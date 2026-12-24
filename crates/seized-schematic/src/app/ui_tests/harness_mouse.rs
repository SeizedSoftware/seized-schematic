//! A harness workspace worked with the mouse, through the application (T14.23, ADR-0280; spec
//! HPRJ-060 to HPRJ-080, HWS-001, HWS-002).

use super::view3d_mouse::{click, click_with, doc, point};
use super::*;
use seized_core::harness_doc as hd;
use seized_core::harness_navigator::At;
use seized_core::harness_paths::{self as hpa, End, EndSide, PathKind};
use seized_core::harness_project as hpj;
use seized_core::object::ObjectId;
use seized_geom::view3d::{Vec3, Viewpoint, v3};

use crate::handles3d::Handles;
use crate::harness_place_ui::Source;
use crate::viewport3d::Mark3d;

/// An open workspace with the library beside it that has connector C-1.
pub(super) fn workspace(dir: &std::path::Path) -> (Checked, ObjectId) {
    // Wide, so that the document panel and the windows lie beside the middle of the view.
    let mut h = harness_sized(dir, 3000.0);
    let s = &mut h.state_mut().state;
    let lib = s.create_harness_library(dir, "Lib", "").unwrap();
    s.create_harness_project(
        &dir.join("work"),
        "Car",
        &["A".to_string()],
        Some(&lib.display().to_string()),
        hpj::Flavour::Harness,
    )
    .unwrap();
    crate::harness_place_ui::tests::library_connector(s, "C-1");
    let d = &s.session().unwrap().doc;
    let v = hpj::variants(d)[0].id;
    let ws = hpj::documents(d, v, hpj::DocKind::Workspace)[0].id;
    s.open_harness_document(ws).unwrap();
    h.run_steps(4);
    (h, ws)
}

pub(super) fn connector(h: &mut Checked, ws: ObjectId, x: f64) -> ObjectId {
    let at = At::Free([x, 0.0, 0.0]);
    let s = &mut h.state_mut().state;
    s.place_harness_part(ws, Source::Library, "C-1", "", at)
        .unwrap()
}

/// `width` mm of the scene each way around the origin, so that a click lands where the test
/// means whatever the document holds.
pub(super) fn look(h: &mut Checked, from: Viewpoint) {
    let s = &mut h.state_mut().state;
    s.selection3d.clear();
    s.view3d.go_to(from.view(), false);
    s.view3d
        .zoom_to(v3(-150.0, -150.0, -150.0), v3(150.0, 150.0, 150.0));
    h.run_steps(3);
}

pub(super) fn key(h: &mut Checked, modifiers: egui::Modifiers, k: egui::Key) {
    h.key_press_modifiers(modifiers, k);
    h.run_steps(2);
}

pub(super) fn right_click(h: &mut Checked, p: Vec3) {
    let pos = point(h, p);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run_steps(3);
}

fn position(h: &Checked, id: ObjectId) -> Vec3 {
    let [x, y, z] = hd::position(doc(h).get(id).unwrap());
    v3(x, y, z)
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1.5
}

pub(super) fn on(h: &Checked, p: Vec3) -> egui::Pos2 {
    h.state().state.view3d.on_screen(p)
}

pub(super) fn message(h: &Checked) -> Option<String> {
    let p = h.state().state.harness_panel.as_ref()?;
    p.message.clone()
}

