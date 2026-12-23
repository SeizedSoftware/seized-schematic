//! The properties of part placements and mounting panels, and their column in the bill of
//! materials, through the application (GED-074, GED-080, PDAT-026, ADR-0256).

use super::panel_layout::{commit, device, panel_page, part, pending, placements, relay_macro};
use super::*;
use crate::component_ui::{ComponentDialog, Subject};
use crate::state::Dialog;
use seized_core::command::Change;
use seized_core::function::Representation;
use seized_core::object::ObjectId;
use seized_core::panel_layout as pl;
use seized_core::value::Value;
use seized_core::{part_data, part_macro, part_reference, parts};
use seized_geom::pt;

fn dialog(h: &mut Checked) -> &mut ComponentDialog {
    match &mut h.state_mut().state.dialog {
        Some(Dialog::Component(d)) => d,
        _ => panic!("no properties dialog"),
    }
}

/// The part `number` classified as a mounting panel, with `more` data and no size.
fn panel_part(s: &mut AppState, number: &str, more: &[(&str, Value)]) {
    let db = s.parts.as_mut().unwrap();
    let (id, c) = parts::new_part(&db.session.doc, db.root, number, "").unwrap();
    db.session.commit("p", vec![c]).unwrap();
    let class = [
        (parts::GENERIC_GROUP_KEY, Value::Text("mechanics".into())),
        (parts::GROUP_KEY, Value::Text("housings".into())),
        (parts::SUBGROUP_KEY, Value::Text("mounting_panels".into())),
    ];
    let changes = class
        .iter()
        .chain(more)
        .map(|(k, v)| Change::set(id, k, v.clone()))
        .collect();
    db.session.commit("d", changes).unwrap();
}

/// Double-clicks `text`, apart from the clicks before: a third at once would make a
/// triple-click.
fn double_click(h: &mut Checked, text: &str) {
    let t = h.ctx.input(|i| i.time) + 1.0;
    h.input_mut().time = Some(t);
    h.step();
    for _ in 0..2 {
        h.get_by_label(text).click();
        h.step();
    }
    h.run_steps(3);
}

fn panels(s: &AppState, page: ObjectId) -> Vec<ObjectId> {
    let doc = &s.session().unwrap().doc;
    doc.children(page)
        .filter(|o| pl::is_panel(o))
        .map(|o| o.id)
        .collect()
}

#[test]
fn a_placement_has_a_dialog_of_its_own_with_a_property_selection() {
    // GED-080: main, Display and Format tab; properties added by the selection and deleted;
    // the representation type; another part redraws it.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    relay_macro(s, page);
    part(s, "ACME.Q", &[]);
    let file = Value::Text("Relay.sschwm".into());
    part(s, "ACME.K", &[(part_macro::SCHEMATIC_KEY, file)]);
    s.start_placing_parts(vec![pending("ACME.Q", "-K1")], false);
    s.pick_with(page, pt(100.0, 150.0), 1.0, false).unwrap();
    let id = placements(s, page)[0].id;
    s.open_component(id);
    h.run_steps(3);
    h.get_by_label("Properties (part placement)");
    h.get_by_label("Part placement");
    h.get_by_label("ACME.Q");
    assert!(h.query_by_label("Symbol / function data").is_none());

    h.get_by_label("Add properties…").click();
    h.run_steps(3);
    h.get_by_label("Property selection");
    dialog(&mut h).property_pick.as_mut().unwrap().find = "engraving".into();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, "Engraving text")
        .click();
    h.run_steps(2);
    h.get_all_by_role_and_label(Role::Button, "OK")
        .last()
        .unwrap()
        .click();
    h.run_steps(3);
    let d = dialog(&mut h);
    assert!(d.property_pick.is_none());
    let row = d.table.iter_mut().find(|(k, _)| k == "engraving_text");
    row.expect("the ticked property is in the table").1 = "Pump".into();
    d.representation = Representation::DetailedPanelLayout;
    let chosen = {
        let db = h.state().state.parts.as_ref().unwrap();
        let k = db
            .session
            .doc
            .iter()
            .find(|o| o.text(parts::NUMBER_KEY) == "ACME.K");
        k.unwrap().id
    };
    let s = &mut h.state_mut().state;
    let Some(Dialog::Component(mut d)) = s.dialog.take() else {
        panic!("no properties dialog")
    };
    s.give_placement_part(&mut d, chosen);
    s.apply_component(&d).unwrap();
    let doc = &s.session().unwrap().doc;
    let o = doc.get(id).unwrap();
    assert_eq!(
        seized_core::function::Function(o).representation(),
        Representation::DetailedPanelLayout
    );
    let rows = part_reference::rows(doc, id);
    assert_eq!((rows.len(), rows[0].number.as_str()), (1, "ACME.K"));
    assert!(pl::drawn(o).is_some(), "drawn by the new part's macro");

    // The added property is there when the dialog opens again, and goes when deleted.
    s.open_component(id);
    let Some(Dialog::Component(mut d)) = s.dialog.take() else {
        panic!("no properties dialog")
    };
    let row = ("engraving_text".to_string(), "Pump".to_string());
    assert!(d.table.contains(&row), "{:?}", d.table);
    d.table.retain(|r| *r != row);
    d.deleted.push(row.0);
    s.apply_component(&d).unwrap();
    let doc = &s.session().unwrap().doc;
    assert_eq!(doc.get(id).unwrap().get("engraving_text"), None);
}

