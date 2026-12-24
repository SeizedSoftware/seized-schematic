//! The window of the work instructions, through the application (T14.23; spec HPRJ-068).

use super::harness_mouse::{connector, key, look, workspace};
use super::view3d_mouse::doc;
use super::*;
use eframe::egui::accesskit::Role;
use seized_core::command::Change;
use seized_core::harness_doc as hd;
use seized_core::harness_instructions as hi;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::view3d::Viewpoint;

/// The control `name` of the window.
fn node<'a>(h: &'a Checked, role: Role, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::Window, "Work instructions")
        .get_by_role_and_label(role, name)
}

fn press(h: &mut Checked, name: &str) {
    node(h, Role::Button, name).click();
    h.run_steps(4);
}

fn open(h: &mut Checked) {
    let s = &mut h.state_mut().state;
    s.run_action(None, "harness.instructions", &mut Default::default())
        .unwrap();
    h.run_steps(4);
}

fn double_click(h: &mut Checked, name: &str) {
    let pos = node(h, Role::Button, name).rect().center();
    h.hover_at(pos);
    h.step();
    for pressed in [true, false, true, false] {
        h.input_mut().events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(4);
}

fn steps(h: &Checked, ws: ObjectId) -> Vec<String> {
    let sc = hi::scenarios(doc(h), ws)[0].id;
    let steps = hi::steps(doc(h), sc);
    steps
        .iter()
        .map(|s| s.text(hi::NAME_KEY).to_string())
        .collect()
}

#[test]
fn a_scenario_is_written_in_the_window_and_its_steps_bring_their_views() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, 0.0);
    look(&mut h, Viewpoint::Top);
    open(&mut h);
    press(&mut h, "Add scenario");
    press(&mut h, "Open scenario");
    press(&mut h, "Add step");
    press(&mut h, "Open step");
    // On the last step the next one is added, with the view as it is then.
    look(&mut h, Viewpoint::Front);
    let hide = vec![Change::set(a, hd::HIDDEN_KEY, Value::Bool(true))];
    let s = &mut h.state_mut().state;
    s.harness_project_commit("hide", hide).unwrap();
    press(&mut h, "Add step");
    assert_eq!(steps(&h, ws), ["Step 1", "Step 2"]);
    let front = h.state().state.view3d.camera;
    press(&mut h, "Previous step");
    assert_ne!(h.state().state.view3d.camera, front);
    assert!(!hd::hidden(doc(&h).get(a).unwrap()));
    press(&mut h, "Next step");
    assert_eq!(h.state().state.view3d.camera, front);
    assert!(hd::hidden(doc(&h).get(a).unwrap()));
    // Without the toggle the view stays.
    press(&mut h, "Back to list");
    node(&h, Role::CheckBox, "Apply view when changing steps").click();
    h.run_steps(3);
    double_click(&mut h, "1. Step 1");
    assert!(
        h.state()
            .state
            .harness_instructions
            .as_ref()
            .unwrap()
            .step
            .is_some()
    );
    assert_eq!(h.state().state.view3d.camera, front);
    press(&mut h, "Restore saved states from this step");
    assert_ne!(h.state().state.view3d.camera, front);
    press(&mut h, "Mark as finished");
    let sc = hi::scenarios(doc(&h), ws)[0].id;
    assert_eq!(hi::progress(doc(&h), sc), (1, 2));
}

#[test]
fn the_details_get_their_looks_and_undo_is_the_field_s_own() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let s = &mut h.state_mut().state;
    let sc = s.add_instruction_scenario(ws, "Assembly").unwrap();
    let step = s.add_instruction_step(sc, "Fit").unwrap();
    open(&mut h);
    let w = h.state_mut().state.harness_instructions.as_mut().unwrap();
    (w.scenario, w.step) = (Some(sc), Some(step));
    h.run_steps(3);
    let details = |h: &Checked| doc(h).get(step).unwrap().text(hi::DETAILS_KEY).to_string();
    let field = |h: &mut Checked| {
        node(h, Role::MultilineTextInput, "Details").click();
        h.run_steps(2);
    };
    field(&mut h);
    let changes = h.state().state.session().unwrap().history.mark();
    h.input_mut().events.push(egui::Event::Text("Press".into()));
    h.run_steps(2);
    key(&mut h, egui::Modifiers::COMMAND, egui::Key::A);
    press(&mut h, "Bold");
    h.run_steps(6);
    press(&mut h, "List");
    h.run_steps(6);
    // The field has the keyboard again: Undo takes back what was done in it, and nothing
    // of the project.
    key(&mut h, egui::Modifiers::COMMAND, egui::Key::Z);
    assert_eq!(h.state().state.session().unwrap().history.mark(), changes);
    node(&h, Role::TextInput, "Short description").click();
    h.run_steps(3);
    assert_eq!(details(&h), "**Press**");
    assert_ne!(h.state().state.session().unwrap().history.mark(), changes);
}

#[test]
fn steps_are_dragged_copied_and_pasted_and_scenarios_exported_together() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let s = &mut h.state_mut().state;
    let sc = s.add_instruction_scenario(ws, "Assembly").unwrap();
    for n in ["Place", "Fit", "Close"] {
        s.add_instruction_step(sc, n).unwrap();
    }
    open(&mut h);
    double_click(&mut h, "Assembly (0/3)");
    // The third is dragged over the upper half of the first.
    let from = node(&h, Role::Button, "3. Close").rect().center();
    let to = node(&h, Role::Button, "1. Place").rect();
    let to = egui::pos2(to.center().x, to.top() + 2.0);
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(steps(&h, ws), ["Close", "Place", "Fit"]);
    // Two chosen with Shift, copied and pasted at the end.
    node(&h, Role::Button, "1. Close").click();
    h.run_steps(3);
    node(&h, Role::Button, "2. Place").click_modifiers(egui::Modifiers::SHIFT);
    h.run_steps(3);
    press(&mut h, "Copy");
    press(&mut h, "Paste");
    assert_eq!(steps(&h, ws), ["Close", "Place", "Fit", "Close", "Place"]);
    press(&mut h, "Delete");
    assert_eq!(steps(&h, ws), ["Close", "Place", "Fit"]);
    press(&mut h, "Back to list");
    press(&mut h, "Copy");
    press(&mut h, "Paste");
    assert_eq!(hi::scenarios(doc(&h), ws).len(), 2);
    // None chosen: all of them are exported.
    let s = &mut h.state_mut().state;
    s.harness_instructions.as_mut().unwrap().selected.clear();
    let file = tmp.path().join("all.pdf");
    press(&mut h, "Export to PDF…");
    let w = h.state_mut().state.harness_instructions.as_mut().unwrap();
    w.pdf = Some(file.display().to_string());
    h.run_steps(3);
    let dialog = h.get_by_role_and_label(Role::Window, "Export work instructions");
    dialog.get_by_role_and_label(Role::Button, "Export").click();
    h.run_steps(3);
    let w = h.state().state.harness_instructions.as_ref().unwrap();
    assert_eq!((w.pdf.clone(), w.message.clone()), (None, None));
    let pdf = lopdf::Document::load(&file).unwrap();
    assert_eq!(pdf.get_pages().len(), 6);
}
