//! The acceptance lines of API-017, API-018, UI-052 and ECA-054, over real loopback
//! connections, and what is refused.

use std::path::Path;

use seized_core::value::Value;
use seized_geom::pt;

use super::*;
use crate::actions::tests::{Checked, test_state};
use crate::cmdline::CommandLine;

const WAIT: Duration = Duration::from_secs(60);
const TOKEN: &str = "0123456789abcdef0123456789abcdef";

/// A state that announces itself in `dir` only.
fn state(dir: &Path) -> Checked {
    let mut s = test_state(dir);
    s.remote_dir = Some(dir.join("remote"));
    s
}

fn new_page(s: &mut AppState, description: &str) {
    let n = s.suggest_page_name(&s.structure_of(None));
    s.create_page(
        &n,
        seized_core::PageType::SchematicMultiLine,
        description,
        "",
        "",
    )
    .unwrap();
}

/// The same with project Plant and one page open, and remote access as `line` says.
fn plant(dir: &Path, line: &[&str]) -> Checked {
    let mut s = state(dir);
    s.create_project(dir, "Plant").unwrap();
    new_page(&mut s, "One");
    let line: Vec<String> = line.iter().map(|a| a.to_string()).collect();
    s.remote_options = CommandLine::parse(&line).unwrap().remote;
    s
}

/// The same with `/ServerPort`, which takes the usual range only: see [`free_port`].
fn plant_on(dir: &Path, port: u16) -> Checked {
    let mut s = plant(dir, &["/ServerPort:50000"]);
    assert_eq!(s.remote_options.port.replace(port), Some(50000));
    s
}

fn enable(s: &mut AppState) {
    s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
    s.poll_remote();
}

/// Runs `client` on a thread of its own while `s` answers, as the window's frames do.
fn serve<T: Send + 'static>(s: &mut AppState, client: impl FnOnce() -> T + Send + 'static) -> T {
    let client = std::thread::spawn(client);
    while !client.is_finished() {
        s.poll_remote();
        std::thread::sleep(Duration::from_millis(2));
    }
    client.join().unwrap()
}

fn announced(s: &AppState) -> seized_remote::Server {
    s.remote.as_ref().unwrap().announced.clone()
}