#[test]
fn a_frame_selects_and_the_handles_move_and_turn() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let (a, b) = (connector(&mut h, ws, 0.0), connector(&mut h, ws, 60.0));
    look(&mut h, Viewpoint::Top);
    let (from, to) = (on(&h, v3(-20.0, 25.0, 0.0)), on(&h, v3(80.0, -25.0, 0.0)));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    let mut both = h.state().state.selection3d.clone();
    both.sort();
    assert_eq!(both, [a, b]);
    // Drawn to the left it takes what it touches.
    let (from, to) = (on(&h, v3(75.0, 25.0, 0.0)), on(&h, v3(60.0, -25.0, 0.0)));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(h.state().state.selection3d, [b]);
    // HPRJ-005: M shows the handles, an arrow moves along its axis only.
    point(&mut h, v3(100.0, 100.0, 0.0));
    key(&mut h, egui::Modifiers::NONE, egui::Key::M);
    assert_eq!(h.state().state.harness_mouse.handles, Some(Handles::Move));
    let grip = 60.0 * h.state().state.view3d.camera.scale;
    let (from, to) = (
        on(&h, v3(60.0, grip, 0.0)),
        on(&h, v3(67.0, grip + 40.0, 0.0)),
    );
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(message(&h), None);
    assert!(near(position(&h, b), v3(60.0, 40.0, 0.0)));
    assert_eq!(position(&h, a), v3(0.0, 0.0, 0.0));
    // HPRJ-071: what is anchored says why it stays.
    h.state_mut()
        .state
        .anchor_harness_objects(&[b], true)
        .unwrap();
    h.run_steps(2);
    let (from, to) = (
        on(&h, v3(60.0, 40.0 + grip, 0.0)),
        on(&h, v3(60.0, grip, 0.0)),
    );
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert!(near(position(&h, b), v3(60.0, 40.0, 0.0)));
    assert!(message(&h).unwrap().contains("anchored"));
    // Esc puts the handles away, Delete the object.
    key(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert_eq!(h.state().state.harness_mouse.handles, None);
    key(&mut h, egui::Modifiers::NONE, egui::Key::Delete);
    assert!(doc(&h).get(b).is_none() && doc(&h).get(a).is_some());
}

#[test]
fn a_wire_is_drawn_from_pin_to_pin_and_its_point_dragged() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let (a, b) = (connector(&mut h, ws, -60.0), connector(&mut h, ws, 60.0));
    look(&mut h, Viewpoint::Top);
    point(&mut h, v3(100.0, 100.0, 0.0));
    key(&mut h, egui::Modifiers::NONE, egui::Key::W);
    assert!(h.state().state.harness_drawing.is_some());
    click(&mut h, v3(-60.0, 0.0, 0.0));
    let start = h.state().state.harness_drawing.as_ref().unwrap();
    assert!(matches!(start.draft.start, Some(End::Pin { placement, .. }) if placement == a));
    // HPRJ-003: Y holds the next point to the Y axis through the last one.
    key(&mut h, egui::Modifiers::NONE, egui::Key::Y);
    click(&mut h, v3(-20.0, 50.0, 0.0));
    key(&mut h, egui::Modifiers::NONE, egui::Key::Y);
    let d = h.state().state.harness_drawing.as_ref().unwrap();
    let p = d.draft.points[0];
    assert!(
        (p[0] + 60.0).abs() < 1e-6 && (p[1] - 50.0).abs() < 1.5,
        "{p:?}"
    );
    // The path is seen before it is there.
    point(&mut h, v3(40.0, 50.0, 0.0));
    let seen = h.state().state.view3d.overlay.iter();
    assert!(seen.clone().any(|m| matches!(m, Mark3d::Text { .. })));
    click(&mut h, v3(60.0, 0.0, 0.0));
    assert!(h.state().state.harness_drawing.is_none());
    let wire = h.state().state.selection3d[0];
    let o = doc(&h).get(wire).unwrap();
    assert!(matches!(hpa::end(o, EndSide::B), End::Pin { placement, .. } if placement == b));
    // HWS-023: its control point goes with the mouse.
    let (from, to) = (on(&h, v3(-60.0, 50.0, 0.0)), on(&h, v3(0.0, 80.0, 0.0)));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(message(&h), None);
    let points = hpa::points(doc(&h), doc(&h).get(wire).unwrap());
    assert!(near(points[1].at, v3(0.0, 80.0, 0.0)), "{points:?}");
    // The chosen point is deleted, not the wire.
    key(&mut h, egui::Modifiers::NONE, egui::Key::Delete);
    let points = hpa::points(doc(&h), doc(&h).get(wire).unwrap());
    assert_eq!(points.len(), 2);
}

