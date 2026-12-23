//! The 2D panel layout through the application (T14.15, ADR-0256).

use super::*;
use crate::panel_layout_ui::{Pending, ToPlace};
use crate::state::Dialog;
use seized_core::command::Change;
use seized_core::function::Representation;
use seized_core::object::ObjectId;
use seized_core::page::PageType;
use seized_core::panel_layout as pl;
use seized_core::value::Value;
use seized_core::{graphics, part_data, part_macro, parts};
use seized_geom::{Point, Shape, pt};

/// Commits `changes` as `s`'s project sees them.
pub(super) fn commit(s: &mut AppState, changes: Vec<Change>) {
    let p = s.project.as_mut().unwrap();
    p.session.commit("t", changes).unwrap();
}

/// A project with a parts database and an open panel layout page with panel -MP1 of
/// 400 × 300 mm.
pub(super) fn panel_page(s: &mut AppState, dir: &std::path::Path) -> ObjectId {
    s.create_project(dir, "Cabinet").unwrap();
    s.create_parts_database(&dir.join("Parts")).unwrap();
    let page = s
        .create_page("1", PageType::PanelLayout, "", "", "")
        .unwrap();
    s.open_page(page);
    let shape = Shape::Rectangle {
        corner: Point::ORIGIN,
        width: 400.0,
        height: 300.0,
        angle: 0.0,
    };
    s.insert_mounting_panel(page, &shape).unwrap();
    s.dialog = None;
    page
}

/// Part `number` of 40 × 80 mm in the parts database, with `more` data.
pub(super) fn part(s: &mut AppState, number: &str, more: &[(&str, Value)]) {
    let db = s.parts.as_mut().unwrap();
    let (id, c) = parts::new_part(&db.session.doc, db.root, number, "").unwrap();
    db.session.commit("p", vec![c]).unwrap();
    let size = [
        (part_data::WIDTH_KEY, Value::Dec(40.0)),
        (part_data::HEIGHT_KEY, Value::Dec(80.0)),
    ];
    let changes = size
        .iter()
        .chain(more)
        .map(|(k, v)| Change::set(id, k, v.clone()))
        .collect();
    db.session.commit("d", changes).unwrap();
}

/// Saves the panel layout macro `Relay.sschwm`, a circle of 10 mm in a square of 20 mm, drawn
/// for it on `page`.
pub(super) fn relay_macro(s: &mut AppState, page: ObjectId) {
    let (square, c1) = graphics::new_element(
        page,
        Shape::Rectangle {
            corner: pt(500.0, 0.0),
            width: 20.0,
            height: 20.0,
            angle: 0.0,
        },
    );
    let (circle, c2) = graphics::new_element(
        page,
        Shape::Circle {
            center: pt(510.0, 10.0),
            radius: 5.0,
        },
    );
    commit(s, vec![c1, c2]);
    s.element_selection.page = Some(page);
    s.element_selection.ids = [square, circle].into_iter().collect();
    s.ask_save_macro().unwrap();
    let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
        panic!("no dialog")
    };
    d.name = "Relay".into();
    d.dir = s.macros_dir.display().to_string();
    d.representation = Representation::PanelLayout.code();
    s.save_macro(&d, false).unwrap();
    commit(s, vec![Change::Remove(square), Change::Remove(circle)]);
}

pub(super) fn pending(number: &str, tag: &str) -> Pending {
    Pending::Part(Box::new(ToPlace {
        number: number.into(),
        tag: tag.into(),
        ..ToPlace::default()
    }))
}

pub(super) fn placements(s: &AppState, page: ObjectId) -> Vec<&seized_core::object::Object> {
    let doc = &s.session().unwrap().doc;
    doc.children(page).filter(|o| pl::is_placement(o)).collect()
}

