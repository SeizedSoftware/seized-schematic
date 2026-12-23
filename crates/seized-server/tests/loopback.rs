//! The program `seized-server` over loopback sockets, as an operator runs it. The other tests
//! go through the in-process transport, because the self-hosted CI runner refuses sockets
//! (ADR-0146); the nightly run has this one on hosted runners (ADR-0312).

use std::io::{BufRead, BufReader};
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
