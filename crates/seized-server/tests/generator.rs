//! The project generator in the browser (T14.31, ADR-0309; BLD-001, BLD-005, BLD-023, BLD-024,
//! BLD-026): who shares libraries, who answers which versions, and where the project goes.

mod people;

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};

use people::{Browser, Server, backup, id};
use seized_core::bld::{Library, TypicalKind};
use seized_core::bld_groups::{add_element, set_instances};
use seized_core::bld_layout::Script;
use seized_core::bld_plan::Spot;
use seized_core::bld_share::Change;
use seized_core::bld_typicals::{Instancing, create};
use seized_core::cloud::API;
use seized_server::{InProcess, Options, Run};
use serde_json::{Value, json};

const L: &str = "/generator/libraries";

/// What the stand-in for the program was asked: the arguments and the project it got.
type Asked = Arc<Mutex<Vec<(Vec<String>, Option<Vec<u8>>)>>>;

struct Org {
    s: Server,
    admin: Browser,
    designer: Browser,
    user: Browser,
    /// Without a role in the generator.
    outsider: Browser,
    folder: String,
    asked: Asked,
    /// What the program waits for before it ends.
    gate: Arc<Mutex<()>>,
    /// The project the program makes.
    made: Vec<u8>,
}

fn role(admin: &Browser, email: &str, generator: impl Into<Value>, data: &str) {
    admin.ok(
        "POST",
        "/members/roles",
        json!({"members": [id(&admin.member(email))],
               "roles": {"Typicals": generator.into(), "DataManagement": data}}),
    );
}

fn after<'a>(args: &'a [String], option: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == option)?;
    args.get(at + 1).map(String::as_str)
}

fn org() -> Org {
    let tmp = tempfile::tempdir().unwrap();
    let made = backup(tmp.path());
    let (asked, gate) = (Asked::default(), Arc::new(Mutex::new(())));
    let (log, wait, out) = (asked.clone(), gate.clone(), made.clone());
    let program: Run = Arc::new(move |args: &[OsString], _: &Path| {
        let args: Vec<String> = args.iter().map(|a| a.to_str().unwrap().into()).collect();
        assert_eq!(args[0], "generate-shared");
        let answers = std::fs::read_to_string(after(&args, "--answers").unwrap()).unwrap();
        let project = after(&args, "--project").map(|p| std::fs::read(p).unwrap());
        std::fs::write(&args[2], &out).unwrap();
        let said = after(&args, "--messages").unwrap();
        std::fs::write(said, r#"["1 page generated"]"#).unwrap();
        let broken = answers.contains("broken");
        log.lock().unwrap().push((args, project));
        drop(wait.lock().unwrap());
        if broken {
            return Err("the macro is broken".into());
        }
        Ok(())
    });
    let server = InProcess::with_program(tmp.path(), Options::default(), program).unwrap();
    let server = Arc::new(server);
    let s = Server { tmp, server };
    let admin = s.company_of("Acme", "a@example.com");
    role(&admin, "a@example.com", "Designer", "Admin");
    let person = |email: &str, generator: Value, data: &str| {
        let b = s.member(&admin, email);
        role(&admin, email, generator, data);
        b
    };
    let designer = person("d@example.com", json!("Designer"), "Designer");
    let user = person("u@example.com", json!("User"), "Designer");
    let outsider = person("g@example.com", Value::Null, "Designer");
    let folder = id(&designer.ok(
        "POST",
        "/folders",
        json!({"name": "Plants", "parent": null}),
    ));
    Org {
        s,
        admin,
        designer,
        user,
        outsider,
        folder,
        asked,
        gate,
        made,
    }
}

/// Configurator Line of up to so many Motors, each asking its name, and one with a script.
fn machines() -> Library {
    let mut lib = Library::new("Machines").unwrap();
    let c = &mut lib.editing;
    create(c, TypicalKind::Group, "Motor").unwrap();
    seized_core::bld_vars::create(&mut c.typicals[0].variables, "Name").unwrap();
    c.typicals[0].variables[0].mandatory = true;
    create(c, TypicalKind::Configurator, "Line").unwrap();
    add_element(c, "Line", "Motor").unwrap();
    set_instances(c, "Line", 0, Instancing::Unlimited).unwrap();
    create(c, TypicalKind::Script, "After").unwrap();
    c.typicals[2].script = Some(Script {
        file: "after.rhai".into(),
        status: Default::default(),
        parameters: Vec::new(),
    });
    create(c, TypicalKind::Group, "Afterwards").unwrap();
    add_element(c, "Afterwards", "After").unwrap();
    create(c, TypicalKind::Configurator, "Scripted").unwrap();
    add_element(c, "Scripted", "Afterwards").unwrap();
    lib
}

fn packed(lib: &Library) -> Vec<u8> {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("after.rhai"), "1").unwrap();
    let package = tmp.path().join("p.zip");
    seized_store::bld_package::pack(lib, tmp.path(), &package).unwrap();
    std::fs::read(package).unwrap()
}