#[test]
fn a_part_is_drawn_by_its_macro_turned_and_scaled_into_its_dimensions() {
    // GED-072, GED-086: the panel layout variant of the part's macro, turned by 30°.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    relay_macro(s, page);
    let file = Value::Text("Relay.sschwm".into());
    part(s, "ACME.K", &[(part_macro::SCHEMATIC_KEY, file)]);

    s.set_setting(pl::ROTATION_SETTING, Value::Dec(30.0))
        .unwrap();
    s.start_placing_parts(vec![pending("ACME.K", "-K1")], false);
    assert!(
        s.panel_outline().len() >= 2,
        "its macro hangs on the cursor"
    );
    assert_eq!(
        s.position_on_panel(page, pt(150.0, 140.0)),
        Some(pt(150.0, 140.0))
    );
    assert_eq!(s.position_on_panel(page, pt(450.0, 140.0)), None);
    s.pick_with(page, pt(150.0, 150.0), 1.0, false).unwrap();
    let placed = placements(s, page);
    assert_eq!(placed.len(), 1);
    let body = pl::Body::of(placed[0]).unwrap();
    assert_eq!(body.angle, 30.0);
    assert_eq!((body.footprint.width, body.footprint.height), (40.0, 80.0));
    let (graphic, angle) = pl::drawn(placed[0]).unwrap();
    assert_eq!((graphic.shapes.len(), angle), (2, 30.0));

    // Without the macro the placement is its rectangle.
    s.set_setting(pl::APPLY_SETTING, Value::Text("dimensions".into()))
        .unwrap();
    s.start_placing_parts(vec![pending("ACME.K", "-K2")], false);
    assert_eq!(s.panel_outline().len(), 1);
    s.pick_with(page, pt(300.0, 150.0), 1.0, false).unwrap();
    let plain = placements(s, page)
        .into_iter()
        .filter(|o| pl::drawn(o).is_none())
        .count();
    assert_eq!(plain, 1);
}

#[test]
fn parts_stand_on_a_slanted_rail() {
    // GED-078: the rail is picked first, the parts then take its free sections and turn
    // with it.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    part(s, "ACME.K", &[]);
    let (rail, c) = graphics::new_element(
        page,
        Shape::Line {
            a: pt(80.0, 80.0),
            b: pt(280.0, 280.0 - 80.0),
        },
    );
    commit(s, vec![c]);
    s.start_placing_parts(
        vec![pending("ACME.K", "-K1"), pending("ACME.K", "-K2")],
        true,
    );
    assert!(
        s.pick_with(page, pt(20.0, 280.0), 1.0, false).is_err(),
        "nothing to stand on there"
    );
    for p in [pt(130.0, 110.0), pt(130.0, 110.0), pt(130.0, 110.0)] {
        s.pick_with(page, p, 1.0, false).unwrap();
    }
    let placed = placements(s, page);
    assert_eq!(placed.len(), 2, "one click for the rail, one for each part");
    let slope = (120.0_f64 / 200.0).atan().to_degrees();
    for o in placed {
        assert_eq!(o.get(pl::RAIL_KEY), Some(&Value::Text(rail.to_string())));
        assert!((pl::Body::of(o).unwrap().angle - slope).abs() < 1e-6);
    }
}

/// Device `dt` of the schematic holding `count` of part `number`.
pub(super) fn device(s: &mut AppState, dt: &str, number: &str, count: i64) -> ObjectId {
    let c = s.completion();
    let doc = &s.session().unwrap().doc;
    let root = doc
        .of_class(seized_core::props::class::PROJECT)
        .next()
        .unwrap()
        .id;
    let lib = seized_core::function_definitions::library();
    let device = seized_core::function_definitions::ReportRole::Device;
    let key = &lib
        .definitions
        .iter()
        .find(|d| d.report == device)
        .unwrap()
        .key;
    let tag = [(seized_core::identifier::Block::Device, dt.to_string())];
    let (id, changes) = seized_core::function::create(doc, root, key, &tag, &c).unwrap();
    commit(s, changes);
    s.bom_add_part(&[id], number, "").unwrap();
    let doc = &s.session().unwrap().doc;
    let mut rows = seized_core::part_reference::rows(doc, id);
    rows[0].count = count;
    let changes = seized_core::part_reference::set_rows(doc, id, &rows).unwrap();
    commit(s, changes);
    id
}

