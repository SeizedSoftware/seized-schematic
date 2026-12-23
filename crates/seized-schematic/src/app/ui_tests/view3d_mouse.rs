//! Working in the 3D view with the mouse (T14.8, ADR-0235, ADR-0236), through the running
//! application's frame loop: the menus above the view and clicks on what the scene shows.

use super::*;
use seized_core::arrange3d::{self as ar, PlacingMode};
use seized_core::mechanics3d::{self as m3, EnclosureType, LengthKind};
use seized_core::object::ObjectId;
use seized_core::placement3d as p3;
use seized_core::value::Value;
use seized_core::view3d_settings as vs;
use seized_geom::view3d::{Vec3, Viewpoint, v3};

use crate::tools3d_ui::Command;

/// Starts command `label` of menu `menu` above the view.
pub(super) fn command(h: &mut Checked, menu: &str, label: &str) {
    h.get_all_by_role_and_label(Role::Button, menu)
        .last()
        .unwrap()
        .click();
    h.run_steps(4);
    // With its shortcut in the name when it has one.
    let with_key = format!("{label} ");
    h.get_all_by(|n| {
        n.role() == Role::Button
            && n.label()
                .is_some_and(|l| l == label || l.starts_with(&with_key))
    })
    .last()
    .unwrap()
    .click();
    h.run_steps(4);
}

/// The view from `from` with the whole scene in it.
pub(super) fn look(h: &mut Checked, from: Viewpoint) {
    let v = &mut h.state_mut().state.view3d;
    v.go_to(from.view(), false);
    v.fit_all();
    h.run_steps(3);
}

pub(super) fn snap_to_grid(h: &mut Checked, step: f64) {
    let s = &mut h.state_mut().state;
    s.set_setting(vs::GRID_SNAP_SETTING, Value::Bool(true))
        .unwrap();
    s.set_setting(vs::GRID_SIZE_SETTING, Value::Dec(step))
        .unwrap();
    h.run_steps(2);
}

/// Types `value` over option `label` of the running command.
pub(super) fn option(h: &mut Checked, label: &str, value: f64) {
    h.get_by_role_and_label(Role::SpinButton, label).click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.input_mut()
        .events
        .push(egui::Event::Text(value.to_string()));
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
}

fn button(h: &mut Checked, at: egui::Pos2, pressed: bool, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    });
    h.step();
}

fn point(h: &mut Checked, p: Vec3) -> egui::Pos2 {
    let at = h.state().state.view3d.on_screen(p);
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(2);
    at
}

/// Clicks where the view shows scene point `p`, holding `modifiers`.
fn click_with(h: &mut Checked, p: Vec3, modifiers: egui::Modifiers) {
    h.input_mut()
        .events
        .push(egui::Event::ModifiersChanged(modifiers));
    let at = point(h, p);
    button(h, at, true, modifiers);
    button(h, at, false, modifiers);
    h.input_mut()
        .events
        .push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    // Apart from the next one: no double-click.
    h.run_steps(30);
}

pub(super) fn click(h: &mut Checked, p: Vec3) {
    click_with(h, p, egui::Modifiers::NONE);
}

/// Clicks at `(x, y)` of mounting surface `surface`.
pub(super) fn click_on(h: &mut Checked, surface: ObjectId, at: (f64, f64)) {
    let p = on(h, surface, at);
    click(h, p);
}

fn on(h: &Checked, surface: ObjectId, (x, y): (f64, f64)) -> Vec3 {
    let doc = doc(h);
    seized_core::logic3d::world(doc, doc.get(surface).unwrap()).apply(v3(x, y, 0.0))
}

fn doc(h: &Checked) -> &seized_core::object::Document {
    &h.state().state.session().unwrap().doc
}

/// The first mounting surface of the open layout space on an item called `item`.
pub(super) fn surface(h: &Checked, item: &str) -> ObjectId {
    let space = h.state().state.view3d.layout_space.unwrap();
    crate::devices3d_ui::surfaces(doc(h), space)
        .into_iter()
        .find(|(_, l)| l.contains(item))
        .unwrap_or_else(|| {
            let all = crate::devices3d_ui::surfaces(doc(h), space);
            panic!("{item}: {all:?} {}", h.state().state.status)
        })
        .0
}

fn count(h: &Checked) -> usize {
    p3::items_in(doc(h), h.state().state.view3d.layout_space.unwrap()).len()
}

/// Where item `id` stands on its surface.
fn place_of(h: &Checked, id: ObjectId) -> (f64, f64) {
    let doc = doc(h);
    let o = doc.get(id).unwrap();
    let t = p3::placement(ar::carrier(doc, o).unwrap())
        .inverse()
        .then_inner(&p3::placement(o));
    let r = |v: f64| (v * 1e3).round() / 1e3;
    (r(t.translation.x), r(t.translation.y))
}

