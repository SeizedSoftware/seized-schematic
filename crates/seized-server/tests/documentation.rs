//! The machine documentation (T14.31, ADR-0305; CLD-051 to CLD-059): who sees what, structure,
//! codes, copies that go and come, sharing and projects.

mod people;

use std::collections::BTreeSet;
use std::io::Read;
use std::sync::Arc;

use people::{Browser, Server, backup, between, id};
use seized_core::cloud::API;
use seized_server::{Answer, InProcess, Options, Run};
use serde_json::{Value, json};

const D: &str = "/documentations";

fn member(s: &Server, admin: &Browser, email: &str, role: &str) -> Browser {
    let b = s.member(admin, email);
    admin.ok(
        "POST",
        "/members/roles",
        json!({"members": [id(&admin.member(email))],
               "roles": {"Documentation": role, "Viewer": role}}),
    );
    b
}

fn send(b: &Browser, method: &str, path: &str, body: &[u8]) -> Answer {
    b.send(
        method,
        &format!("{API}{path}"),
        &[("seized-page", "1")],
        body.to_vec(),
    )
}

fn put(b: &Browser, path: &str, body: &[u8]) -> (u16, Value) {
    let a = send(b, "PUT", path, body);
    (a.status, serde_json::from_slice(&a.body).unwrap())
}

/// A documentation `name` of `b`'s for the enclosure with serial number `serial`.
fn made(b: &Browser, name: &str, serial: &str) -> String {
    let body = json!({"name": name, "enclosure": {"part": "8806.000", "serial": serial}});
    id(&b.ok("POST", D, body))
}

fn names(b: &Browser) -> Vec<String> {
    let all = b.get(D);
    let docs = all["documentations"].as_array().unwrap();
    docs.iter()
        .map(|d| d["name"].as_str().unwrap().to_string())
        .collect()
}

fn share(b: &Browser, docs: &[&str], members: &[&str], on: bool) -> Value {
    let body = json!({"documentations": docs, "members": members, "share": on});
    b.ok("POST", &format!("{D}/shares"), body)["changed"].clone()
}

fn blobs(s: &Server) -> usize {
    std::fs::read_dir(s.dir().join("blobs"))
        .map(|all| all.filter(|f| f.as_ref().unwrap().path().is_file()).count())
        .unwrap_or(0)
}

#[test]
fn everybody_sees_what_their_role_and_shares_give() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let ben = member(&s, &admin, "ben@example.com", "Designer");
    let carl = member(&s, &admin, "carl@example.com", "User");
    let gus = member(&s, &admin, "gus@example.com", "Guest");
    let press = made(&ben, "Press", "1");
    let own = made(&admin, "Saw", "2");
    let (status, _) = put(&ben, &format!("{D}/{press}/files?name=manual.pdf"), b"%PDF");
    assert_eq!(status, 201);

    // CLD-051: administrators see all, designers their own and shared ones, others shared ones.
    assert_eq!(names(&admin), ["Press", "Saw"]);
    assert_eq!(names(&ben), ["Press"]);
    assert_eq!(names(&carl), [""; 0]);
    let at = format!("{D}/{press}");
    carl.refused(404, "GET", &at, Value::Null);
    ben.refused(404, "GET", &format!("{D}/{own}"), Value::Null);
    ben.refused(404, "DELETE", &format!("{D}/{own}"), Value::Null);

    let of = |email: &str| id(&admin.member(email));
    let (c, g) = (of("carl@example.com"), of("gus@example.com"));
    assert_eq!(share(&ben, &[&press], &[&c, &g], true), 2);
    assert_eq!(
        (names(&carl), names(&gus)),
        (vec!["Press".into()], vec!["Press".into()])
    );
    let file = id(&carl.get(&at)["files"][0]);
    let content = format!("{at}/files/{file}/versions/1");
    assert_eq!(send(&carl, "GET", &content, b"").body, b"%PDF");
    // A guest opens no files, and a user changes nothing.
    assert_eq!(send(&gus, "GET", &content, b"").status, 403);
    assert_eq!(send(&gus, "GET", &format!("{at}/archive"), b"").status, 403);
    carl.refused(403, "DELETE", &at, Value::Null);
    carl.refused(403, "POST", &format!("{at}/folders"), json!({"name": "x"}));
    assert_eq!(share(&admin, &[&press], &[&c], false), 1);
    carl.refused(404, "GET", &at, Value::Null);

    // CLD-057: three documentations with two users in one action make six grants.
    let more = [made(&ben, "Drill", "3"), made(&ben, "Lathe", "4")];
    let three = [&*press, &*more[0], &*more[1]];
    assert_eq!(share(&ben, &three, &[&c, &g], true), 5, "one was there");
    let grants: i64 = s
        .db()
        .query_row("SELECT COUNT(*) FROM doc_shares", [], |r| r.get(0))
        .unwrap();
    assert_eq!(grants, 6);
    // All or nothing: one documentation that is not Ben's to share.
    let body = json!({"documentations": [press, own], "members": [c], "share": false});
    ben.refused(404, "POST", &format!("{D}/shares"), body);
    assert_eq!(names(&carl).len(), 3);
}