fn put(b: &Browser, path: &str, body: Vec<u8>) -> (u16, Value) {
    let a = b.send(
        "PUT",
        &format!("{API}{path}"),
        &[("seized-page", "1")],
        body,
    );
    let text = String::from_utf8_lossy(&a.body).into_owned();
    let said = serde_json::from_str(&text).unwrap_or(Value::String(text));
    (a.status, said)
}

fn blobs(s: &Server) -> usize {
    let all = std::fs::read_dir(s.dir().join("blobs")).unwrap();
    all.filter(|f| f.as_ref().unwrap().path().is_file()).count()
}

impl Org {
    /// The library with one published version, shared: its path.
    fn shared(&self) -> String {
        let mut lib = machines();
        lib.publish();
        let (status, said) = put(&self.designer, L, packed(&lib));
        assert_eq!(status, 200, "{said}");
        format!("{L}/{}", id(&said))
    }
}

/// The answers for one motor `name` of version 1.
fn answers(b: &Browser, library: &str, name: &str) -> String {
    let ask = |answers: Value, change: Option<Change>| {
        let body = json!({"version": 1, "configurator": "Line", "answers": answers,
                          "change": change});
        b.ok("POST", &format!("{library}/questions"), body)["answers"].clone()
    };
    let value = Change::Value {
        spot: Spot::of(0, 0),
        name: "Name".into(),
        text: name.into(),
    };
    let given = ask(ask(Value::Null, None), Some(value));
    given.as_str().unwrap().to_string()
}