/// A project with a layout space holding a mounting panel of 600 × 800 mm lying on the
/// ground, seen from above; the panel's surface.
fn with_panel(dir: &std::path::Path) -> (Checked, ObjectId) {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    let space = s.new_layout_space().unwrap();
    s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
    h.run_steps(4);
    snap_to_grid(&mut h, 10.0);
    look(&mut h, Viewpoint::Top);
    let surface = surface(&h, "MP1");
    (h, surface)
}

fn rail(h: &mut Checked, surface: ObjectId, y: f64, (from, to): (f64, f64)) -> ObjectId {
    let s = &mut h.state_mut().state;
    let id = s
        .place_length_item(
            surface,
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((from, y), (to, y)),
        )
        .unwrap();
    h.run_steps(2);
    id
}

#[test]
fn a_rail_is_placed_moved_copied_and_deleted_with_the_mouse() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    // P3D-016: two clicks; the second point is kept level.
    command(&mut h, "Place", "Mounting rail");
    click_on(&mut h, panel, (100.0, 200.0));
    click_on(&mut h, panel, (400.0, 230.0));
    assert_eq!(count(&h), 2, "{}", h.state().state.status);
    let space = h.state().state.view3d.layout_space.unwrap();
    let rail = p3::items_in(doc(&h), space)[1].id;
    assert_eq!(m3::length_of(doc(&h).get(rail).unwrap()), 300.0);
    assert_eq!(place_of(&h, rail), (100.0, 182.5));
    // It goes on until Esc, then a click selects and one on nothing clears.
    assert!(h.state().state.tools3d.running.is_some());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().state.tools3d.running, None);
    click_on(&mut h, panel, (250.0, 200.0));
    assert_eq!(h.state().state.selection3d, [rail]);
    click(&mut h, v3(-80.0, 400.0, 0.0));
    assert!(h.state().state.selection3d.is_empty());

    // P3D-022: dragging the selected rail moves it, with Ctrl it is copied.
    click_on(&mut h, panel, (250.0, 200.0));
    let v = |h: &Checked, at| h.state().state.view3d.on_screen(on(h, panel, at));
    let (a, b) = (v(&h, (250.0, 200.0)), v(&h, (250.0, 500.0)));
    drag(&mut h, a, b, egui::Modifiers::NONE);
    let moved = place_of(&h, rail);
    assert!(
        (moved.1 - 482.5).abs() < 6.0 && (moved.0 - 100.0).abs() < 6.0,
        "{moved:?} {}",
        h.state().state.status
    );
    let (a, b) = (v(&h, (250.0, 500.0)), v(&h, (250.0, 300.0)));
    drag(&mut h, a, b, egui::Modifiers::COMMAND);
    assert_eq!(count(&h), 3, "{}", h.state().state.status);
    assert_eq!(place_of(&h, rail), moved, "the copied one stays");

    // P3D-004: Delete over the view.
    point(&mut h, v3(300.0, 700.0, 3.0));
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    assert_eq!(count(&h), 2);
}

#[test]
fn a_frame_selects_inside_to_the_right_and_touched_to_the_left() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let a = rail(&mut h, panel, 200.0, (100.0, 300.0));
    let b = rail(&mut h, panel, 400.0, (100.0, 500.0));
    let v = |h: &Checked, at| h.state().state.view3d.on_screen(on(h, panel, at));
    let (from, to) = (v(&h, (50.0, 500.0)), v(&h, (350.0, 100.0)));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(h.state().state.selection3d, [a]);
    drag(&mut h, to, from, egui::Modifiers::NONE);
    let chosen = &h.state().state.selection3d;
    assert!(chosen.contains(&a) && chosen.contains(&b), "touched");
}

#[test]
fn a_duct_ends_where_its_length_is_changed_to_or_typed() {
    // P3D-024: the end nearer the click moves; a typed value is the change.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let r = rail(&mut h, panel, 200.0, (100.0, 300.0));
    command(&mut h, "Edit", "Change length");
    click_on(&mut h, panel, (120.0, 200.0));
    h.state_mut().state.tool3d_type("50").unwrap();
    h.run_steps(2);
    let length = |h: &Checked| m3::length_of(doc(h).get(r).unwrap());
    assert_eq!((length(&h), place_of(&h, r).0), (250.0, 50.0));
    command(&mut h, "Edit", "Change length");
    click_on(&mut h, panel, (280.0, 200.0));
    // The free point is a point of the panel, not of the grid.
    click_on(&mut h, panel, (450.0, 200.0));
    assert!(
        (length(&h) - 400.0).abs() < 2.0,
        "{} {}",
        length(&h),
        h.state().state.status
    );
    assert_eq!(place_of(&h, r).0, 50.0, "the start stays");
}

