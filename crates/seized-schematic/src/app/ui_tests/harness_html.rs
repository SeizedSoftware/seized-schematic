//! Export to an HTML file through its dialog (T14.23; spec HPRJ-051).

use super::harness_mouse::{connector, look, workspace};
use super::view3d_mouse::doc;
use super::*;
use seized_core::command::Change;
use seized_core::harness_doc as hd;
use seized_core::harness_instructions as hi;
use seized_core::harness_project as hpj;
use seized_core::value::Value;
use seized_geom::view3d::Viewpoint;

/// The data in the page at `path`.
fn data(path: &std::path::Path) -> serde_json::Value {
    let page = std::fs::read_to_string(path).unwrap();
    let from = page.split_once("const DATA = ").unwrap().1;
    let json = from.split_once(";</script>").unwrap().0;
    serde_json::from_str(json).unwrap()
}

/// Clicks a control of the dialog.
fn in_dialog(h: &Checked, role: egui::accesskit::Role, name: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Window, "Export to HTML file")
        .get_by_role_and_label(role, name)
        .click();
}

#[test]
fn the_dialog_writes_several_documents_with_their_views_and_instructions() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, -40.0);
    let b = connector(&mut h, ws, 40.0);
    look(&mut h, Viewpoint::Top);
    let s = &mut h.state_mut().state;
    let v = hpj::variants(s.project_doc().unwrap())[0].id;
    let sc = s.add_instruction_scenario(ws, "Assembly").unwrap();
    s.add_instruction_step(sc, "Place the housings").unwrap();
    s.save_layout_view(1).unwrap();
    // The second step and the export have X2 hidden and the planes on.
    s.harness_project_commit(
        "hide",
        vec![Change::set(b, hd::HIDDEN_KEY, Value::Bool(true))],
    )
    .unwrap();
    s.set_cutting_on(ws, true).unwrap();
    let second = s.add_instruction_step(sc, "Fit the seal").unwrap();
    let text = Value::Text("Press it **in**\n- by hand".into());
    s.set_instruction_value(second, hi::DETAILS_KEY, text)
        .unwrap();
    s.set_instruction_value(second, hi::DONE_KEY, Value::Bool(true))
        .unwrap();
    let names = [a, b].map(|id| doc(&h).get(id).unwrap().text(hd::NAME_KEY).to_string());
    let all = [hpj::DocKind::Workspace, hpj::DocKind::Workdesk]
        .iter()
        .map(|k| hpj::documents(doc(&h), v, *k).len())
        .sum::<usize>();

    let s = &mut h.state_mut().state;
    s.run_action(None, "harness.export_html", &mut Default::default())
        .unwrap();
    let w = s.harness_html.as_mut().unwrap();
    assert_eq!(w.documents.iter().copied().collect::<Vec<_>>(), [ws]);
    w.location = tmp.path().display().to_string();
    w.name = "car: all".into();
    h.run_steps(3);
    // The variant ticks all of its documents.
    in_dialog(&h, egui::accesskit::Role::CheckBox, "A");
    h.run_steps(3);
    in_dialog(&h, egui::accesskit::Role::Button, "Export");
    h.run_steps(3);
    assert_eq!(h.state().state.harness_html, None);

    let page = data(&tmp.path().join("car_ all.html"));
    let models = page["models"].as_array().unwrap();
    assert_eq!(models.len(), all);
    let m = &models[0];
    let number = |name: &str| {
        let objects = m["objects"].as_array().unwrap();
        objects.iter().position(|o| o["name"] == name).unwrap()
    };
    let (x1, x2) = (number(&names[0]), number(&names[1]));
    assert_ne!(x1, x2);
    assert_eq!(m["now"]["hidden"], serde_json::json!([x2]));
    assert_eq!(m["now"]["planes"].as_array().unwrap().len(), 3);
    assert!(m["now"]["camera"]["dir"][2].as_f64().unwrap() > 0.99);
    assert_eq!(m["views"].as_array().unwrap().len(), 1);
    let steps = m["scenarios"][0]["steps"].as_array().unwrap();
    assert_eq!(steps[0]["scene"]["hidden"], serde_json::json!([]));
    assert_eq!(steps[0]["scene"]["planes"], serde_json::json!([]));
    assert_eq!(steps[1]["scene"]["hidden"], serde_json::json!([x2]));
    assert_eq!(steps[1]["done"], true);
    assert_eq!(steps[1]["text"][0]["runs"][1]["bold"], true);
    assert_eq!(steps[1]["text"][1]["item"], true);
    // The project itself is as it was.
    assert!(hd::hidden(doc(&h).get(b).unwrap()));
}

#[test]
fn a_folder_that_is_not_there_is_said_in_the_dialog() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let s = &mut h.state_mut().state;
    s.run_action(None, "harness.export_html", &mut Default::default())
        .unwrap();
    let w = s.harness_html.as_mut().unwrap();
    w.location = tmp.path().join("nowhere").display().to_string();
    h.run_steps(3);
    in_dialog(&h, egui::accesskit::Role::Button, "Export");
    h.run_steps(3);
    let w = h.state().state.harness_html.as_ref().unwrap();
    assert!(w.message.as_ref().unwrap().contains("nowhere"));
}
