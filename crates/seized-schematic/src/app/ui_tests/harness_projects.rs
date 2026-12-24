//! The files of harness projects from the start page and the structure window (T14.23; spec
//! HPRJ-007, HPRJ-008, HPRJ-011, HPRJ-012, HPRJ-013, HPRJ-033).

use super::harness_mouse::workspace;
use super::view3d_mouse::doc;
use super::*;
use crate::picker::NoPicker;
use seized_core::command::Change;
use seized_core::harness_options as opt;
use seized_core::harness_prefs::PROJECT_TEMPLATES_DIR_SETTING;
use seized_core::harness_project::{self as hpj, Command, DocKind, Node};
use seized_core::value::Value;

/// The next file or folder asked for is `file`.
fn answer(h: &mut Checked, file: &std::path::Path) {
    h.state_mut().state.picker = Box::new(NoPicker {
        file: Some(file.to_path_buf()),
        ..NoPicker::default()
    });
}

fn press(h: &mut Checked, name: &str) {
    h.get_by_label(name).click();
    h.run_steps(3);
}

fn write(h: &mut Checked, field: &str, text: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, field)
        .focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::Text(text.into()));
    h.run_steps(2);
}

#[test]
fn a_project_template_is_saved_and_a_project_made_from_it_on_the_start_page() {
    // HPRJ-008 AC: two electrical options and the active library come along.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let templates = tmp.path().join("templates");
    std::fs::create_dir(&templates).unwrap();
    let s = &mut h.state_mut().state;
    let folder = Value::Text(templates.display().to_string());
    s.set_setting(PROJECT_TEMPLATES_DIR_SETTING, folder)
        .unwrap();
    let cs = opt::paste_options(s.project_doc().unwrap(), "ABS\nAC\n").unwrap();
    s.harness_project_commit("options", cs).unwrap();
    let library = hpj::root(doc(&h)).unwrap().text(hpj::ACTIVE_LIBRARY_KEY);
    let library = library.to_string();
    assert!(!library.is_empty());
    answer(&mut h, &templates.join("Van base.sschtpl"));
    let structure = h.state_mut().state.harness_structure.as_mut().unwrap();
    structure.selected = Some(Node::Project);
    h.run_steps(2);
    press(&mut h, "Save as template");
    // Its name field is not the wizard's.
    h.state_mut().state.harness_structure = None;
    let s = &mut h.state_mut().state;
    s.open_backstage(Some(s.new_page_state()), false);
    h.run_steps(3);
    let row = h.get_by_label("Van base").rect().center();
    double_click_at(&mut h, row);
    h.run_steps(3);
    write(&mut h, "Name", "Van");
    write(&mut h, "Location", &tmp.path().display().to_string());
    press(&mut h, "Finish");
    let d = doc(&h);
    assert_eq!(h.state().state.project_name(), "Van");
    assert_eq!(opt::options(d).len(), 2);
    assert_eq!(hpj::root(d).unwrap().text(hpj::ACTIVE_LIBRARY_KEY), library);
    let v = hpj::variants(d)[0].id;
    for k in [DocKind::Workspace, DocKind::Workdesk] {
        assert_eq!(hpj::documents(d, v, k).len(), 1);
    }
}

#[test]
fn a_backup_given_at_the_start_is_restored_and_the_project_deleted_with_its_files() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let s = &mut h.state_mut().state;
    let folder = s.harness_folder().unwrap();
    let backup = folder.join("Car.sschbak");
    let project = s.project.as_ref().unwrap().path.clone();
    s.close_project();
    let options = Default::default();
    seized_store::backup::back_up(&project, &backup, &options, s.env.as_ref()).unwrap();
    // HPRJ-012: the backup on the command line asks for the name and the place.
    s.open_from_command_line(&backup, None).unwrap();
    h.run_steps(3);
    write(&mut h, "Name", "Bus");
    write(&mut h, "Location", &tmp.path().display().to_string());
    press(&mut h, "Finish");
    assert!(h.state().state.harness_restore.is_none());
    assert_eq!(h.state().state.project_name(), "Bus");
    // HPRJ-011 AC: with the first box the files go and the backups stay.
    let s = &mut h.state_mut().state;
    s.open_backstage(Some(s.open_page_state()), false);
    h.run_steps(3);
    let shown = project.display().to_string();
    h.get_all_by_label_contains("Car")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    press(&mut h, "Delete project from history…");
    h.get_by_label(&shown);
    press(&mut h, "Delete project files");
    press(&mut h, "OK");
    assert!(h.state().state.harness_delete.is_none());
    assert!(!project.exists() && backup.exists());
    let recent = &h.state().state.recent.entries;
    assert!(recent.iter().all(|e| e.path != project));
}

