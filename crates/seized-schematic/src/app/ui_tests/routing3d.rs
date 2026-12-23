//! Drawing routing paths and defining connection points with the mouse, and the connection
//! point table (T14.9, ADR-0239), through the running application's frame loop.

use super::view3d_mouse::{click, click_on, command, doc, option, point, with_panel};
use super::*;
use seized_core::object::ObjectId;
use seized_core::part_data as pd;
use seized_core::routing3d as r3;
use seized_core::value::Value;
use seized_geom::view3d::{Vec3, v3};

fn status(h: &Checked) -> &str {
    &h.state().state.status
}

/// The connection points of the open layout space: designation, position, direction.
fn points(h: &mut Checked) -> Vec<(String, Vec3, Vec3)> {
    h.run_steps(2);
    let points = &h.state().state.view3d.points;
    points
        .iter()
        .map(|(_, p)| (p.designation.clone(), p.position, p.direction))
        .collect()
}

fn paths(h: &Checked) -> Vec<(Vec3, Vec3)> {
    let space = h.state().state.view3d.layout_space.unwrap();
    r3::manual_paths(doc(h), space)
        .into_iter()
        .map(|p| (p.a, p.b))
        .collect()
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 0.01
}

fn escape(h: &mut Checked) {
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
}

/// The panel item under mounting surface `surface`.
fn item(h: &Checked, surface: ObjectId) -> ObjectId {
    doc(h).get(surface).unwrap().parent.unwrap()
}

#[test]
fn paths_go_on_from_each_other_and_snap_to_the_paths_there() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    // RTE-013: like a polyline, until Esc.
    command(&mut h, "Routing", "Draw routing path");
    click_on(&mut h, panel, (100.0, 100.0));
    click_on(&mut h, panel, (300.0, 100.0));
    click_on(&mut h, panel, (300.0, 500.0));
    escape(&mut h);
    let drawn = paths(&h);
    assert_eq!(drawn.len(), 2, "{}", status(&h));
    assert!(near(drawn[0].1, drawn[1].0), "{drawn:?}");
    assert_eq!(h.state().state.routing_markers(), "~*");

    // Its start is caught by the middle of the first path, its end lies 40 mm above the face.
    command(&mut h, "Routing", "Draw routing path");
    let middle = (drawn[0].0 + drawn[0].1) * 0.5;
    click(&mut h, middle + v3(3.0, 2.0, 0.0));
    option(&mut h, "Offset Z", 40.0);
    click_on(&mut h, panel, (200.0, 600.0));
    escape(&mut h);
    let drawn = paths(&h);
    assert_eq!(drawn.len(), 3, "{}", status(&h));
    assert!(near(drawn[2].0, middle), "{drawn:?}");
    assert!((drawn[2].1.z - middle.z - 40.0).abs() < 0.01, "{drawn:?}");

    // RTE-013 AC: both are part of the network, and the report says so.
    command(&mut h, "Routing", "Generate routing path network");
    let report = h.state().state.network_report.as_ref().unwrap();
    assert_eq!((report[0].manual_paths, report[0].networks), (3, 1));
    assert_eq!(h.state().state.routing_markers(), "");
    h.get_by_label("Routing path network");

    // Its cross-section and length, picked in the view.
    h.state_mut().state.network_report = None;
    h.run_steps(2);
    command(&mut h, "Routing", "Routing path properties");
    click(&mut h, v3(drawn[1].0.x, 300.0, drawn[1].0.z));
    h.run_steps(2);
    assert!(h.state().state.dialog.is_some(), "{}", status(&h));
}