#[test]
fn the_right_button_ends_a_bundle_and_opens_the_menu() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, 0.0);
    look(&mut h, Viewpoint::Top);
    point(&mut h, v3(100.0, 100.0, 0.0));
    key(&mut h, egui::Modifiers::NONE, egui::Key::B);
    for x in [-90.0, -40.0, 90.0] {
        click(&mut h, v3(x, 70.0, 0.0));
    }
    right_click(&mut h, v3(90.0, -70.0, 0.0));
    let s = &h.state().state;
    assert!(s.harness_drawing.is_none());
    let o = doc(&h).get(s.selection3d[0]).unwrap();
    assert_eq!(o.text(hd::PATH_KIND_KEY), PathKind::Bundle.key());
    assert_eq!(hpa::points(doc(&h), o).len(), 3);
    // HPRJ-026: the menu is for the object under the button.
    right_click(&mut h, v3(3.0, 3.0, 10.0));
    assert_eq!(h.state().state.selection3d, [a]);
    // The panel has a button of this name too; the menu's lies at the pointer.
    let at = on(&h, v3(3.0, 3.0, 10.0));
    h.get_all_by_role_and_label(Role::Button, "Hide")
        .min_by(|a, b| {
            let far = |n: &egui_kittest::Node| n.rect().distance_to_pos(at);
            far(a).total_cmp(&far(b))
        })
        .unwrap()
        .click();
    h.run_steps(3);
    assert!(hd::hidden(doc(&h).get(a).unwrap()));
    // HPRJ-065: what is not drawn is not picked; interactive visibility shows it with a click.
    click(&mut h, v3(3.0, 3.0, 10.0));
    assert!(h.state().state.selection3d.is_empty());
    key(&mut h, egui::Modifiers::NONE, egui::Key::A);
    click(&mut h, v3(3.0, 3.0, 10.0));
    assert!(!hd::hidden(doc(&h).get(a).unwrap()));
    key(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    let panel = h.state().state.harness_panel.as_ref().unwrap();
    assert!(!panel.view.interactive);
}

#[test]
fn a_part_in_hand_is_seen_turned_and_put_on_a_face() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, 0.0);
    look(&mut h, Viewpoint::Top);
    h.state_mut().state.harness_navigator = Some(crate::harness_place_ui::PartNavigator {
        chosen: Some(("C-1".into(), String::new())),
        armed: true,
        angle: 90.0,
        ..Default::default()
    });
    h.run_steps(2);
    let quiet = h.state().state.view3d.overlay.len();
    point(&mut h, v3(5.0, 5.0, 10.0));
    assert!(h.state().state.view3d.overlay.len() > quiet + 11);
    key(&mut h, egui::Modifiers::NONE, egui::Key::R);
    click(&mut h, v3(5.0, 5.0, 10.0));
    let id = h.state().state.selection3d[0];
    assert_ne!(id, a);
    assert!(near(position(&h, id), v3(5.0, 5.0, 10.0)));
    let x = hd::frame(doc(&h).get(id).unwrap())
        .q
        .rotate(v3(1.0, 0.0, 0.0));
    assert!((x - v3(0.0, 1.0, 0.0)).length() < 1e-9);
    // It follows what it stands on.
    let s = &mut h.state_mut().state;
    s.move_harness_objects(&[a], [0.0, 0.0, 20.0], false)
        .unwrap();
    assert!(near(position(&h, id), v3(5.0, 5.0, 30.0)));
    // The right button puts the part away; Ctrl adds to the selection.
    right_click(&mut h, v3(-90.0, -90.0, 0.0));
    // The parts list, back again, would lie over the view.
    let list = h.state_mut().state.harness_navigator.take();
    assert!(!list.unwrap().armed);
    click(&mut h, v3(-90.0, -90.0, 0.0));
    click(&mut h, v3(-8.0, -8.0, 30.0));
    click_with(&mut h, v3(12.0, 12.0, 40.0), egui::Modifiers::COMMAND);
    assert_eq!(h.state().state.selection3d, [a, id]);
}

