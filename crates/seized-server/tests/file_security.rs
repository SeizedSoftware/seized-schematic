//! What a review of the server's files found (T14.30): each test does what an attacker would.

mod people;

use people::{Browser, Server, id};
use seized_core::cloud::API;
use serde_json::{Value, json};

/// Sends the file `content` to `path`: the status and the answer.
fn put(b: &Browser, path: &str, content: &[u8]) -> (u16, Value) {
    let headers = [("seized-page", "1")];
    let a = b.send("PUT", &format!("{API}{path}"), &headers, content.to_vec());
    (
        a.status,
        serde_json::from_slice(&a.body).unwrap_or_default(),
    )
}

fn read(b: &Browser, path: &str) -> (u16, Vec<u8>) {
    let a = b.send(
        "GET",
        &format!("{API}{path}"),
        &[("seized-page", "1")],
        Vec::new(),
    );
    (a.status, a.body)
}

#[test]
fn a_library_element_names_no_file_of_its_own_choice() {
    let s = Server::open();
    let secret = s.dir().join("secret.txt");
    std::fs::write(&secret, "of the server").unwrap();
    let eve = s.company_of("Plant", "eve@example.com");
    // The folder of the files is there, as on any server in use.
    assert_eq!(put(&eve, "/library/documents/own.pdf", b"own").0, 200);
    for kind in ["Document", "Part"] {
        for (n, file) in ["../secret.txt", secret.to_str().unwrap()]
            .iter()
            .enumerate()
        {
            let content = json!({"document": file});
            let e = json!({"kind": kind, "key": format!("{n}.pdf"), "variant": "1", "content": content});
            let mut e = eve.ok("POST", "/library/elements", e);
            let at = format!("/library/elements/{}", id(&e));
            for change in [false, true] {
                if change {
                    e = eve.ok("PUT", &at, content.clone());
                }
                let (status, body) = read(&eve, &format!("{at}/document"));
                let body = String::from_utf8_lossy(&body);
                assert_eq!(status, 404, "{kind} {file}: {body}");
                assert_eq!(e["content"]["document"], json!(null), "{kind} {file}");
            }
            // Nor one that a record names all the same.
            s.db()
                .execute(
                    "UPDATE library_elements SET draft = json_set(draft, '$.document', ?1)",
                    [file],
                )
                .unwrap();
            let (status, body) = read(&eve, &format!("{at}/document"));
            assert_eq!(status, 500, "{}", String::from_utf8_lossy(&body));
            eve.ok("DELETE", &at, Value::Null);
            assert!(secret.exists(), "{kind} {file}");
        }
    }
}

#[test]
fn documents_released_or_discarded_leave_no_file_behind() {
    let s = Server::open();
    let eve = s.company_of("Plant", "eve@example.com");
    let files = || {
        std::fs::read_dir(s.dir().join("blobs"))
            .unwrap()
            .filter(|f| f.as_ref().unwrap().path().is_file())
            .count()
    };
    let upload = |text: &str| {
        let (status, e) = put(&eve, "/library/documents/a.pdf", text.as_bytes());
        assert_eq!(status, 200, "{e}");
        format!("/library/elements/{}", id(&e))
    };
    let at = upload("first");
    let release = || eve.ok("POST", &format!("{at}/release"), json!({"all": false}));
    release();
    upload("second");
    release();
    assert_eq!(files(), 1);
    upload("third");
    assert_eq!(files(), 2);
    eve.ok("POST", &format!("{at}/discard"), Value::Null);
    assert_eq!(files(), 1);
    assert_eq!(
        read(&eve, &format!("{at}/document")),
        (200, b"second".to_vec())
    );
}

#[test]
fn a_database_that_brings_queries_is_refused() {
    let s = Server::open();
    let eve = s.company_of("Plant", "eve@example.com");
    let db = eve.ok(
        "POST",
        "/parts-databases",
        json!({"name": "Parts", "description": ""}),
    );
    let at = format!("/parts-databases/{}/content", id(&db));
    let (status, own) = read(&eve, &at);
    assert_eq!(status, 200);
    let copy = s.dir().join("copy.spdb");
    let with = |sql: &str| {
        std::fs::write(&copy, &own).unwrap();
        let c = rusqlite::Connection::open(&copy).unwrap();
        c.execute_batch(sql).unwrap();
        drop(c);
        std::fs::read(&copy).unwrap()
    };
    let to = format!("{at}?base=1");
    for sql in [
        "CREATE VIEW v AS WITH RECURSIVE t(x) AS (SELECT 1 UNION ALL SELECT x FROM t) SELECT x FROM t",
        "CREATE TABLE a (x); CREATE TRIGGER b AFTER INSERT ON a BEGIN DELETE FROM a; END",
        // Under a false name.
        "CREATE VIEW v AS SELECT 1; PRAGMA writable_schema = ON;
         UPDATE sqlite_schema SET type = 'table' WHERE name = 'v'",
    ] {
        assert_eq!(put(&eve, &to, &with(sql)).0, 415, "{sql}");
    }
    let (status, answer) = put(
        &eve,
        &to,
        &with("CREATE TABLE a (x); CREATE UNIQUE INDEX b ON a (x)"),
    );
    assert_eq!(status, 200, "{answer}");
}

/// The server reads a form whole.
#[test]
fn a_viewer_form_has_its_own_limit() {
    let s = Server::open();
    let eve = s.company_of("Plant", "eve@example.com");
    let folder = id(&eve.ok("POST", "/folders", json!({"name": "F"})));
    let project = s.dir().join("p.sschbak");
    let mut db = seized_store::ProjectDb::create(&project).unwrap();
    db.add_basic_file(
        ".package/backup.toml",
        b"project = \"Plant\"\nsubdirectory = \"\"\ndescription = \"\"\ncreated_by = \"Ada\"\ncreated_at = 0\n",
    )
    .unwrap();
    drop(db);
    let (status, item) = put(
        &eve,
        &format!("/folders/{folder}/projects/p.sschbak"),
        &std::fs::read(&project).unwrap(),
    );
    assert_eq!(status, 201, "{item}");
    let publish = |announced: &str| {
        let headers = [("seized-page", "1"), ("content-length", announced)];
        let path = format!("{API}/viewer/items/{}/versions", id(&item));
        eve.send("PUT", &path, &headers, b"{}".to_vec()).status
    };
    assert_eq!(publish("2"), 400, "no form");
    assert_eq!(publish("300000000"), 413);
}

#[test]
fn a_guest_starts_no_jobs() {
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let ada = s.member(&boss, "ada@example.com");
    let as_a = |role: &str| {
        let members = [id(&boss.member("ada@example.com"))];
        let roles = json!({"DataManagement": role});
        boss.ok(
            "POST",
            "/members/roles",
            json!({"members": members, "roles": roles}),
        );
    };
    as_a("Guest");
    assert_eq!(ada.get("/jobs"), json!([]));
    for path in [
        "/jobs",
        "/jobs/request/plan.jmx",
        "/jobs/1/stop",
        "/jobs/1/cancel",
    ] {
        ada.refused(403, "POST", path, json!({"definition": "plan.jmx"}));
    }
    ada.refused(403, "PUT", "/jobs/1/note", json!("mine"));
    ada.refused(403, "DELETE", "/jobs/1", Value::Null);
    as_a("User");
    ada.refused(404, "POST", "/jobs/1/cancel", Value::Null);
    ada.refused(404, "DELETE", "/jobs/1", Value::Null);
}
