//! A library part's 3D window worked with the mouse, through the application (T14.25; spec
//! HLIB-040 to HLIB-054).

use super::view3d_mouse::{click, click_with, point};
use super::*;
use seized_core::harness_library::ItemType;
use seized_core::harness_pins as pn;
use seized_core::harness_window3d as w3;
use seized_core::object::{Document, ObjectId};
use seized_geom::design::Aux;
use seized_geom::primitives::{Placement, Primitive};
use seized_geom::view3d::{Vec3, Viewpoint, v3};

use crate::harness_window3d_view_ui::Handles;
use crate::viewport3d::Mark3d;

/// A part's 3D window, seen from `from`, with a project open beside the library.
fn window(dir: &std::path::Path, t: ItemType, category: &str) -> (Checked, ObjectId) {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    s.create_harness_library(dir, "Lib", "").unwrap();
    let data = seized_core::harness_part::NewItem {
        number: "X-1".into(),
        category: category.into(),
        ..Default::default()
    };
    let part = s.create_harness_item(t, &data).unwrap();
    s.open_part_window3d(part).unwrap();
    h.run_steps(4);
    (h, part)
}

fn cube(h: &mut Checked, name: &str, at: Vec3) -> ObjectId {
    let p = Primitive::Cuboid {
        dx: 10.0,
        dy: 10.0,
        dz: 10.0,
    };
    let at = Placement {
        t: at,
        ..Placement::default()
    };
    h.state_mut()
        .state
        .add_window3d_primitive(&p, &at, name)
        .unwrap()
}

/// `width` mm of the scene around the origin on the screen, so that a click lands where the
/// test means whatever the part holds.
fn look(h: &mut Checked, from: Viewpoint) {
    let v = &mut h.state_mut().state.view3d;
    v.go_to(from.view(), false);
    v.zoom_to(v3(-40.0, -40.0, -40.0), v3(40.0, 40.0, 40.0));
    h.run_steps(3);
}

fn command(h: &mut Checked, label: &str) {
    h.get_all_by_role_and_label(Role::Button, label)
        .last()
        .unwrap_or_else(|| panic!("no {label}"))
        .click();
    h.run_steps(3);
}

fn doc(h: &Checked) -> &Document {
    h.state().state.library_doc().unwrap()
}

fn selection(h: &Checked) -> Vec<ObjectId> {
    h.state().state.window3d_selection()
}

fn at(h: &Checked, id: ObjectId) -> Vec3 {
    w3::world(doc(h), doc(h).get(id).unwrap()).t
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 0.6
}

fn key(h: &mut Checked, k: egui::Key) {
    h.key_press(k);
    h.run_steps(2);
}

#[test]
fn a_cylinder_is_drawn_with_previews_and_repeated_with_space() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, part) = window(tmp.path(), ItemType::Connector, "Connectors");
    look(&mut h, Viewpoint::SouthWest);
    // The window of a library part stays open beside a project that does not hold it.
    assert_eq!(h.state().state.view3d.layout_space, Some(part));
    command(&mut h, "Cylinder");
    click(&mut h, v3(0.0, 0.0, 0.0));
    point(&mut h, v3(10.0, 0.0, 0.0));
    let marks = h.state().state.view3d.overlay.clone();
    assert!(
        marks
            .iter()
            .any(|m| matches!(m, Mark3d::Text { text, .. } if text == "10.00")),
        "the radius is shown: {marks:?}"
    );
    click(&mut h, v3(10.0, 0.0, 0.0));
    click(&mut h, v3(0.0, 0.0, 15.0));
    let w = h.state().state.harness_w3d.as_ref().unwrap();
    assert_eq!(w.message, None);
    let id = selection(&h)[0];
    let Some(Primitive::Cylinder { r, h: height }) = w3::primitive(doc(&h).get(id).unwrap()) else {
        panic!("a cylinder")
    };
    assert!(
        (r - 10.0).abs() < 0.3 && (height - 15.0).abs() < 0.5,
        "{r} {height}"
    );
    key(&mut h, egui::Key::Space);
    let tool = &h.state().state.harness_w3d.as_ref().unwrap().tools.tool;
    assert!(matches!(
        tool,
        crate::harness_window3d_tools_ui::Tool::Solid { .. }
    ));
    key(&mut h, egui::Key::Escape);
    let tool = &h.state().state.harness_w3d.as_ref().unwrap().tools.tool;
    assert_eq!(*tool, crate::harness_window3d_tools_ui::Tool::Select);
}