#[test]
fn a_mounting_panel_shows_its_parts_as_a_main_function_only() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    let panel = panels(s, page)[0];
    s.open_component(panel);
    h.run_steps(3);
    h.get_by_label("Properties (mounting panel)");
    h.get_by_label("Parts");
    h.get_by_label("Suppress generation of the enclosure legend");
    let d = dialog(&mut h);
    assert_eq!(d.subject, Subject::MountingPanel);
    assert_eq!(d.displayed, "-MP1", "the free tag is suggested");
    h.get_by_role_and_label(Role::CheckBox, "Main function")
        .click();
    h.run_steps(3);
    assert!(h.query_by_label("Parts").is_none());
}

#[test]
fn a_panel_of_the_parts_database_takes_its_macro_or_the_size_agreed_to() {
    // GED-074: the macro whatever the setting for parts; without one the question; without
    // a size either, a refusal.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    relay_macro(s, page);
    let file = Value::Text("Relay.sschwm".into());
    panel_part(s, "P.MACRO", &[(part_macro::SCHEMATIC_KEY, file)]);
    let size = [
        (part_data::WIDTH_KEY, Value::Dec(200.0)),
        (part_data::HEIGHT_KEY, Value::Dec(100.0)),
    ];
    panel_part(s, "P.SIZE", &size);
    panel_part(s, "P.NONE", &[]);
    s.set_setting(pl::APPLY_SETTING, Value::Text("dimensions".into()))
        .unwrap();
    let new_panel = |s: &AppState, old: &[ObjectId]| {
        let doc = &s.session().unwrap().doc;
        let now = panels(s, page);
        let id = now.into_iter().find(|p| !old.contains(p));
        doc.get(id.expect("a new panel")).unwrap().clone()
    };

    // The insert center's way.
    let old = panels(s, page);
    s.insert_device("P.MACRO", "").unwrap();
    s.pick_with(page, pt(600.0, 0.0), 1.0, false).unwrap();
    let o = new_panel(s, &old);
    let b = pl::Body::of(&o).unwrap();
    assert_eq!((b.footprint.width, b.footprint.height), (20.0, 20.0));
    assert_eq!(pl::drawn(&o).unwrap().0.shapes.len(), 2);
    s.dialog = None;

    let old = panels(s, page);
    s.start_placing_parts(vec![pending("P.NONE", "")], false);
    assert!(s.status.contains("cannot be placed"), "{}", s.status);
    assert!(s.panel_layout_nav.panel_dimensions.is_none());

    s.start_placing_parts(vec![pending("P.SIZE", "")], false);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Yes").click();
    h.run_steps(3);
    let s = &mut h.state_mut().state;
    s.pick_with(page, pt(700.0, 0.0), 1.0, false).unwrap();
    let b = pl::Body::of(&new_panel(s, &old)).unwrap();
    assert_eq!((b.footprint.width, b.footprint.height), (200.0, 100.0));
}