/// A request as the listener reads it.
fn request(method: &str, target: &str, token: Option<&str>, body: &str) -> Request {
    let auth = token.map_or(String::new(), |t| format!("Authorization: Bearer {t}\r\n"));
    let text = format!(
        "{method} {target} HTTP/1.1\r\nHost: x\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    crate::web_config::read_request(&mut text.as_bytes()).unwrap()
}

fn tokens(s: &mut AppState, lines: &str) {
    s.settings
        .set(crate::mcp::TOKENS_SETTING, Value::Text(lines.into()))
        .unwrap();
}

fn pages(s: &AppState) -> usize {
    s.page_index().unwrap().order().len()
}

/// A free port below the usual range. That one is also where the system takes the port of every
/// connection a test opens, and one of those would hold it before the program listens.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let port = 20000 + (std::process::id() % 1000) as u16 * 10 + n;
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

#[test]
fn off_by_default_and_a_call_is_refused_until_enabled() {
    // UI-052 AC. `/ServerPort` alone switches nothing on; `/NoRemoting` keeps it off.
    let tmp = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut s = plant_on(tmp.path(), port);
    let connect = move || {
        seized_remote::Client::connect(
            &format!("http://127.0.0.1:{port}"),
            TOKEN,
            Duration::from_secs(5),
        )
        .map(|c| c.info().clone())
    };
    tokens(&mut s, &format!("erp {TOKEN} read\n"));
    assert!(!s.settings.bool(ENABLED_SETTING));
    let r = serve(&mut s, connect);
    assert!(
        matches!(r, Err(seized_remote::Error::Unreachable(_))),
        "{r:?}"
    );
    enable(&mut s);
    let info = serve(&mut s, connect).unwrap();
    assert_eq!((&*info.client, &*info.profile), ("erp", "read"));
    assert_eq!(info.version, seized_core::APP_VERSION);
    // The user stops it for this session.
    s.stop_remote();
    assert!(serve(&mut s, connect).is_err());
    s.remote_options = CommandLine::parse(&["/NoRemoting".into(), "/WebService".into()])
        .unwrap()
        .remote;
    s.poll_remote();
    assert!(s.remote.is_none());
    let left = registry::announced(s.remote_dir.as_ref().unwrap());
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_client_finds_the_instance_runs_actions_and_gets_a_callback() {
    // API-017 AC: an instance with a given port; connect; an action that returns a
    // parameter; one asynchronously with its callback; disconnect.
    let tmp = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut s = plant_on(tmp.path(), port);
    enable(&mut s);
    let project = s.project.as_ref().unwrap().path.display().to_string();
    let servers = registry::announced(s.remote_dir.as_ref().unwrap());
    assert_eq!(servers.len(), 1);
    assert_eq!(
        (servers[0].port, servers[0].pid),
        (port, std::process::id())
    );
    let server = servers[0].clone();
    let (now, later, unknown) = serve(&mut s, move || {
        let client = server.connect(WAIT).unwrap();
        let now = client
            .execute("selectionset", [("TYPE", "PROJECT")])
            .unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        client.execute_async("selectionset", [("TYPE", "PROJECT")], move |r| {
            tell.send(r).unwrap();
        });
        let later = told.recv_timeout(WAIT).unwrap().unwrap();
        (now, later, client.execute("no.such", Params::new()))
    });
    assert_eq!(now["PROJECT"], project);
    assert_eq!(now["TYPE"], "PROJECT", "its own parameters come back too");
    assert_eq!(later, now);
    let e = unknown.unwrap_err();
    assert!(
        matches!(&e, seized_remote::Error::Refused { kind, .. } if kind == "unknown_action"),
        "{e:?}"
    );
}

#[test]
fn the_web_service_answers_a_ping_and_a_call() {
    // API-018 AC: started with a URL; GET ping returns 200; GET call-action for an action
    // with a result returns `1:<text>`.
    let tmp = tempfile::tempdir().unwrap();
    let url = format!("http://localhost:{}/seized", free_port());
    let mut s = plant(tmp.path(), &[&format!("/WebService:{url}")]);
    tokens(&mut s, &format!("erp {TOKEN}\n"));
    // An action that gives a result, as a script would add one.
    let mut registry = crate::actions::build_registry();
    registry.register(
        seized_core::action::ActionDef::new("test.greet", "Greet", "")
            .params(const { &[seized_core::action::Param::required("Name", "Who")] })
            .effect(seized_core::action::Effect::Read),
        |_: &mut AppState, c| {
            let text = format!("Hello <{}>", c.get("Name").unwrap());
            c.set(seized_core::action::RESULT, text);
            Ok(())
        },
    );
    s.actions = std::rc::Rc::new(registry);
    s.poll_remote();
    assert_eq!(
        s.remote.as_ref().unwrap().address(),
        url.replace("localhost", "127.0.0.1")
    );
    let get = |s: &mut AppState, path: &str, token: Option<&str>| {
        let address = s.remote.as_ref().unwrap().listener.address;
        let text = format!(
            "GET /seized{path} HTTP/1.1\r\nHost: localhost\r\n{}\r\n",
            token.map_or(String::new(), |t| format!("Authorization: Bearer {t}\r\n"))
        );
        serve(s, move || {
            use std::io::{Read, Write};
            let mut c = std::net::TcpStream::connect(address).unwrap();
            c.write_all(text.as_bytes()).unwrap();
            let mut answer = String::new();
            c.read_to_string(&mut answer).unwrap();
            answer
        })
    };
    let ping = get(&mut s, "/ping", None);
    assert!(ping.starts_with("HTTP/1.1 200 OK\r\n"), "{ping}");
    assert!(ping.ends_with("<string>OK</string>"), "{ping}");
    let call = "/action?command=test.greet+%22%2FName%3AAda+L%22";
    let r = get(&mut s, call, Some(TOKEN));
    assert!(r.ends_with("<string>1:Hello &lt;Ada L&gt;</string>"), "{r}");
    // Without a result, only the flag; a failure with its message.
    let r = get(&mut s, "/action?command=ClosePages", Some(TOKEN));
    assert!(r.ends_with("<string>1</string>"), "{r}");
    let r = get(&mut s, "/action?command=test.greet", Some(TOKEN));
    assert!(r.ends_with("<string>0:Name is missing</string>"), "{r}");
    // A call without a token is refused.
    let r = get(&mut s, call, None);
    assert!(r.starts_with("HTTP/1.1 401 "), "{r}");
    assert!(!r.contains("Hello"), "{r}");
}

#[test]
fn without_the_right_token_nothing_is_answered() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = plant(tmp.path(), &[&format!("/WebService:{}", free_port())]);
    tokens(
        &mut s,
        &format!("erp {TOKEN} external\nshort abc external\n"),
    );
    s.poll_remote();
    let own = announced(&s).token;
    let before = pages(&s);
    let new_page = r#"{"action": "page.new", "parameters": {"name": "2"}}"#;
    let wrong = TOKEN.replace('f', "e");
    for token in [None, Some("abc"), Some(&*wrong), Some(&TOKEN[..31])] {
        for (method, target, body) in [
            ("GET", "/info", ""),
            ("GET", "/action?command=page.new+/name:2", ""),
            ("POST", "/call", new_page),
            ("POST", "/select", r#"{"objects": []}"#),
        ] {
            let r = s.handle_remote(&request(method, target, token, body), true);
            assert_eq!(r.status, 401, "{token:?} {target}");
        }
    }
    // The token for the user's own programs is good on this computer only.
    let info = request("GET", "/info", Some(&own), "");
    assert_eq!(s.handle_remote(&info, true).status, 200);
    assert_eq!(s.handle_remote(&info, false).status, 401);
    // The token in the address is not looked at: addresses end up in logs.
    let target = format!("/info?token={TOKEN}");
    let r = s.handle_remote(&request("GET", &target, None, ""), true);
    assert_eq!(r.status, 401);
    // A web page gets nothing, not even the ping, and nothing with a token.
    for target in ["/ping", "/info"] {
        let mut r = request("GET", target, Some(TOKEN), "");
        r.headers
            .push(("origin".into(), "https://example.com".into()));
        assert_eq!(s.handle_remote(&r, true).status, 403);
    }
    // Reading by GET, changing by POST.
    let r = s.handle_remote(&request("GET", "/call", Some(TOKEN), new_page), true);
    assert_eq!(r.status, 405);
    let r = s.handle_remote(&request("GET", "/mcp", Some(TOKEN), ""), true);
    assert_eq!(r.status, 404);
    assert_eq!(pages(&s), before);
}

fn call(s: &mut AppState, token: &str, action: &str, parameters: J) -> (u16, Answer) {
    let body = json!({"action": action, "parameters": parameters}).to_string();
    let r = s.handle_remote(&request("POST", "/call", Some(token), &body), true);
    (r.status, serde_json::from_slice(&r.body).unwrap())
}

#[test]
fn a_call_stays_within_its_profile_and_is_one_undo_step() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = plant(tmp.path(), &[&format!("/WebService:{}", free_port())]);
    let writer = TOKEN.replace('0', "9");
    tokens(&mut s, &format!("reader {TOKEN} read\nerp {writer} edit\n"));
    s.poll_remote();
    let new = json!({"name": "2", "type": "schematic"});
    let (status, a) = call(&mut s, TOKEN, "page.new", new.clone());
    assert_eq!((status, &*a.error), (403, "permission"), "{a:?}");
    let steps = |s: &AppState| -> Vec<String> {
        let h = &s.session().unwrap().history;
        h.undo_labels().map(String::from).collect()
    };
    let before = steps(&s).len();
    assert_eq!(pages(&s), 1);
    let (_, a) = call(&mut s, &writer, "page.new", new);
    assert!(a.ok, "{a:?}");
    assert_eq!(pages(&s), 2);
    assert_eq!(steps(&s).len(), before + 1);
    assert!(steps(&s).contains(&"Agent erp: page.new".to_string()));
    // Beyond the project, no; settings, tokens and the server's own switch, never.
    let (status, _) = call(
        &mut s,
        &writer,
        "ExecuteScript",
        json!({"ScriptFile": "x.rhai"}),
    );
    assert_eq!(status, 403);
    for action in [
        "SetSetting",
        "settings.reset",
        "mcp.stop_all",
        "remote.stop",
    ] {
        let (status, a) = call(&mut s, &writer, action, json!({}));
        assert_eq!((status, &*a.error), (404, "unknown_action"), "{action}");
    }
    // Every call is in the log, the refused ones too.
    let log: Vec<(J, J)> = s
        .audit_entries()
        .iter()
        .map(|e| (e["client"].clone(), e["outcome"].clone()))
        .collect();
    assert_eq!(
        log,
        [
            (json!("reader"), json!("permission")),
            (json!("erp"), json!("ok")),
            (json!("erp"), json!("permission")),
        ]
    );
}

#[test]
fn a_client_selects_pages_or_the_objects_of_a_page() {
    // API-017: the selection the next action works on.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = plant(tmp.path(), &[&format!("/WebService:{}", free_port())]);
    tokens(&mut s, &format!("erp {TOKEN}\n"));
    s.poll_remote();
    let one = s.page_index().unwrap().order()[0];
    new_page(&mut s, "Two");
    let two = *s.page_index().unwrap().order().last().unwrap();
    let mut texts = Vec::new();
    for (page, x) in [(one, 5.0), (one, 25.0), (two, 5.0)] {
        let (id, c) = seized_core::text::new_text(page, pt(x, 5.0), []);
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("text", vec![c])
            .unwrap();
        texts.push(id);
    }
    let class = s
        .session()
        .unwrap()
        .doc
        .get(texts[0])
        .unwrap()
        .class
        .clone();
    let name = |c: &str, id: seized_core::object::ObjectId| Selection::object(c, &id.to_string());
    let select = |s: &mut AppState, objects: Vec<String>, add: bool| -> Answer {
        let body = serde_json::to_string(&Selection {
            project: "Plant".into(),
            objects,
            add,
        })
        .unwrap();
        let r = s.handle_remote(&request("POST", "/select", Some(TOKEN), &body), true);
        serde_json::from_slice(&r.body).unwrap()
    };
    assert!(select(&mut s, vec![name(&class, texts[0])], false).ok);
    assert_eq!(s.selection_set().pages, [one]);
    assert_eq!(s.selection_set().objects, [texts[0]]);
    assert!(select(&mut s, vec![name(&class, texts[1])], true).ok);
    assert_eq!(s.selection_set().objects, [texts[0], texts[1]]);
    // What cannot be selected leaves the selection as it is.
    for (objects, why) in [
        (vec![name("page", texts[2])], "no object"),
        (
            vec![name(&class, texts[0]), name(&class, texts[2])],
            "different pages",
        ),
        (vec![name("page", two), name(&class, texts[0])], "not both"),
    ] {
        let a = select(&mut s, objects, false);
        assert!(!a.ok && a.message.contains(why), "{a:?}");
    }
    assert_eq!(s.selection_set().objects, [texts[0], texts[1]]);
    assert!(select(&mut s, vec![name("page", two), name("page", one)], false).ok);
    let (_, a) = call(&mut s, TOKEN, "selectionset", json!({"TYPE": "PAGES"}));
    assert_eq!(a.parameters["PAGES"].split(';').count(), 2, "{a:?}");
}

#[test]
fn after_changing_the_port_generation_works_on_the_new_port() {
    // ECA-054 AC, and its several workers: each instance takes the next port of the list.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = state(tmp.path());
    crate::config_generate_ui::tests::three_pages(&mut s, tmp.path());
    let (a, b, c) = (free_port(), free_port(), free_port());
    s.settings
        .set(PORTS_SETTING, Value::Text(a.to_string()))
        .unwrap();
    // Generating writes a project beside the open one (ADR-0298).
    s.settings
        .set(LOCAL_PROFILE_SETTING, Value::Text("external".into()))
        .unwrap();
    enable(&mut s);
    let old = announced(&s);
    assert_eq!(old.port, a);
    s.settings
        .set(PORTS_SETTING, Value::Text(format!("{b}, {c}")))
        .unwrap();
    s.poll_remote();
    let new = announced(&s);
    assert_eq!(new.port, b);
    let generated = serve(&mut s, move || {
        assert!(old.connect(Duration::from_secs(5)).is_err(), "closed");
        new.connect(WAIT)
            .unwrap()
            .execute("config.generate_project", [("Project", "Line")])
    });
    generated.unwrap();
    assert_eq!(pages(&s), 3);
    let other = tempfile::tempdir().unwrap();
    let mut t = state(other.path());
    t.settings
        .set(PORTS_SETTING, Value::Text(format!("{b}, {c}")))
        .unwrap();
    enable(&mut t);
    assert_eq!(announced(&t).port, c);
    // A port named on the command line is that one or none.
    let mut u = state(other.path());
    u.remote_options.port = Some(b);
    enable(&mut u);
    assert!(u.remote.is_none());
    assert!(u.errors.pop().unwrap().contains(&b.to_string()));
    u.poll_remote();
    assert!(u.errors.is_empty(), "said once");
}

#[test]
fn a_hidden_instance_waits_for_no_dialog_and_ends_when_told() {
    let tmp = tempfile::tempdir().unwrap();
    let service = format!("/WebService:{}", free_port());
    let mut s = plant(tmp.path(), &["/Frame:0", &service]);
    tokens(&mut s, &format!("erp {TOKEN}\n"));
    s.poll_remote();
    let (_, a) = call(&mut s, TOKEN, "page.new", json!({}));
    assert!(!a.ok && a.message.contains("dialog"), "{a:?}");
    assert!(s.dialog.is_none());
    let (_, a) = call(&mut s, TOKEN, "app.exit", json!({}));
    assert!(a.ok, "{a:?}");
    assert!(s.close_now(), "nobody is there to confirm it");
}

#[test]
fn calls_are_answered_while_the_window_draws_nothing() {
    // A minimized, covered or hidden window: `logic` runs, `ui` does not.
    use eframe::App;
    let tmp = tempfile::tempdir().unwrap();
    let mut s = AppState::with_env(
        Box::new(seized_store::project_file::FixedEnv {
            user: "t".into(),
            host: "h".into(),
        }),
        tmp.path().to_path_buf(),
    );
    s.remote_dir = Some(tmp.path().join("remote"));
    s.settings
        .set(PORTS_SETTING, Value::Text(free_port().to_string()))
        .unwrap();
    s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
    let mut app = crate::app::SeizedSchematicApp::with_state(s);
    let (ctx, mut frame) = (egui::Context::default(), eframe::Frame::_new_kittest());
    app.logic(&ctx, &mut frame);
    let server = announced(&app.state);
    let client = std::thread::spawn(move || {
        let client = server.connect(WAIT)?;
        client.execute("selectionset", [("TYPE", "PROJECT")])
    });
    while !client.is_finished() {
        app.logic(&ctx, &mut frame);
        std::thread::sleep(Duration::from_millis(2));
    }
    client.join().unwrap().unwrap();
}

#[test]
fn the_status_bar_shows_remote_access_and_ends_it() {
    // UI-052: that other programs can control this instance is always to be seen.
    use egui_kittest::kittest::Queryable;
    let tmp = tempfile::tempdir().unwrap();
    let service = format!("/WebService:{}", free_port());
    let options = CommandLine::parse(&[service]).unwrap().remote;
    let root = tmp.path().to_path_buf();
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_eframe(move |_| {
            let mut s = AppState::with_env(
                Box::new(seized_store::project_file::FixedEnv {
                    user: "t".into(),
                    host: "h".into(),
                }),
                root.clone(),
            );
            s.remote_dir = Some(root.join("remote"));
            s.remote_options = options;
            crate::app::SeizedSchematicApp::with_state(s)
        });
    h.run_steps(3);
    let address = h.state().state.remote.as_ref().unwrap().address();
    h.get_by_label_contains(&address);
    h.get_by_label("Stop remote access").click();
    h.run_steps(3);
    assert!(h.state().state.remote.is_none());
    assert!(h.query_by_label_contains(&address).is_none());
}

#[test]
fn the_command_line_names_port_and_address() {
    // AUTO-009, API-010.
    let parse = |a: &[&str]| {
        CommandLine::parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .map(|c| (c.remote, c.notes))
    };
    let (o, notes) = parse(&["/NoRemoting:0", "/ServerPort:49200", "/Frame:0", "print"]).unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!((o.off, o.port, o.hidden), (false, Some(49200), true));
    assert!(parse(&["-no-remoting"]).unwrap().0.off);
    for bad in [
        "/NoRemoting:x",
        "/ServerPort",
        "/ServerPort:80",
        "/ServerPort:70000",
        "/WebService:https://localhost",
        "/WebService:http://example.com",
        "/WebService:http://127.0.0.1:x",
    ] {
        assert!(parse(&[bad]).is_err(), "{bad}");
    }
    let service = |t: &str| {
        let s = Service::parse(t).unwrap();
        (s.ip.map(|i| i.to_string()), s.port, s.base)
    };
    let local = || Some("127.0.0.1".to_string());
    assert_eq!(service(""), (None, None, String::new()));
    assert_eq!(service("8080"), (None, Some(8080), String::new()));
    assert_eq!(service("http://localhost"), (local(), Some(80), "".into()));
    assert_eq!(
        service("http://127.0.0.1:8080/seized/"),
        (local(), Some(8080), "/seized".into())
    );
    assert_eq!(
        service("http://[::1]:81/a"),
        (Some("::1".into()), Some(81), "/a".into())
    );
    assert_eq!(service("http://[::1]").1, Some(80));
    assert_eq!(ports("").unwrap(), [PORTS]);
    assert_eq!(
        ports("8080, 8090-8093").unwrap(),
        [8080..=8080, 8090..=8093]
    );
    assert!(ports("0").is_err() && ports("9-8").is_err() && ports("x").is_err());
}
