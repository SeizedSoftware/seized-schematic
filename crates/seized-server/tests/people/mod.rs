//! People at their browsers, for the tests of the accounts (T14.30): each keeps its cookies
//! and talks to an in-process server (ADR-0146) as the pages do.

#![allow(dead_code, reason = "each test file uses its own part")]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use seized_server::{Answer, InProcess, Options};
use serde_json::{Value, json};

pub const PASSWORD: &str = "correct horse battery";

pub struct Server {
    pub tmp: tempfile::TempDir,
    pub server: Arc<InProcess>,
}

impl Server {
    /// A server open to everyone.
    pub fn open() -> Server {
        Server::with(Options {
            open: true,
            ..Options::default()
        })
    }

    pub fn with(options: Options) -> Server {
        let tmp = tempfile::tempdir().unwrap();
        let server = Arc::new(InProcess::with(tmp.path(), options).unwrap());
        Server { tmp, server }
    }

    pub fn dir(&self) -> &Path {
        self.tmp.path()
    }

    pub fn browser(&self) -> Browser {
        Browser {
            server: self.server.clone(),
            cookies: Mutex::default(),
        }
    }

    pub fn db(&self) -> Connection {
        let c = Connection::open(self.dir().join("server.db")).unwrap();
        c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
        c
    }

    /// The newest mail to `to`: its subject and text.
    pub fn mail(&self, to: &str) -> (String, String) {
        self.db()
            .query_row(
                "SELECT subject, body FROM mail_outbox WHERE recipient = ?1 ORDER BY id DESC LIMIT 1",
                [to],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_else(|e| panic!("no mail to {to}: {e}"))
    }

    /// The code in the newest mail to `to`.
    pub fn code(&self, to: &str) -> String {
        between(&self.mail(to).1, "<b>", "</b>").to_string()
    }

    /// The secret of the invitation mailed to `to`.
    pub fn invitation(&self, to: &str) -> String {
        between(&self.mail(to).1, "#invitation=", "\"").to_string()
    }

    /// A browser in which `email` registered, starting with `start`.
    pub fn person(&self, email: &str, start: Value) -> Browser {
        let b = self.browser();
        b.register(self, email, start);
        b
    }

    /// Provides company organization `name` for customer `customer`: its serial number.
    pub fn company(&self, name: &str, customer: &str) -> String {
        let said = seized_server::company_command(
            self.dir(),
            name,
            &seized_server::CompanyCommand::Provide {
                customer: customer.into(),
            },
        )
        .unwrap();
        said.rsplit(' ').next().unwrap().to_string()
    }

    /// Company organization `name` with `email` as its main administrator.
    pub fn company_of(&self, name: &str, email: &str) -> Browser {
        let serial = self.company(name, name);
        self.person(
            email,
            json!({"Company": {"serial": serial, "customer": name}}),
        )
    }

    /// `email`, invited by `admin`, registered, and working in that organization.
    pub fn member(&self, admin: &Browser, email: &str) -> Browser {
        admin.ok("POST", "/members/invite", json!({"addresses": email}));
        let secret = self.invitation(email);
        let b = self.person(email, json!("None"));
        b.ok(
            "POST",
            "/identity/invitations/accept",
            json!({"Secret": secret}),
        );
        let org = admin.identity()["organization"].clone();
        b.ok(
            "POST",
            "/identity/organization",
            json!({"organization": org}),
        );
        b
    }
}

/// A project backup with a document, an image and a file that belongs to neither.
pub fn backup(dir: &Path) -> Vec<u8> {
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

pub fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    let rest = text
        .split_once(from)
        .unwrap_or_else(|| panic!("{from} in {text}"))
        .1;
    rest.split_once(to)
        .unwrap_or_else(|| panic!("{to} in {rest}"))
        .0
}

pub struct Browser {
    server: Arc<InProcess>,
    pub cookies: Mutex<BTreeMap<String, String>>,
}

impl Browser {
    /// Asks for `path` as it is, with the cookies and `headers`, and keeps the cookies set.
    pub fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> Answer {
        let cookies = self
            .cookies
            .lock()
            .unwrap()
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        let mut all = headers.to_vec();
        all.push(("cookie", &cookies));
        let a = self.server.browse(method, path, &all, body).unwrap();
        for (_, v) in a.headers.iter().filter(|(k, _)| k == "set-cookie") {
            let (name, rest) = v.split_once('=').unwrap();
            let value = rest.split(';').next().unwrap();
            let mut jar = self.cookies.lock().unwrap();
            if rest.contains("Max-Age=0") {
                jar.remove(name);
            } else {
                jar.insert(name.into(), value.into());
            }
        }
        a
    }