#[test]
fn the_right_button_closes_a_base_and_the_end_angle_is_clicked() {
    // HLIB-049: a triangle revolved about an existing edge of a cube.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = window(tmp.path(), ItemType::Connector, "Connectors");
    look(&mut h, Viewpoint::Top);
    command(&mut h, "Revolution");
    for p in [v3(10.0, 0.0, 0.0), v3(20.0, 0.0, 0.0), v3(20.0, 10.0, 0.0)] {
        click(&mut h, p);
    }
    let p = point(&mut h, v3(5.0, 5.0, 0.0));
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run_steps(3);
    click(&mut h, v3(0.0, 0.0, 0.0));
    click(&mut h, v3(0.0, 10.0, 0.0));
    look(&mut h, Viewpoint::Front);
    // The base's far point turned a quarter about Y lies on the Z axis.
    click(&mut h, v3(0.0, 0.0, -20.0));
    let w = h.state().state.harness_w3d.as_ref().unwrap();
    assert_eq!(w.message, None);
    let id = selection(&h)[0];
    let Some(Primitive::Revolution { angle, .. }) = w3::primitive(doc(&h).get(id).unwrap()) else {
        panic!("a revolution")
    };
    assert!((angle - 90.0).abs() < 2.0, "{angle}");
}

#[test]
fn handles_move_and_turn_and_a_frame_selects() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = window(tmp.path(), ItemType::Connector, "Connectors");
    let a = cube(&mut h, "A", v3(0.0, 0.0, 0.0));
    let b = cube(&mut h, "B", v3(25.0, 0.0, 0.0));
    look(&mut h, Viewpoint::Top);
    let on = |h: &Checked, p| h.state().state.view3d.on_screen(p);
    let (from, to) = (on(&h, v3(-8.0, 12.0, 0.0)), on(&h, v3(38.0, -12.0, 0.0)));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    let mut both = selection(&h);
    both.sort();
    assert_eq!(both, [a, b]);
    // HLIB-041: an arrow moves along its axis only.
    click(&mut h, v3(2.0, 2.0, 5.0));
    assert_eq!(selection(&h), [a]);
    let v = &mut h.state_mut().state;
    v.harness_w3d.as_mut().unwrap().view.handles = Some(Handles::Move);
    h.run_steps(2);
    let scale = h.state().state.view3d.camera.scale;
    let grip = 60.0 * scale;
    let (from, to) = (
        on(&h, v3(0.0, grip, 0.0)),
        on(&h, v3(7.0, grip + 12.0, 0.0)),
    );
    let before = at(&h, a);
    drag(&mut h, from, to, egui::Modifiers::NONE);
    let after = at(&h, a);
    assert!(near(after, before + v3(0.0, 12.0, 0.0)), "{after:?}");
    // A ring turns; with Ctrl in steps of 15 degrees.
    let v = &mut h.state_mut().state;
    v.harness_w3d.as_mut().unwrap().view.handles = Some(Handles::Rotate);
    h.run_steps(2);
    let r = 90.0 * scale;
    let c = at(&h, a);
    let turned = |deg: f64| {
        let t = f64::to_radians(deg);
        c + v3(t.cos() * r, t.sin() * r, 0.0)
    };
    let (from, to) = (on(&h, turned(20.0)), on(&h, turned(63.0)));
    drag(&mut h, from, to, egui::Modifiers::COMMAND);
    let q = w3::world(doc(&h), doc(&h).get(a).unwrap()).q;
    let x = q.rotate(v3(1.0, 0.0, 0.0));
    let deg = x.y.atan2(x.x).to_degrees();
    assert!((deg - 45.0).abs() < 1e-6, "{deg}");
    // Esc puts the handles away, Delete the object.
    point(&mut h, v3(-20.0, -20.0, 0.0));
    key(&mut h, egui::Key::Escape);
    assert!(
        h.state()
            .state
            .harness_w3d
            .as_ref()
            .unwrap()
            .view
            .handles
            .is_none()
    );
    key(&mut h, egui::Key::Delete);
    let w = h.state().state.harness_w3d.as_ref().unwrap();
    assert_eq!(w.message, None, "{:?} {:?}", w.selection, w.tools.tool);
    assert!(doc(&h).get(a).is_none() && doc(&h).get(b).is_some());
}

