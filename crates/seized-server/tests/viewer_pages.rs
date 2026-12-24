//! What the viewer's page does beside showing pages (T14.31; CLD-074 … CLD-080), driven as
//! browsers drive it.

mod people;

use people::{Browser, Server, backup, between, id};
use seized_core::cloud::API;
use serde_json::{Value, json};

const FORM: &str = r#"{"project":"Plant","pages":[{"name":"1","svg":"<svg/>","texts":["-X1"]}]}"#;

fn put(b: &Browser, path: &str, body: &[u8]) -> (u16, Value) {
    let a = b.send(
        "PUT",
        &format!("{API}{path}"),
        &[("seized-page", "1")],
        body.to_vec(),
    );
    let text = String::from_utf8_lossy(&a.body).into_owned();
    (
        a.status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

/// `email` as a member with `role` in the viewer.
fn member(s: &Server, admin: &Browser, email: &str, role: &str) -> Browser {
    let b = s.member(admin, email);
    let account = id(&admin.member(email));
    admin.ok(
        "POST",
        "/members/roles",
        json!({"members": [account], "roles": {"DataManagement": role, "Viewer": role}}),
    );
    b
}

/// A published project of `admin`, shared with `email` of each permission; the item and the
/// viewer project.
fn published(s: &Server, admin: &Browser, shares: &[(&str, &str)]) -> (String, String) {
    let folder = id(&admin.ok(
        "POST",
        "/folders",
        json!({"name": "Plants", "parent": null}),
    ));
    let (status, item) = put(
        admin,
        &format!("/folders/{folder}/projects/Plant.sschbak"),
        &backup(s.dir()),
    );
    assert_eq!(status, 201, "{item}");
    let item = id(&item);
    let internal: Vec<Value> = shares
        .iter()
        .map(|(email, permission)| {
            let account = id(&admin.member(email));
            json!({"subject": {"Account": account}, "permission": permission, "until": null})
        })
        .collect();
    admin.ok(
        "PUT",
        &format!("/items/{item}/shares"),
        json!({"internal": internal, "external": []}),
    );
    let (status, project) = put(
        admin,
        &format!("/viewer/items/{item}/versions"),
        FORM.as_bytes(),
    );
    assert_eq!(status, 201, "{project}");
    (item, id(&project))
}

/// The files the server keeps.
fn kept(s: &Server) -> usize {
    std::fs::read_dir(s.dir().join("blobs"))
        .unwrap()
        .filter(|f| f.as_ref().unwrap().path().is_file())
        .count()
}

fn element(attachment: Option<&str>) -> Value {
    json!({"shape": "Attachment", "page": 0, "points": [[10.0, 20.0]], "text": "photo.png",
           "attachment": attachment})
}

#[test]
fn a_file_is_attached_to_a_red_lining_and_goes_with_it() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let ben = member(&s, &admin, "ben@example.com", "Designer");
    let carl = member(&s, &admin, "carl@example.com", "User");
    let (_, project) = published(
        &s,
        &admin,
        &[("ben@example.com", "Edit"), ("carl@example.com", "View")],
    );
    let all = format!("/viewer/projects/{project}/versions/1/redlinings");
    let before = kept(&s);
    let red = id(&ben.ok(
        "POST",
        &all,
        json!({"description": "Wrong clamp", "elements": []}),
    ));
    let one = format!("{all}/{red}");
    // Only its creator attaches something, and only what is attached is named.
    let photo = format!("{one}/attachments/photo.png");
    assert_eq!(put(&admin, &photo, b"png").0, 403);
    // View holders do not see it at all.
    assert_eq!(put(&carl, &photo, b"png").0, 404);
    let (status, file) = put(&ben, &photo, b"png");
    assert_eq!(status, 201, "{file}");
    assert_eq!(file["name"], "photo.png");
    let file = id(&file);
    assert_eq!(kept(&s), before + 1);
    ben.refused(400, "PUT", &one, json!({"elements": [element(Some("x"))]}));
    ben.refused(
        400,
        "POST",
        &all,
        json!({"description": "", "elements": [element(Some(&file))]}),
    );
    ben.ok(
        "PUT",
        &one,
        json!({"elements": [element(Some(&file)), element(None)]}),
    );
    // Whoever sees the red-lining gets the file; a browser runs nothing in it.
    let get = |b: &Browser| {
        b.send(
            "GET",
            &format!("{API}{one}/attachments/{file}"),
            &[("seized-page", "1")],
            vec![],
        )
    };
    let got = get(&admin);
    assert_eq!((got.status, got.body.as_slice()), (200, &b"png"[..]));
    let policy = got
        .headers
        .iter()
        .find(|(k, _)| k == "content-security-policy");
    assert!(policy.unwrap().1.starts_with("sandbox"));
    assert_eq!(get(&carl).status, 404);
    let other = id(&ben.ok("POST", &all, json!({"description": "", "elements": []})));
    ben.refused(
        404,
        "GET",
        &format!("{all}/{other}/attachments/{file}"),
        Value::Null,
    );
    // Without its element, the red-lining or the version it is gone.
    ben.ok("PUT", &one, json!({"elements": []}));
    assert_eq!(kept(&s), before);
    assert_eq!(put(&ben, &photo, b"png 2").0, 201);
    ben.ok("DELETE", &one, Value::Null);
    assert_eq!(kept(&s), before);
    let again = format!("{all}/{other}/attachments/photo.png");
    assert_eq!(put(&ben, &again, b"png 3").0, 201);
    // Not once it is with somebody else.
    ben.ok(
        "POST",
        &format!("{all}/{other}/status"),
        json!({"status": "Review"}),
    );
    assert_eq!(put(&ben, &again, b"png 4").0, 403);
    admin.ok(
        "DELETE",
        &format!("/viewer/projects/{project}"),
        Value::Null,
    );
    assert_eq!(kept(&s), before - 1, "the version's form went, too");
}

#[test]
fn a_red_lining_is_mailed_with_what_it_is_about_and_a_link() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let ben = member(&s, &admin, "ben@example.com", "Designer");
    let (item, project) = published(&s, &admin, &[("ben@example.com", "Edit")]);
    let all = format!("/viewer/projects/{project}/versions/1/redlinings");
    let red = id(&ben.ok(
        "POST",
        &all,
        json!({"description": "Clamp <X1>\r\nBcc: x", "elements": []}),
    ));
    let status = format!("{all}/{red}/status");
    ben.ok("POST", &status, json!({"status": "Review"}));
    let (subject, body) = s.mail("ada@example.com");
    assert_eq!(subject, "Red-lining \"Clamp <X1>\": Review");
    assert!(body.contains("Clamp &lt;X1&gt;"), "{body}");
    let link = between(&body, "href=\"", "\"").replace("&amp;", "&");
    assert!(
        link.ends_with(&format!("/viewer/#item={item}&version=1&redlining={red}")),
        "{link}"
    );
    // CLD-079: the creator reads why it was rejected, in their language.
    let settings = ben.identity()["identity"]["settings"].clone();
    let mut german = settings;
    german["language"] = "de".into();
    ben.ok("PUT", "/identity/settings", german);
    admin.ok(
        "POST",
        &status,
        json!({"status": "Rejected", "comment": "Drawn & built as ordered"}),
    );
    let (subject, body) = s.mail("ben@example.com");
    assert_eq!(subject, "Red-Lining „Clamp <X1>“: Abgelehnt");
    assert!(body.contains("Drawn &amp; built as ordered"), "{body}");
}

