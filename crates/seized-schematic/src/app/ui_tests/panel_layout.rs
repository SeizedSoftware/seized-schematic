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
fn commit(s: &mut AppState, changes: Vec<Change>) {
    let p = s.project.as_mut().unwrap();
    p.session.commit("t", changes).unwrap();
}

/// A project with a parts database and an open panel layout page with panel -MP1 of
/// 400 × 300 mm.
fn panel_page(s: &mut AppState, dir: &std::path::Path) -> ObjectId {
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
fn part(s: &mut AppState, number: &str, more: &[(&str, Value)]) {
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
        .map(|(k, v)| Change::set(id, *k, v.clone()))
        .collect();
    db.session.commit("d", changes).unwrap();
}

fn pending(number: &str, tag: &str) -> Pending {
    Pending::Part(ToPlace {
        number: number.into(),
        tag: tag.into(),
        ..ToPlace::default()
    })
}

fn placements(s: &AppState, page: ObjectId) -> Vec<&seized_core::object::Object> {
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
    // The macro: a circle of 10 mm in a square of 20 mm.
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
    let file = Value::Text("Relay.sschwm".into());
    part(s, "ACME.K", &[(part_macro::SCHEMATIC_KEY, file)]);

    s.set_setting(pl::ROTATION_SETTING, Value::Dec(30.0))
        .unwrap();
    s.start_placing_parts(vec![pending("ACME.K", "-K1")], false);
    assert!(
        s.panel_outline().len() >= 2,
        "its macro hangs on the cursor"
    );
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
