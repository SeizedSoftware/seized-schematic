//! What the data management page does (T14.31; CLD-028 … CLD-037), driven as browsers drive it.

mod people;

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

use people::{Browser, Server, id};
use seized_core::cloud::API;
use seized_server::{InProcess, Options, Run};
use serde_json::{Value, json};

/// A project backup with a document, an image and a file that belongs to neither.
fn backup(dir: &Path) -> Vec<u8> {
    let path = dir.join("made.sschbak");
    let mut db = seized_store::ProjectDb::create(&path).unwrap();
    for (name, data) in [
        (
            ".package/backup.toml",
            "project = \"Plant\"\nsubdirectory = \"\"\ndescription = \"\"\ncreated_by = \"Ada\"\ncreated_at = 0\n",
        ),
        ("documents/pumps/manual.pdf", "%PDF"),
        ("images/logo.png", "png"),
        ("models/cabinet.step", "step"),
    ] {
        db.add_basic_file(name, data.as_bytes()).unwrap();
    }
    drop(db);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    bytes
}

const PAGE: (&str, &str) = ("seized-page", "1");

fn put(b: &Browser, path: &str, body: Vec<u8>) -> (u16, Value) {
    let a = b.send("PUT", &format!("{API}{path}"), &[PAGE], body);
    let text = String::from_utf8_lossy(&a.body).into_owned();
    (
        a.status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

fn file(b: &Browser, folder: &str, name: &str, body: &[u8]) -> String {
    let (status, item) = put(b, &format!("/folders/{folder}/files/{name}"), body.to_vec());
    assert_eq!(status, 201, "{item}");
    id(&item)
}

fn folder(b: &Browser, name: &str) -> String {
    id(&b.ok("POST", "/folders", json!({"name": name, "parent": null})))
}

/// Gives `email` a data management role.
fn role(admin: &Browser, email: &str, role: &str) -> String {
    let member = id(&admin.member(email));
    admin.ok(
        "POST",
        "/members/roles",
        json!({"members": [member], "roles": {"DataManagement": role, "Viewer": role}}),
    );
    member
}

/// An organization with its administrator and a member of each other role, one folder and in it
/// a file of the designer.
struct Org {
    s: Server,
    admin: Browser,
    designer: Browser,
    user: Browser,
    user_id: String,
    guest: Browser,
    guest_id: String,
    folder: String,
    file: String,
}

fn org_on(s: Server) -> Org {
    let admin = s.company_of("Acme", "a@example.com");
    role(&admin, "a@example.com", "Admin");
    let designer = s.member(&admin, "d@example.com");
    role(&admin, "d@example.com", "Designer");
    let user = s.member(&admin, "u@example.com");
    let user_id = role(&admin, "u@example.com", "User");
    let guest = s.member(&admin, "g@example.com");
    let guest_id = role(&admin, "g@example.com", "Guest");
    let folder = folder(&designer, "Machines");
    let file = file(&designer, &folder, "notes.txt", b"torque 12 Nm");
    Org {
        s,
        admin,
        designer,
        user,
        user_id,
        guest,
        guest_id,
        folder,
        file,
    }
}

fn org() -> Org {
    org_on(Server::with(Options {
        url: "https://cloud.example.com".into(),
        ..Options::default()
    }))
}

impl Org {
    fn share(&self, item: &str, grants: &[(&str, &str)]) {
        let internal: Vec<Value> = grants
            .iter()
            .map(|(a, p)| json!({"subject": {"Account": a}, "permission": p, "until": null}))
            .collect();
        self.designer.ok(
            "PUT",
            &format!("/items/{item}/shares"),
            json!({"internal": internal, "external": []}),
        );
    }
}

#[test]
fn a_projects_documents_and_images_go_into_folders_beside_it_when_asked() {
    // CLD-030.
    let o = org();
    let archive = backup(o.s.dir());
    let path = format!("/folders/{}/projects/Plant.sschbak", o.folder);
    assert_eq!(put(&o.designer, &path, archive.clone()).0, 201);
    assert_eq!(o.designer.get("/folders").as_array().unwrap().len(), 1);
    for expected in [200, 200] {
        let (status, item) = put(&o.designer, &format!("{path}?unpack=true"), archive.clone());
        assert_eq!(status, expected);
        assert_eq!(item["name"], "Plant.sschbak");
        let folders = o.designer.get("/folders");
        let mut names: Vec<&str> = folders
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["Documents", "Images", "Machines", "Plant", "pumps"]);
        let items = o.designer.get("/items");
        let mut names: Vec<&str> = items
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            ["Plant.sschbak", "logo.png", "manual.pdf", "notes.txt"]
        );
    }
    // Whoever may not upload unpacks nothing.
    let (status, _) = put(&o.user, &format!("{path}?unpack=true"), archive);
    assert_eq!(status, 403);
}

