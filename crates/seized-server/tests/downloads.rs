//! The downloads area and the versions the parts data service answers (T14.5, ADR-0228; spec
//! CLD-014, SYS-012), over the server's in-process transport.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use seized_cloud::fetch::{self, Access, Source};
use seized_core::cloud::{NewAccount, VERSION_HEADER};
use seized_core::cloud_access::Role;
use seized_server::InProcess;
use sha2::{Digest, Sha256};

const URL: &str = "https://acme.example";

/// The server at [`URL`], reached in-process.
struct Server(Arc<InProcess>);

impl Source for Server {
    fn get(&self, url: &str, token: Option<&str>) -> Result<Box<dyn Read>, String> {
        let path = url.strip_prefix(URL).unwrap();
        let bearer = token.map(|t| format!("Bearer {t}"));
        let headers: Vec<_> = bearer.iter().map(|b| ("authorization", &**b)).collect();
        match self.0.get(path, &headers)? {
            (200, body) => Ok(Box::new(std::io::Cursor::new(body))),
            (status, _) => Err(format!("{url}: status {status}")),
        }
    }
}

fn sha(content: &[u8]) -> String {
    Sha256::digest(content)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A folder as the release workflow leaves it, with version `version` as its one release.
fn folder(dir: &Path, version: &str, content: &[u8]) {
    std::fs::create_dir_all(dir).unwrap();
    let name = format!("seized-schematic-{version}.deb");
    std::fs::write(dir.join(&name), content).unwrap();
    let list = serde_json::json!({"product": "seized-schematic", "releases": [
        {"version": version, "date": "2027-01-01", "files": [
            {"system": "linux", "arch": "x86_64", "name": name, "size": content.len(),
             "url": format!("https://downloads.example/{name}"), "sha256": sha(content)}]}]});
    std::fs::write(dir.join("releases.json"), list.to_string()).unwrap();
}

#[test]
fn members_download_what_the_operator_loaded_and_guests_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let admin = seized_server::init(&data, "Acme", "a@acme.example", "A")
        .unwrap()
        .secret;
    let server = Arc::new(InProcess::new(&data).unwrap());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    let source = Server(server);
    let access = |role: Role| {
        let a = client
            .add_account(&NewAccount {
                email: format!("{}@acme.example", role.label()),
                name: role.label().into(),
                role,
            })
            .unwrap();
        Access {
            server: URL.into(),
            token: client.token_for(&a.id, None).unwrap().secret,
        }
    };
    let (user, guest) = (access(Role::User), access(Role::Guest));
    let list = format!("{URL}/api/v1/downloads/releases.json");

    assert!(
        fetch::list(&source, &list, Some(&user))
            .unwrap()
            .releases
            .is_empty(),
        "nothing loaded yet"
    );
    let from = tmp.path().join("release");
    folder(&from, "1.0.0", b"package");
    assert_eq!(seized_server::load_downloads(&data, &from), Ok(1));
    let l = fetch::list(&source, &list, Some(&user)).unwrap();
    let file = &l.releases[0].files[0];
    let to = tmp.path().join("got");
    // The operator's copy, not the address the list came with.
    let path = fetch::download(&source, &list, file, &to, Some(&user), |_| true).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"package");

    for (who, status) in [(Some(&guest), "403"), (None, "401")] {
        let e = fetch::list(&source, &list, who).unwrap_err();
        assert!(e.contains(status), "{e}");
        let e = fetch::download(&source, &list, file, &to, who, |_| true).unwrap_err();
        assert!(e.contains(status), "{e}");
    }

    // A changed file replaces nothing; the next release takes the place of this one.
    let next = tmp.path().join("next");
    folder(&next, "1.1.0", b"newer");
    std::fs::write(next.join("seized-schematic-1.1.0.deb"), b"other").unwrap();
    let e = seized_server::load_downloads(&data, &next).unwrap_err();
    assert!(e.contains("release list describes"), "{e}");
    assert_eq!(
        fetch::list(&source, &list, Some(&user)).unwrap().releases[0].version,
        "1.0.0"
    );
    folder(&next, "1.1.0", b"newer");
    assert_eq!(seized_server::load_downloads(&data, &next), Ok(1));
    assert!(fetch::download(&source, &list, file, &to, Some(&user), |_| true).is_err());
    assert_eq!(
        std::fs::read_dir(data.join("downloads")).unwrap().count(),
        2
    );
}

#[test]
fn parts_data_is_refused_to_a_version_no_longer_served() {
    let tmp = tempfile::tempdir().unwrap();
    let token = seized_server::init(tmp.path(), "Acme", "a@acme.example", "A")
        .unwrap()
        .secret;
    let server = InProcess::new(tmp.path()).unwrap();
    let bearer = format!("Bearer {token}");
    let status = |path: &str, version: Option<&str>| {
        let mut headers = vec![("authorization", &*bearer)];
        headers.extend(version.map(|v| (VERSION_HEADER, v)));
        server.get(&format!("/api/v1{path}"), &headers).unwrap().0
    };
    assert_eq!(status("/parts-databases", Some("0.0.9")), 403);
    assert_eq!(status("/me", Some("0.0.9")), 200, "parts data only");
    for served in [None, Some(seized_core::APP_VERSION)] {
        assert_eq!(status("/parts-databases", served), 200);
    }
}