#[test]
fn folders_files_and_locations_are_kept_in_order() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let hall = id(&admin.ok("POST", &format!("{D}/locations"), json!({"name": "Hall 1"})));
    let bay = json!({"name": "Bay", "parent": hall});
    let bay = id(&admin.ok("POST", &format!("{D}/locations"), bay));
    admin.refused(
        409,
        "POST",
        &format!("{D}/locations"),
        json!({"name": "hall 1"}),
    );
    // CLD-055: a template gives folders; deleting it leaves them.
    let template = json!({"name": "Plant", "folders": [{"name": "Electrics", "folders": [{"name": "Plans"}]}]});
    let template = id(&admin.ok("PUT", &format!("{D}/templates"), template)[0]);
    let new = json!({"name": "Press", "enclosure": {"serial": "1"}, "location": bay, "template": template});
    let doc = admin.ok("POST", D, new);
    admin.ok("DELETE", &format!("{D}/templates/{template}"), Value::Null);
    assert_eq!(doc["place"], json!(["Hall 1", "Bay"]));
    let at = format!("{D}/{}", id(&doc));
    let doc = admin.get(&at);
    let folder = |name: &str| {
        let all = doc["folders"].as_array().unwrap();
        id(all.iter().find(|f| f["name"] == name).unwrap())
    };
    let (electrics, plans) = (folder("Electrics"), folder("Plans"));

    // CLD-058: versions, comments, and the files that are taken.
    let files = format!("{at}/files");
    let (_, added) = put(
        &admin,
        &format!("{files}?name=a.txt&folder={plans}"),
        b"one",
    );
    let file = format!("{files}/{}", added["file"].as_str().unwrap());
    assert_eq!(
        put(&admin, &format!("{files}?name=A.TXT&folder={plans}"), b"x").0,
        409
    );
    assert_eq!(put(&admin, &format!("{files}?name=page.html"), b"x").0, 415);
    assert_eq!(
        put(&admin, &format!("{files}?name=fake.sschbak"), b"x").0,
        415
    );
    let (_, now) = put(&admin, &format!("{file}/versions"), b"two");
    assert_eq!(now["files"][0]["version"], 2);
    admin.ok("POST", &format!("{file}/comments"), json!("Check page 3"));
    let past = admin.get(&file);
    assert_eq!(past["versions"].as_array().unwrap().len(), 2);
    assert_eq!(past["comments"][0]["text"], "Check page 3");
    assert_eq!(
        send(&admin, "GET", &format!("{file}/versions/1"), b"").body,
        b"one"
    );
    admin.ok("DELETE", &format!("{file}/versions/2"), Value::Null);
    admin.refused(400, "DELETE", &format!("{file}/versions/1"), Value::Null);

    // A file moves inside its documentation only.
    let other = made(&admin, "Saw", "2");
    let theirs = admin.ok(
        "POST",
        &format!("{D}/{other}/folders"),
        json!({"name": "Plans"}),
    );
    let theirs = id(&theirs["folders"][0]);
    let said = admin.refused(400, "PUT", &file, json!(theirs));
    assert!(
        said.contains("no such folder in this documentation"),
        "{said}"
    );
    // The top of the documentation, which the page says as `null`.
    let json = [("content-type", "application/json"), ("seized-page", "1")];
    let top = admin.send("PUT", &format!("{API}{file}"), &json, b"null".to_vec());
    assert_eq!(top.status, 200);
    admin.ok("PUT", &file, json!(plans));
    let into_itself = json!({"name": "Electrics", "parent": plans});
    admin.refused(
        400,
        "PUT",
        &format!("{at}/folders/{electrics}"),
        into_itself,
    );

    // CLD-053: deleting a folder deletes what is in the folders in it.
    assert_eq!(blobs(&s), 1);
    let now = admin.ok("DELETE", &format!("{at}/folders/{electrics}"), Value::Null);
    assert_eq!(
        (now["folders"].clone(), now["files"].clone()),
        (json!([]), json!([]))
    );
    assert_eq!(blobs(&s), 0);
    assert_eq!(now["activities"][0]["kind"], "FolderDeleted");

    // Deleting a location deletes what it holds, unless somebody would not see it.
    let dora = member(&s, &admin, "dora@example.com", "Designer");
    dora.refused(403, "DELETE", &format!("{D}/locations/{hall}"), Value::Null);
    admin.ok("DELETE", &format!("{D}/locations/{hall}"), Value::Null);
    assert_eq!(names(&admin), ["Saw"]);
    assert_eq!(admin.get(D)["locations"], json!([]));
}

