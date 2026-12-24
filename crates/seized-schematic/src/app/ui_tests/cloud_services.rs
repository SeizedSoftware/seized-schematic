//! Signing in from the program, the online services' tab and the dashboard, against an
//! in-process server (CLD-003, CLD-018, UI-026, NEWS-031, ADR-0322).

#[path = "../../../../seized-server/tests/people/mod.rs"]
pub(super) mod people;

use super::*;
use crate::cloud_services::{OPEN, SERVICES_TAB};
use crate::cloud_ui::{Connection, load_connection, save_connection};
use people::{Browser, PASSWORD, Server, id};
use seized_core::cloud_accounts::Product;
use serde_json::json;

fn at_server(s: &Server, dir: &std::path::Path) -> Checked {
    let mut h = harness(dir);
    let state = &mut h.state_mut().state;
    state.open_page = |_, _| Ok(());
    state.cloud_transport = Some(s.server.clone());
    h
}

/// Draws until the server's answer has arrived.
fn settle(h: &mut Checked) {
    for _ in 0..500 {
        h.step();
        if !h.state_mut().state.poll_services() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.run_steps(3);
}

/// Gives member `email` exactly `roles`.
fn give(admin: &Browser, email: &str, roles: serde_json::Value) {
    let member = id(&admin.member(email));
    let mut all: serde_json::Map<_, _> = Product::ALL
        .iter()
        .map(|p| (p.key().to_string(), json!(null)))
        .collect();
    all.extend(roles.as_object().unwrap().clone());
    admin.ok(
        "POST",
        "/members/roles",
        json!({"members": [member], "roles": all}),
    );
}

fn signed_in(h: &mut Checked, b: &Browser, email: &str) {
    let sign_in = json!({"email": email, "password": PASSWORD, "program": "test"});
    let token = b.ok("POST", "/identity/sign-in", sign_in)["secret"].clone();
    let state = &mut h.state_mut().state;
    let c = Connection {
        url: "https://cloud.example.com".into(),
        token: token.as_str().unwrap().into(),
    };
    save_connection(&state.config.root, &c).unwrap();
    state.check_services();
    settle(h);
}

fn service_buttons(h: &Checked) -> Vec<String> {
    let tab = h.state().state.services_tab();
    let entries = tab.iter().flat_map(|t| &t.groups).flat_map(|g| &g.items);
    entries
        .flat_map(|i| i.entries())
        .filter(|e| e.command.id == OPEN)
        .map(|e| e.label.clone().unwrap())
        .collect()
}

#[test]
fn two_services_of_the_organization_are_two_buttons() {
    // UI-026 AC.
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let ben = s.member(&ada, "ben@example.com");
    give(
        &ada,
        "ben@example.com",
        json!({"Viewer": "User", "Downloads": "User"}),
    );
    let tmp = tempfile::tempdir().unwrap();
    let mut h = at_server(&s, tmp.path());
    h.run();
    assert!(
        h.query_by_label("Online services").is_none(),
        "nobody is signed in"
    );
    signed_in(&mut h, &ben, "ben@example.com");
    assert_eq!(service_buttons(&h), ["Downloads", "Web project viewer"]);
    h.get_by_label("Online services").click();
    h.run();
    assert_eq!(h.state().state.ribbon.active, SERVICES_TAB);
    // The browser opens the service's page at the server the sign-in is from.
    static OPENED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    h.state_mut().state.open_page = |_, url| {
        OPENED.lock().unwrap().push(url.to_string());
        Ok(())
    };
    h.get_by_role_and_label(Role::Button, "Web project viewer")
        .click();
    h.run();
    assert_eq!(
        *OPENED.lock().unwrap(),
        ["https://cloud.example.com/viewer/"]
    );
    assert_eq!(h.state().state.errors, Vec::<String>::new());

    // The tab is generated: neither Customize nor a stored layout nor the toolbar holds it.
    let state = &h.state().state;
    assert!(!state.may_be_placed(OPEN));
    assert!(state.ribbon.layout().tab(SERVICES_TAB).is_none());

    // Signed out, it is gone, and the server has forgotten the sign-in.
    let kept = load_connection(&state.config.root).unwrap();
    let client = state.client_at(&kept);
    h.state_mut().state.cloud_sign_out();
    h.run();
    assert!(h.query_by_label("Online services").is_none());
    assert!(load_connection(&h.state().state.config.root).is_none());
    for _ in 0..500 {
        if client.me().is_err() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the sign-in still holds");
}

#[test]
fn signing_in_asks_for_the_organization_and_shows_the_dashboard() {
    // CLD-003 AC, in the program's own window.
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let serial = s.company("Works", "w");
    ada.ok(
        "POST",
        "/organizations/join",
        json!({"serial": serial, "customer": "w"}),
    );
    let tmp = tempfile::tempdir().unwrap();
    let mut h = at_server(&s, tmp.path());
    h.state_mut()
        .state
        .run_action(None, "data.dashboard", &mut Default::default())
        .unwrap();
    h.run();
    h.get_by_label("With e-mail address and password").click();
    h.run();
    for (field, text) in [
        ("Server", "https://cloud.example.com"),
        ("E-mail address", "ada@example.com"),
        ("Password", PASSWORD),
    ] {
        let role = if field == "Password" {
            Role::PasswordInput
        } else {
            Role::TextInput
        };
        let f = h.get_by_role_and_label(role, field);
        f.focus();
        f.type_text(text);
        h.run();
    }
    h.get_by_role_and_label(Role::Button, "Sign in").click();
    h.run();
    h.get_by_label("Select organization");
    h.get_by_role_and_label(Role::Button, "Works").click();
    settle(&mut h);
    let info = h.state().state.services.info.clone().unwrap();
    assert_eq!(info.me.organization_name, "Works");
    h.get_by_label_contains("· Works");
    h.get_by_role_and_label(Role::Button, "Sign out").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Sign in in the browser");
}

#[test]
fn a_member_without_the_data_management_role_still_connects() {
    // CLD-018: what the roles leave out is left out, and nothing fails.
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let ben = s.member(&ada, "ben@example.com");
    give(&ada, "ben@example.com", json!({"Viewer": "User"}));
    let tmp = tempfile::tempdir().unwrap();
    let mut h = at_server(&s, tmp.path());
    signed_in(&mut h, &ben, "ben@example.com");
    let state = &mut h.state_mut().state;
    let c = load_connection(&state.config.root).unwrap();
    let o = state.cloud_connect(&c).unwrap();
    assert!(o.folders.is_empty() && o.items.is_empty());
    assert_eq!(o.members.len(), 2);
}

#[test]
fn the_portal_window_stays_beside_the_page_on_a_fine_display() {
    // NEWS-031 AC: at double scale the window is as wide as a side panel at most.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.set_pixels_per_point(2.0);
    h.state_mut().state.portal_dialog = Some(Default::default());
    h.run();
    let window = |h: &Checked| {
        h.get_by_role_and_label(Role::Window, "Parts catalog portal")
            .rect()
    };
    let before = window(&h);
    let corner = before.right_bottom() - egui::vec2(1.0, 1.0);
    h.drag_at(corner);
    h.run();
    let to = before.left_top() + egui::vec2(20.0, 20.0);
    h.hover_at(to);
    h.run();
    h.drop_at(to);
    h.run();
    let after = window(&h);
    assert!(after.width() < 320.0 && after.height() < 260.0, "{after:?}");
}

#[test]
fn a_user_of_the_configurator_generates_from_published_libraries_only() {
    // CLD-026 AC.
    use crate::bld_area_ui::Area;
    use seized_core::bld::Pick;
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let ben = s.member(&ada, "ben@example.com");
    let tmp = tempfile::tempdir().unwrap();
    let mut h = at_server(&s, tmp.path());
    let state = &mut h.state_mut().state;
    let store = crate::bld_ui::tests::feeder_library(state, tmp.path());
    state.open_generator(Area::Authoring).unwrap();
    let g = state.generator.as_mut().unwrap();
    g.store = store.display().to_string();
    g.library = Some("Machines".into());
    let versions = |h: &Checked| h.state().state.generator_versions("Machines");
    give(&ada, "ben@example.com", json!({"Typicals": "User"}));
    signed_in(&mut h, &ben, "ben@example.com");
    assert_eq!(service_buttons(&h), ["Configurator"]);
    assert_eq!(versions(&h).unwrap(), [], "nothing is published");
    let state = &mut h.state_mut().state;
    let e = state.authoring_publish().unwrap_err();
    assert!(e.contains("Designer"), "{e}");

    give(&ada, "ben@example.com", json!({"Typicals": "Designer"}));
    signed_in(&mut h, &ben, "ben@example.com");
    assert_eq!(h.state_mut().state.authoring_publish().unwrap(), 1);
    assert_eq!(versions(&h).unwrap(), [Pick::Editing, Pick::Numbered(1)]);

    give(&ada, "ben@example.com", json!({"Typicals": "User"}));
    signed_in(&mut h, &ben, "ben@example.com");
    // The button opens the generator, where a configuration is run on what is published.
    h.state_mut().state.generator = None;
    h.get_by_label("Online services").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Configurator")
        .click();
    h.run();
    let state = &mut h.state_mut().state;
    assert!(state.open_generator(Area::Authoring).is_err());
    state.generator.as_mut().unwrap().store = store.display().to_string();
    assert_eq!(versions(&h).unwrap(), [Pick::Numbered(1)]);
    let state = &mut h.state_mut().state;
    state
        .generator_choose_library("Machines", Pick::Numbered(1))
        .unwrap();
}

#[test]
fn a_shared_generator_library_reaches_another_workplace_with_its_macros() {
    // BLD-001, BLD-006 (ADR-0309).
    use crate::bld_area_ui::Area;
    use seized_core::value::Value;
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    give(&ada, "ada@example.com", json!({"Typicals": "Designer"}));
    let workplace = |dir: &std::path::Path| {
        let mut h = at_server(&s, dir);
        signed_in(&mut h, &ada, "ada@example.com");
        let store = crate::bld_ui::tests::feeder_library(&mut h.state_mut().state, dir);
        (h, store)
    };
    let press = |h: &mut Checked, dir: &std::path::Path, store: &std::path::Path, label: &str| {
        let state = &mut h.state_mut().state;
        let macros = Value::Text(dir.display().to_string());
        state
            .set_setting(crate::macro_ui::DIR_SETTING, macros)
            .unwrap();
        state.open_generator(Area::Authoring).unwrap();
        let g = state.generator.as_mut().unwrap();
        g.store = store.display().to_string();
        g.library = Some("Machines".into());
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, label).click();
        h.run_steps(3);
        assert_eq!(h.state().state.errors, Vec::<String>::new());
    };
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut h, store) = workplace(one.path());
    press(&mut h, one.path(), &store, "Share");
    assert_eq!(ada.get("/generator/libraries")[0]["name"], "Machines");
    // What is there already is not taken again.
    press(&mut h, one.path(), &store, "Import shared");
    let said = |h: &Checked| h.state().state.generator.as_ref().unwrap().messages.clone();
    assert!(said(&h).is_empty(), "{:?}", said(&h));

    let (mut h, _) = workplace(two.path());
    let (macros, store) = (two.path().join("macros"), two.path().join("mine.sbld"));
    std::fs::create_dir_all(&macros).unwrap();
    press(&mut h, &macros, &store, "Import shared");
    assert_eq!(said(&h), ["Machines"]);
    let state = &h.state().state;
    assert_eq!(state.generator_libraries().unwrap(), ["Machines"]);
    let lib = seized_store::bld_store::LibraryStore::open(&store).unwrap();
    let lib = lib.load("Machines").unwrap().unwrap();
    let files = seized_core::bld_share::files(&lib.editing);
    assert_eq!(files.len(), 2, "the page macro and the window macro");
    for f in files {
        assert!(macros.join(&f).is_file(), "{f}");
    }
}
