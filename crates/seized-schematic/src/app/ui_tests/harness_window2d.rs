//! A library part's 2D window worked with the mouse, through the application (T14.25; spec
//! HLIB-045, HLIB-057 to HLIB-064).

use super::view3d_mouse::button;
use super::*;
use seized_core::graphics;
use seized_core::harness_library::ItemType;
use seized_core::harness_window2d as w2;
use seized_core::object::{Document, ObjectId};
use seized_geom::{Point, Rect, Shape, pt};

use crate::harness_window2d_ui::{Command, Node, Window2d};

/// A part's 2D window with nothing held by a grid, beside an open project.
fn window(dir: &std::path::Path) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    s.create_harness_library(dir, "Lib", "").unwrap();
    let data = seized_core::harness_part::NewItem {
        number: "X-1".into(),
        category: "Connectors".into(),
        ..Default::default()
    };
    let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
    s.open_part_window2d(part).unwrap();
    h.run_steps(4);
    h
}

fn w(h: &Checked) -> &Window2d {
    h.state().state.harness_w2d.as_ref().unwrap()
}

fn doc(h: &Checked) -> &Document {
    h.state().state.library_doc().unwrap()
}

fn screen(h: &Checked, p: Point) -> egui::Pos2 {
    w(h).view.screen_of(egui::pos2(p.x as f32, p.y as f32))
}

fn hover(h: &mut Checked, p: Point) -> egui::Pos2 {
    let at = screen(h, p);
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(2);
    at
}

pub(super) fn click(h: &mut Checked, p: Point) {
    let at = hover(h, p);
    button(h, at, true, egui::Modifiers::NONE);
    button(h, at, false, egui::Modifiers::NONE);
    // Apart from the next one: no double-click.
    h.run_steps(30);
}

fn drag(h: &mut Checked, from: Point, to: Point) {
    let at = hover(h, from);
    button(h, at, true, egui::Modifiers::NONE);
    hover(h, (from + to) * 0.5);
    let at = hover(h, to);
    button(h, at, false, egui::Modifiers::NONE);
    h.run_steps(3);
}

fn press(h: &mut Checked, label: &str) {
    h.get_all_by_role_and_label(Role::Button, label)
        .last()
        .unwrap_or_else(|| panic!("no {label}"))
        .click();
    h.run_steps(3);
}

fn key(h: &mut Checked, k: egui::Key) {
    h.key_press(k);
    h.run_steps(3);
}

fn add(h: &mut Checked, s: Shape) -> ObjectId {
    let id = h.state_mut().state.draw_window2d(vec![s]).unwrap()[0];
    h.state_mut().state.harness_w2d.as_mut().unwrap().selection = Vec::new();
    h.run_steps(2);
    id
}

fn bounds(h: &Checked, id: ObjectId) -> Rect {
    graphics::shape_of(doc(h).get(id).unwrap())
        .unwrap()
        .bounds()
}

fn near(a: Point, b: Point) -> bool {
    a.distance(b) < 0.6
}

fn selected(h: &Checked) -> Vec<ObjectId> {
    w(h).objects()
}

fn message(h: &Checked) -> Option<&str> {
    w(h).message.as_deref()
}

#[test]
fn a_rectangle_is_drawn_dragged_reshaped_turned_and_undone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = window(tmp.path());
    press(&mut h, "Rectangle");
    for p in [pt(50.0, 50.0), pt(90.0, 50.0), pt(90.0, 80.0)] {
        click(&mut h, p);
    }
    assert_eq!(message(&h), None);
    // The new object is selected and Space draws the next one.
    let id = selected(&h)[0];
    let b = bounds(&h, id);
    assert!(
        near(b.min, pt(50.0, 50.0)) && near(b.max, pt(90.0, 80.0)),
        "{b:?}"
    );
    key(&mut h, egui::Key::Space);
    assert!(matches!(w(&h).command, Command::Pick(..)));
    key(&mut h, egui::Key::Escape);
    assert_eq!(w(&h).command, Command::Pointer);
    // Its line moves it.
    drag(&mut h, pt(70.0, 50.0), pt(80.0, 60.0));
    assert!(
        near(bounds(&h, id).min, pt(60.0, 60.0)),
        "{:?}",
        bounds(&h, id)
    );
    // Its corner reshapes it.
    drag(&mut h, pt(100.0, 90.0), pt(120.0, 100.0));
    let b = bounds(&h, id);
    assert!(
        near(b.min, pt(60.0, 60.0)) && near(b.max, pt(120.0, 100.0)),
        "{b:?}"
    );
    // The typed angle turns it about its middle, and shows in the properties.
    key(&mut h, egui::Key::R);
    press(&mut h, "Counter-clockwise");
    let b = bounds(&h, id);
    assert!(
        near(b.min, pt(70.0, 50.0)) && near(b.max, pt(110.0, 110.0)),
        "{b:?}"
    );
    let turned = w2::rotation_and_scale(doc(&h).get(id).unwrap()).0;
    assert!((turned - 90.0).abs() < 1e-6);
    // HLIB-004: Undo is the library's while its window is open.
    h.state_mut().run("edit.undo", &mut ActionContext::new());
    h.run_steps(2);
    assert!(near(bounds(&h, id).max, pt(120.0, 100.0)));
    // The ring turns it as far as it is dragged.
    let reach = 60.0 / f64::from(w(&h).view.zoom);
    let c = pt(90.0, 80.0);
    drag(&mut h, c + pt(reach, 0.0), c + pt(0.0, reach));
    let turned = w2::rotation_and_scale(doc(&h).get(id).unwrap()).0;
    assert!((turned - 90.0).abs() < 2.0, "{turned}");
}

