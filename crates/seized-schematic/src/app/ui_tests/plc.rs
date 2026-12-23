//! The PLC dialogs in the running application: Generate PLC schematic with what opens from it,
//! and the import that starts it (PLC-043, PLC-054, PLC-055).

use super::*;
use crate::state::Dialog;
use seized_core::object::{Object, ObjectId};
use seized_core::plc;
use seized_core::value::Value;

/// A project with one PLC card `A1`.
fn with_card(h: &mut Checked, dir: &std::path::Path) -> ObjectId {
    project_with_pages(h, dir, &["1"]);
    let s = &mut h.state_mut().state;
    let mut b = Object::new(seized_core::function::CLASS);
    b.parent = Some(s.project.as_ref().unwrap().root);
    for (k, v) in [
        (seized_core::function::DEFINITION_KEY, plc::BOX_DEFINITION),
        (seized_core::identifier::Block::Device.key(), "A1"),
        (plc::CONFIGURATION_PROJECT_KEY, "CP"),
        (plc::STATION_KEY, "S1"),
        (plc::RACK_KEY, "R1"),
        (
            seized_core::plc_exchange::TYPE_DESIGNATION_KEY,
            "DI 16x24VDC",
        ),
    ] {
        b.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    b.props
        .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(true));
    let id = b.id;
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit("card", vec![seized_core::command::Change::Insert(b)])
        .unwrap();
    id
}

fn generation(h: &Checked) -> &crate::plc_generation_ui::GenerateDialog {
    match h.state().state.dialog.as_ref() {
        Some(Dialog::GeneratePlc(d)) => d,
        _ => panic!("the generation dialog is open"),
    }
}

#[test]
fn a_start_page_takes_its_structure_from_the_full_page_name_dialog() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    with_card(&mut h, tmp.path());
    h.state_mut().state.ask_generate_plc_schematic().unwrap();
    h.run_steps(8);
    let open = |h: &mut Checked| {
        // The multi-line start page is the only active one; its button follows its field.
        let field = h
            .get_by_role_and_label(Role::TextInput, "Start page multi-line")
            .rect();
        h.get_all_by_label("…")
            .filter(|b| {
                let r = b.rect();
                (r.center().y - field.center().y).abs() < 6.0 && r.min.x > field.max.x
            })
            .min_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
            .unwrap()
            .click();
        h.run_steps(8);
    };
    let edit = |h: &mut Checked, function: &str| {
        let name = h
            .get_by_role_and_label(Role::Window, "Start page")
            .get_by_role_and_label(Role::TextInput, "Function designation (=)");
        name.focus();
        name.type_text(function);
        h.run_steps(4);
    };
    open(&mut h);
    edit(&mut h, "G7");
    // Escape gives up the page name alone: the generation dialog and its table stay.
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    assert!(generation(&h).editing_start.is_none());
    assert!(
        generation(&h).start[1]
            .structure
            .iter()
            .all(|(_, v)| v.is_empty())
    );
    open(&mut h);
    edit(&mut h, "G7");
    h.get_by_role_and_label(Role::Window, "Start page")
        .get_by_label("OK")
        .click();
    h.run_steps(8);
    assert!(
        generation(&h).start[1]
            .structure
            .iter()
            .any(|(_, v)| v == "G7")
    );
}

#[test]
fn global_properties_return_to_the_generation_table() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    with_card(&mut h, tmp.path());
    h.state_mut().state.ask_generate_plc_schematic().unwrap();
    let Some(Dialog::GeneratePlc(d)) = h.state_mut().state.dialog.as_mut() else {
        panic!()
    };
    d.rows[0].file = "typed by hand".into();
    d.selected = vec![0];
    h.run_steps(8);
    h.get_by_label("Properties (global)").click();
    h.run_steps(8);
    assert!(
        matches!(&h.state().state.dialog, Some(Dialog::Component(d)) if d.global),
        "the device's properties, in global editing"
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    assert_eq!(generation(&h).rows[0].file, "typed by hand");
}

#[test]
fn an_import_opens_the_generation_dialog_for_its_devices() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    let card = with_card(&mut h, tmp.path());
    let file = tmp.path().join("plc.aml");
    let s = &mut h.state_mut().state;
    s.export_plc(
        "CP",
        &seized_core::plc_exchange::PROGRAMS[0],
        seized_core::plc_exchange::Version::V1_4,
        Default::default(),
        "en_US",
        &file,
    )
    .unwrap();
    s.run_action(
        None,
        "data.plc_import",
        &mut seized_core::action::ActionContext::new(),
    )
    .unwrap();
    s.plc_import_dialog.as_mut().unwrap().file = file.display().to_string();
    h.run_steps(8);
    h.get_by_label("Start \"Generate PLC schematic\"").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Window, "Import PLC data")
        .get_by_role_and_label(Role::Button, "Import")
        .click();
    h.run_steps(8);
    assert_eq!(
        generation(&h)
            .rows
            .iter()
            .map(|r| r.card)
            .collect::<Vec<_>>(),
        [card]
    );
}