/// CLD-071: the version list is for users and up, with Limited or more.
#[test]
fn who_may_only_view_sees_the_current_version() {
    let s = Server::open();
    let admin = s.company_of("Acme", "ada@example.com");
    let ben = member(&s, &admin, "ben@example.com", "User");
    let carl = member(&s, &admin, "carl@example.com", "User");
    let (item, project) = published(
        &s,
        &admin,
        &[("ben@example.com", "Limited"), ("carl@example.com", "View")],
    );
    let form = format!("/viewer/items/{item}/versions");
    assert_eq!(put(&admin, &form, FORM.as_bytes()).0, 201);
    let seen = |b: &Browser| {
        let all = b.ok("GET", "/viewer/projects", Value::Null);
        all[0]["versions"].as_array().unwrap().len()
    };
    assert_eq!((seen(&ben), seen(&carl)), (2, 1));
    let one = format!("/viewer/projects/{project}");
    for path in [
        format!("{one}/versions/1/form"),
        format!("{one}/versions/1/markups"),
        format!("{one}/search?q=x&version=1"),
    ] {
        ben.ok("GET", &path, Value::Null);
        carl.refused(404, "GET", &path, Value::Null);
        carl.ok(
            "GET",
            &path.replace("/1/", "/2/").replace("=1", "=2"),
            Value::Null,
        );
    }
}