#[test]
fn a_code_leads_to_its_documentation() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let carl = member(&s, &admin, "carl@example.com", "User");
    let doc = made(&admin, "Press", "A1");
    let at = format!("{D}/{doc}");
    let shown = admin.get(&at);
    let link = shown["link"].as_str().unwrap();
    assert!(shown["qr"].as_str().unwrap().starts_with("<svg"));
    let scan = |b: &Browser, text: &str| b.ok("POST", &format!("{D}/scan"), json!(text));
    assert_eq!(id(&scan(&admin, link)["documentations"][0]), doc);
    // Somebody who does not see it learns only that it is a code of this kind.
    let found = scan(&carl, link);
    assert_eq!(
        (&found["documentations"], &found["code"]),
        (&json!([]), &json!(true))
    );
    assert_eq!(found["organization"], Value::Null);
    // The type plate of a registered enclosure, and one nobody registered (CLD-052).
    assert_eq!(
        id(&scan(&admin, "PN=8806.000;SN=a1")["documentations"][0]),
        doc
    );
    let new = scan(&admin, "https://x.example/01/8806.000/21/B2");
    assert_eq!(new["documentations"], json!([]));
    assert_eq!(new["plate"]["serial"], "B2");

    let e = id(&shown["enclosures"][0]);
    let components = format!("{at}/enclosures/{e}/components");
    let now = admin.ok(
        "POST",
        &components,
        json!({"part": "3RT2015", "serial": "9"}),
    );
    assert_eq!(now["enclosures"][0]["components"][0]["part"], "3RT2015");
    admin.refused(400, "DELETE", &format!("{at}/enclosures/{e}"), Value::Null);
    admin.ok("POST", &format!("{at}/enclosures"), new["plate"].clone());
    let read = scan(&admin, "https://x.example/01/8806.000/21/B2");
    assert_eq!(id(&read["documentations"][0]), doc);

    // CLD-052: up to two items of the machine information, which must be there.
    let information = json!({"contacts": "Ada", "delivered": "2026-05-01",
        "fields": [{"name": "Weight", "kind": "Number", "value": "120.5"}]});
    admin.ok("PUT", &format!("{at}/information"), information);
    let bad = json!({"fields": [{"name": "Weight", "kind": "Number", "value": "heavy"}]});
    admin.refused(400, "PUT", &format!("{at}/information"), bad);
    let sticker = format!("{at}/sticker");
    let now = admin.ok("PUT", &sticker, json!(["delivered", "field:Weight"]));
    let on_it = json!([{"key": "delivered", "value": "2026-05-01"},
                       {"key": "field:Weight", "value": "120.5"}]);
    assert_eq!(now["sticker"], on_it);
    admin.refused(
        400,
        "PUT",
        &sticker,
        json!(["contacts", "delivered", "field:Weight"]),
    );
    admin.refused(400, "PUT", &sticker, json!(["operated"]));
}