#[test]
fn a_connection_point_is_defined_by_a_face_and_a_point_and_turned() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = item(&h, panel);
    command(&mut h, "Routing", "Define connection point");
    assert!(h.state().state.view3d.show_points);
    click_on(&mut h, panel, (50.0, 50.0));
    click_on(&mut h, panel, (100.0, 200.0));
    assert!(r3::is_local(doc(&h).get(id).unwrap()), "{}", status(&h));
    // Typed in the coordinates of the item, under the next designation.
    click_on(&mut h, panel, (50.0, 50.0));
    h.state_mut().state.tool3d_type("120 200 3").unwrap();
    escape(&mut h);
    let defined = points(&mut h);
    let names: Vec<&str> = defined.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(names, ["1", "2"], "{}", status(&h));
    assert!(defined.iter().all(|p| near(p.2, v3(0.0, 0.0, 1.0))));

    // RTE-012: the name under the mouse.
    point(&mut h, defined[1].1);
    h.run_steps(60);
    let named = h.query_all_by(|n| {
        let text = n.label().or(n.value()).unwrap_or_default();
        text.contains("MP1") && text.ends_with("  2")
    });
    assert!(named.count() > 0, "no tooltip");

    // One point is turned, then all of the item.
    let state = &mut h.state_mut().state;
    let first = state.view3d.points[0].1.id;
    state
        .change_point_direction(id, Some(first), v3(1.0, 0.0, 0.0))
        .unwrap();
    let turned = points(&mut h);
    assert!(near(turned[0].2, v3(1.0, 0.0, 0.0)));
    assert!(near(turned[1].2, v3(0.0, 0.0, 1.0)));
    command(&mut h, "Routing", "Change connection point direction");
    click(&mut h, turned[0].1);
    click_on(&mut h, panel, (400.0, 600.0));
    escape(&mut h);
    let turned = points(&mut h);
    assert!(near(turned[0].2, v3(0.0, 0.0, 1.0)), "{}", status(&h));
}

#[test]
fn the_table_edits_the_points_and_the_routing_direction_makes_them_local() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = item(&h, panel);
    h.state_mut()
        .state
        .define_connection_point(id, "1", v3(10.0, 20.0, 3.0), v3(0.0, 0.0, 1.0))
        .unwrap();
    h.state_mut().state.layout_space_properties(id);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Connection point pattern")
        .click();
    h.run_steps(3);
    h.get_by_label("On the placement only");
    h.get_by_role_and_label(Role::Button, "Add point").click();
    h.run_steps(3);
    assert_eq!(h.get_all_by_label("On the placement only").count(), 2);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert!(h.state().state.dialog.is_none(), "{}", status(&h));
    let o = doc(&h).get(id).unwrap();
    let own = |h: &Checked, n: usize, key: &str| {
        let c = h.state().state.completion();
        let doc = doc(h);
        r3::point_objects(doc, doc.get(id).unwrap(), &c)[n]
            .get(key)
            .cloned()
    };
    assert!(r3::is_local(o));
    assert_eq!(
        own(&h, 1, pd::POINT_DESIGNATION_KEY),
        Some(Value::Text("2".into()))
    );

    // P3D-035 AC: the routing direction of the selected item, from the menu.
    h.state_mut().state.selection3d = vec![id];
    h.run_steps(2);
    command(&mut h, "Routing", "Routing direction: down");
    let down = Value::Int(r3::RoutingDirection::Down.code());
    assert_eq!(own(&h, 1, r3::ROUTING_DIRECTION_KEY), Some(down));

    // Unticking the local pattern gives the part's points back: here none.
    h.state_mut().state.layout_space_properties(id);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Connection point pattern")
        .click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, "Local connection point pattern")
        .click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert!(!r3::is_local(doc(&h).get(id).unwrap()));
    assert!(points(&mut h).is_empty());
}

#[test]
fn the_points_of_a_placement_become_a_pattern_of_the_parts_database() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = item(&h, panel);
    let s = &mut h.state_mut().state;
    assert!(s.generate_point_pattern(id).is_err(), "no points yet");
    s.create_parts_database(&tmp.path().join("Parts")).unwrap();
    s.define_connection_point(id, "A1", v3(10.0, 20.0, 3.0), v3(0.0, 1.0, 0.0))
        .unwrap();
    s.generate_point_pattern(id).unwrap();
    h.run_steps(4);
    let s = &mut h.state_mut().state;
    let Some(crate::parts_editor::Sel::Record(pattern)) =
        s.parts_editor.as_ref().unwrap().sel.clone()
    else {
        panic!("no record chosen");
    };
    let db = &s.parts_database().unwrap().session.doc;
    let stored: Vec<&str> = db
        .children(pattern)
        .map(|p| p.text(pd::POINT_DESIGNATION_KEY))
        .collect();
    assert_eq!(stored, ["A1"]);
}