#[test]
fn a_frame_the_tree_and_the_keys_select_move_and_group() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = window(tmp.path());
    let circle = |x: f64| Shape::Circle {
        center: pt(x, 100.0),
        radius: 5.0,
    };
    let (a, b) = (add(&mut h, circle(60.0)), add(&mut h, circle(80.0)));
    drag(&mut h, pt(50.0, 120.0), pt(90.0, 90.0));
    assert_eq!(selected(&h), [a, b]);
    // To the left it takes what it touches, to the right what is inside.
    drag(&mut h, pt(70.0, 98.0), pt(90.0, 102.0));
    assert_eq!(selected(&h), []);
    drag(&mut h, pt(90.0, 98.0), pt(70.0, 102.0));
    assert_eq!(selected(&h), [b]);
    // The arrows move by a millimetre without a grid.
    key(&mut h, egui::Key::ArrowUp);
    assert!((bounds(&h, b).min.y - 96.0).abs() < 1e-9);
    // HLIB-058: at least two objects make a group, which the tree shows with its members.
    drag(&mut h, pt(50.0, 120.0), pt(90.0, 90.0));
    press(&mut h, "Group");
    let g = selected(&h)[0];
    assert!(seized_core::groups::is_group(doc(&h).get(g).unwrap()));
    // HLIB-057: a member is reached in the tree, where the keys fold the group.
    h.get_all_by_label("Circle").next().unwrap().click();
    h.run_steps(2);
    assert_eq!(selected(&h).len(), 1);
    assert!([a, b].contains(&selected(&h)[0]));
}

#[test]
fn points_are_typed_as_lengths_and_angles_and_distances_measured() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = window(tmp.path());
    press(&mut h, "Line");
    let typed = |h: &mut Checked, name: &str, t: &str| {
        let f = h.get_by_role_and_label(Role::TextInput, name);
        f.focus();
        h.run_steps(1);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role_and_label(Role::TextInput, name).type_text(t);
        h.run_steps(2);
    };
    typed(&mut h, "X", "10");
    typed(&mut h, "Y", "20,5");
    press(&mut h, "OK");
    h.get_by_label("Length and angle").click();
    h.run_steps(2);
    typed(&mut h, "Length", "30");
    typed(&mut h, "Angle", "90");
    press(&mut h, "OK");
    assert_eq!(message(&h), None);
    let id = selected(&h)[0];
    let Some(Shape::Line { a, b }) = graphics::shape_of(doc(&h).get(id).unwrap()) else {
        panic!("a line")
    };
    assert!(a.distance(pt(10.0, 20.5)) < 1e-9 && b.distance(pt(10.0, 50.5)) < 1e-9);
    // HLIB-045: three links and their total.
    press(&mut h, "Continued");
    for p in [
        pt(50.0, 50.0),
        pt(80.0, 50.0),
        pt(80.0, 90.0),
        pt(90.0, 90.0),
    ] {
        click(&mut h, p);
    }
    let Command::Measure { points, .. } = &w(&h).command else {
        panic!("it measures")
    };
    let total: f64 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
    assert!(points.len() == 4 && (total - 80.0).abs() < 1.0, "{total}");
    key(&mut h, egui::Key::Delete);
    assert_eq!(w(&h).command, Command::Pointer);
    assert!(doc(&h).get(id).is_some(), "only the measurement goes");
}

