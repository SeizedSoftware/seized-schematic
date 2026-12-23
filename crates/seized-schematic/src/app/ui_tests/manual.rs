//! The manual's window and the context help in the running application (UI-004, UI-005).

use super::*;

/// Presses F1 and gives the address of the topic it opened.
fn context_help(h: &mut Checked) -> String {
    h.key_press(egui::Key::F1);
    h.run();
    h.state().state.manual_address().to_string()
}

/// Types `text` into the manual's search field.
fn search(h: &mut Checked, text: &str) {
    let field = h
        .get_by_role_and_label(Role::Window, "User manual")
        .get_by_role_and_label(Role::TextInput, "Search");
    field.focus();
    field.type_text(text);
    h.run();
}

fn choose(h: &mut Checked, list: &str, entry: &str) {
    h.get_by_role_and_label(Role::Window, "User manual")
        .get_by_role_and_label(Role::ComboBox, list)
        .click();
    h.run();
    // The table of contents or the hits may show the same text; the open list comes last.
    h.get_all_by_role_and_label(Role::Button, entry)
        .last()
        .unwrap()
        .click();
    h.run();
}

#[test]
fn f1_in_the_filter_dialog_opens_the_filter_topic() {
    // UI-004's acceptance, also while the keyboard is in one of the dialog's fields.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    filtered_project(&mut h, tmp.path());
    h.get_by_label("…").click();
    h.run();
    assert_eq!(context_help(&mut h), "application#filter");
    h.get_by_role_and_label(Role::Label, "Filter a list or navigator");
    // The table of contents shows where the topic is.
    h.get_by_role_and_label(Role::Button, "Filter a list or navigator");

    h.state_mut().state.open_manual(Some("README"));
    h.get_by_role_and_label(Role::Button, "Add criterion")
        .click();
    h.run_steps(8);
    assert!(h.state().state.filter_dialog.is_some());
    assert_eq!(context_help(&mut h), "application#filter");
}

#[test]
fn f1_finds_the_topic_of_a_german_dialog() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    h.state_mut()
        .state
        .set_setting(
            "user.gui.language",
            seized_core::value::Value::Text("de".into()),
        )
        .unwrap();
    h.state_mut().run("page.new", &mut ActionContext::new());
    h.run();
    assert_eq!(context_help(&mut h), "pages#new-page");
    h.get_by_role_and_label(Role::Window, "Benutzerhandbuch");
}

#[test]
fn the_manual_is_usable_above_a_modal_dialog() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    h.state_mut()
        .run("data.structure_identifiers", &mut ActionContext::new());
    h.run();
    let s = &mut h.state_mut().state;
    s.identifier_editor.as_mut().unwrap().new_identifier = Some(String::new());
    h.run();
    assert_eq!(context_help(&mut h), "projects#identifiers");
    h.get_by_label("Start page").click();
    h.run();
    assert_eq!(h.state().state.manual_address(), "README");
}

#[test]
fn f1_without_a_dialog_opens_the_panel_in_focus() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    h.state_mut().run("view.layers", &mut ActionContext::new());
    h.run();
    let dock = &mut h.state_mut().state.dock;
    let layers = dock.find_tab(&crate::dock::Tab::Layers).unwrap();
    dock.set_active_tab(layers).unwrap();
    dock.set_focused_node_and_surface(layers.node_path());
    h.run();
    assert_eq!(context_help(&mut h), "drawing#layers");
}

#[test]
fn the_backstage_opens_the_manual() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.get_by_label("File").click();
    h.run();
    h.get_by_label("Help").click();
    h.run();
    h.get_by_label("User manual").click();
    h.run();
    assert_eq!(h.state().state.manual_address(), "README");
    h.get_by_label("Start page");
}

#[test]
fn a_category_restricts_the_hits_and_a_suggestion_completes_the_word() {
    // UI-005's acceptance through the window.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.state_mut().state.open_manual(None);
    h.run();
    search(&mut h, "termin");
    choose(&mut h, "Search in", "Terminals, plugs and cables");
    h.get_by_label("terminal").click();
    h.run();
    assert!(h.query_by_label_contains("Topics found: ").is_some());
    // The hits name their chapter below; no other chapter is among them.
    let hits = h
        .get_all_by_label_contains("Terminals, plugs and cables, ")
        .count();
    assert!(hits > 2, "{hits} hits");
    assert!(
        h.query_by_label_contains("Symbols and devices, ").is_none(),
        "a hit outside the category"
    );
}

#[test]
fn the_language_changes_on_the_same_topic_and_its_address_can_be_copied() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.state_mut().state.open_manual(Some("application#filter"));
    h.run();
    choose(&mut h, "Language", "Deutsch");
    assert_eq!(h.state().state.manual_address(), "application#filter");
    h.get_by_role_and_label(Role::Label, "Eine Liste oder einen Navigator filtern");
    h.get_by_label("Copy address").click();
    h.step();
    let copied = h
        .output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        });
    assert_eq!(
        copied.as_deref(),
        Some("seized-help:/de/application#filter")
    );

    // Pasted into the search field of another manual, it opens its topic in its language.
    h.state_mut().state.open_manual(Some("README"));
    h.run();
    choose(&mut h, "Language", "English");
    search(&mut h, "seized-help:/de/application#filter");
    assert_eq!(h.state().state.manual_address(), "application#filter");
    h.get_by_role_and_label(Role::Label, "Eine Liste oder einen Navigator filtern");
}

#[test]
fn a_glossary_term_opens_beside_the_topic() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.state_mut().state.open_manual(Some("application#panels"));
    h.run();
    h.get_by_label("workspace").click();
    h.run();
    h.get_by_label_contains("A named arrangement of panels");
    assert_eq!(h.state().state.manual_address(), "application#panels");
}