    /// Asks the API as the pages do: the status and the JSON or the error's text.
    pub fn call(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
        let bytes = if body.is_null() {
            Vec::new()
        } else {
            body.to_string().into_bytes()
        };
        let a = self.send(
            method,
            &match path.strip_prefix("..") {
                // Outside the API.
                Some(p) => p.to_string(),
                None => format!("{}{path}", seized_core::cloud::API),
            },
            &[("content-type", "application/json"), ("seized-page", "1")],
            bytes,
        );
        let text = String::from_utf8_lossy(&a.body).into_owned();
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (a.status, value)
    }

    pub fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, answer) = self.call(method, path, body);
        assert!(
            (200..300).contains(&status),
            "{method} {path}: {status} {answer}"
        );
        answer
    }

    /// Confirms who they are and makes an access token for `product` alone.
    pub fn token(&self, product: &str) -> String {
        self.prove();
        let org = &self.organizations()[0]["organization"];
        let asked = json!({"name": "script", "organization": org, "product": product, "days": 5});
        let made = self.ok("POST", "/identity/tokens", asked);
        made["secret"].as_str().unwrap().to_string()
    }

    pub fn get(&self, path: &str) -> Value {
        self.ok("GET", path, Value::Null)
    }

    /// Asks for something that is refused with `status`: the reason.
    pub fn refused(&self, status: u16, method: &str, path: &str, body: Value) -> String {
        let (s, answer) = self.call(method, path, body);
        assert_eq!(s, status, "{method} {path}: {answer}");
        answer.to_string()
    }

    /// Confirms `email` with the mailed code: the ticket.
    pub fn confirm(&self, s: &Server, email: &str) -> String {
        let sent = self.ok("POST", "/identity/register", json!({"email": email}));
        let code = s.code(email);
        let c = self.ok(
            "POST",
            "/identity/confirm",
            json!({"request": sent["request"], "email": email, "code": code}),
        );
        c["ticket"].as_str().unwrap().to_string()
    }

    pub fn register(&self, s: &Server, email: &str, start: Value) -> Value {
        let ticket = self.confirm(s, email);
        self.ok(
            "POST",
            "/identity/create",
            json!({"ticket": ticket, "password": PASSWORD, "start": start}),
        )["session"]
            .clone()
    }

    pub fn sign_in(&self, email: &str) -> Value {
        self.ok(
            "POST",
            "/identity/sign-in",
            json!({"email": email, "password": PASSWORD}),
        )["session"]
            .clone()
    }

    pub fn prove(&self) {
        self.ok(
            "POST",
            "/identity/prove",
            json!({"password": PASSWORD, "code": ""}),
        );
    }

    /// The sign-in: its step, person and organization.
    pub fn identity(&self) -> Value {
        self.get("/identity")
    }

    /// The person's organizations.
    pub fn organizations(&self) -> Vec<Value> {
        self.identity()["identity"]["organizations"]
            .as_array()
            .unwrap()
            .clone()
    }

    /// The member `email` of the organization, as user management shows them.
    pub fn member(&self, email: &str) -> Value {
        self.get("/members")
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["email"] == email)
            .unwrap_or_else(|| panic!("{email} is no member"))
            .clone()
    }

    /// Switches two factors on: the secret of the app and the recovery codes.
    pub fn enroll(&self) -> (String, Vec<String>) {
        self.prove();
        let e = self.ok("POST", "/identity/two-factor", Value::Null);
        let secret = e["secret"].as_str().unwrap().to_string();
        assert!(e["svg"].as_str().unwrap().starts_with("<svg"));
        let codes = self.ok(
            "POST",
            "/identity/two-factor/confirm",
            json!({"code": seized_server::totp(&secret, now())}),
        );
        let codes = codes["codes"].as_array().unwrap();
        (
            secret,
            codes
                .iter()
                .map(|c| c.as_str().unwrap().to_string())
                .collect(),
        )
    }
}

pub fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