#[test]
fn the_bill_of_materials_says_where_parts_are_placed() {
    // PDAT-026: the placement and representation type columns; a double click opens the
    // placement's dialog, or the form for the part of an unplaced entry.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    part(s, "ACME.K", &[]);
    part(s, "ACME.Q", &[]);
    device(s, "K1", "ACME.K", 1);
    let q1 = device(s, "Q1", "ACME.K", 1);
    s.bom_add_project_part("ACME.Q", "", 1).unwrap();
    s.run_action(None, "data.parts", &mut ActionContext::new())
        .unwrap();
    s.bom_nav.view = crate::bom_nav::View::List;
    h.run_steps(5);
    let shown = |h: &Checked| h.query_all_by_label("Panel layout").count();
    let before = shown(&h);
    let s = &mut h.state_mut().state;
    s.start_placing_parts(vec![pending("ACME.K", "-K1")], false);
    s.pick_with(page, pt(100.0, 150.0), 1.0, false).unwrap();
    s.element_selection.ids.clear();
    h.run_steps(5);
    for title in ["Placement", "Representation type", "Project part"] {
        h.get_by_label(title);
    }
    assert_eq!(
        shown(&h),
        before + 1,
        "the representation of -K1's placement"
    );
    h.get_by_label("✔");
    double_click(&mut h, "-K1");
    assert_eq!(dialog(&mut h).subject, Subject::Placement);
    h.state_mut().state.dialog = None;
    h.run_steps(30);

    double_click(&mut h, "-Q1");
    let s = &mut h.state_mut().state;
    assert!(s.dialog.is_none());
    let Some(crate::bom_nav::Form::Edit { number, .. }) = &mut s.bom_nav.form else {
        panic!("{:?}", s.bom_nav.form)
    };
    assert_eq!(number, "ACME.K");
    *number = "ACME.Q".into();
    h.run_steps(3);
    h.get_by_label("Edit part");
    h.get_all_by_role_and_label(Role::Button, "Apply")
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
    let doc = &h.state().state.session().unwrap().doc;
    assert_eq!(part_reference::rows(doc, q1)[0].number, "ACME.Q");
}

#[test]
fn the_texts_of_a_turned_placement_are_arranged_in_its_own_directions() {
    // GED-080, ADR-0256: moving a text along the page moves it along the turned part.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    part(s, "ACME.K", &[]);
    s.set_setting(pl::ROTATION_SETTING, Value::Dec(90.0))
        .unwrap();
    s.start_placing_parts(vec![pending("ACME.K", "-K1")], false);
    s.pick_with(page, pt(150.0, 150.0), 1.0, false).unwrap();
    let o = placements(s, page)[0];
    let doc = &s.session().unwrap().doc;
    let before = seized_core::component::arrangements(doc, o).unwrap().shown;
    let id = o.id;
    let moved = seized_core::component::move_placed(doc, o, 0, pt(0.0, 5.0));
    commit(s, moved);
    let doc = &s.session().unwrap().doc;
    let after = seized_core::component::arrangements(doc, doc.get(id).unwrap())
        .unwrap()
        .shown;
    let (a, b) = (before.properties[0].at, after.properties[0].at);
    assert!(
        (b.x - a.x - 5.0).abs() < 1e-9 && (b.y - a.y).abs() < 1e-9,
        "{a:?} {b:?}"
    );
}