#[test]
fn a_downloaded_archive_makes_the_documentation_again() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let doc = made(&admin, "Press", "1");
    let at = format!("{D}/{doc}");
    let now = admin.ok("POST", &format!("{at}/folders"), json!({"name": "Plans"}));
    let plans = id(&now["folders"][0]);
    put(
        &admin,
        &format!("{at}/files?name=a.txt&folder={plans}"),
        b"one",
    );
    put(
        &admin,
        &format!("{at}/files?name=Plant.sschbak"),
        &backup(s.dir()),
    );
    admin.ok(
        "PUT",
        &format!("{at}/information"),
        json!({"contacts": "Ada"}),
    );
    let zip = send(&admin, "GET", &format!("{at}/archive"), b"");
    assert_eq!(zip.status, 200);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip.body.clone())).unwrap();
    let held: BTreeSet<String> = archive
        .file_names()
        .map(|n| n.unwrap().into_owned())
        .collect();
    let wanted = [
        "documentation.json",
        "Files/Plans/a.txt",
        "Files/Plant.sschbak",
    ];
    assert_eq!(held, wanted.map(String::from).into());
    let mut text = String::new();
    archive
        .by_name("Files/Plans/a.txt")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "one");

    // CLD-055 AC, in another organization.
    let bob = s.company_of("Bolt", "bob@example.com");
    let import = format!("{D}/import");
    let (status, copy) = put(&bob, &import, &zip.body);
    assert_eq!(status, 201, "{copy}");
    assert_eq!(copy["name"], "Press");
    assert_eq!(copy["information"]["contacts"], "Ada");
    assert_eq!(copy["enclosures"][0]["serial"], "1");
    assert_eq!(copy["folders"][0]["name"], "Plans");
    let files = copy["files"].as_array().unwrap();
    let names: Vec<_> = files.iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["a.txt", "Plant.sschbak"]);
    assert_ne!(copy["link"], admin.get(&at)["link"], "a code of its own");

    // What is no such archive leaves nothing behind.
    let before = blobs(&s);
    assert_eq!(put(&bob, &import, b"no zip").0, 400);
    let mut evil = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let head = json!({"name": "Evil", "enclosures": [{"serial": "1"}],
        "files": [{"name": "../x.txt", "sha256": "", "size": 0}]});
    for (name, data) in [
        ("documentation.json", head.to_string()),
        ("Files/../x.txt", "evil".into()),
    ] {
        evil.start_file(name, options).unwrap();
        std::io::Write::write_all(&mut evil, data.as_bytes()).unwrap();
    }
    let evil = evil.finish().unwrap().into_inner();
    assert_eq!(put(&bob, &import, &evil).0, 400);
    assert_eq!(blobs(&s), before);
    assert_eq!(bob.get(D)["documentations"].as_array().unwrap().len(), 1);
}