#[test]
fn the_levels_of_a_cable_go_to_their_pins_one_after_the_other() {
    use crate::harness_connections_ui::tests::library_cable;
    use seized_core::{harness_cable_place as cp, harness_library::ItemType};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let ends = [connector(&mut h, ws, 60.0), connector(&mut h, ws, 100.0)];
    let s = &mut h.state_mut().state;
    library_cable(s, ItemType::Cable, "CAB", Some("Pair"), &["a", "b"]);
    look(&mut h, Viewpoint::Top);
    let s = &mut h.state_mut().state;
    s.start_harness_path(PathKind::Cable).unwrap();
    s.harness_drawing.as_mut().unwrap().part.0 = "CAB".into();
    h.run_steps(2);
    let aside = v3(-90.0, -90.0, 0.0);
    for x in [-100.0, -20.0] {
        click(&mut h, v3(x, 60.0, 0.0));
    }
    right_click(&mut h, aside);
    let now = |h: &Checked| {
        let s = &h.state().state;
        let l = s.harness_drawing.as_ref()?.levels.as_ref()?;
        let o = doc(h).get(l.now.path).unwrap();
        Some((o.text(hd::NAME_KEY).to_string(), l.now.side, l.cable))
    };
    let (_, _, cable) = now(&h).expect("the first level waits");
    // Every level stays where the cable starts; at its other end each goes on.
    for name in ["Pair", "a", "b"] {
        let (n, side, _) = now(&h).unwrap();
        assert_eq!((n.as_str(), side), (name, EndSide::A));
        right_click(&mut h, aside);
    }
    assert_eq!(now(&h).unwrap().0, "Pair");
    // HWS-003: an insulator goes to no single pin; the pair ends in the open, a bend on.
    for y in [20.0, 0.0] {
        click(&mut h, v3(10.0, y, 0.0));
    }
    right_click(&mut h, aside);
    for (name, x) in [("a", 60.0), ("b", 100.0)] {
        let (n, side, _) = now(&h).unwrap();
        let m = &h.state().state.harness_drawing.as_ref().unwrap().message;
        assert_eq!((n.as_str(), side), (name, EndSide::B), "{m:?}");
        click(&mut h, v3(x, 0.0, 0.0));
    }
    let s = &h.state().state;
    assert!(s.harness_drawing.is_none());
    let content = cp::content(doc(&h), ws, cable);
    for (name, to) in [("a", ends[0]), ("b", ends[1])] {
        let o = content.iter().find(|o| o.text(hd::NAME_KEY) == name);
        let end = hpa::end(o.unwrap(), EndSide::B);
        assert!(matches!(end, End::Pin { placement, .. } if placement == to));
    }
    // Assign wires to pins, for one connector after the other.
    let editor = s.harness_connections_editor.as_ref().unwrap();
    assert_eq!(
        (editor.host, editor.after.as_slice()),
        (Some(ends[0]), &ends[1..])
    );
}