/// How the project came out.
fn ended(b: &Browser) -> Value {
    for _ in 0..500 {
        let run = b.get("/generator/run");
        if run["progress"] != "Running" {
            return run;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("generating does not end")
}

#[test]
fn designers_share_libraries_and_users_see_what_is_published() {
    let o = org();
    let mut lib = machines();
    lib.description = "Conveyors".into();
    let (status, first) = put(&o.designer, L, packed(&lib));
    assert_eq!(status, 200, "{first}");
    // Without a published version it is not there for a user.
    assert_eq!(o.user.get(L), json!([]));
    o.user.refused(
        404,
        "GET",
        &format!("{L}/{}/configurators", id(&first)),
        Value::Null,
    );
    assert_eq!(put(&o.user, L, packed(&lib)).0, 403);
    o.outsider.refused(403, "GET", L, Value::Null);
    // Shared again it is the same library, and the first file is gone.
    lib.publish();
    lib.publish();
    lib.set_published(1, false).unwrap();
    let (_, second) = put(&o.designer, L, packed(&lib));
    assert_eq!(id(&second), id(&first));
    assert_eq!(blobs(&o.s), 1);
    let numbers = |b: &Browser| -> Vec<Value> {
        let all = b.get(L)[0]["versions"].clone();
        let all = all.as_array().unwrap();
        all.iter().map(|v| v["number"].clone()).collect()
    };
    assert_eq!(numbers(&o.user), [2]);
    assert_eq!(numbers(&o.designer), [Value::Null, json!(2), json!(1)]);
    // Nor is what is not published answered to those who guess it.
    let at = format!("{L}/{}", id(&first));
    for version in ["", "?version=1"] {
        let path = format!("{at}/configurators{version}");
        o.user.refused(400, "GET", &path, Value::Null);
        o.designer.get(&path);
    }
    let offered = o.user.get(&format!("{at}/configurators?version=2"));
    assert_eq!(offered[0]["name"], "Line");
    assert_eq!(offered[0]["desktop_only"], false);
    assert_eq!(offered[1]["desktop_only"], true);
    // The package holds every version and the macros: it is the Designers'.
    let package = format!("{at}/package");
    o.user.refused(403, "GET", &package, Value::Null);
    let headers = [("seized-page", "1")];
    let got = o
        .designer
        .send("GET", &format!("{API}{package}"), &headers, Vec::new());
    assert_eq!(got.body, packed(&lib));
    // Another organization has none of it.
    let other = o.s.company_of("Other", "x@example.com");
    role(&other, "x@example.com", "Designer", "Admin");
    assert_eq!(other.get(L), json!([]));
    other.refused(404, "GET", &package, Value::Null);
    other.refused(404, "DELETE", &at, Value::Null);
    // What is no library is refused and leaves nothing.
    assert_eq!(put(&o.designer, L, b"PK nonsense".to_vec()).0, 400);
    assert_eq!(blobs(&o.s), 1);
    o.user.refused(403, "DELETE", &at, Value::Null);
    o.designer.ok("DELETE", &at, Value::Null);
    assert_eq!(blobs(&o.s), 0);
}

#[test]
fn answers_go_out_as_a_file_and_come_back() {
    let o = org();
    let at = o.shared();
    let given = answers(&o.user, &at, "M7");
    for xml in [true, false] {
        let body = json!({"version": 1, "answers": given, "xml": xml});
        let headers = [("seized-page", "1"), ("content-type", "application/json")];
        let path = format!("{API}{at}/export");
        let file = o
            .user
            .send("POST", &path, &headers, body.to_string().into_bytes());
        assert_eq!(file.status, 200);
        let name = if xml { "line.xml" } else { "line.xlsx" };
        let data = seized_core::base64::encode(&file.body);
        let body = json!({"version": 1, "configurator": "Line",
                          "file": {"name": name, "data": data}});
        let read = o.user.ok("POST", &format!("{at}/questions"), body);
        assert_eq!(read["answers"], given, "{name}");
        assert_eq!(read["form"][0]["instances"][0]["fields"][0]["value"], "M7");
    }
    // Made-up answers are refused, not evaluated.
    let many = json!({"Instances": {"element": 0, "count": 100_000}});
    let body = json!({"version": 1, "configurator": "Line", "change": many});
    let why = o
        .user
        .refused(400, "POST", &format!("{at}/questions"), body);
    assert!(why.contains("At most"), "{why}");
}

#[test]
fn a_project_is_generated_into_data_management() {
    let o = org();
    let at = o.shared();
    let path = format!("{at}/generate");
    let new = |name: &str| json!({"new": {"folder": o.folder, "name": name, "template": null}});
    let ask = |answers: &str, project: Value| json!({"version": 1, "answers": answers, "project": project});
    // Something mandatory is missing; scripts are the desktop program's.
    let empty = answers(&o.user, &at, "");
    o.user.refused(400, "POST", &path, ask(&empty, new("P1")));
    let body = json!({"version": 1, "configurator": "Scripted"});
    let scripted = o.user.ok("POST", &format!("{at}/questions"), body)["answers"].clone();
    let why = o.user.refused(
        400,
        "POST",
        &path,
        ask(scripted.as_str().unwrap(), new("P1")),
    );
    assert!(why.contains("desktop program"), "{why}");
    assert!(o.asked.lock().unwrap().is_empty());

    let given = answers(&o.user, &at, "M1");
    let begun = o.user.call("POST", &path, ask(&given, new("P1")));
    assert_eq!(begun.0, 202, "{}", begun.1);
    let run = ended(&o.user);
    assert_eq!(run["progress"], "Idle", "{run}");
    assert_eq!(run["last"]["project"], "P1");
    assert_eq!(run["last"]["messages"], json!(["1 page generated"]));
    let items = o.user.get("/items");
    assert_eq!(items[0]["name"], "P1.sschbak");
    assert_eq!(items[0]["id"], run["last"]["item"]);
    let item = json!({"item": run["last"]["item"]});
    // The name is taken now; into the project itself it works, and the program gets it.
    o.user.refused(409, "POST", &path, ask(&given, new("P1")));
    assert_eq!(o.user.call("POST", &path, ask(&given, item.clone())).0, 202);
    assert_eq!(ended(&o.user)["progress"], "Idle");
    {
        let asked = o.asked.lock().unwrap();
        assert_eq!((asked.len(), &asked[0].1), (2, &None));
        assert_eq!(asked[1].1.as_ref(), Some(&o.made));
        assert_eq!(after(&asked[1].0, "--version"), Some("1"));
        assert_eq!(after(&asked[1].0, "--name"), Some("P1"));
    }
    // Others do not see how it went; what fails says why.
    assert_eq!(o.designer.get("/generator/run")["last"], Value::Null);
    let broken = answers(&o.user, &at, "broken");
    o.user.call("POST", &path, ask(&broken, new("P2")));
    let why = ended(&o.user)["progress"]["Failed"].to_string();
    assert!(why.contains("the macro is broken"), "{why}");
    assert_eq!(o.user.get("/items").as_array().unwrap().len(), 1);

    // A template is a basic project.
    let mut with = new("P3");
    with["new"]["template"] = item["item"].clone();
    o.user
        .refused(400, "POST", &path, ask(&given, with.clone()));
    let up = format!("/folders/{}/files/Empty.sschb", o.folder);
    let (_, basic) = put(&o.user, &up, b"basic".to_vec());
    with["new"]["template"] = json!(id(&basic));
    assert_eq!(o.user.call("POST", &path, ask(&given, with)).0, 202);
    assert_eq!(ended(&o.user)["progress"], "Idle");
    let last = o.asked.lock().unwrap().last().unwrap().0.clone();
    assert!(after(&last, "--template").is_some());
}

#[test]
fn whoever_may_not_store_a_project_generates_none() {
    let o = org();
    let at = o.shared();
    let path = format!("{at}/generate");
    let given = answers(&o.user, &at, "M1");
    let ask = |project: Value| json!({"version": 1, "answers": given, "project": project});
    let new = json!({"new": {"folder": o.folder, "name": "P1", "template": null}});
    // A role in the generator gives none in data management.
    for data in [Value::Null, json!("Guest"), json!("User")] {
        let user = id(&o.admin.member("u@example.com"));
        let roles = json!({"DataManagement": data});
        let body = json!({"members": [user], "roles": roles});
        o.admin.ok("POST", "/members/roles", body);
        o.user.refused(403, "POST", &path, ask(new.clone()));
    }
    role(&o.admin, "u@example.com", "User", "Designer");
    // Nor does an access token for the generator reach the stored projects.
    let bearer = format!("Bearer {}", o.user.token("Typicals"));
    let headers = [
        ("authorization", bearer.as_str()),
        ("content-type", "application/json"),
    ];
    let by_token = |method: &str, path: &str, body: Vec<u8>| {
        o.s.browser()
            .send(method, &format!("{API}{path}"), &headers, body)
            .status
    };
    assert_eq!(by_token("GET", L, Vec::new()), 200);
    let body = ask(new.clone()).to_string().into_bytes();
    assert_eq!(by_token("POST", &path, body), 403);
    assert!(o.asked.lock().unwrap().is_empty());

    // Whoever lost the role while it was made stores nothing, nor is a change overwritten.
    let while_running = |project: Value, change: &dyn Fn()| -> String {
        let before = o.asked.lock().unwrap().len();
        let gate = o.gate.lock().unwrap();
        assert_eq!(o.user.call("POST", &path, ask(project)).0, 202);
        while o.asked.lock().unwrap().len() == before {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        change();
        drop(gate);
        ended(&o.user)["progress"]["Failed"].to_string()
    };
    let demoted = || role(&o.admin, "u@example.com", "User", "Guest");
    let why = while_running(new, &demoted);
    assert!(why.contains("may not"), "{why}");
    assert_eq!(o.designer.get("/items"), json!([]));
    role(&o.admin, "u@example.com", "User", "Designer");
    let up = format!("/folders/{}/projects/Plant.sschbak", o.folder);
    let item = id(&put(&o.user, &up, o.made.clone()).1);
    let mut other = o.made.clone();
    other.push(0);
    let changed = || {
        let (status, said) = put(&o.user, &up, other.clone());
        assert!(status < 300, "{said}");
    };
    let why = while_running(json!({"item": item}), &changed);
    assert!(why.contains("changed meanwhile"), "{why}");
}
