//! The configurator in the whole window (T14.27).

use super::*;

#[test]
fn the_configurator_shows_without_a_project() {
    // The tutorial starts from a model file alone: no project is open.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.run();
    assert!(
        h.query_by_label("New project…").is_some(),
        "the start screen"
    );
    let s = &mut h.state_mut().state;
    s.run_action(None, "configurator.workbench", &mut Default::default())
        .unwrap();
    h.run();
    assert!(h.query_by_label("New project…").is_none());
    assert!(h.query_by_label("Library catalog").is_some());
    assert!(h.query_by_label("Project catalog").is_some());
}

#[test]
fn two_keys_one_after_the_other_run_a_command() {
    // ECU-088: Alt+E then Alt+M creates a component; Alt+Shift+Q then a letter shows a view.
    use seized_core::config_model as cm;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.run_action(None, "configurator.workbench", &mut Default::default())
        .unwrap();
    s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
    let l = s
        .new_config_assembly(cm::AssemblyKind::Library, "L", &["Base".to_string()])
        .unwrap();
    h.run();
    let names = |h: &Checked| -> Vec<String> {
        let doc = h.state().state.config_doc().unwrap();
        doc.children(l).map(|o| cm::name(o).to_string()).collect()
    };
    let alt = egui::Modifiers::ALT;
    // Nothing is selected, so no command could follow: the key is not taken.
    h.key_press_modifiers(alt, egui::Key::E);
    h.run();
    assert_eq!(h.state().state.key_pending, None);
    h.state_mut().state.select_config(l).unwrap();
    h.key_press_modifiers(alt, egui::Key::E);
    h.run();
    assert_eq!(h.state().state.key_pending.as_deref(), Some("Alt+E"));
    assert!(names(&h).is_empty());
    // The window reports Alt as a press of its own, before the key it is held for.
    h.key_press_modifiers(alt, egui::Key::AltLeft);
    h.run();
    assert_eq!(h.state().state.key_pending.as_deref(), Some("Alt+E"));
    h.key_press_modifiers(alt, egui::Key::M);
    h.run();
    assert_eq!(h.state().state.key_pending, None);
    assert_eq!(names(&h), ["Component1"]);
    // From the component, the next goes into the library it is in.
    h.key_press_modifiers(alt, egui::Key::E);
    h.key_press_modifiers(alt, egui::Key::U);
    h.run();
    assert_eq!(names(&h), ["Component1", "Unit1"]);
    // A second key without a command, and Escape, end the sequence and run nothing.
    for second in [egui::Key::X, egui::Key::Escape] {
        h.key_press_modifiers(alt, egui::Key::E);
        h.run();
        h.key_press(second);
        h.run();
        assert_eq!(h.state().state.key_pending, None);
    }
    h.key_press_modifiers(alt, egui::Key::P);
    h.run();
    assert_eq!(names(&h).len(), 2);
    assert!(h.query_by_label("Message log").is_some());
    let log = crate::dock::Tab::ConfigLog;
    assert!(h.state().state.dock.find_tab(&log).is_none());
    h.key_press_modifiers(alt | egui::Modifiers::SHIFT, egui::Key::Q);
    h.run();
    h.key_press(egui::Key::L);
    h.run();
    assert!(h.state().state.dock.find_tab(&log).is_some());
}

#[test]
fn a_shortcut_of_two_keys_is_recorded() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.keys_ui.open = true;
    s.keys_ui.selected = Some("edit.history".into());
    h.run();
    h.get_by_label("Record shortcut").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::AltLeft);
    h.run();
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::E);
    h.run();
    h.get_by_label("Add a second key").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::H);
    h.run();
    h.get_by_label("Assign").click();
    h.run();
    assert_eq!(
        h.state().state.keymap.keys("edit.history").last().unwrap(),
        "Alt+E Alt+H"
    );
}
