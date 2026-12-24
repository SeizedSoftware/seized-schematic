//! The program `seized-server` over loopback sockets, as an operator runs it. The other tests
//! go through the in-process transport, because the self-hosted CI runner refuses sockets
//! (ADR-0146); the nightly run has this one on hosted runners (ADR-0312).

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};

const SERVER: &str = env!("CARGO_BIN_EXE_seized-server");

/// The serving process, ended with the test however that ends.
struct Serving(Child);

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "needs loopback sockets"]
fn the_server_answers_over_loopback() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let init = Command::new(SERVER)
        .args([
            "init",
            "--org",
            "Acme",
            "--admin",
            "a@example.com",
            "--data",
        ])
        .arg(&data)
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    let printed = String::from_utf8(init.stdout).unwrap();
    let token = printed.trim().rsplit(' ').next().unwrap();

    let mut serving = Serving(
        Command::new(SERVER)
            .args(["serve", "--addr", "127.0.0.1:0", "--data"])
            .arg(&data)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(serving.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    // "Serving on http://127.0.0.1:PORT (…)"
    let url = line.split(' ').nth(2).unwrap();

    let me = seized_cloud::Client::new(url, token).me().unwrap();
    assert_eq!(me.organization_name, "Acme");
    let e = seized_cloud::Client::new(url, "wrong").me().unwrap_err();
    assert!(e.contains("token"), "{e}");
}

#[test]
#[ignore = "needs loopback sockets"]
fn the_administration_page_is_reached_over_https() {
    // ECA-013 AC: with a key store, the job server's pages answer over https.
    use p12_keystore as p12;
    use ureq::tls::{Certificate, RootCerts, TlsConfig};
    let tmp = tempfile::tempdir().unwrap();
    let made = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let mut keys = p12::KeyStore::new();
    let chain = p12::PrivateKeyChain::new(
        "jobs",
        p12::PrivateKey::from_der(&made.signing_key.serialize_der()).unwrap(),
        [p12::Certificate::from_der(made.cert.der()).unwrap()],
    );
    keys.add_entry("jobs", p12::KeyStoreEntry::PrivateKeyChain(chain));
    let store = tmp.path().join("jobs.p12");
    std::fs::write(&store, keys.writer("geheim").write().unwrap()).unwrap();
    let data = tmp.path().join("data");
    seized_server::init(&data, "Acme", "a@example.com", "Ada").unwrap();
    let options = |password: &str| seized_server::Options {
        https: Some(seized_server::Https {
            addr: "127.0.0.1:0".into(),
            key_store: store.clone(),
            password: password.into(),
        }),
        ..Default::default()
    };
    let e = seized_server::start_with(&data, "127.0.0.1:0", options("wrong"))
        .err()
        .unwrap();
    assert!(e.contains("password"), "{e}");

    let running = seized_server::start_with(&data, "127.0.0.1:0", options("geheim")).unwrap();
    let port = running.https.unwrap().port();
    // One that never says a word keeps no other waiting.
    let _silent = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let trusting = |roots: RootCerts| {
        ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .tls_config(TlsConfig::builder().root_certs(roots).build())
                .build(),
        )
        .get(format!("https://localhost:{port}/jobs/admin"))
        .call()
    };
    let own = Certificate::from_der(made.cert.der()).to_owned();
    let page = trusting(RootCerts::new_with_certs(&[own]))
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    assert!(page.contains("Job server"));
    assert!(
        trusting(RootCerts::WebPki).is_err(),
        "not signed by a known authority"
    );
    drop(running);
}

/// Answers one request on a port of its own with a redirect to `to`, or just takes it; the
/// address, and the first line of each request received.
fn receiver(to: Option<String>) -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut first = String::new();
            stream.read_line(&mut first).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                let line = line.trim().to_ascii_lowercase();
                if line.is_empty() {
                    break;
                }
                if let Some(n) = line.strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
            }
            stream.read_exact(&mut vec![0; length]).unwrap();
            let head = match &to {
                Some(to) => format!("302 Found\r\nLocation: {to}/inner"),
                None => "200 OK".into(),
            };
            let answer =
                format!("HTTP/1.1 {head}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            stream.get_mut().write_all(answer.as_bytes()).unwrap();
            let _ = tx.send(first);
        }
    });
    (url, rx)
}

/// A receiver the operator allows must not send the server on to one they do not (ADR-0294).
#[test]
#[ignore = "needs loopback sockets"]
fn a_callback_over_loopback_follows_no_redirect() {
    let (inner, reached) = receiver(None);
    let (allowed, called) = receiver(Some(inner));
    let tmp = tempfile::tempdir().unwrap();
    let token = seized_server::init(tmp.path(), "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let options = seized_server::Options {
        callbacks: vec![seized_server::Origin::parse(&allowed).unwrap()],
        ..Default::default()
    };
    let server = seized_server::start_with(tmp.path(), "127.0.0.1:0", options).unwrap();
    let c = seized_cloud::Client::new(&format!("http://{}", server.addr), &token);
    let definition = serde_json::json!({"file": "any.jmx", "name": "any", "priority": ""});
    let worker = c
        .register_worker(&seized_core::cloud::WorkerRegistration {
            alias: "worker".into(),
            slots: 1,
            definitions: vec![serde_json::from_value(definition).unwrap()],
        })
        .unwrap()
        .id;
    let href = format!("{allowed}/done");
    c.request_job("any.jmx", &serde_json::json!({"callback": {"href": href}}))
        .unwrap();
    let job = c.take_job(&worker).unwrap().unwrap().id;
    let finished = seized_core::cloud::JobFinished {
        ok: true,
        name: "any_1".into(),
        folder: None,
        log: Vec::new(),
        progress: Default::default(),
    };
    c.finish_job(&worker, &job, &finished).unwrap();
    let wait = std::time::Duration::from_secs(10);
    assert_eq!(
        called.recv_timeout(wait).unwrap().trim(),
        "POST /done HTTP/1.1"
    );
    let second = std::time::Duration::from_secs(1);
    assert!(
        reached.recv_timeout(second).is_err(),
        "the redirect was followed"
    );
}