#[test]
fn a_file_is_shown_to_a_user_and_not_to_a_guest_and_never_runs() {
    // CLD-028, CLD-029: Limited views, View sees the details only.
    let o = org();
    let view = format!("{API}/items/{}/view", o.file);
    let see = |b: &Browser| b.send("GET", &view, &[PAGE], Vec::new());
    assert_eq!(see(&o.user).status, 404, "nothing is shared yet");
    o.share(
        &o.file,
        &[(&o.user_id, "Limited"), (&o.guest_id, "Limited")],
    );
    let a = see(&o.user);
    assert_eq!((a.status, a.body.as_slice()), (200, &b"torque 12 Nm"[..]));
    let header = |n: &str| {
        a.headers
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    };
    assert_eq!(header("content-type"), "text/plain; charset=utf-8");
    assert!(header("content-security-policy").starts_with("sandbox; default-src 'none'"));
    assert_eq!(header("x-content-type-options"), "nosniff");
    assert_eq!(see(&o.guest).status, 403, "a guest sees the details only");
    // A User looks and does not download.
    let content = format!("/items/{}/content", o.file);
    o.user.refused(403, "GET", &content, Value::Null);
    // A web page is no text to show.
    let page = file(&o.designer, &o.folder, "page.html", b"<script>1</script>");
    let path = format!("/items/{page}/view");
    o.designer.refused(415, "GET", &path, Value::Null);
}

#[test]
fn an_item_moves_where_its_name_is_free_and_only_by_who_may() {
    // CLD-028.
    let o = org();
    let other = folder(&o.designer, "Archive");
    let path = format!("/items/{}/move", o.file);
    o.share(&o.file, &[(&o.user_id, "Edit")]);
    o.user.refused(403, "POST", &path, json!({"folder": other}));
    o.guest
        .refused(404, "POST", &path, json!({"folder": other}));
    file(&o.designer, &other, "notes.txt", b"other");
    let why = o
        .designer
        .refused(409, "POST", &path, json!({"folder": other}));
    assert!(why.contains("already holds"), "{why}");
    o.designer
        .refused(404, "POST", &path, json!({"folder": "nowhere"}));
    let free = folder(&o.designer, "Free");
    let moved = o.designer.ok("POST", &path, json!({"folder": free}));
    assert_eq!(moved["folder"], free);
}