#[test]
fn the_object_under_the_mouse_is_highlighted_and_shift_click_aims_the_camera() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = window(tmp.path(), ItemType::Connector, "Connectors");
    let a = cube(&mut h, "Body", v3(10.0, 0.0, 0.0));
    look(&mut h, Viewpoint::Top);
    point(&mut h, v3(12.0, 2.0, 0.0));
    let tip = |h: &Checked| {
        h.state()
            .state
            .view3d
            .overlay
            .iter()
            .any(|m| matches!(m, Mark3d::Text { text, .. } if text.starts_with("Body")))
    };
    assert!(tip(&h));
    // Its Highlightable property excludes it.
    let off = seized_core::command::Change::set(
        a,
        w3::HIGHLIGHTABLE_KEY,
        seized_core::value::Value::Bool(false),
    );
    h.state_mut()
        .state
        .window3d_commit("Flag", vec![off])
        .unwrap();
    point(&mut h, v3(13.0, 3.0, 0.0));
    assert!(!tip(&h));
    h.state_mut()
        .state
        .harness_w3d
        .as_mut()
        .unwrap()
        .selection
        .clear();
    let centre = {
        let m = w3::meshes(
            doc(&h),
            h.state().state.view3d.layout_space.unwrap(),
            [1.0; 4],
        );
        let (lo, hi) = m[0].1.bounds().unwrap();
        (lo + hi) * 0.5
    };
    click_with(&mut h, v3(12.0, 2.0, 0.0), egui::Modifiers::SHIFT);
    assert!((h.state().state.view3d.camera.target - centre).length() < 1e-6);
    assert!(selection(&h).is_empty(), "aiming selects nothing");
}

#[test]
fn a_box_is_aligned_to_a_reference_plane() {
    // HLIB-044 AC: 5 mm parallel to a plane.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = window(tmp.path(), ItemType::Connector, "Connectors");
    let a = cube(&mut h, "Box", v3(12.0, 12.0, 20.0));
    look(&mut h, Viewpoint::Top);
    let t = &mut h.state_mut().state.harness_w3d.as_mut().unwrap().tools;
    t.offset = "5".into();
    command(&mut h, "Surfaces");
    click(&mut h, v3(14.0, 14.0, 30.0));
    click(&mut h, v3(-15.0, -15.0, 0.0));
    assert_eq!(h.state().state.harness_w3d.as_ref().unwrap().message, None);
    let part = h.state().state.view3d.layout_space.unwrap();
    let m = w3::meshes(doc(&h), part, [1.0; 4]);
    let (lo, hi) = m.iter().find(|m| m.0 == a).unwrap().1.bounds().unwrap();
    assert!(
        (lo.z - 5.0).abs() < 1e-6 || (hi.z + 5.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
}

#[test]
fn an_annotation_is_anchored_to_a_corner_and_a_measured_chain_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, part) = window(tmp.path(), ItemType::Connector, "Connectors");
    let a = cube(&mut h, "Box", v3(0.0, 0.0, 0.0));
    look(&mut h, Viewpoint::Top);
    let corner = {
        let m = w3::meshes(doc(&h), part, [1.0; 4]);
        m[0].1.bounds().unwrap().1
    };
    let t = &mut h.state_mut().state.harness_w3d.as_mut().unwrap().tools;
    t.note = "Key here".into();
    t.anchored = true;
    h.run_steps(2);
    command(&mut h, "Annotation");
    click(&mut h, corner);
    click(&mut h, v3(25.0, 25.0, 0.0));
    let note = selection(&h)[0];
    let o = doc(&h).get(note).unwrap();
    assert!(matches!(w3::aux(o), Some(Aux::Annotation { .. })));
    let to = w3::anchor(doc(&h), o).unwrap();
    assert!((v3(to.x, to.y, 0.0) - v3(corner.x, corner.y, 0.0)).length() < 1e-6);
    h.run_steps(2);
    let overlay = &h.state().state.view3d.overlay;
    assert!(
        overlay
            .iter()
            .any(|m| matches!(m, Mark3d::Note { text, .. } if text == "Key here"))
    );
    // HLIB-045 AC: three links and their total.
    h.get_by_label("Measure").click();
    h.run_steps(2);
    for p in [
        v3(-20.0, -20.0, 0.0),
        v3(-10.0, -20.0, 0.0),
        v3(-10.0, -10.0, 0.0),
        v3(-20.0, -10.0, 0.0),
    ] {
        click(&mut h, p);
    }
    let crate::harness_window3d_tools_ui::Tool::Measure { pts, .. } = h
        .state()
        .state
        .harness_w3d
        .as_ref()
        .unwrap()
        .tools
        .tool
        .clone()
    else {
        panic!("measuring")
    };
    assert_eq!(pts.len(), 4);
    assert!((seized_geom::primitives::chain(&pts).1 - 30.0).abs() < 1.0);
    key(&mut h, egui::Key::Delete);
    assert!(
        doc(&h).get(a).is_some(),
        "Delete takes the measurement only"
    );
}