#[test]
fn a_copy_goes_to_somebody_outside_once() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let bob = s.company_of("Bolt", "bob@example.com");
    member(&s, &admin, "carl@example.com", "User");
    let doc = made(&admin, "Press", "1");
    let at = format!("{D}/{doc}");
    put(&admin, &format!("{at}/files?name=a.txt"), b"one");
    let link = admin.get(&at)["link"].clone();
    let to = format!("{at}/recipients");
    let inbox = format!("{D}/inbox");
    let send_to = |email: &str, sticker: bool| json!({"email": email, "message": "As <agreed>", "sticker": sticker});
    // Members get a share instead.
    admin.refused(400, "POST", &to, send_to("carl@example.com", false));
    let sent = admin.ok("POST", &to, send_to("bob@example.com", true));
    admin.refused(400, "POST", &to, send_to("bob@example.com", false));
    admin.refused(400, "POST", &to, send_to("eve@example.com", true));
    let (subject, body) = s.mail("bob@example.com");
    assert!(subject.contains("Press"), "{subject}");
    assert!(body.contains("As &lt;agreed&gt;"), "{body}");
    assert!(between(&body, "href=\"", "\"").ends_with("/documentation/#inbox"));

    // Recalled, it is gone; sent again it waits (CLD-056).
    let first = id(&sent[0]);
    assert_eq!(
        admin.ok("DELETE", &format!("{to}/{first}"), Value::Null),
        json!([])
    );
    assert_eq!(bob.get(&inbox), json!([]));
    admin.ok("POST", &to, send_to("bob@example.com", true));
    // It is a copy: what changes now does not reach it.
    admin.ok("PUT", &at, json!({"name": "Press 2", "location": null}));
    let waits = bob.get(&inbox);
    assert_eq!(waits[0]["name"], "Press");
    assert_eq!(waits[0]["link"], link);
    let found = bob.ok("POST", &format!("{D}/scan"), link.clone());
    assert_eq!(found["received"], true);
    // Nobody else has it in their inbox, nor may take it from there.
    let one = format!("{inbox}/{}", id(&waits[0]));
    assert_eq!(admin.get(&inbox), json!([]));
    admin.refused(404, "POST", &one, json!({"location": null}));
    admin.refused(404, "DELETE", &one, Value::Null);
    // An access token of Bob's reads no inbox: what comes from outside is for the person.
    let bearer = format!("Bearer {}", bob.token("Documentation"));
    let path = format!("{API}{inbox}");
    let answer = s
        .browser()
        .send("GET", &path, &[("authorization", &bearer)], Vec::new());
    assert_eq!(answer.status, 403, "{:?}", String::from_utf8(answer.body));

    let taken = bob.ok("POST", &one, json!({"location": null}));
    assert_eq!((&taken["link"], &taken["mine"]), (&link, &json!(true)));
    assert_eq!(taken["files"][0]["name"], "a.txt");
    // Once: it waits no more, cannot be recalled, and the sender has a new code.
    bob.refused(404, "POST", &one, json!({"location": null}));
    assert_eq!(admin.get(&to), json!([]));
    assert_ne!(admin.get(&at)["link"], link);
    admin.ok("DELETE", &at, Value::Null);
    let file = id(&taken["files"][0]);
    let content = format!("{D}/{}/files/{file}/versions/1", id(&taken));
    assert_eq!(
        send(&bob, "GET", &content, b"").body,
        b"one",
        "kept for Bob"
    );
}

/// The program that draws projects, as a stand-in.
fn program() -> Run {
    Arc::new(|args, _| {
        let form = r#"{"project": "Plant", "pages": [], "models": []}"#;
        std::fs::write(&args[2], form).map_err(|e| e.to_string())
    })
}

