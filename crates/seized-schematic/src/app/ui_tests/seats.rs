//! Module policy, seat server, borrowing and administration as people meet them (T14.32,
//! ADR-0307; SYS-017 to SYS-028).

use std::path::Path;

use super::*;
use crate::seats::{Source, Start};
use seized_cloud::seats::{Client, Kept};
use seized_core::features::{self, PANEL3D};
use seized_core::seats::{Kind, Role as ServerRole};
use seized_server::seats::{self as server, Options, Running};

fn begin(h: &mut Checked) {
    h.state_mut().state.begin_seats(&Start::default());
    h.run_steps(4);
}

/// The registered commands the window offers.
fn offered(h: &Checked) -> Vec<String> {
    let s = &h.state().state;
    let mut all: Vec<String> = s
        .actions
        .defs()
        .map(|d| d.id.to_string())
        .filter(|id| s.offers(id))
        .collect();
    all.sort();
    all
}

#[test]
fn without_policy_and_seat_server_everything_is_as_before() {
    // SYS-017 AC: nothing asks for a key, nothing is limited, and nothing is written.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let before = offered(&h);
    let config = h.state().state.config.root.clone();
    begin(&mut h);
    let s = &h.state().state;
    assert!(matches!(s.seats.source, Source::Everything));
    assert!(s.seats.lost().is_none() && s.seats.tool.is_none() && s.dialog.is_none());
    assert_eq!(offered(&h), before);
    assert!(features::modules().all(|m| s.permits(m.key)));
    assert!(!config.join("seats.json").exists());
    // No command is refused for a module, whichever it needs.
    let ids: Vec<String> = s.actions.defs().map(|d| d.id.to_string()).collect();
    assert!(!ids.is_empty(), "no commands");
    for id in ids {
        assert_eq!(h.state_mut().state.need_command(&id), Ok(()), "{id}");
    }
}

#[test]
fn a_policy_takes_a_modules_commands_and_leaves_its_data_to_look_at() {
    // SYS-018 AC.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    project_with_pages(&mut h, tmp.path(), &["1"]);
    h.state_mut()
        .run("layout_space.new", &mut ActionContext::new());
    h.run_steps(8);
    let space = h.state().state.view3d.layout_space.expect("it opens");
    let file = h.state().state.project.as_ref().unwrap().path.clone();
    h.state_mut().state.close_project();
    let policy = h.state().state.config.root.join("modules.toml");
    std::fs::write(&policy, "disabled = [\"panel3d\", \"language_de\"]").unwrap();
    begin(&mut h);
    let now = offered(&h);
    assert!(!now.contains(&"layout_space.new".to_string()));
    assert!(now.contains(&"view3d.home".to_string()), "looking stays");
    let s = &mut h.state_mut().state;
    s.open_project(&file, seized_store::project_file::OpenMode::Default)
        .unwrap();
    assert!(s.session().unwrap().doc.get(space).is_some());
    // Neither a command nor the mouse changes it.
    let e = s
        .run_action(None, "layout_space.new", &mut ActionContext::new())
        .unwrap_err();
    assert!(e.to_string().contains("3D panel layout"), "{e}");
    let c = seized_core::command::Change::set(
        space,
        "name",
        seized_core::value::Value::Text("other".into()),
    );
    assert!(s.commit_3d("Rename", vec![c]).is_err());
    // Without its module a language of the window gives way to English.
    let german = seized_core::value::Value::Text("de".into());
    s.set_setting("user.gui.language", german).unwrap();
    s.apply_settings();
    assert_eq!(s.i18n.lang(), "en");
    // A policy that cannot be read is no policy that allows everything.
    std::fs::write(&policy, "disabled = [\"panel4d\"]").unwrap();
    begin(&mut h);
    let s = &mut h.state_mut().state;
    assert!(s.seats.lost().unwrap().contains("panel4d"));
    assert!(s.need_command("page.new").is_err());
    assert_eq!(s.need_command("app.exit"), Ok(()));
    s.errors.clear();
}

/// A seat server that runs in the test, with a bundle "Panels" beside the default one.
struct AtServer {
    dir: tempfile::TempDir,
    password: String,
    addr: String,
    running: Option<Running>,
}

impl AtServer {
    fn new() -> AtServer {
        let dir = tempfile::tempdir().unwrap();
        let password = server::init(dir.path(), ServerRole::Primary).unwrap();
        let mut s = AtServer {
            dir,
            password,
            addr: "127.0.0.1:0".into(),
            running: None,
        };
        s.start();
        let a = Client::new(&s.addr).unwrap().sign_in(&s.password).unwrap();
        let mut c = a.administration().unwrap().configuration;
        let b = c.add("Panels", Kind::Variable).unwrap();
        c.set_count(b, features::BASE, 1).unwrap();
        c.set_count(b, PANEL3D, 1).unwrap();
        a.apply(&c).unwrap();
        a.publish().unwrap();
        s
    }

    fn start(&mut self) {
        let o = Options {
            addr: self.addr.clone(),
            ..Default::default()
        };
        let r = server::start(self.dir.path(), o).unwrap();
        self.addr = r.addr.to_string();
        self.running = Some(r);
    }