#[test]
fn a_document_template_keeps_the_settings_and_a_restored_document_its_revision() {
    // HPRJ-033 AC, HPRJ-014.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let file = tmp.path().join("Body.json");
    let show = seized_core::harness_doc_prefs::TRUE_CONTENT_KEY;
    let set = |h: &mut Checked, on: bool| {
        let c = vec![Change::set(ws, show, Value::Bool(on))];
        h.state_mut()
            .state
            .harness_project_commit("Names", c)
            .unwrap();
    };
    set(&mut h, true);
    answer(&mut h, &file);
    let s = &mut h.state_mut().state;
    let node = Node::Document(ws);
    s.run_harness_command(&node, Command::SaveAsTemplate)
        .unwrap();
    s.run_harness_command(&node, Command::CreateRevision)
        .unwrap();
    let v = s.project_doc().unwrap().get(ws).unwrap().parent.unwrap();
    let group = Node::Group(v, DocKind::Workspace);
    s.run_harness_command(&group, Command::AddFromTemplate)
        .unwrap();
    let made = hpj::documents(doc(&h), v, DocKind::Workspace);
    assert_eq!(made.len(), 2);
    let shown = |o: &seized_core::object::Object| o.get(show).cloned();
    assert_eq!(shown(made[1]), Some(Value::Bool(true)));
    set(&mut h, false);
    let s = &mut h.state_mut().state;
    s.run_harness_command(&node, Command::Restore).unwrap();
    assert_eq!(shown(doc(&h).get(ws).unwrap()), Some(Value::Bool(true)));
}

#[test]
fn bundles_that_meet_are_imported_step_by_step() {
    // HPRJ-043 AC, and the settings of the first import as a template for the second.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    h.state_mut().state.harness_structure = None;
    let list = tmp.path().join("bundles.csv");
    // The names of the points are the last column here.
    let text = "[ControlPoints]\nX;Y;Z;ID\n0;0;0;P1\n100;0;0;P2\n200;50;0;P3\n200;-50;0;P4\n[Bundles]\nID;Color;Points\nB1;#ff0000;P1,P2\nB2;;P2,P3\nB3;;P2,P4\n";
    std::fs::write(&list, text).unwrap();
    h.run_steps(2);
    let open = |h: &mut Checked| {
        if h.query_by_label("Bundles…").is_none() {
            // The ribbon has a group of that name too.
            let heading = h.get_all_by_label("Import").last().unwrap();
            heading.scroll_to_me();
            heading.click();
            h.run_steps(8);
        }
        press(h, "Bundles…");
        write(h, "Source file", &list.display().to_string());
    };
    open(&mut h);
    press(&mut h, "Continue");
    assert!(h.query_by_label("P4").is_some(), "the preview");
    press(&mut h, "Continue");
    assert!(h.query_by_value("4 ID").is_some(), "found by its name");
    press(&mut h, "Continue");
    press(&mut h, "Continue");
    let template = tmp.path().join("points.ssbt");
    answer(&mut h, &template);
    press(&mut h, "Save as template");
    press(&mut h, "Start import");
    let bundles = |h: &Checked| seized_core::harness_routing::organizers(doc(h), ws).count();
    assert_eq!(bundles(&h), 3);
    press(&mut h, "Finish");
    assert!(h.state().state.harness_import.is_none());
    open(&mut h);
    write(
        &mut h,
        "Template file (optional)",
        &template.display().to_string(),
    );
    for _ in 0..4 {
        press(&mut h, "Continue");
    }
    press(&mut h, "Start import");
    assert!(h.query_by_label("Finish").is_some());
    assert_eq!(bundles(&h), 3, "none twice");
}

#[test]
fn options_and_configurations_are_edited_at_their_nodes() {
    // HPRJ-021 AC, HPRJ-022 AC and HPRJ-023 AC through the structure window.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, document) = workspace(tmp.path());
    let variant = doc(&h).get(document).unwrap().parent.unwrap();
    let select = |h: &mut Checked, n: Node| {
        let structure = h.state_mut().state.harness_structure.as_mut().unwrap();
        structure.selected = Some(n);
        h.run_steps(3);
    };
    select(&mut h, Node::Project);
    let rows = "ABS;Brakes\nAC;Climate\nRadio;Sound";
    let role = egui::accesskit::Role::MultilineTextInput;
    h.get_by_role_and_label(role, "Paste rows (name; description)")
        .focus();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Paste(rows.into()));
    h.run_steps(2);
    press(&mut h, "Add pasted options");
    assert_eq!(opt::options(doc(&h)).len(), 3);
    press(&mut h, "Add electrical option");
    write(&mut h, "Function 1: Description", "Not named yet");
    press(&mut h, "Radio: Delete");
    let names: Vec<&str> = (opt::options(doc(&h)).iter())
        .map(|o| o.text(opt::NAME_KEY))
        .collect();
    assert_eq!(names, ["ABS", "AC", "Function 1"]);

    select(&mut h, Node::Variant(variant));
    press(&mut h, "Add configuration");
    for option in ["Configuration 1: ABS", "Configuration 1: Function 1"] {
        h.get_by_label(option).scroll_to_me();
        h.run_steps(3);
        press(&mut h, option);
    }
    h.get_by_label("Configuration 1: Name").scroll_to_me();
    h.run_steps(3);
    write(&mut h, "Configuration 1: Name", "Basic");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let c = opt::configurations(doc(&h), variant)[0];
    assert_eq!(opt::Configuration::of(c).options, ["ABS", "Function 1"]);
    assert_eq!(c.text(opt::NAME_KEY), "Basic");
    // It is offered in the 3D document.
    let c = opt::select(doc(&h), document, "Basic").unwrap();
    let s = &mut h.state_mut().state;
    s.harness_project_commit("select", vec![c]).unwrap();
}