#[test]
fn a_project_is_one_in_three_stores() {
    let tmp = tempfile::tempdir().unwrap();
    let options = Options {
        open: true,
        ..Options::default()
    };
    let server = Arc::new(InProcess::with_program(tmp.path(), options, program()).unwrap());
    let s = Server { tmp, server };
    let admin = s.company_of("Acme", "ada@example.com");
    let carl = member(&s, &admin, "carl@example.com", "User");
    let c = id(&admin.member("carl@example.com"));
    let (press, saw) = (made(&admin, "Press", "1"), made(&admin, "Saw", "2"));
    let data = backup(s.dir());
    // CLD-059: the file has the project's name; both hold one project.
    let add = |doc: &str, name: &str| {
        let (status, now) = put(&admin, &format!("{D}/{doc}/files?name={name}"), &data);
        assert_eq!(status, 201, "{now}");
        assert_eq!(now["documentation"]["files"][0]["name"], "Plant.sschbak");
        format!("{D}/{doc}/files/{}", now["file"].as_str().unwrap())
    };
    let (one, two) = (add(&press, "other.sschbak"), add(&saw, "Plant.sschbak"));
    assert_eq!(admin.get(&one)["also_in"], json!(["Saw"]));
    let items = admin.get("/items");
    assert_eq!(items.as_array().unwrap().len(), 1);
    assert_eq!(items[0]["name"], "Plant.sschbak");

    // Opened first, it is published; for a user it is shared with, too.
    carl.refused(404, "POST", &format!("{one}/open"), Value::Null);
    share(&admin, &[&press], &[&c], true);
    let open = |b: &Browser, file: &str| -> String {
        for _ in 0..200 {
            let now = b.ok("POST", &format!("{file}/open"), Value::Null);
            if now["ready"] == true {
                return now["item"].as_str().unwrap().to_string();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("never drawn");
    };
    let item = open(&carl, &one);
    let seen = |b: &Browser| b.get("/viewer/projects").as_array().unwrap().len();
    assert_eq!((seen(&carl), seen(&admin)), (1, 1));
    share(&admin, &[&press], &[&c], false);
    assert_eq!(seen(&carl), 0, "it goes with the share");

    // Deleted in data management, it is made again from the backup here.
    admin.ok("DELETE", &format!("/items/{item}"), Value::Null);
    assert_eq!(seen(&admin), 0);
    let again = open(&admin, &two);
    assert_ne!(again, item);
    assert_eq!(seen(&admin), 1);

    // One of two copies leaves the project; the last takes it from all three.
    admin.ok("DELETE", &one, Value::Null);
    assert_eq!(admin.get("/items").as_array().unwrap().len(), 1);
    admin.ok("DELETE", &two, Value::Null);
    assert_eq!(admin.get("/items"), json!([]));
    assert_eq!(seen(&admin), 0);
    assert_eq!(blobs(&s), 0);

    // From data management, for whoever may copy it there.
    let folder = id(&admin.ok("POST", "/folders", json!({"name": "Plans"})));
    let path = format!("/folders/{folder}/projects/P.sschbak");
    let stored = id(&put(&admin, &path, &data).1);
    let dora = member(&s, &admin, "dora@example.com", "Designer");
    let hers = made(&dora, "Drill", "3");
    let body = json!({"item": stored});
    dora.refused(403, "POST", &format!("{D}/{hers}/projects"), body.clone());
    // Nor does a token for the documentation alone reach data management.
    let bearer = format!("Bearer {}", admin.token("Documentation"));
    let headers = [
        ("authorization", &*bearer),
        ("content-type", "application/json"),
    ];
    let path = format!("{API}{D}/{press}/projects");
    let bytes = body.to_string().into_bytes();
    let answer = s.browser().send("POST", &path, &headers, bytes);
    assert_eq!(answer.status, 403, "{:?}", String::from_utf8(answer.body));
    let now = admin.ok("POST", &format!("{D}/{press}/projects"), body);
    assert_eq!(now["documentation"]["files"][0]["name"], "Plant.sschbak");
    // The same project elsewhere is another one for somebody who does not see this.
    let (_, own) = put(&dora, &format!("{D}/{hers}/files?name=x.sschbak"), &data);
    assert_eq!(own["documentation"]["files"][0]["copies"], 1);
    assert_eq!(admin.get("/items").as_array().unwrap().len(), 3);
}