#[test]
fn the_navigator_shows_tree_list_filter_and_preview() {
    // GED-073: the tree by part status with its check marks, the list with its columns and
    // the user's own, saved filters on reference data, the preview of the marked part.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    part(s, "ACME.K", &[]);
    part(s, "ACME.Q", &[]);
    device(s, "K1", "ACME.K", 1);
    device(s, "Q1", "ACME.Q", 2);
    s.start_placing_parts(vec![pending("ACME.K", "-K1")], false);
    s.pick_with(page, pt(100.0, 150.0), 1.0, false).unwrap();
    s.run_action(
        None,
        "data.panel_layout_navigator",
        &mut ActionContext::new(),
    )
    .unwrap();
    s.element_selection.ids.clear();
    h.run_steps(5);
    h.get_by_label("All parts");
    h.get_by_label("Without structure identifier");
    h.get_by_label("✔ -K1");
    h.get_by_label("-Q1").click();
    h.run_steps(3);
    h.get_by_label("ACME.Q").click();
    h.run_steps(3);
    let nav = &h.state().state.panel_layout_nav;
    assert_eq!(nav.selected.len(), 1);
    assert_eq!(nav.preview.as_ref().unwrap().number, "ACME.Q");
    h.get_by_label("Part preview").click();
    h.run_steps(3);
    h.get_by_label_contains("40 × 80 mm");

    // The list, with a column of the user's: the part's data source is on the reference.
    h.state_mut().state.panel_layout_nav.mode.list = true;
    h.run_steps(3);
    for title in ["Unplaced", "Legend item"] {
        h.get_by_label(title);
    }
    h.get_by_label("-Q1");
    // A filter on the reference's part number leaves -K1.
    use seized_core::filter::{Criterion, Filter, Operator, Row};
    let only_k = Filter {
        rows: vec![Row::Criterion(Criterion::new(
            seized_core::part_reference::NUMBER_KEY,
            Operator::Equal,
            "ACME.K",
        ))],
    };
    let s = &mut h.state_mut().state;
    let list = crate::filter_ui::NavList::PanelLayout;
    s.nav_filters.get_mut(&list).unwrap().active = Some(("K".into(), only_k));
    let numbers: Vec<String> = s
        .panel_layout_rows()
        .into_iter()
        .map(|r| r.number)
        .collect();
    assert_eq!(numbers, ["ACME.K"]);
    h.run_steps(3);
    assert!(h.query_by_label("-Q1").is_none());
}

#[test]
fn going_to_several_parts_selects_their_placements() {
    // GED-084: Go to (graphic) for all parts chosen; Update main elements for placements
    // selected in the editor, after its warning.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    part(s, "ACME.K", &[]);
    part(s, "ACME.Q", &[]);
    let k1 = device(s, "K1", "ACME.K", 2);
    s.start_placing_parts(
        vec![pending("ACME.K", "-K1"), pending("ACME.Q", "-K1")],
        false,
    );
    for x in [50.0, 150.0] {
        s.pick_with(page, pt(x, 150.0), 1.0, false).unwrap();
    }
    let rows: Vec<ObjectId> = s.panel_layout_rows().iter().map(|r| r.reference).collect();
    s.element_selection.ids.clear();
    s.go_to_graphic(&rows).unwrap();
    assert_eq!(s.element_selection.ids.len(), 2);
    let mut c = ActionContext::new();
    s.run_action(None, "edit.update_main_elements", &mut c)
        .unwrap();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Yes").click();
    h.run_steps(3);
    let doc = &h.state().state.session().unwrap().doc;
    let parts: Vec<String> = seized_core::part_reference::rows(doc, k1)
        .into_iter()
        .map(|r| r.number)
        .collect();
    assert_eq!(parts, ["ACME.K", "ACME.Q"], "those of its placements");
}

#[test]
fn a_wiring_diagram_takes_a_panels_devices_with_manual_placement_only() {
    // RPT-026: choosing a panel's devices prompts to switch manual placement on.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let page = panel_page(s, tmp.path());
    let panel = s.mounting_panels()[0].0;
    let key = seized_core::identifier::Block::Device.key();
    commit(s, vec![Change::set(panel, key, Value::Text("MP1".into()))]);
    s.selected_page = Some(page);
    let mut c = ActionContext::new();
    s.run_action(None, "tools.reports", &mut c).unwrap();
    h.run_steps(3);
    let Some(Dialog::Reports(d)) = &mut h.state_mut().state.dialog else {
        panic!("no reports dialog")
    };
    d.new = Some(crate::reports_ui::NewReport {
        report_type: seized_core::report_connections::DEVICE_CONNECTION_DIAGRAM.into(),
        start: String::new(),
        structure: Vec::new(),
        form: None,
        settings: Default::default(),
        template: None,
        embedded: None,
        source_project: String::new(),
    });
    d.panel = Some(panel);
    h.run_steps(3);
    h.get_by_label("Select from panel").click();
    h.run_steps(3);
    let manual = |h: &Checked| match &h.state().state.dialog {
        Some(Dialog::Reports(d)) => (d.manual_placement, d.available.is_some()),
        _ => panic!("no reports dialog"),
    };
    assert_eq!(manual(&h), (false, false), "asked first");
    h.get_by_role_and_label(Role::Button, "Yes").click();
    h.run_steps(3);
    assert_eq!(manual(&h), (true, true));
}