    /// Who sits where.
    fn users(&self) -> Vec<String> {
        let a = Client::new(&self.addr)
            .unwrap()
            .sign_in(&self.password)
            .unwrap();
        let all = a.overview().unwrap().sessions.unwrap();
        all.into_iter().map(|s| s.user).collect()
    }
}

/// Draws until `f` holds.
fn until(h: &mut Checked, what: &str, f: impl Fn(&AppState) -> bool) {
    for _ in 0..2000 {
        h.step();
        if f(&h.state().state) {
            h.run_steps(3);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let s = &h.state().state.seats;
    let said = s.tool.as_ref().and_then(|t| t.said());
    panic!("{what}: {:?}, {said:?}", s.lost());
}

fn click(h: &mut Checked, label: &str) {
    // A window that has just changed its size still moves.
    let mut at = h.get_by_role_and_label(Role::Button, label).rect();
    for _ in 0..20 {
        h.step();
        let now = h.get_by_role_and_label(Role::Button, label).rect();
        if now == std::mem::replace(&mut at, now) {
            break;
        }
    }
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(3);
}

fn answers(h: &mut Checked, file: &Path) {
    h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
        file: Some(file.to_path_buf()),
        ..Default::default()
    });
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_the_first_start_asks_for_a_bundle_and_holds_the_program_without_one() {
    // ECA-017 AC as amended by D3, SYS-023 AC.
    let mut at = AtServer::new();
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 1800.0);
    let server = seized_core::value::Value::Text(at.addr.clone());
    h.state_mut()
        .state
        .set_setting(crate::seats::SERVER_SETTING, server)
        .unwrap();
    begin(&mut h);
    assert!(h.state().state.seats.lost().is_some());
    until(&mut h, "the bundles are listed", |s| {
        s.seats.tool.as_ref().is_some_and(|t| t.has_choices())
    });
    assert!(h.state_mut().state.need_command("page.new").is_err());
    h.get_by_label("Panels").click();
    h.run_steps(2);
    h.get_by_label("Always use this bundle, without asking")
        .click();
    h.run_steps(2);
    click(&mut h, "Start with this bundle");
    until(&mut h, "it has a seat", |s| s.seats.lost().is_none());
    assert_eq!(at.users(), ["tester"]);
    let s = &mut h.state_mut().state;
    assert!(s.seats.tool.is_none());
    assert_eq!(s.need_command("layout_space.new"), Ok(()));
    let e = s.need_command("harness.project_new").unwrap_err();
    assert!(e.contains("Wire harness design"), "{e}");
    // The next start asks nothing.
    drop(h);
    assert_eq!(at.users(), Vec::<String>::new());
    let mut h = harness_sized(tmp.path(), 1800.0);
    begin(&mut h);
    let s = &h.state().state;
    assert!(s.seats.lost().is_none() && s.seats.tool.is_none());
    assert_eq!(at.users(), ["tester"]);
    // Asking for what is missing reaches the administrators (CLD-015 as amended by D3).
    h.state_mut().run("tools.seats", &mut ActionContext::new());
    until(&mut h, "the bundles are listed", |s| {
        s.seats.tool.as_ref().is_some_and(|t| t.has_choices())
    });
    h.get_by_label("Ask for modules").click();
    h.run_steps(8);
    h.get_by_label("Wire harness design").click();
    h.run_steps(2);
    click(&mut h, "Send the request");
    until(&mut h, "it is sent", |s| {
        s.seats.tool.as_ref().is_some_and(|t| t.is_idle())
    });
    h.get_by_label("The administrators see your request");
    // A server that is away at the start is said, and the program waits for it.
    drop(h);
    at.running = None;
    let mut h = harness_sized(tmp.path(), 1800.0);
    begin(&mut h);
    assert!(
        h.state()
            .state
            .seats
            .lost()
            .unwrap()
            .contains("does not answer")
    );
    h.get_by_label("Exit the program");
    at.start();
    until(&mut h, "it tried", |s| {
        s.seats.tool.as_ref().is_some_and(|t| t.is_idle())
    });
    click(&mut h, "Connect");
    until(&mut h, "the bundles are listed", |s| {
        s.seats.tool.as_ref().is_some_and(|t| t.has_choices())
    });
    click(&mut h, "Start with this bundle");
    until(&mut h, "it has a seat", |s| s.seats.lost().is_none());
    h.state_mut().state.errors.clear();
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_a_seat_borrowed_by_files_works_without_the_server() {
    // SYS-025 AC: two days, the program runs disconnected, the way back needs the server.
    let mut at = AtServer::new();
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 1800.0);
    let (request, confirmation) = (tmp.path().join("r.json"), tmp.path().join("c.json"));
    let open = |h: &mut Checked| {
        h.state_mut().run("tools.seats", &mut ActionContext::new());
        h.run_steps(3);
        h.get_by_label("Borrow without a connection").click();
        h.run_steps(8);
    };
    open(&mut h);
    answers(&mut h, &request);
    click(&mut h, "Write request file…");
    // The administrator, elsewhere.
    let ask: seized_core::seats::RequestFile =
        serde_json::from_str(&std::fs::read_to_string(&request).unwrap()).unwrap();
    assert_eq!((ask.user.as_str(), ask.days), ("tester", 7));
    let c = Client::new(&at.addr)
        .unwrap()
        .sign_in(&at.password)
        .unwrap();
    let given = c
        .confirm(&seized_core::seats::ConfirmRequest {
            request: ask,
            bundle: 1,
            modules: Default::default(),
            days: 2,
            ignore_rights: false,
        })
        .unwrap();
    std::fs::write(&confirmation, serde_json::to_string(&given).unwrap()).unwrap();
    at.running = None;
    answers(&mut h, &confirmation);
    click(&mut h, "Load confirmation file…");
    let s = &h.state().state;
    assert!(matches!(s.seats.source, Source::Loan(_)));
    assert!(s.permits(PANEL3D) && !s.permits(features::HARNESS));
    drop(h);
    let mut h = harness_sized(tmp.path(), 1800.0);
    begin(&mut h);
    assert!(h.state().state.seats.lost().is_none());
    // Without the server it cannot go back.
    h.state_mut().run("tools.seats", &mut ActionContext::new());
    h.run_steps(3);
    let idle = |s: &AppState| s.seats.tool.as_ref().is_some_and(|t| t.is_idle());
    click(&mut h, "Return the seat");
    until(&mut h, "it tried", idle);
    assert!(matches!(h.state().state.seats.source, Source::Loan(_)));
    at.start();
    click(&mut h, "Return the seat");
    until(&mut h, "it is back", |s| {
        idle(s) && matches!(s.seats.source, Source::Everything)
    });
    // The same file lends nothing a second time.
    let s = &mut h.state_mut().state;
    let kept = Kept::load(&s.config.root).unwrap();
    assert!(crate::seats::confirmation(&confirmation, &kept, s.env.now()).is_err());
    // Over the server, and past the end of the period.
    let borrow = seized_core::seats::BorrowRequest {
        caller: s.seat_caller(""),
        bundle: 1,
        days: 1,
        ..Default::default()
    };
    let l = Client::new(&at.addr).unwrap().borrow(&borrow).unwrap();
    let mut old = l.clone();
    old.loan.until = s.env.now() - 1;
    s.use_loan(kept, l).unwrap();
    assert!(s.need_command("page.new").is_ok());
    let kept = Kept::load(&s.config.root).unwrap();
    s.use_loan(kept, old).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert!(s.seats.lost().is_none());
    s.poll_seats();
    assert!(s.seats.lost().unwrap().contains("ended"));
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_an_administrator_makes_a_bundle_and_sees_who_uses_it() {
    // SYS-019, SYS-020, SYS-026 and SYS-027 as the windows show them.
    let at = AtServer::new();
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 1800.0);
    h.state_mut()
        .run("tools.seat_administration", &mut ActionContext::new());
    h.run_steps(3);
    let idle = |s: &AppState| s.seat_tools.admin.as_ref().is_some_and(|t| t.is_idle());
    let sign_in = |h: &mut Checked, password: &str| {
        for (label, text) in [
            ("Seat server (name:port)", at.addr.as_str()),
            ("Administrator password", password),
        ] {
            let field = h.get_by_label(label);
            field.focus();
            h.run_steps(2);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.get_by_label(label).type_text(text);
            h.run_steps(2);
        }
        click(h, "Sign in");
        until(h, "it answers", idle);
    };
    sign_in(&mut h, "wrong");
    h.get_by_label("The user name or the password is wrong");
    sign_in(&mut h, &at.password);
    h.get_by_label("Module bundles").click();
    h.run_steps(3);
    click(&mut h, "New bundle…");
    h.get_by_label("Name").focus();
    h.run_steps(2);
    h.get_by_label("Name").type_text("Harness team");
    h.run_steps(2);
    click(&mut h, "OK");
    for module in ["Schematic design", "Wire harness design"] {
        h.get_by_label(module).click();
        h.run_steps(2);
        click(&mut h, "⬅ Add to the bundle");
    }
    click(&mut h, "Apply");
    until(&mut h, "it is applied", idle);
    until(&mut h, "it is shown", idle);
    click(&mut h, "Update service");
    until(&mut h, "it is used", idle);
    let s = &mut h.state_mut().state;
    let who = s.seat_caller("");
    let all = Client::new(&at.addr).unwrap().choices(&who).unwrap();
    let team = all.iter().find(|c| c.name == "Harness team").unwrap();
    assert_eq!(team.modules.len(), 2, "{team:?}");
    // The monitor sees a program that starts with it.
    let _seat = seized_cloud::seats::Seat::start(&at.addr, "", who, team.id).unwrap();
    click(&mut h, "Monitor");
    until(&mut h, "it looked", |s| {
        s.seat_tools
            .monitor
            .as_ref()
            .is_some_and(|m| m.has_answer())
    });
    h.get_by_label("tester");
    h.get_by_label("Computers: 1");
}