#[test]
fn a_path_is_bent_and_its_dimension_edited_on_the_workdesk() {
    use seized_core::harness_workdesk as wd;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let variant = hpj::variants(doc(&h))[0].id;
    let desk = hpj::documents(doc(&h), variant, hpj::DocKind::Workdesk)[0].id;
    let s = &mut h.state_mut().state;
    s.open_harness_document(desk).unwrap();
    s.start_harness_path(hpa::PathKind::Bundle).unwrap();
    for p in [[0.0; 3], [50.0, 0.0, 0.0], [100.0, 0.0, 0.0]] {
        s.harness_path_point(p).unwrap();
    }
    let b = s.finish_harness_path(None).unwrap();
    look(&mut h, Viewpoint::Top);
    h.state_mut().state.selection3d = vec![b];
    let at = |h: &Checked| -> Vec<Vec3> {
        let doc = doc(h);
        hpa::points(doc, doc.get(b).unwrap())
            .iter()
            .map(|p| p.at)
            .collect()
    };
    // The middle point, then its right neighbour; the mouse turns it to the next sector.
    h.state_mut().state.start_harness_bend().unwrap();
    h.run_steps(2);
    click(&mut h, v3(50.0, 0.0, 0.0));
    click(&mut h, v3(100.0, 0.0, 0.0));
    let s = &h.state().state;
    assert!(s.harness_bends(), "{:?} {:?}", s.harness_bend, message(&h));
    click(&mut h, v3(52.0, 40.0, 0.0));
    let p = at(&h);
    assert!((p[2] - v3(50.0, 50.0, 0.0)).length() < 1e-6, "{p:?}");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().state.harness_bend.is_none());
    // The first segment's dimension stands 12 mm above it: clicked, it takes a new length.
    click(&mut h, v3(15.0, 12.0, 0.0));
    let chosen = h.state().state.chosen_harness_dimension();
    assert_eq!(chosen.map(|d| d.0.segment), Some(0));
    h.run_steps(2);
    h.get_by_label("Flipped").click();
    h.run_steps(2);
    let o = doc(&h).get(b).unwrap();
    assert!(wd::dimensions(doc(&h), o)[0].flipped);
    click(&mut h, v3(15.0, -12.0, 0.0));
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    let o = doc(&h).get(b).unwrap();
    assert_eq!(wd::dimensions(doc(&h), o)[0].segment, 1);
}

/// HPRJ-047, HPRJ-048: a drawing by its lower-left corner and its width, an image by two
/// corners, both clicked; a typed width brings the height along.
#[test]
fn a_drawing_and_an_image_are_placed_by_clicks() {
    use seized_core::harness_background::{self as bg, Kind};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let png = tmp.path().join("photo.png");
    image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 10, 10, 255]))
        .save(&png)
        .unwrap();
    let dxf = tmp.path().join("board.dxf");
    std::fs::write(
        &dxf,
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n200\n21\n100\n0\nENDSEC\n0\nEOF\n",
    )
    .unwrap();
    look(&mut h, Viewpoint::Top);
    let placed = |h: &Checked| {
        let s = &h.state().state;
        let o = doc(h).get(s.selection3d[0]).unwrap();
        (o.text(bg::NAME_KEY).to_string(), bg::size(o))
    };
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5;
    let s = &mut h.state_mut().state;
    s.start_harness_background(Kind::Drawing, &dxf).unwrap();
    h.run_steps(2);
    click(&mut h, v3(-20.0, 10.0, 0.0));
    click(&mut h, v3(40.0, 30.0, 0.0));
    let (name, size) = placed(&h);
    assert!(
        name == "board" && near(size, (60.0, 30.0)),
        "{name} {size:?}"
    );
    let s = &mut h.state_mut().state;
    s.start_harness_background(Kind::Image, &png).unwrap();
    h.run_steps(2);
    click(&mut h, v3(-20.0, 0.0, 0.0));
    click(&mut h, v3(20.0, -30.0, 0.0));
    let (name, size) = placed(&h);
    assert!(
        name == "photo" && near(size, (40.0, 20.0)),
        "{name} {size:?}"
    );
    // Typed: the height follows the width, and Place needs no click.
    let s = &mut h.state_mut().state;
    s.start_harness_background(Kind::Image, &png).unwrap();
    h.run_steps(2);
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Width (mm)");
    field.click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Width (mm)")
        .type_text("90");
    h.run_steps(2);
    h.get_by_label("Place").click();
    h.run_steps(2);
    assert!(h.state().state.harness_background_placing.is_none());
    assert!(near(placed(&h).1, (90.0, 45.0)), "{:?}", placed(&h));
}