#[test]
fn an_item_is_chosen_in_the_component_navigator_and_placed_by_a_click() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, part) = window(tmp.path(), ItemType::Assembly, "Assemblies");
    let s = &mut h.state_mut().state;
    let data = seized_core::harness_part::NewItem {
        number: "PLUG-7".into(),
        category: "Connectors".into(),
        ..Default::default()
    };
    s.create_harness_item(ItemType::Connector, &data).unwrap();
    look(&mut h, Viewpoint::Top);
    h.get_by_label("Pins, handles and items").click();
    h.run_steps(10);
    command(&mut h, "Place connectable object");
    let row = h.get_by_label("PLUG-7").rect().center();
    double_click_at(&mut h, row);
    h.run_steps(3);
    click(&mut h, v3(15.0, 5.0, 0.0));
    let held = seized_core::harness_part_logic::contents(doc(&h), part);
    assert_eq!(
        held.len(),
        1,
        "{:?}",
        h.state().state.harness_w3d.as_ref().unwrap().message
    );
    assert!(near(at(&h, held[0].0), v3(15.0, 5.0, 0.0)));
    assert!(pn::pins(doc(&h), part).is_empty());
}

#[test]
fn alt_click_lists_what_lies_there_with_its_group_and_shows_or_hides_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = window(tmp.path(), ItemType::Connector, "Connectors");
    let a = cube(&mut h, "Body", v3(0.0, 0.0, 0.0));
    let b = cube(&mut h, "Latch", v3(25.0, 0.0, 0.0));
    let s = &mut h.state_mut().state;
    s.harness_w3d.as_mut().unwrap().selection = vec![a, b];
    s.group_window3d().unwrap();
    look(&mut h, Viewpoint::Top);
    click_with(&mut h, v3(2.0, 2.0, 5.0), egui::Modifiers::ALT);
    // The member beside it is listed too and hidden there.
    h.get_by_label("Visible Latch 2").click();
    h.run_steps(3);
    assert!(!w3::visible(doc(&h).get(b).unwrap()));
    assert!(w3::visible(doc(&h).get(a).unwrap()));
    h.get_by_label("Show all").click();
    h.run_steps(3);
    assert!(w3::visible(doc(&h).get(b).unwrap()));
    h.get_by_label("Close list").click();
    h.run_steps(3);
    assert!(h.query_by_label("Show all").is_none());
}

#[test]
fn a_part_is_built_without_a_project_and_the_library_window_comes_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_harness_library(tmp.path(), "Lib", "").unwrap();
    let data = seized_core::harness_part::NewItem {
        number: "X-1".into(),
        category: "Connectors".into(),
        ..Default::default()
    };
    let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
    let mut w = crate::harness_library_ui::LibraryWindow::default();
    w.open.push(part);
    w.part = Some(part);
    s.harness_window = Some(w);
    h.run_steps(3);
    h.get_by_label("3D window").click();
    h.run_steps(4);
    assert!(
        h.query_by_label("Quick search").is_none() && h.query_by_label("Library view").is_none()
    );
    look(&mut h, Viewpoint::SouthWest);
    command(&mut h, "Sphere");
    click(&mut h, v3(0.0, 0.0, 0.0));
    click(&mut h, v3(8.0, 0.0, 0.0));
    assert_eq!(w3::objects(doc(&h), part).len(), 1);
    command(&mut h, "Close");
    h.get_by_label("Library view");
    assert_eq!(h.state().state.open_window3d_part(), None);
}
