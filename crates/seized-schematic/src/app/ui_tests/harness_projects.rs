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

/// Types `text` into field `field` of the window opened last.
fn write(h: &mut Checked, field: &str, text: &str) {
    let fields = h.get_all_by_role_and_label(egui::accesskit::Role::TextInput, field);
    fields.last().unwrap().focus();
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