#[test]
fn an_annotation_on_a_corner_follows_it_and_the_table_opens_its_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = window(tmp.path());
    let r = add(&mut h, Shape::rect(pt(40.0, 40.0), pt(80.0, 60.0)));
    h.state_mut().state.harness_w2d.as_mut().unwrap().selection = vec![Node::Grid];
    h.run_steps(2);
    h.get_by_label("Key points").click();
    h.run_steps(2);
    press(&mut h, "Annotation");
    click(&mut h, pt(80.5, 60.5));
    click(&mut h, pt(110.0, 80.0));
    assert_eq!(message(&h), None);
    let leader = |h: &Checked| {
        let window = w(h).window;
        graphics::elements(doc(h), window)
            .into_iter()
            .filter_map(graphics::shape_of)
            .find_map(|s| match s {
                Shape::Line { a, .. } => Some(*a),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(leader(&h), pt(80.0, 60.0));
    drag(&mut h, pt(60.0, 40.0), pt(60.0, 20.0));
    let corner = bounds(&h, r).max;
    assert!(corner.y < 45.0 && leader(&h).distance(corner) < 1e-9);
    // HLIB-062: the settings, two clicks, and a double-click to come back to them.
    press(&mut h, "Table…");
    assert!(h.query_by_label("Table settings").is_some());
    h.get_by_role_and_label(Role::TextInput, "1:1").focus();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "1:1")
        .type_text("Pin");
    h.run_steps(2);
    let typed = &w(&h).table.as_ref().unwrap().table.cells[0][0];
    assert_eq!(typed, "Pin");
    press(&mut h, "OK");
    click(&mut h, pt(150.0, 150.0));
    click(&mut h, pt(200.0, 120.0));
    let g = selected(&h)[0];
    let t = seized_core::harness_table::of(doc(&h), g).unwrap();
    assert_eq!(t.cells[0][0], "Pin");
    let at = hover(&mut h, pt(150.0, 135.0));
    double_click_at(&mut h, at);
    assert!(w(&h).table.is_some(), "the double-click opens the settings");
}

#[test]
fn a_symbol_is_derived_as_the_3d_preview_is_turned() {
    // HPRT-045 AC: with hidden lines and without; the preview is brought up to date by hand.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = window(tmp.path());
    let s = &mut h.state_mut().state;
    let data = seized_core::harness_part::NewItem {
        number: "P-1".into(),
        category: "Parts".into(),
        ..Default::default()
    };
    let part = s.create_harness_item(ItemType::Part, &data).unwrap();
    let body = seized_geom::primitives::Primitive::Cuboid {
        dx: 40.0,
        dy: 20.0,
        dz: 10.0,
    };
    let (_, cs) = seized_core::harness_window3d::add_primitive(
        part,
        &body,
        &seized_geom::primitives::Placement::default(),
        "Body",
    )
    .unwrap();
    s.library_commit("body", cs).unwrap();
    s.open_part_window2d(part).unwrap();
    h.run_steps(4);
    let mut derive = |hidden: bool| -> (Rect, usize) {
        press(&mut h, "Symbol derivation…");
        press(&mut h, "Front");
        if hidden {
            h.get_by_label("Hidden lines").click();
            h.run_steps(3);
        }
        assert!(h.query_by_label_contains("Update shows").is_some());
        press(&mut h, "Update");
        assert!(h.query_by_label_contains("Update shows").is_none());
        press(&mut h, "Derive");
        assert!(w(&h).derivation.is_none());
        let group = selected(&h);
        let ids = w2::resolve(doc(&h), &group);
        let area = ids.iter().map(|id| bounds(&h, *id)).reduce(Rect::union);
        (area.unwrap(), ids.len())
    };
    // From the front: its width and its height.
    let (seen, edges) = derive(false);
    assert!((seen.width() - 40.0).abs() < 0.1 && (seen.height() - 10.0).abs() < 0.1);
    let (_, all) = derive(true);
    assert!(all >= edges);
}

#[test]
fn a_colour_and_the_look_of_a_2d_pin_go_to_the_library() {
    use seized_core::harness_points2d as p2;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = window(tmp.path());
    let part = w(&h).part;
    let s = &mut h.state_mut().state;
    let (_, cs) =
        seized_core::harness_pins::add_pin(s.library_doc().unwrap(), part, "1", [0.0; 3], 1.0)
            .unwrap();
    s.library_commit("pin", vec![cs]).unwrap();
    let window = w(&h).window;
    let pin = p2::in_window(doc(&h), window)[0].id;
    h.state_mut().state.harness_w2d.as_mut().unwrap().selection = vec![Node::Object(pin)];
    h.run_steps(3);
    h.get_by_label("Visible").click();
    h.run_steps(3);
    let hidden = doc(&h).get(pin).unwrap().get(p2::VISIBLE_KEY).cloned();
    assert_eq!(hidden, Some(seized_core::value::Value::Bool(false)));
}
