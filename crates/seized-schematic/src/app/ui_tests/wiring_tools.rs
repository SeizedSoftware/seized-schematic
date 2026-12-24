//! The wiring tools (T14.10, ADR-0241…0243) through the running application's frame loop.

use super::*;
use seized_core::object::ObjectId;
use seized_core::wiring3d::Status;

use crate::routing3d_ui::routing_tests::wired_in;

/// The window with -K1 wired to -K2 past a duct: the duct and the connection.
fn wired(dir: &std::path::Path) -> (Checked, ObjectId, ObjectId) {
    let mut h = harness_sized(dir, 1800.0);
    let (duct, k) = wired_in(&mut h.state_mut().state, dir);
    h.run_steps(4);
    (h, duct, k)
}

fn right_click(h: &mut Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click_secondary();
    h.run_steps(4);
}

/// The files below `dir`, in order.
fn files(dir: &std::path::Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|f| f.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

fn press(h: &mut Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(4);
}

fn type_into(h: &mut Checked, label: &str, text: &str) {
    h.get_all_by_role_and_label(Role::TextInput, label)
        .last()
        .unwrap()
        .click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.input_mut().events.push(egui::Event::Text(text.into()));
    h.run_steps(2);
}

#[test]
fn wires_are_exported_with_a_scheme_made_in_the_dialogs() {
    // RTE-033…036, RTE-039, RPT-045: the export dialog, a scheme of the user's own with its
    // tabs and a text from format elements, the result and the second, empty export.
    use seized_core::wirefab::Machine;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, k) = wired(tmp.path());
    h.state_mut().state.route_3d(None).unwrap();
    h.state_mut()
        .state
        .open_wire_export(Machine::KomaxZeta, vec![k]);
    h.run_steps(4);
    h.get_by_label("1 connections selected");
    h.get_by_value("Komax");
    press(&mut h, "Edit the machine's schemes");
    type_into(&mut h, "Name", "Line 1");
    press(&mut h, "New…");
    h.get_by_value("Line 1");
    for tab in [
        "Single conductors",
        "Wire termination processing",
        "Settings",
    ] {
        press(&mut h, tab);
    }
    press(&mut h, "Labeling");
    press(&mut h, "Print labeling");
    let labeling = |h: &mut Checked| {
        let d = h.state_mut().state.wirefab_ui.machine.as_mut().unwrap();
        d.chosen.values.labeling.clone()
    };
    press(&mut h, "Format elements: Connection start: Text 1");
    press(&mut h, "Colour/number");
    press(&mut h, "Close");
    let texts = labeling(&mut h);
    let chosen = &texts.start[0].elements;
    assert_eq!(chosen, &[seized_core::wirefab_machine::Element::Color]);
    press(&mut h, "Save");
    press(&mut h, "Close");
    assert!(h.state().state.wirefab_ui.machine.is_none());
    // The dialog takes the new scheme and a folder with a path variable's value.
    let out = tmp.path().join("wires");
    let d = h.state_mut().state.wirefab_ui.export.as_mut().unwrap();
    d.scheme = "Line 1".into();
    d.directory = out.display().to_string();
    h.run_steps(2);
    press(&mut h, "OK");
    h.get_by_label("Wire fabrication export");
    assert_eq!(files(&out), ["Wires.csv"]);
    press(&mut h, "Close");
    // Exported once; the next run finds nothing new and starts with the scheme used last.
    let s = &mut h.state_mut().state;
    s.open_wire_export(Machine::KomaxZeta, Vec::new());
    let d = s.wirefab_ui.export.clone().unwrap();
    assert_eq!((d.scheme.as_str(), d.entire_project), ("Line 1", true));
    let report = s.run_export_dialog(&d).unwrap();
    assert_eq!(report.exported, 0);
}

#[test]
fn the_wiring_manager_follows_the_selection_and_routes_from_its_menu() {
    // RTE-006 AC: rows not routed become routed; the content follows the selection made
    // elsewhere, live; the message, the menu on the ends and the export state show.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, duct, k) = wired(tmp.path());
    h.state_mut()
        .run("routing3d.wiring_manager", &mut ActionContext::new());
    h.run_steps(8);
    h.get_by_label("Not routed (1)");
    right_click(&mut h, "-K1:A1");
    h.get_by_label("Go to 3D source");
    assert!(h.query_by_label("Go to 3D target").is_none());
    h.get_all_by_label("Route").last().unwrap().click();
    h.run_steps(4);
    h.get_by_label("Routed (1)");
    h.get_by_label("Not routed (0)");
    // Go to 3D connection marks the route in the view.
    right_click(&mut h, "Routed");
    h.get_by_label("Go to 3D connection").click();
    h.run_steps(4);
    assert_eq!(h.state().state.wiring_ui.marked, [k]);
    assert!(!h.state().state.view3d.overlay.is_empty());
    // Exported, then changed: to be exported again.
    let s = &mut h.state_mut().state;
    s.export_wire_fabrication(&crate::wirefab_ui::WireExport {
        machine: seized_core::wirefab::Machine::Generic,
        scheme: String::new(),
        directory: Some(tmp.path().join("out")),
        file_name: None,
        reexport: false,
        only: None,
        language: None,
    })
    .unwrap();
    h.run_steps(2);
    h.get_by_label("Exported (1)");
    // A selection made elsewhere is followed without reopening: the duct has no wires.
    h.state_mut().state.selection3d = vec![duct];
    h.run_steps(2);
    h.get_by_label("No valid selection");
    h.state_mut().state.connection_nav.selected = vec![k];
    h.run_steps(2);
    h.get_by_label("Total: 1");
    // Taking the duct away leaves the connection without a way, which its row says.
    let s = &mut h.state_mut().state;
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit("Delete", vec![seized_core::command::Change::Remove(duct)])
        .unwrap();
    s.route_3d(None).unwrap();
    h.run_steps(2);
    h.get_by_label("No routing track joins the connection's ends");
    let rows = h.state_mut().state.wiring_rows();
    assert_eq!(rows[0].status, Status::NotRouted);
}