#[test]
fn an_administrator_invites_while_sharing_and_nobody_else_does() {
    // CLD-029: the organization's invitation and one to what is shared.
    let o = org();
    let path = format!("/items/{}/invite", o.file);
    let new = json!({"email": "new@example.com", "permission": "Edit", "until": null});
    o.share(&o.file, &[(&o.user_id, "Edit")]);
    o.designer.refused(403, "POST", &path, new.clone());
    o.user.refused(403, "POST", &path, new.clone());
    // An administrator who may only look at the file shares it no more than others do.
    o.admin.refused(403, "POST", &path, new.clone());
    let mine = file(&o.admin, &o.folder, "plan.txt", b"plan");
    let path = format!("/items/{mine}/invite");
    let member = json!({"email": "u@example.com", "permission": "View", "until": null});
    o.admin.refused(400, "POST", &path, member);
    let shares = o.admin.ok("POST", &path, new);
    assert_eq!(shares["invited"][0]["email"], "new@example.com");
    assert_eq!(shares["internal"][0]["permission"], "Edit");
    let (subject, body) = o.s.mail("new@example.com");
    assert_eq!(subject, "a@example.com shares plan.txt with you");
    assert!(body.contains("https://cloud.example.com/data/"), "{body}");
    // Applying the dialog again keeps somebody who has not joined yet.
    o.admin.ok("PUT", &format!("/items/{mine}/shares"), shares);
    let secret: String = {
        let body: String =
            o.s.db()
                .query_row(
                    "SELECT body FROM mail_outbox WHERE recipient = 'new@example.com'
                     AND body LIKE '%#invitation=%'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
        people::between(&body, "#invitation=", "\"").into()
    };
    let new = o.s.person("new@example.com", json!("None"));
    new.ok(
        "POST",
        "/identity/invitations/accept",
        json!({"Secret": secret}),
    );
    let org = o.admin.identity()["organization"].clone();
    new.ok(
        "POST",
        "/identity/organization",
        json!({"organization": org}),
    );
    let items = new.get("/items");
    assert_eq!(items[0]["name"], "plan.txt");
    assert_eq!(items[0]["permission"], "Edit", "with the role it needs");
    assert!(o.admin.get(&format!("/items/{mine}/shares"))["invited"].is_null());
}

#[test]
fn an_external_recipient_gets_a_mail_with_a_link_that_opens_what_they_may() {
    // CLD-029, CLD-037.
    let o = org();
    let shares = json!({"internal": [], "external": [
        {"email": "buyer@example.org", "access": "View", "until": null}]});
    let path = format!("/items/{}/shares", o.file);
    let applied = o.designer.ok("PUT", &path, shares.clone());
    let secret = applied["external"][0]["link"].as_str().unwrap();
    let (subject, body) = o.s.mail("buyer@example.org");
    assert_eq!(subject, "d@example.com shares notes.txt with you");
    let link = format!("https://cloud.example.com/shared/#{secret}");
    assert!(body.contains(&link), "{body}");
    let bearer = format!("Bearer {secret}");
    let stranger = o.s.browser();
    let ask = |path: &str, with: &str| {
        stranger.send(
            "GET",
            &format!("{API}{path}"),
            &[("authorization", with)],
            Vec::new(),
        )
    };
    let details: Value = serde_json::from_slice(&ask("/link", &bearer).body).unwrap();
    assert_eq!(details["name"], "notes.txt");
    assert_eq!(details["organization"], "Acme");
    assert_eq!(ask("/link/view", &bearer).body, b"torque 12 Nm");
    assert_eq!(ask("/link/content", &bearer).status, 403);
    for path in ["/link", "/link/view", "/link/content"] {
        assert_eq!(ask(path, "Bearer nonsense").status, 404, "{path}");
    }
    // The link is no token.
    assert_eq!(ask("/items", &bearer).status, 401);
    // Applying again mails nobody.
    let mails = |s: &Server| -> i64 {
        s.db()
            .query_row("SELECT COUNT(*) FROM mail_outbox", [], |r| r.get(0))
            .unwrap()
    };
    let before = mails(&o.s);
    o.designer.ok("PUT", &path, shares);
    // CLD-075 AC: nor does revoking.
    o.designer
        .ok("PUT", &path, json!({"internal": [], "external": []}));
    assert_eq!(mails(&o.s), before);
    assert_eq!(ask("/link", &bearer).status, 404);
}

/// A program that writes a form, or fails on a project with `broken` in it.
fn program() -> Run {
    Arc::new(|args: &[OsString], _: &Path| {
        assert_eq!(args[0], "viewer-form");
        let project = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
        if String::from_utf8_lossy(&project).contains("broken") {
            return Err("the project is broken".into());
        }
        let form = json!({"project": "Plant", "models": [],
            "pages": [{"name": "1", "svg": "<svg/>", "texts": ["-K1"]}]});
        std::fs::write(&args[2], form.to_string()).map_err(|e| e.to_string())
    })
}

/// How publishing ended.
fn ended(b: &Browser, path: &str) -> Value {
    for _ in 0..500 {
        let p = b.get(path);
        if p != "Running" {
            return p;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("publishing does not end")
}

#[test]
fn a_project_is_published_from_the_browser_and_a_new_version_is_mailed() {
    // CLD-033, CLD-074.
    let tmp = tempfile::tempdir().unwrap();
    let options = Options {
        url: "https://cloud.example.com".into(),
        ..Options::default()
    };
    let server = InProcess::with_program(tmp.path(), options, program()).unwrap();
    let o = org_on(Server {
        tmp,
        server: Arc::new(server),
    });
    let archive = backup(o.s.dir());
    let up = format!("/folders/{}/projects/Plant.sschbak", o.folder);
    let item = id(&put(&o.designer, &up, archive.clone()).1);
    let path = format!("/items/{item}/publish");
    o.share(&item, &[(&o.user_id, "Limited"), (&o.guest_id, "View")]);
    for b in [&o.user, &o.guest] {
        b.refused(403, "POST", &path, Value::Null);
        b.refused(403, "GET", &path, Value::Null);
    }
    assert_eq!(o.designer.call("POST", &path, Value::Null).0, 202);
    assert_eq!(ended(&o.designer, &path), "Idle");
    assert_eq!(o.guest.get("/viewer/projects")[0]["name"], "Plant");
    assert_eq!(o.designer.get("/items")[0]["published"], true);
    // The first version is mailed to nobody, the second to those it is shared with.
    let told = |s: &Server| -> Vec<String> {
        s.db()
            .prepare("SELECT recipient FROM mail_outbox WHERE subject = 'Version 2 of Plant' ORDER BY recipient")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert!(told(&o.s).is_empty());
    o.designer.call("POST", &path, Value::Null);
    ended(&o.designer, &path);
    assert_eq!(told(&o.s), ["g@example.com", "u@example.com"]);
    // CLD-074 AC: the first version stays.
    let versions = o.guest.get("/viewer/projects")[0]["versions"].clone();
    assert_eq!(versions.as_array().unwrap().len(), 2);
    // What fails says why, and leaves the versions as they are.
    let mut broken = archive;
    broken.extend(b"broken");
    put(&o.designer, &up, broken);
    o.designer.call("POST", &path, Value::Null);
    let why = ended(&o.designer, &path)["Failed"].clone();
    assert!(
        why.as_str().unwrap().contains("the project is broken"),
        "{why}"
    );
    // CLD-070 AC: nothing is added in the demo tier.
    seized_server::set_tier(o.s.dir(), "Acme", seized_core::viewer::Tier::Demo).unwrap();
    o.designer.refused(403, "POST", &path, Value::Null);
}