#[test]
fn rails_are_spaced_aligned_and_turned_from_the_menus() {
    // P3D-036, P3D-025.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let rails = [
        rail(&mut h, panel, 100.0, (100.0, 300.0)),
        rail(&mut h, panel, 150.0, (120.0, 320.0)),
        rail(&mut h, panel, 500.0, (140.0, 340.0)),
    ];
    for (k, y) in [100.0, 150.0, 500.0].into_iter().enumerate() {
        let p = on(&h, panel, (200.0, y));
        let m = if k == 0 {
            egui::Modifiers::NONE
        } else {
            egui::Modifiers::COMMAND
        };
        click_with(&mut h, p, m);
    }
    assert_eq!(h.state().state.selection3d.len(), 3, "Ctrl adds");
    command(&mut h, "Align", "Space evenly upwards");
    command(&mut h, "Align", "Align vertically");
    let places: Vec<(f64, f64)> = rails.iter().map(|r| place_of(&h, *r)).collect();
    assert_eq!(places, [(120.0, 82.5), (120.0, 282.5), (120.0, 482.5)]);
    h.state_mut().state.selection3d = vec![rails[1]];
    command(&mut h, "Edit", "Rotate by 90°");
    let o = doc(&h).get(rails[1]).unwrap();
    let x = p3::world(doc(&h), o).apply_direction(v3(1.0, 0.0, 0.0));
    assert!((x.y - 1.0).abs() < 1e-9, "upright: {x:?}");
}

#[test]
fn one_surface_is_activated_and_another_defined_on_a_face() {
    // P3D-012: Activate directly shows the surface's item alone; P3D-027: Mounting surface.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    let space = s.new_layout_space().unwrap();
    s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
        .unwrap();
    h.run_steps(4);
    look(&mut h, Viewpoint::Front);
    assert_eq!(h.state().state.view3d.picker.bodies.len(), 3);
    let panel = surface(&h, "MP1");
    // The door is looked through: it has no mounting surface.
    command(&mut h, "Tools", "Activate directly");
    click_on(&mut h, panel, (300.0, 300.0));
    assert_eq!(h.state().state.view3d.active_surface, Some(panel));
    assert_eq!(h.state().state.view3d.picker.bodies.len(), 1);
    h.get_by_label("Show all").click();
    h.run_steps(3);
    assert_eq!(h.state().state.view3d.picker.bodies.len(), 3);
    command(&mut h, "Mounting aids", "Mounting surface");
    click_on(&mut h, panel, (300.0, 300.0));
    let door = surface(&h, "Door");
    let (w, high) = ar::size_of(doc(&h).get(door).unwrap());
    assert_eq!((w.round(), high.round()), (800.0, 1000.0));
    // Moving the door moves the enclosure it belongs to, over the ground.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    look(&mut h, Viewpoint::Top);
    let door = doc(&h).get(door).unwrap().parent.unwrap();
    h.state_mut().state.selection3d = vec![door];
    h.run_steps(1);
    let before = p3::world(doc(&h), doc(&h).get(door).unwrap()).translation;
    command(&mut h, "Edit", "Move");
    click(&mut h, v3(400.0, 100.0, 1000.0));
    click(&mut h, v3(700.0, 100.0, 1000.0));
    let after = p3::world(doc(&h), doc(&h).get(door).unwrap()).translation;
    let by = after - before;
    assert!(
        (by.x - 300.0).abs() < 8.0 && by.z.abs() < 1e-9,
        "{by:?} {}",
        h.state().state.status
    );
}

#[test]
fn distances_are_measured_and_typed_values_count_from_the_last_point() {
    // P3D-040, P3D-039, GED-013.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    command(&mut h, "Tools", "Measure");
    // Corners are snapped to.
    click(&mut h, v3(3.0, 2.0, 3.0));
    click(&mut h, v3(597.0, 1.0, 3.0));
    assert!(
        h.state().state.status.contains("600.0 mm"),
        "{}",
        h.state().state.status
    );
    // A duct from a typed point, 200 long towards the mouse.
    command(&mut h, "Place", "Wire duct");
    let p = on(&h, panel, (300.0, 300.0));
    point(&mut h, p);
    h.state_mut().state.tool3d_type("50 100").unwrap();
    point(&mut h, p);
    h.state_mut().state.tool3d_type("200<90").unwrap();
    h.run_steps(2);
    let space = h.state().state.view3d.layout_space.unwrap();
    let items = p3::items_in(doc(&h), space);
    assert_eq!(items.len(), 2, "{}", h.state().state.status);
}

#[test]
fn placing_that_would_collide_is_refused_and_stays_in_hand() {
    // P3D-037 with the mouse: the command goes on after a refusal.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    rail(&mut h, panel, 200.0, (100.0, 500.0));
    command(&mut h, "Place", "Wire duct");
    click_on(&mut h, panel, (300.0, 100.0));
    click_on(&mut h, panel, (300.0, 400.0));
    assert_eq!(count(&h), 2, "refused");
    let r = h.state().state.tools3d.running.clone().unwrap();
    assert_eq!(r.command, Command::Length(LengthKind::WireDuct));
    assert_eq!(r.picks.len(), 1, "the start point is kept");
    click_on(&mut h, panel, (550.0, 100.0));
    assert_eq!(count(&h), 3, "{}", h.state().state.status);
    assert_eq!(
        h.state().state.tools3d.arrangement.mode,
        PlacingMode::LeftToRight
    );
}
