//! Working in the 3D view with the mouse (T14.8, ADR-0235, ADR-0236), through the running
//! application's frame loop: the menus above the view and clicks on what the scene shows.

use super::*;
use seized_core::arrange3d::{self as ar, PlacingMode};
use seized_core::mechanics3d::{self as m3, EnclosureType, LengthKind};
use seized_core::object::ObjectId;
use seized_core::placement3d as p3;
use seized_core::value::Value;
use seized_core::view3d_settings as vs;
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, Viewpoint, v3};

use crate::tools3d_ui::Command;

/// Starts command `label` of menu `menu` above the view.
pub(super) fn command(h: &mut Checked, menu: &str, label: &str) {
    h.get_all_by_role_and_label(Role::Button, menu)
        .last()
        .unwrap()
        .click();
    h.run_steps(4);
    // With its shortcut in the name when it has one; other names can start the same.
    let with_key = format!("{label} ");
    let buttons = |fits: &dyn Fn(&str) -> bool| {
        h.query_all_by(|n| n.role() == Role::Button && n.label().is_some_and(|l| fits(&l)))
            .last()
            .map(|n| n.click())
    };
    // A button without a shortcut ends in the blank before it.
    buttons(&|l| l.trim_end() == label)
        .or_else(|| buttons(&|l| l.starts_with(&with_key)))
        .unwrap_or_else(|| panic!("no command {label}"));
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

pub(super) fn button(h: &mut Checked, at: egui::Pos2, pressed: bool, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    });
    h.step();
}

pub(super) fn point(h: &mut Checked, p: Vec3) -> egui::Pos2 {
    let at = h.state().state.view3d.on_screen(p);
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(2);
    at
}

/// Clicks where the view shows scene point `p`, holding `modifiers`.
pub(super) fn click_with(h: &mut Checked, p: Vec3, modifiers: egui::Modifiers) {
    let at = point(h, p);
    click_at(h, at, modifiers);
}

/// Clicks at `at` of the window.
pub(super) fn click_at(h: &mut Checked, at: egui::Pos2, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.step();
    h.input_mut()
        .events
        .push(egui::Event::ModifiersChanged(modifiers));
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

pub(super) fn on(h: &Checked, surface: ObjectId, (x, y): (f64, f64)) -> Vec3 {
    let doc = doc(h);
    seized_core::logic3d::world(doc, doc.get(surface).unwrap()).apply(v3(x, y, 0.0))
}

pub(super) fn doc(h: &Checked) -> &seized_core::object::Document {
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
pub(super) fn with_panel(dir: &std::path::Path) -> (Checked, ObjectId) {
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

/// Devices K1 and K2, 30 × 80 × 60, placed from `at` on `surface`, `distance` apart.
fn two_devices(h: &mut Checked, surface: ObjectId, at: (f64, f64), distance: f64) -> Vec<ObjectId> {
    let functions = devices(h, &["K1", "K2"]);
    let a = ar::Arrangement {
        distance,
        ..Default::default()
    };
    let s = &mut h.state_mut().state;
    let placed = s
        .place_devices_3d(surface, &functions, at, &a, |_| (30.0, 80.0, 60.0))
        .unwrap();
    h.run_steps(3);
    placed
}

/// New devices that are not placed yet.
fn devices(h: &mut Checked, tags: &[&str]) -> Vec<ObjectId> {
    use seized_core::{command::Change, function, identifier::Block, object::Object};
    let project = h.state_mut().state.project.as_mut().unwrap();
    let mut functions = Vec::new();
    for tag in tags.iter().copied() {
        let mut f = Object::new(function::CLASS);
        f.parent = Some(project.root);
        for (key, text) in [
            (Block::Device.key(), tag),
            (
                function::DEFINITION_KEY,
                seized_core::panel_layout::PLACEMENT,
            ),
        ] {
            f.props.insert_raw(key, 0, Value::Text(text.to_string()));
        }
        functions.push(f.id);
        project
            .session
            .commit_system("f", vec![Change::Insert(f)])
            .unwrap();
    }
    functions
}

#[test]
fn the_rest_of_a_row_of_devices_follows_another_distance_reference() {
    // P3D-013 acceptance.
    use seized_core::logic3d as lg;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let ids = devices(&mut h, &["K1", "K2", "K3", "K4"]);
    h.state_mut().state.place_generated_3d(&ids).unwrap();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    let left = |h: &Checked| -> Vec<f64> {
        let space = h.state().state.view3d.layout_space.unwrap();
        let to = lg::world(doc(h), doc(h).get(panel).unwrap()).inverse();
        let mut all: Vec<f64> = p3::items_in(doc(h), space)
            .into_iter()
            .filter(|o| Some(o.id) != doc(h).get(panel).unwrap().parent)
            .map(|o| to.apply(p3::world(doc(h), o).translation).x)
            .collect();
        all.sort_by(f64::total_cmp);
        all
    };
    option(&mut h, "Distance", 10.0);
    option(&mut h, "Quantity", 2.0);
    click_on(&mut h, panel, (100.0, 400.0));
    let first = left(&h);
    assert_eq!(first.len(), 2, "{}", h.state().state.status);
    let wide = first[1] - first[0] - 10.0;
    assert!(wide > 1.0);
    // The rest, from centre to centre, clicked only roughly where the row goes on.
    h.get_by_label("Centre to centre").click();
    h.run_steps(2);
    let apart = wide + 30.0;
    option(&mut h, "Distance", apart);
    click_on(&mut h, panel, (first[1] + apart + 5.0, 408.0));
    let all = left(&h);
    assert_eq!(all.len(), 4, "{}", h.state().state.status);
    for k in [1, 2] {
        assert!((all[k + 1] - all[k] - apart).abs() < 1e-3, "{all:?}");
    }
    assert!(h.state().state.tools3d.running.is_none());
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
    // Seen at an angle, the target is under the mouse at the height it was picked up at.
    look(&mut h, Viewpoint::SouthWest);
    command(&mut h, "Edit", "Move");
    click(&mut h, v3(700.0, 0.0, 400.0));
    let from = h.state().state.tools3d.running.as_ref().unwrap().picks[0].at;
    let to = from + v3(150.0, -250.0, 0.0);
    click(&mut h, to);
    let by = p3::world(doc(&h), doc(&h).get(door).unwrap()).translation - after;
    let off = by - v3(150.0, -250.0, 0.0);
    assert!(off.length() < 12.0 && by.z.abs() < 1e-9, "{by:?}");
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
    // Its values stand in a window; closed, measuring goes on.
    assert!(h.query_by_label("Measurement").is_some());
    assert!(h.query_all_by_label("600.00 mm").next().is_some());
    // From a rail's edge to the panel's: the shortest way, on the panel without the height.
    rail(&mut h, panel, 400.0, (100.0, 500.0));
    let top = {
        let doc = doc(&h);
        let space = h.state().state.view3d.layout_space.unwrap();
        let o = p3::items_in(doc, space).pop().unwrap();
        let (width, height) = m3::profile_of(o);
        p3::world(doc, o).apply(v3(100.0, width, height))
    };
    h.state_mut().state.edit3d_ui.on_surface = true;
    click(&mut h, top);
    click_on(&mut h, panel, (230.0, 800.0));
    let (a, b) = h.state().state.tools3d.measured.expect("measured");
    assert!(a.edge.is_some() && b.edge.is_some(), "{a:?} {b:?}");
    let (m, shared) = h.state().state.measurement_3d(&a, &b);
    assert!(shared.is_some() && m.by().z == 0.0);
    assert!((m.distance() - (800.0 - top.y)).abs() < 1e-6, "{m:?}");
    h.state_mut().state.edit3d_ui.on_surface = false;
    let (m, _) = h.state().state.measurement_3d(&a, &b);
    assert!(m.by().z.abs() > 1.0, "{m:?}");
    let last = p3::items_in(doc(&h), h.state().state.view3d.layout_space.unwrap());
    let last = last.last().unwrap().id;
    h.state_mut().state.delete_items_3d(&[last]).unwrap();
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

/// The layout space navigator's row called `label`.
fn row(h: &Checked, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

#[test]
fn the_navigator_lists_filters_and_names_items_as_configured() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = rail(&mut h, panel, 400.0, (100.0, 500.0));
    h.state_mut()
        .run("data.layout_spaces_navigator", &mut ActionContext::new());
    h.run_steps(6);
    assert!(row(&h, "MP1 Mounting rail"));

    // P3D-003 AC: the representation changes the names here and in the 3D view.
    h.get_by_label("Configure representation").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::CheckBox, "Grouping sign")
        .click();
    h.run_steps(4);
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(row(&h, "Mounting rail") && !row(&h, "MP1 Mounting rail"));
    assert_eq!(h.state().state.item_name_3d(id), "Mounting rail");

    // A filter keeps in the tree what the item is mounted on, in the list the item alone.
    let filter = seized_core::filter::Filter {
        rows: vec![seized_core::filter::Row::Criterion(
            seized_core::filter::Criterion::new(
                p3::NAME_KEY,
                seized_core::filter::Operator::Equal,
                "Mounting rail",
            ),
        )],
    };
    let list = crate::filter_ui::NavList::LayoutSpaces;
    h.state_mut()
        .state
        .nav_filters
        .get_mut(&list)
        .unwrap()
        .active = Some(("Rails".into(), filter));
    h.run_steps(4);
    assert!(row(&h, "Mounting rail") && row(&h, "Mounting panel"));
    h.state_mut().state.layout_copy_ui.mode.list = true;
    h.run_steps(4);
    assert!(row(&h, "Mounting rail") && !row(&h, "Mounting panel"));
}

#[test]
fn only_the_doors_or_the_panels_are_shown_until_all_are() {
    // P3D-004: the others stay in the project unhidden; Show all brings back hidden ones too.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = rail(&mut h, panel, 400.0, (100.0, 500.0));
    for (action, found) in [
        // There is no door.
        ("view3d.only_doors", None),
        ("view3d.only_mounting_panels", Some(id)),
    ] {
        h.state_mut().run(action, &mut ActionContext::new());
        h.run_steps(4);
        click_on(&mut h, panel, (300.0, 400.0));
        let selected = h.state().state.selection3d.first().copied();
        assert_eq!(selected, found, "{action}");
    }
    h.state_mut().state.hide_3d(&[id]).unwrap();
    h.state_mut()
        .run("view3d.show_all", &mut ActionContext::new());
    h.run_steps(4);
    assert_eq!(h.state().state.view3d.only, None);
    assert!(!seized_core::devices3d::hidden(
        doc(&h),
        doc(&h).get(id).unwrap()
    ));
}

#[test]
fn layout_spaces_are_pasted_as_the_table_says() {
    // P3D-007.
    use seized_core::command::Change;
    use seized_core::layout_space as ls;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = with_panel(tmp.path());
    let site = seized_core::identifier::Block::LocationDesignation.key();
    let s = &mut h.state_mut().state;
    let one = s.view3d.layout_space.unwrap();
    let two = s.new_layout_space().unwrap();
    let session = &mut s.project.as_mut().unwrap().session;
    let at = |id, v: &str| Change::set(id, site, Value::Text(v.into()));
    session
        .commit("site", vec![at(one, "A1"), at(two, "A2")])
        .unwrap();
    s.copy_layout_spaces(&[two, one]).unwrap();
    s.ask_paste_layout_spaces().unwrap();
    h.run_steps(4);
    // The names count on; the first copy's place is typed, then the sources' brought back.
    let place = |h: &mut Checked, was: &str, new: &str| {
        h.get_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some(was))
            .click();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::Text(new.into()));
        h.run_steps(2);
    };
    place(&mut h, "A1", "B1");
    h.get_by_label("Reset").click();
    h.run_steps(2);
    place(&mut h, "A2", "B2");
    h.get_by_label("Automatic layout space name").click();
    h.run_steps(2);
    place(&mut h, "3", "2");
    let ok = |h: &mut Checked| {
        h.get_by_role_and_label(Role::Button, "OK").click();
        h.run_steps(4);
    };
    ok(&mut h);
    assert!(
        h.query_by_label_contains("A layout space 2 exists")
            .is_some()
    );
    place(&mut h, "2", "Door");
    ok(&mut h);
    let spaces: Vec<(&str, &str)> = ls::layout_spaces(doc(&h))
        .iter()
        .map(|o| (o.text(ls::NAME_KEY), o.text(site)))
        .collect();
    let want = [("1", "A1"), ("2", "A2"), ("4", "B2"), ("Door", "A1")];
    assert_eq!(spaces, want);
    assert!(h.state().state.layout_copy_ui.pasting.is_none());
}

#[test]
fn a_saved_view_is_renamed_and_replaced_or_deleted_only_after_asking() {
    // P3D-010.
    use seized_core::saved_views3d as sv;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = with_panel(tmp.path());
    let space = h.state().state.view3d.layout_space.unwrap();
    h.state_mut().state.save_layout_view(1).unwrap();
    h.state_mut()
        .run("view.layout_space_views", &mut ActionContext::new());
    h.run_steps(6);
    let name =
        |h: &Checked| sv::on_tile(doc(h), space, 1).map(|v| v.text(sv::NAME_KEY).to_string());
    h.get_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some("View 1"))
        .click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    // Letter by letter, as typed.
    for c in ["F", "r", "o", "n", "t"] {
        h.input_mut().events.push(egui::Event::Text(c.into()));
        h.run_steps(1);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(name(&h).as_deref(), Some("Front"));

    h.get_by_label("Delete view").click();
    h.run_steps(3);
    assert!(name(&h).is_some(), "it asks first");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    h.get_by_label("Delete view").click();
    h.run_steps(3);
    // The ribbon has a Delete too.
    h.get_all_by_role_and_label(Role::Button, "Delete")
        .last()
        .unwrap()
        .click();
    h.run_steps(3);
    assert_eq!(name(&h), None);

    // A double click adds the view to an empty tile and uses the one of a filled tile.
    let scale = h.state().state.view3d.camera.scale;
    double_click(&mut h, "3 empty");
    assert!(sv::on_tile(doc(&h), space, 3).is_some());
    h.state_mut().state.view3d.camera.scale = scale * 2.0;
    double_click(&mut h, "3 View 3");
    assert_eq!(h.state().state.view3d.camera.scale, scale);
}

#[test]
fn a_device_dragged_from_the_navigator_is_placed_where_it_is_dropped() {
    // P3D-006.
    use seized_core::object::Object;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let project = h.state_mut().state.project.as_mut().unwrap();
    let mut f = Object::new(seized_core::function::CLASS);
    f.parent = Some(project.root);
    for (key, text) in [
        (seized_core::identifier::Block::Device.key(), "K1"),
        (
            seized_core::function::DEFINITION_KEY,
            seized_core::panel_layout::PLACEMENT,
        ),
    ] {
        f.props.insert_raw(key, 0, Value::Text(text.into()));
    }
    project
        .session
        .commit_system("f", vec![seized_core::command::Change::Insert(f)])
        .unwrap();
    h.state_mut().run(
        "data.mounting_layout_3d_navigator",
        &mut ActionContext::new(),
    );
    h.run_steps(8);
    look(&mut h, Viewpoint::Top);
    let row = h
        .get_by(|n| n.role() == Role::Button && n.label().is_some_and(|l| l.ends_with("K1")))
        .rect()
        .center();
    let on_panel = h
        .state()
        .state
        .view3d
        .on_screen(on(&h, panel, (200.0, 300.0)));
    let before = count(&h);
    // Let go beside the view: nothing.
    drag(
        &mut h,
        row,
        row + egui::vec2(0.0, 60.0),
        egui::Modifiers::NONE,
    );
    assert_eq!(count(&h), before);
    drag(&mut h, row, on_panel, egui::Modifiers::NONE);
    // P3D-018: its size is asked for where it was dropped; Cancel leaves it out.
    assert_eq!(
        (count(&h), h.state().state.tools3d.running.is_none()),
        (before, true)
    );
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(3);
    assert_eq!(count(&h), before);
    drag(&mut h, row, on_panel, egui::Modifiers::NONE);
    option(&mut h, "Width", 120.0);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert_eq!(count(&h), before + 1, "{}", h.state().state.status);
    assert_eq!(h.state().state.tools3d.running, None);
    let space = h.state().state.view3d.layout_space.unwrap();
    let id = p3::items_in(doc(&h), space).last().unwrap().id;
    let at = place_of(&h, id);
    assert!(
        (at.0 - 200.0).abs() < 6.0 && (at.1 - 300.0).abs() < 6.0,
        "{at:?}"
    );
    let bounds = h
        .state()
        .state
        .item_bounds(doc(&h), doc(&h).get(id).unwrap());
    let (lo, hi) = bounds.unwrap();
    assert!((hi.x - lo.x - 120.0).abs() < 1e-6);
}

#[test]
fn an_activated_surface_is_seen_from_the_front_with_its_grid() {
    // P3D-012, GED-018.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    let space = s.new_layout_space().unwrap();
    s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
        .unwrap();
    s.set_setting(vs::GRID_SIZE_SETTING, Value::Dec(50.0))
        .unwrap();
    h.run_steps(4);
    let panel = surface(&h, "MP1");
    h.state_mut().state.activate_surface(panel);
    h.run_steps(60);
    assert_eq!(h.state().state.view3d.camera.view, Viewpoint::Front.view());
    let (w, high) = ar::size_of(doc(&h).get(panel).unwrap());
    let lines = (w / 50.0) as usize + (high / 50.0) as usize + 2;
    assert_eq!(h.state().state.view3d.overlay.len(), lines);
    h.get_by_label("Show grid").click();
    h.run_steps(4);
    assert_eq!(h.state().state.view3d.overlay.len(), 0);
}

#[test]
fn a_group_moves_by_the_handle_defined_on_it() {
    // P3D-028: the superior handle; P3D-022: the group moves as one.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let a = rail(&mut h, panel, 200.0, (100.0, 300.0));
    let b = rail(&mut h, panel, 300.0, (100.0, 300.0));
    h.state_mut().state.group_3d(&[a, b]).unwrap();
    h.run_steps(3);
    command(&mut h, "Mounting aids", "Handle");
    // The lower left corner of the lower rail.
    click_on(&mut h, panel, (101.0, 183.5));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    click_on(&mut h, panel, (250.0, 200.0));
    assert_eq!(h.state().state.selection3d.len(), 2);
    let (from_a, from_b) = (place_of(&h, a), place_of(&h, b));
    command(&mut h, "Edit", "Move");
    let r = h.state().state.tools3d.running.clone().unwrap();
    assert_eq!(r.picks.len(), 1, "held already: {}", h.state().state.status);
    // One click puts the corner on the grid point.
    click_on(&mut h, panel, (200.0, 500.0));
    assert_eq!(
        place_of(&h, a),
        (200.0, 500.0),
        "{}",
        h.state().state.status
    );
    let by = (200.0 - from_a.0, 500.0 - from_a.1);
    assert_eq!(place_of(&h, b), (from_b.0 + by.0, from_b.1 + by.1));
}

#[test]
fn the_placement_tab_names_an_item_and_attaches_it_to_the_one_below() {
    // P3D-045.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = rail(&mut h, panel, 200.0, (100.0, 300.0));
    h.state_mut().state.open_properties(id, false);
    h.run_steps(6);
    h.get_by_role_and_label(Role::TextInput, "Legend item")
        .click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("7".into()));
    h.run_steps(2);
    for label in [
        "Output in mounting list",
        "Item requires holes in mounting surface",
        "Immovably attached to superior item",
    ] {
        h.get_by_role_and_label(Role::CheckBox, label).click();
        h.run_steps(2);
    }
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    let o = doc(&h).get(id).unwrap();
    assert_eq!(o.text(seized_core::collision3d::LEGEND_KEY), "7");
    assert!(seized_core::mounting_list::flagged(o));
    assert_eq!(
        o.get(seized_core::machining::REQUIRES_HOLES_KEY),
        Some(&Value::Bool(false)),
        "on until it is switched off"
    );
    assert!(p3::attached(o));
    // Moving the rail now takes its panel along.
    let below = o.parent.unwrap();
    h.state_mut().state.select_3d(&[id], false);
    h.state_mut().state.start_tool3d(Command::Move).unwrap();
    let r = h.state().state.tools3d.running.clone().unwrap();
    assert_eq!(r.items(), [below]);
}

#[test]
fn the_format_tab_makes_an_item_transparent_and_opaque_again() {
    // DEV-058.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = rail(&mut h, panel, 200.0, (100.0, 300.0));
    for (percent, stored) in [(40.0, Some(Value::Int(40))), (0.0, None)] {
        h.state_mut().state.open_properties(id, false);
        h.run_steps(6);
        h.get_by_label("Format").click();
        h.run_steps(2);
        // The Enter that ends the typing is the dialog's OK too.
        option(&mut h, "Transparency (%)", percent);
        h.run_steps(4);
        let have = doc(&h).get(id).unwrap().get(m3::TRANSPARENCY_KEY).cloned();
        assert_eq!(have, stored, "{}", h.state().state.status);
    }
}

#[test]
fn navigator_entries_have_icons_and_go_to_the_view_the_list_and_the_table() {
    // P3D-003: an icon for each kind, locked areas below their surface. P3D-004: Go to
    // (graphic), List with preselection, Select in tree, Edit in table.
    use crate::nav_commands::Common;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = rail(&mut h, panel, 400.0, (100.0, 500.0));
    let area = {
        let surface = doc(&h).get(panel).unwrap();
        seized_core::collision3d::locked_area(surface, 10.0, 20.0, 100.0, 50.0).unwrap()
    };
    let locked = area.id;
    let insert = vec![seized_core::command::Change::Insert(area)];
    h.state_mut().state.commit_3d("area", insert).unwrap();
    h.state_mut()
        .run("data.layout_spaces_navigator", &mut ActionContext::new());
    h.run_steps(6);
    for icon in ["Mounting panel", "Rail", "Mounting surface", "Locked area"] {
        let shown = h.query_all_by_role_and_label(Role::Image, icon).count();
        assert!(shown > 0, "{icon}");
    }
    assert!(row(&h, "Locked area 100 × 50 mm (X 10, Y 20)"));
    h.state_mut().state.delete_logic_element(locked).unwrap();
    h.run_steps(3);
    assert!(!row(&h, "Locked area 100 × 50 mm (X 10, Y 20)"));

    let name = "MP1 Mounting rail";
    h.get_by_role_and_label(Role::Button, name)
        .click_secondary();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "List with preselection")
        .click();
    h.run_steps(4);
    let mode = h.state().state.layout_copy_ui.mode.clone();
    assert!(mode.list);
    assert_eq!(mode.preselection, Some(vec![id]));
    assert!(row(&h, name) && !row(&h, "MP1 Mounting panel"));
    crate::nav_commands::run(
        &mut h.state_mut().state,
        Common::SelectInTree(id),
        Some(|s| (&mut s.layout_copy_ui.mode, &mut s.selection3d)),
    );
    h.run_steps(4);
    assert!(row(&h, "MP1 Mounting panel"));
    assert_eq!(h.state().state.selection3d, [id]);

    // Turned away, the item is brought into sight and selected.
    h.state_mut().state.selection3d.clear();
    h.state_mut().state.go_to_items_3d(&[id]).unwrap();
    h.run_steps(40);
    assert_eq!(h.state().state.selection3d, [id]);
    h.state_mut().state.open_table_edit(vec![id]).unwrap();
    h.run_steps(4);
    assert!(h.state().state.table_edit.is_some());
}

#[test]
fn placed_devices_are_marked_gone_to_and_taken_out_of_the_layout_space() {
    // P3D-006: placement state, Place for unplaced devices only, Go to (graphic), Delete
    // after a question, the list with a preselection.
    use seized_core::object::Object;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let project = h.state_mut().state.project.as_mut().unwrap();
    let mut ids = Vec::new();
    for tag in ["K1", "K2"] {
        let mut f = Object::new(seized_core::function::CLASS);
        f.parent = Some(project.root);
        for (key, text) in [
            (seized_core::identifier::Block::Device.key(), tag),
            (
                seized_core::function::DEFINITION_KEY,
                seized_core::panel_layout::PLACEMENT,
            ),
        ] {
            f.props.insert_raw(key, 0, Value::Text(text.into()));
        }
        ids.push(f.id);
        project
            .session
            .commit_system("f", vec![seized_core::command::Change::Insert(f)])
            .unwrap();
    }
    h.state_mut().run(
        "data.mounting_layout_3d_navigator",
        &mut ActionContext::new(),
    );
    h.run_steps(8);
    look(&mut h, Viewpoint::Top);
    let before = count(&h);
    h.get_by_role_and_label(Role::Button, "-K1").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Place devices")
        .click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    click_on(&mut h, panel, (200.0, 300.0));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(count(&h), before + 1, "{}", h.state().state.status);
    // Not a device of the schematic: it has no component on a page.
    let mark = "Placed in a layout space, not in the schematic";
    assert_eq!(h.query_all_by_label(mark).count(), 1);
    // Both selected, only the one not placed yet is.
    h.get_by_role_and_label(Role::Button, "-K1").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "-K2")
        .click_modifiers(egui::Modifiers::SHIFT);
    h.run_steps(3);
    assert_eq!(h.state().state.mounting_nav.selected, ids);
    let s = &h.state().state;
    assert_eq!(s.devices_to_place(&ids), [ids[1].into()]);

    // While the second is in hand a line leads to the first, which it is wired to.
    use seized_core::connection as cn;
    let mut wire = Object::new(cn::CLASS);
    let project = h.state_mut().state.project.as_mut().unwrap();
    wire.parent = Some(project.root);
    for (key, value) in [
        (cn::SOURCE_FUNCTION_KEY, Value::Text(ids[0].to_string())),
        (cn::SOURCE_POINT_KEY, Value::Int(1)),
        (cn::TARGET_FUNCTION_KEY, Value::Text(ids[1].to_string())),
        (cn::TARGET_POINT_KEY, Value::Int(1)),
    ] {
        wire.props.insert_raw(key, 0, value);
    }
    project
        .session
        .commit_system("w", vec![seized_core::command::Change::Insert(wire)])
        .unwrap();
    h.get_by_role_and_label(Role::Button, "Place devices")
        .click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    let there = on(&h, panel, (500.0, 300.0));
    point(&mut h, there);
    let marks = h.state().state.view3d.overlay.len();
    h.get_by_label("Connection preview").click();
    h.run_steps(3);
    assert!(h.state().state.tools3d.hide_connections);
    point(&mut h, there);
    assert_eq!(h.state().state.view3d.overlay.len(), marks - 1);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);

    h.state_mut().state.selection3d.clear();
    h.state_mut().state.go_to_mounted(&ids).unwrap();
    assert_eq!(h.state().state.selection3d.len(), 1);

    let k2 = crate::nav_commands::Common::ListPreselect(vec![ids[1]]);
    crate::nav_commands::run(
        &mut h.state_mut().state,
        k2,
        Some(|s| (&mut s.mounting_nav.mode, &mut s.mounting_nav.selected)),
    );
    h.run_steps(4);
    let named = |h: &Checked, tag: &str| {
        h.query_all(egui_kittest::kittest::By::new().predicate({
            let tag = tag.to_string();
            move |n| n.role() == Role::Button && n.label().is_some_and(|l| l.ends_with(&tag))
        }))
        .count()
    };
    assert_eq!((named(&h, "K1"), named(&h, "K2")), (0, 1));

    h.state_mut().state.mounting_nav.confirm_delete = Some(ids.clone());
    h.run_steps(4);
    assert!(row(
        &h,
        "Delete 1 placements? The devices keep their parts."
    ));
    h.get_by_role_and_label(Role::Button, "Yes").click();
    h.run_steps(4);
    assert_eq!(count(&h), before);
    let units: Vec<_> = ids.iter().map(|id| (*id).into()).collect();
    assert_eq!(h.state().state.devices_to_place(&ids), units);
}

#[test]
fn a_new_device_is_chosen_from_the_parts_and_placed_with_a_click() {
    // P3D-006: New device.
    use seized_core::{function_template as ft, parts};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_parts_database(&tmp.path().join("Parts")).unwrap();
    let coil = {
        let doc = &s.session().unwrap().doc;
        let lib = seized_core::function_definitions::library();
        seized_core::project_symbols::libraries(doc)
            .iter()
            .flat_map(|l| seized_core::project_symbols::symbols(doc, l.id).unwrap_or_default())
            .filter_map(|x| x.function)
            .find(|d| lib.get(d).is_some_and(|x| x.main && !x.general))
            .unwrap()
    };
    let db = s.parts.as_mut().unwrap();
    let (part, c) = parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
    db.session.commit("p", vec![c]).unwrap();
    let (_, c) = ft::add(&db.session.doc, part, &coil).unwrap();
    db.session.commit("t", vec![c]).unwrap();
    h.state_mut().run(
        "data.mounting_layout_3d_navigator",
        &mut ActionContext::new(),
    );
    h.run_steps(8);
    look(&mut h, Viewpoint::Top);
    let before = count(&h);
    h.get_by_role_and_label(Role::Button, "New device…").click();
    h.run_steps(6);
    let Some(crate::state::Dialog::NewDevice(d)) = &mut h.state_mut().state.dialog else {
        panic!("{}", h.state().state.status);
    };
    d.chooser.sel = Some(crate::parts_editor::Sel::Record(part));
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(6);
    assert!(h.state().state.dialog.is_none());
    // P3D-018: the size of a device whose part has none.
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    click_on(&mut h, panel, (200.0, 300.0));
    assert_eq!(count(&h), before + 1, "{}", h.state().state.status);
}

#[test]
fn a_locked_area_shows_where_nothing_may_be_placed() {
    // P3D-020.
    use crate::viewport3d::Mark3d;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    command(&mut h, "Place", "Locked area");
    click_on(&mut h, panel, (100.0, 100.0));
    click_on(&mut h, panel, (300.0, 250.0));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    let filled = |h: &Checked| {
        let marks = &h.state().state.view3d.overlay;
        marks
            .iter()
            .filter(|m| matches!(m, Mark3d::Fill { .. }))
            .count()
    };
    assert_eq!(filled(&h), 0, "{}", h.state().state.status);
    // While something is placed on the surface, and on the activated surface.
    command(&mut h, "Place", "Mounting rail");
    let p = on(&h, panel, (400.0, 600.0));
    point(&mut h, p);
    assert_eq!(filled(&h), 1);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(filled(&h), 0);
    h.state_mut().state.activate_surface(panel);
    h.run_steps(3);
    assert_eq!(filled(&h), 1);
}

#[test]
fn a_locked_area_is_drawn_with_an_offset_and_changes_its_size() {
    // P3D-020.
    use seized_core::collision3d as c3;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let area = |h: &Checked| {
        let all = doc(h).of_class(c3::LOCKED_CLASS);
        all.map(|o| (o.id, c3::rect(o).unwrap())).last().unwrap()
    };
    let near = |h: &Checked, want: [f64; 4]| {
        let (_, have) = area(h);
        let off = have.iter().zip(want).any(|(a, b)| (a - b).abs() > 1e-6);
        assert!(!off, "{have:?} instead of {want:?}");
    };
    command(&mut h, "Place", "Locked area");
    option(&mut h, "Offset X", 10.0);
    click_on(&mut h, panel, (100.0, 100.0));
    click_on(&mut h, panel, (300.0, 250.0));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    near(&h, [110.0, 100.0, 200.0, 150.0]);
    h.state_mut().state.tools3d.offset = Default::default();
    // The right side picked and put elsewhere, the top one typed.
    command(&mut h, "Place", "Change size of locked area");
    click_on(&mut h, panel, (450.0, 500.0));
    assert!(
        h.state()
            .state
            .tools3d
            .running
            .as_ref()
            .unwrap()
            .picks
            .is_empty()
    );
    click_on(&mut h, panel, (200.0, 175.0));
    click_on(&mut h, panel, (310.0, 175.0));
    click_on(&mut h, panel, (400.0, 175.0));
    near(&h, [110.0, 100.0, 290.0, 150.0]);
    click_on(&mut h, panel, (200.0, 250.0));
    h.state_mut().state.tool3d_type("50").unwrap();
    near(&h, [110.0, 100.0, 290.0, 200.0]);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
}

#[test]
fn viewpoints_have_shortcuts_over_the_view_and_buttons_on_the_ribbon() {
    // P3D-008, P3D-009.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let set = vs::ANIMATE_SETTING;
    let s = &mut h.state_mut().state;
    s.set_setting(set, Value::Bool(false)).unwrap();
    let over = on(&h, panel, (300.0, 400.0));
    point(&mut h, over);
    let view = |h: &Checked| h.state().state.view3d.camera.view;
    let ctrl = egui::Modifiers::COMMAND;
    for (key, seen) in [
        (egui::Key::Num1, Viewpoint::Rear),
        (egui::Key::Num3, Viewpoint::Left),
        (egui::Key::Num7, Viewpoint::Bottom),
        (egui::Key::Num5, Viewpoint::SouthEast),
        (egui::Key::Num6, Viewpoint::NorthEast),
        (egui::Key::Num4, Viewpoint::NorthWest),
    ] {
        h.key_press_modifiers(ctrl, key);
        h.run_steps(2);
        assert_eq!(view(&h), seen.view(), "{key:?}");
    }
    h.key_press_modifiers(ctrl, egui::Key::Home);
    h.key_press(egui::Key::Num1);
    h.run_steps(2);
    assert_eq!(view(&h), Viewpoint::Front.view());
    h.key_press_modifiers(ctrl, egui::Key::Num8);
    h.run_steps(2);
    assert_eq!(view(&h).roll.abs(), 90.0);
    h.key_press_modifiers(ctrl, egui::Key::Num2);
    h.run_steps(2);
    assert_eq!(view(&h), Viewpoint::Front.view());
    h.key_press(egui::Key::Home);
    h.run_steps(2);
    assert_eq!(view(&h), Viewpoint::NorthWest.view());
    // Pressed beside the view they do nothing.
    h.hover_at(egui::pos2(2.0, 2.0));
    h.run_steps(2);
    h.key_press_modifiers(ctrl, egui::Key::Num1);
    h.run_steps(2);
    assert_eq!(view(&h), Viewpoint::NorthWest.view());

    // UI-008: no page is open, so the View tab has the group of the 3D view only.
    assert!(!h.state().state.editor_open());
    h.get_by_role_and_label(Role::Button, "View").click();
    h.run_steps(3);
    assert!(h.query_by_label("Zoom to window").is_none());
    h.get_all_by_role_and_label(Role::Button, "Front")
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
    assert_eq!(view(&h), Viewpoint::Front.view());
}

#[test]
fn where_two_panels_meet_a_list_asks_for_the_surface() {
    // P3D-018.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, left) = with_panel(tmp.path());
    let s = &mut h.state_mut().state;
    let space = s.view3d.layout_space.unwrap();
    let beside = seized_core::edit3d::shift(v3(600.0, 0.0, 0.0));
    s.place_free_panel_at(space, &beside, (600.0, 800.0, 3.0))
        .unwrap();
    h.run_steps(4);
    look(&mut h, Viewpoint::Top);
    let right = surface(&h, "MP2");
    let start = |h: &Checked| {
        let r = h.state().state.tools3d.running.as_ref().unwrap();
        r.picks.first().and_then(|p| p.surface).map(|s| s.0)
    };
    command(&mut h, "Place", "Mounting rail");
    click_on(&mut h, left, (600.0, 200.0));
    assert_eq!(start(&h), None);
    let list = h.state().state.tools3d.coinciding.clone().expect("a list");
    let on: Vec<_> = list.picks.iter().map(|p| p.surface.unwrap().0).collect();
    assert!(on.len() == 2 && on.contains(&left) && on.contains(&right));
    assert!(h.query_by_label("Several elements lie here").is_some());
    // Escape closes the list and the command goes on.
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().state.tools3d.coinciding.is_none());
    click_on(&mut h, left, (600.0, 200.0));
    let first = h.state().state.tools3d.coinciding.clone().unwrap().picks[0];
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    let under = h.state().state.tools3d.running.as_ref().unwrap().under;
    assert_ne!(under.unwrap().surface, first.surface, "the preview follows");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let other = on.iter().find(|s| **s != first.surface.unwrap().0);
    assert_eq!(start(&h).as_ref(), other);
    // Where only one lies there is no question.
    h.state_mut().state.cancel_tool3d();
    command(&mut h, "Place", "Mounting rail");
    click_on(&mut h, left, (200.0, 200.0));
    assert_eq!(start(&h), Some(left));
}

#[test]
fn a_parallel_line_is_drawn_and_items_turn_about_lines_and_mounting_points() {
    // P3D-039, P3D-023.
    use seized_core::{edit3d as e3, logic3d as lg};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = rail(&mut h, panel, 400.0, (100.0, 300.0));
    let lines = |h: &Checked| -> Vec<(Vec3, Vec3)> {
        let of_class = doc(h).of_class(e3::AUX_CLASS);
        of_class.map(e3::aux_ends).collect()
    };
    // Parallel to the panel's left edge, through x = 200.
    command(&mut h, "Tools", "Parallel auxiliary line");
    click_on(&mut h, panel, (0.0, 600.0));
    click_on(&mut h, panel, (200.0, 600.0));
    let [(a, b)] = lines(&h)[..] else {
        panic!("{:?}", lines(&h))
    };
    let along = b - a;
    assert!(along.x.abs() < 0.5 && (along.y.abs() - 800.0).abs() < 0.5);
    assert!((a.x - 200.0).abs() < 0.5, "{a:?}");

    // The rail turned upright about that line's direction: about Y it goes into the depth.
    h.state_mut().state.cancel_tool3d();
    let x_axis = |h: &Checked| {
        let o = doc(h).get(id).unwrap();
        p3::world(doc(h), o).apply_direction(v3(1.0, 0.0, 0.0))
    };
    let turn = |h: &mut Checked| {
        h.state_mut().state.select_3d(&[id], false);
        h.state_mut().state.edit3d_ui.angle = 90.0;
        command(h, "Edit", "Rotate around axis");
    };
    let middle = |h: &Checked| {
        let o = doc(h).get(id).unwrap();
        p3::world(doc(h), o).apply(v3(100.0, 0.0, 0.0))
    };
    let before = middle(&h);
    turn(&mut h);
    click_on(&mut h, panel, (200.0, 700.0));
    // The line gives the direction only, the rail turns about its own middle.
    let off = middle(&h) - before;
    assert!(off.x.hypot(off.y) < 20.0, "{off:?}");
    assert!((x_axis(&h).z.abs() - 1.0).abs() < 1e-6, "{:?}", x_axis(&h));

    // While the mounting aids show, the axes of a mounting point count too.
    command(&mut h, "Mounting aids", "Mounting point");
    click_on(&mut h, panel, (450.0, 200.0));
    // P3D-029: turned in right angles while it is defined, with an offset.
    let at = on(&h, panel, (500.0, 600.0));
    point(&mut h, at);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::R);
    h.run_steps(2);
    h.state_mut().state.tools3d.offset = (10.0, 0.0, 0.0);
    click_on(&mut h, panel, (500.0, 600.0));
    let turned: Vec<(Vec3, Vec3)> = doc(&h)
        .of_class(lg::CLASS)
        .filter(|o| lg::kind(o) == Some(lg::Kind::MountingPoint))
        .map(|o| lg::world(doc(&h), o))
        .map(|w| (w.translation, w.apply_direction(v3(1.0, 0.0, 0.0))))
        .collect();
    let [(_, x), (spot, y)] = turned[..] else {
        panic!("{turned:?}")
    };
    assert!(x.dot(y).abs() < 1e-6, "a right angle: {turned:?}");
    assert!((spot - at - v3(10.0, 0.0, 0.0)).length() < 0.5, "{spot:?}");
    h.state_mut().run("edit.undo", &mut ActionContext::new());
    h.state_mut().state.tools3d.offset = (0.0, 0.0, 0.0);
    h.state_mut().state.cancel_tool3d();
    let axis = |h: &mut Checked, aids: bool| {
        h.state_mut().state.view3d.show_aids = aids;
        turn(h);
        let at = on(h, panel, (480.0, 200.0));
        point(h, at);
        let r = h.state_mut().state.tools3d.running.take().unwrap();
        r.under.and_then(|p| p.edge)
    };
    assert_eq!(axis(&mut h, false), None);
    let (a, b) = axis(&mut h, true).expect("the axis");
    assert!((b - a).x > 99.0, "towards the end pointed at: {a:?} {b:?}");

    // A line is selected with a click, moved, duplicated and deleted like an item.
    h.state_mut().state.view3d.show_aids = false;
    click_on(&mut h, panel, (200.0, 700.0));
    assert_eq!(h.state().state.selected_aids_3d().len(), 1);
    command(&mut h, "Edit", "Move");
    click_on(&mut h, panel, (200.0, 700.0));
    click_on(&mut h, panel, (300.0, 700.0));
    let xs = |h: &Checked| -> Vec<f64> {
        let mut xs: Vec<f64> = lines(h).iter().map(|l| l.0.x.round()).collect();
        xs.sort_by(f64::total_cmp);
        xs
    };
    assert_eq!(xs(&h), [300.0]);
    h.state_mut().state.edit3d_ui.total = 3;
    command(&mut h, "Edit", "Duplicate");
    click_on(&mut h, panel, (300.0, 700.0));
    click_on(&mut h, panel, (350.0, 700.0));
    assert_eq!(xs(&h), [300.0, 350.0, 400.0]);
    let count = lines(&h).len();
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    assert_eq!(lines(&h).len(), count - 1);
    assert!(doc(&h).get(id).is_some(), "nothing else");
}

#[test]
fn the_sides_of_a_mounting_surface_are_dragged_picked_and_typed() {
    // P3D-027: Change size and Field size.
    use seized_core::{arrange3d as ar, machining};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let size = |h: &Checked| ar::size_of(doc(h).get(panel).unwrap());
    let field = |h: &Checked| machining::field_rect(doc(h), doc(h).get(panel).unwrap()).unwrap();
    let (width, height) = size(&h);
    let corner = on(&h, panel, (0.0, 0.0));
    command(&mut h, "Mounting aids", "Change size of mounting surface");
    click_on(&mut h, panel, (300.0, 400.0));
    // The left side dragged inwards: the origin goes with it.
    let from = on(&h, panel, (0.0, 400.0));
    let to = on(&h, panel, (100.0, 400.0));
    let v = |h: &Checked, p| h.state().state.view3d.on_screen(p);
    let (from, to) = (v(&h, from), v(&h, to));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(size(&h), (width - 100.0, height));
    let moved = on(&h, panel, (0.0, 0.0)) - corner;
    assert!((moved.length() - 100.0).abs() < 1e-6, "{moved:?}");
    // The top one picked and typed, on the same surface.
    let wide = h.state().state.view3d.size_px.0;
    click_on(&mut h, panel, (200.0, height));
    h.run_steps(2);
    let now = h.state().state.view3d.size_px.0;
    assert_eq!(now, wide, "the prompt does not widen the view");
    h.state_mut().state.tool3d_type("-50").unwrap();
    assert_eq!(size(&h), (width - 100.0, height - 50.0));
    // What is machined stays as it was, until it is changed itself.
    assert_eq!(field(&h), (-100.0, 0.0, width, height));
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert!(h.state().state.tools3d.running.is_none());
    command(&mut h, "Mounting aids", "Field size");
    click_on(&mut h, panel, (200.0, 400.0));
    click_on(&mut h, panel, (200.0, 0.0));
    click_on(&mut h, panel, (200.0, 30.0));
    assert_eq!(field(&h), (-100.0, 30.0, width, height - 30.0));
    assert_eq!(size(&h), (width - 100.0, height - 50.0));
}

#[test]
fn mounting_aids_are_selected_moved_turned_and_deleted_while_they_show() {
    // P3D-033: aids are edited as graphical elements, points, lines and grids duplicated.
    use seized_core::logic3d::{self as lg, Kind};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let aids = |h: &Checked, kind: Kind| -> Vec<(ObjectId, Vec3, Vec3)> {
        let of_class = doc(h).of_class(lg::CLASS);
        of_class
            .filter(|o| lg::kind(o) == Some(kind))
            .map(|o| (o.id, lg::world(doc(h), o)))
            .map(|(id, w)| (id, w.translation, w.apply_direction(v3(1.0, 0.0, 0.0))))
            .collect()
    };
    command(&mut h, "Mounting aids", "Mounting point");
    click_on(&mut h, panel, (200.0, 200.0));
    h.state_mut().state.cancel_tool3d();
    let [(id, start, x)] = aids(&h, Kind::MountingPoint)[..] else {
        panic!()
    };
    // Hidden, it is not in the way of the panel behind it.
    click_on(&mut h, panel, (200.0, 200.0));
    assert!(!h.state().state.selection3d.contains(&id));
    h.state_mut().state.view3d.show_aids = true;
    click_on(&mut h, panel, (200.0, 200.0));
    assert_eq!(h.state().state.selection3d, [id]);

    let v = |h: &Checked, at| h.state().state.view3d.on_screen(on(h, panel, at));
    let (a, b) = (v(&h, (200.0, 200.0)), v(&h, (300.0, 400.0)));
    drag(&mut h, a, b, egui::Modifiers::NONE);
    let (_, moved, _) = aids(&h, Kind::MountingPoint)[0];
    let expected = on(&h, panel, (300.0, 400.0)) - on(&h, panel, (200.0, 200.0));
    assert!((moved - start - expected).length() < 6.0, "{moved:?}");
    h.state_mut().state.rotate_quarter_3d().unwrap();
    let (_, spot, turned) = aids(&h, Kind::MountingPoint)[0];
    assert!((spot - moved).length() < 1e-6 && turned.dot(x).abs() < 1e-6);

    h.state_mut().state.edit3d_ui.total = 3;
    command(&mut h, "Edit", "Duplicate");
    click_on(&mut h, panel, (300.0, 400.0));
    click_on(&mut h, panel, (350.0, 400.0));
    assert_eq!(aids(&h, Kind::MountingPoint).len(), 3);
    point(&mut h, start);
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    let left = aids(&h, Kind::MountingPoint);
    assert!(left.len() == 2 && left.iter().all(|p| p.0 != id));

    // A base point is one of its kind.
    command(&mut h, "Mounting aids", "Base point");
    h.state_mut().state.logic_ui.base_point_name = "B".into();
    click_on(&mut h, panel, (450.0, 600.0));
    h.state_mut().state.cancel_tool3d();
    click_on(&mut h, panel, (450.0, 600.0));
    command(&mut h, "Edit", "Duplicate");
    click_on(&mut h, panel, (450.0, 600.0));
    click_on(&mut h, panel, (450.0, 500.0));
    assert_eq!(aids(&h, Kind::BasePoint).len(), 1);
}

#[test]
fn devices_are_lined_up_against_the_end_of_their_rail() {
    // P3D-036.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let id = rail(&mut h, panel, 400.0, (100.0, 500.0));
    let on_rail = seized_core::logic3d::of_item(doc(&h), id)
        .into_iter()
        .find(|o| {
            seized_core::logic3d::kind(o) == Some(seized_core::logic3d::Kind::MountingSurface)
        })
        .unwrap()
        .id;
    let placed = two_devices(&mut h, on_rail, (100.0, 0.0), 40.0);
    assert_eq!(placed.len(), 2);
    h.state_mut().state.select_3d(&placed, false);
    command(&mut h, "Align", "Line up against a rail end");
    click_on(&mut h, panel, (505.0, 400.0));
    let mut xs: Vec<f64> = placed
        .iter()
        .map(|id| p3::placement(doc(&h).get(*id).unwrap()).translation.x)
        .collect();
    xs.sort_by(f64::total_cmp);
    assert_eq!(xs, [340.0, 370.0], "{}", h.state().state.status);
    // Items that stand on no rail have no end to go to.
    h.state_mut().state.select_3d(&[id], false);
    let e = h.state_mut().state.start_tool3d(Command::LineUpEnd);
    assert!(e.unwrap_err().contains("rail"));
}

#[test]
fn a_device_with_a_restricted_handle_goes_to_its_mounting_points_only() {
    // P3D-028, NEWS-017: the points are assigned on the handle's Handle logic tab.
    use seized_core::command::Change;
    use seized_core::logic3d::{self as lg, Kind};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    // On a handle of the project, a point is assigned, added by name and removed again.
    for at in [(200.0, 200.0), (400.0, 200.0)] {
        command(&mut h, "Mounting aids", "Mounting point");
        click_on(&mut h, panel, at);
        h.state_mut().state.cancel_tool3d();
    }
    command(&mut h, "Mounting aids", "Handle");
    click_on(&mut h, panel, (300.0, 600.0));
    h.state_mut().state.cancel_tool3d();
    let aids = |h: &Checked, kind: Kind| -> Vec<ObjectId> {
        let all = doc(h).of_class(lg::CLASS);
        let mut of_kind: Vec<_> = all.filter(|o| lg::kind(o) == Some(kind)).collect();
        of_kind.sort_by(|a, b| {
            let x = |o| lg::world(doc(h), o).translation.x;
            x(a).total_cmp(&x(b))
        });
        of_kind.iter().map(|o| o.id).collect()
    };
    let points = aids(&h, Kind::MountingPoint);
    let names = [("Clip", "Snap-on foot"), ("Hole", "")];
    let c = points.iter().zip(names).flat_map(|(id, (name, text))| {
        [(lg::NAME_KEY, name), (lg::DESCRIPTION_KEY, text)]
            .map(|(key, text)| Change::set(*id, key, Value::Text(text.into())))
    });
    let c = c.collect();
    h.state_mut().state.commit_3d("names", c).unwrap();
    let handle = aids(&h, Kind::Handle)[0];
    let permitted = |h: &Checked| lg::permitted_points(doc(h).get(handle).unwrap());
    h.state_mut().state.open_properties(handle, false);
    h.run_steps(6);
    let press = |h: &mut Checked, label: &str| {
        // The uppermost, in a list the first row's.
        h.get_all_by_role_and_label(Role::Button, label)
            .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
            .unwrap()
            .click();
        h.run_steps(4);
    };
    press(&mut h, "Handle logic");
    assert_eq!(permitted(&h), None);
    let _ = h.get_by_label("Snap-on foot");
    h.get_by_role_and_label(Role::CheckBox, "All mounting points permitted")
        .click();
    h.run_steps(4);
    assert_eq!(permitted(&h), Some(vec![]), "{}", h.state().state.status);
    press(&mut h, "Assign");
    assert_eq!(permitted(&h), Some(vec!["Clip".to_string()]));
    let add = |h: &mut Checked, name: &str| {
        h.state_mut().state.logic_ui.new_point = name.into();
        h.run_steps(2);
        // The one below the lists; the ribbon has a New as well.
        h.get_all_by_role_and_label(Role::Button, "New")
            .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
            .unwrap()
            .click();
        h.run_steps(4);
    };
    add(&mut h, "A;B");
    assert_eq!(permitted(&h).unwrap().len(), 1, "refused");
    add(&mut h, "Screw");
    assert_eq!(permitted(&h).unwrap(), ["Clip", "Screw"]);
    press(&mut h, "Remove");
    assert_eq!(permitted(&h).unwrap(), ["Screw"]);
    press(&mut h, "Close");

    // The device hangs on the handle of its macro, 40 to the right of and 17.5 above its
    // lower left, and goes to "Clip" only.
    let s = &mut h.state_mut().state;
    let (device, _) = crate::macro3d_ui::tests::device_with_macro(s, tmp.path(), panel);
    s.place_generated_3d(&[device]).unwrap();
    h.run_steps(3);
    look(&mut h, Viewpoint::Top);
    let before = count(&h);
    for beside in [(400.0, 200.0), (300.0, 400.0)] {
        click_on(&mut h, panel, beside);
        assert_eq!(count(&h), before, "{beside:?}");
    }
    let lowest = |h: &Checked, from: usize| {
        let space = h.state().state.view3d.layout_space.unwrap();
        let new = p3::items_in(doc(h), space).into_iter().skip(from);
        new.map(|o| p3::world(doc(h), o).translation)
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap()
    };
    click_on(&mut h, panel, (203.0, 202.0));
    assert!(count(&h) > before, "{}", h.state().state.status);
    let clip = on(&h, panel, (200.0, 200.0));
    let at = lowest(&h, before);
    assert!((at.x - (clip.x - 40.0)).abs() < 1e-3, "{at:?}");
    assert!((at.y - (clip.y - 17.5)).abs() < 1e-3, "{at:?}");

    // Without the extended handle logic it goes anywhere.
    h.state_mut().state.cancel_tool3d();
    h.state_mut().run("edit.undo", &mut ActionContext::new());
    h.run_steps(3);
    let s = &mut h.state_mut().state;
    s.place_generated_3d(&[device]).unwrap();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, "Extended handle logic")
        .click();
    h.run_steps(3);
    let before = count(&h);
    click_on(&mut h, panel, (300.0, 400.0));
    assert!(count(&h) > before, "{}", h.state().state.status);
}

#[test]
fn a_device_goes_to_a_grid_a_mounting_point_or_the_surface_as_chosen() {
    // P3D-018, P3D-030: what lies at the spot clicked is listed.
    use seized_core::command::Change;
    use seized_core::logic3d as lg;
    use seized_core::object::Object;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let grid = {
        let s = doc(&h).get(panel).unwrap();
        lg::mounting_grid(s, "G", (103.0, 104.0), (50.0, 70.0), (4, 3)).unwrap()
    };
    let devices: Vec<Object> = (0..4)
        .map(|k| {
            let mut f = Object::new(seized_core::function::CLASS);
            f.parent = Some(h.state().state.project.as_ref().unwrap().root);
            for (key, text) in [
                (
                    seized_core::identifier::Block::Device.key(),
                    format!("K{k}"),
                ),
                (
                    seized_core::function::DEFINITION_KEY,
                    seized_core::panel_layout::PLACEMENT.to_string(),
                ),
            ] {
                f.props.insert_raw(key, 0, Value::Text(text));
            }
            f
        })
        .collect();
    let ids: Vec<ObjectId> = devices.iter().map(|d| d.id).collect();
    let c = devices.into_iter().chain([grid]).map(Change::Insert);
    let c = c.collect();
    h.state_mut().state.commit_3d("setup", c).unwrap();
    command(&mut h, "Mounting aids", "Mounting point");
    option(&mut h, "Angle", 90.0);
    click_on(&mut h, panel, (400.0, 600.0));
    h.state_mut().state.cancel_tool3d();

    let s = &mut h.state_mut().state;
    s.tools3d.arrangement.mode = PlacingMode::Individual;
    s.place_generated_3d(&ids).unwrap();
    h.run_steps(3);
    // P3D-018: the size of a device whose part has none.
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    let title = "Several elements lie here";
    let newest = |h: &Checked| {
        let space = h.state().state.view3d.layout_space.unwrap();
        let o = p3::items_in(doc(h), space).last().unwrap().id;
        let w = p3::world(doc(h), doc(h).get(o).unwrap());
        let to = lg::world(doc(h), doc(h).get(panel).unwrap()).inverse();
        let (at, x) = (
            to.apply(w.translation),
            to.apply_direction(w.apply_direction(v3(1.0, 0.0, 0.0))),
        );
        ((at.x, at.y), (x.x, x.y))
    };
    let near = |a: (f64, f64), b: (f64, f64)| {
        assert!(
            (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3,
            "{a:?} {b:?}"
        );
    };
    let before = count(&h);
    // On the grid: the first entry, and from then on without asking.
    click_on(&mut h, panel, (160.0, 180.0));
    assert!(h.query_by_label(title).is_some());
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(count(&h), before + 1, "{}", h.state().state.status);
    near(newest(&h).0, (153.0, 174.0));
    click_on(&mut h, panel, (250.0, 110.0));
    assert!(h.query_by_label(title).is_none());
    assert_eq!(count(&h), before + 2, "{}", h.state().state.status);
    near(newest(&h).0, (253.0, 104.0));
    // Anywhere on the surface again, and a mounting point turns the device.
    let (surface, _) = h.state().state.tools3d.snap_on.unwrap();
    h.state_mut().state.tools3d.snap_on = Some((surface, None));
    h.run_steps(2);
    click_on(&mut h, panel, (400.0, 600.0));
    assert!(h.query_by_label(title).is_some());
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(count(&h), before + 3, "{}", h.state().state.status);
    let (at, x) = newest(&h);
    near(at, (400.0, 600.0));
    assert!(x.0.abs() < 1e-6 && x.1.abs() > 0.999, "turned {x:?}");
    click_on(&mut h, panel, (200.0, 400.0));
    assert_eq!(count(&h), before + 4, "{}", h.state().state.status);
    near(newest(&h).0, (200.0, 400.0));
}

#[test]
fn a_panel_is_hung_below_the_one_it_is_put_on_only_when_asked_to() {
    // P3D-013: Integrate into enclosure hierarchy, while placing and afterwards.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let base = doc(&h).get(panel).unwrap().parent.unwrap();
    let space = h.state().state.view3d.layout_space.unwrap();
    let option = "Integrate into enclosure hierarchy";
    let tick = |h: &mut Checked| {
        h.get_by_role_and_label(Role::CheckBox, option).click();
        h.run_steps(3);
    };
    h.state_mut().state.logic_ui.mechanics.panel = (100.0, 100.0, 3.0);
    command(&mut h, "Place", "Free mounting panel");
    tick(&mut h);
    click_on(&mut h, panel, (200.0, 300.0));
    h.state_mut().state.cancel_tool3d();
    h.run_steps(3);
    let items = p3::items_in(doc(&h), space);
    let new = items.iter().find(|o| o.parent == Some(base)).unwrap().id;
    let at = |h: &Checked| p3::world(doc(h), doc(h).get(new).unwrap()).translation;
    let start = at(&h);
    assert!((start - on(&h, panel, (200.0, 300.0))).length() < 1e-3);

    // Picked up again it stays below the panel, unless that is unticked.
    let move_by = |h: &mut Checked, untick: bool, to: (f64, f64)| {
        let s = &mut h.state_mut().state;
        s.selection3d = vec![new];
        s.start_tool3d(Command::Move).unwrap();
        h.run_steps(3);
        if untick {
            tick(h);
        }
        let from = at(h);
        click(h, from);
        click_on(h, panel, to);
        h.state_mut().state.cancel_tool3d();
        h.run_steps(3);
    };
    move_by(&mut h, false, (300.0, 300.0));
    assert_eq!(doc(&h).get(new).unwrap().parent, Some(base));
    assert!(
        (at(&h) - start - v3(100.0, 0.0, 0.0)).length() < 1e-2,
        "{:?}",
        at(&h)
    );
    move_by(&mut h, true, (300.0, 400.0));
    let status = h.state().state.status.clone();
    assert_eq!(doc(&h).get(new).unwrap().parent, Some(space), "{status}");
    assert!((at(&h).x - start.x - 100.0).abs() < 1e-2, "{:?}", at(&h));

    // By the offset from where it is, without a click.
    let before = at(&h);
    let s = &mut h.state_mut().state;
    s.selection3d = vec![new];
    s.start_tool3d(Command::Move).unwrap();
    s.tools3d.offset = (5.0, -10.0, 0.0);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Move by offset")
        .click();
    h.run_steps(3);
    let moved = at(&h) - before;
    assert!((moved - v3(5.0, -10.0, 0.0)).length() < 1e-6, "{moved:?}");
    assert!(h.state().state.tools3d.running.is_none());
}

#[test]
fn an_enclosure_is_exchanged_for_the_macro_variant_chosen() {
    // P3D-042: the part, the variant of its macro, and the list of what has no place.
    use seized_core::command::Change;
    use seized_core::{exchange3d as x3, part_macro as pm, parts};
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    let space = s.new_layout_space().unwrap();
    // Variant A without a mounting panel, variant B whole.
    let size = (600.0, 300.0, 700.0);
    let enclosure = s
        .place_enclosure(space, size, EnclosureType::Component)
        .unwrap();
    let file = tmp.path().join("macros").join("Box.sschlm");
    let handle = seized_geom::model3d::Rigid::IDENTITY;
    s.write_3d_macro(space, &[enclosure], &file, &handle, ('B', "Whole"), false)
        .unwrap();
    let panels = |s: &crate::state::AppState| -> Vec<ObjectId> {
        let doc = &s.session().unwrap().doc;
        let items = p3::items_in(doc, space).into_iter();
        let panels = items.filter(|o| m3::panel_size(o).is_some());
        panels.map(|o| o.id).collect()
    };
    let panel = panels(s)[0];
    s.delete_items_3d(&[panel]).unwrap();
    s.write_3d_macro(space, &[enclosure], &file, &handle, ('A', "Bare"), false)
        .unwrap();
    s.delete_items_3d(&[enclosure]).unwrap();

    let size = (800.0, 300.0, 1000.0);
    let enclosure = s
        .place_enclosure(space, size, EnclosureType::Component)
        .unwrap();
    let on = crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space)[0].0;
    let points = ((100.0, 200.0), (300.0, 200.0));
    let rail = LengthKind::MountingRail;
    let rail = s.place_length_item(on, rail, (35.0, 7.5), points).unwrap();
    s.create_parts_database(&tmp.path().join("Parts")).unwrap();
    let db = s.parts.as_mut().unwrap();
    let (part, c) = parts::new_part(&db.session.doc, db.root, "Box", "").unwrap();
    let file = Value::Text(file.display().to_string());
    let c = vec![c, Change::set(part, pm::GRAPHICAL_KEY, file)];
    db.session.commit("p", c).unwrap();

    let mut exchange = |variant: &str| {
        let s = &mut h.state_mut().state;
        s.ask_exchange_enclosures(&[enclosure, rail]).unwrap();
        let chooser = s.exchange3d.as_mut().unwrap().chooser.as_mut().unwrap();
        chooser.sel = Some(crate::parts_editor::Sel::Record(part));
        h.run_steps(4);
        h.get_by_role_and_label(Role::Button, "OK").click();
        h.run_steps(4);
        h.get_by_label(variant).click();
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, "OK").click();
        h.run_steps(4);
        let s = &h.state().state;
        assert!(s.exchange3d.is_none());
        let doc = &s.session().unwrap().doc;
        let holder = doc.get(doc.get(rail).unwrap().parent.unwrap()).unwrap();
        (x3::is_misplaced(holder), panels(s).len(), s.status.clone())
    };
    assert_eq!(exchange("B  Whole"), (false, 1, String::new()));
    let (misplaced, panels, status) = exchange("A  Bare");
    assert!(misplaced && panels == 0);
    assert!(status.contains("Mounting rail"), "{status}");
}

#[test]
fn a_layout_space_has_a_window_of_its_own_and_commands_go_to_the_one_clicked() {
    // P3D-004, Open in new window.
    use crate::dock::Tab;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    let mut spaces = Vec::new();
    for _ in 0..2 {
        let space = s.new_layout_space().unwrap();
        let size = (600.0, 300.0, 700.0);
        let kind = EnclosureType::Component;
        spaces.push((space, s.place_enclosure(space, size, kind).unwrap()));
    }
    let [(one, box1), (two, box2)] = spaces[..] else {
        unreachable!()
    };
    s.open_layout_space(one).unwrap();
    s.selection3d = vec![box1];
    s.open_layout_space_window(two).unwrap();
    h.run_steps(4);
    let s = &h.state().state;
    assert!(
        !s.dock
            .find_tab(&Tab::LayoutSpace(two))
            .unwrap()
            .surface
            .is_main()
    );
    assert_eq!(s.view3d.layout_space, Some(two));
    assert_eq!(s.views3d[&None].layout_space, Some(one), "both show");
    h.get_by_label("3D view – 2");

    // A command started in the window ends when the other view is clicked, and a click there
    // selects there.
    command(&mut h, "Place", "Mounting rail");
    assert!(h.state().state.tools3d.running.is_some());
    let window = h
        .state()
        .state
        .dock
        .find_tab(&Tab::LayoutSpace(two))
        .unwrap();
    let state = &mut h.state_mut().state;
    let w = state.dock.get_window_state_mut(window.surface).unwrap();
    w.set_position(egui::pos2(0.0, 150.0))
        .set_size(egui::vec2(420.0, 400.0));
    h.run_steps(4);
    let middle = |s: &AppState, slot| {
        let view = if s.active_view3d == slot {
            &s.view3d
        } else {
            &s.views3d[&slot]
        };
        view.on_screen(v3(300.0, 150.0, 350.0))
    };
    // The body clicked, of that enclosure.
    let within = |s: &AppState, enclosure| {
        let doc = &s.session().unwrap().doc;
        let [id] = s.selection3d[..] else {
            return false;
        };
        id == enclosure || doc.get(id).unwrap().parent == Some(enclosure)
    };
    let press = |h: &mut Checked, at| {
        h.hover_at(at);
        h.run_steps(2);
        button(h, at, true, egui::Modifiers::NONE);
        h.run_steps(1);
        button(h, at, false, egui::Modifiers::NONE);
        h.run_steps(3);
    };
    let at = middle(&h.state().state, None);
    press(&mut h, at);
    let s = &h.state().state;
    assert_eq!((s.active_view3d, s.view3d.layout_space), (None, Some(one)));
    assert!(s.tools3d.running.is_none());
    assert!(within(s, box1), "{:?}", s.selection3d);
    let at = middle(s, Some(two));
    press(&mut h, at);
    assert_eq!(h.state().state.active_view3d, Some(two));
    assert!(within(&h.state().state, box2));
    let idle = "Click an item to select it, drag a frame to select several";
    assert!(
        h.query_by_label(idle).is_some(),
        "nothing selected in the other view"
    );

    // Opened again it is the same window; deleted, the window closes.
    let s = &mut h.state_mut().state;
    s.open_layout_space(one).unwrap();
    s.open_layout_space(two).unwrap();
    assert_eq!(s.active_view3d, Some(two));
    s.delete_layout_spaces(&[two]).unwrap();
    h.run_steps(3);
    let s = &h.state().state;
    assert!(s.dock.find_tab(&Tab::LayoutSpace(two)).is_none());
    assert_eq!((s.view3d.layout_space, s.views3d.len()), (Some(one), 0));
}

#[test]
fn numbers_typed_over_the_view_go_into_an_input_box_beside_the_mouse() {
    // GED-013 in 3D, and the setting that keeps the box open.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    look(&mut h, Viewpoint::Top);
    command(&mut h, "Place", "Mounting rail");
    let over = on(&h, panel, (300.0, 400.0));
    let at = point(&mut h, over);
    let input = |h: &Checked| h.state().state.tools3d.input.clone();
    assert_eq!(input(&h), None);
    let typed = |h: &mut Checked, text: &str| {
        for c in text.chars() {
            h.input_mut().events.push(egui::Event::Text(c.into()));
            h.run_steps(2);
        }
    };
    // The 1 is a view key too, not while a command waits for a value.
    let view = h.state().state.view3d.camera.view;
    h.key_press(egui::Key::Num1);
    typed(&mut h, "100 2");
    assert_eq!(input(&h).unwrap().text, "100 2");
    assert_eq!(h.state().state.view3d.camera.view, view);
    let hint = h.get_all_by_value("100 2").next().unwrap().rect();
    assert!(
        hint.min.distance(at) < 120.0,
        "beside the mouse: {hint:?} {at:?}"
    );

    // Esc closes the box, the command goes on; again it ends the command.
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(input(&h), None);
    assert!(h.state().state.tools3d.running.is_some());
    typed(&mut h, "100 200");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    // The second value can follow at once.
    typed(&mut h, "0<250");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let rails = doc(&h).iter().filter(|o| m3::length_kind(o).is_some());
    let lengths: Vec<f64> = rails.map(m3::length_of).collect();
    assert_eq!(lengths, [250.0]);
    assert_eq!(input(&h), None, "after the last value");

    h.get_by_role_and_label(Role::CheckBox, "Input box").click();
    h.run_steps(3);
    let running = h.state().state.tools3d.running.is_some();
    if !running {
        command(&mut h, "Place", "Mounting rail");
    }
    assert_eq!(input(&h).unwrap().text, "", "open without typing");
    point(&mut h, over);
    typed(&mut h, "5");
    assert_eq!(input(&h).unwrap().text, "5");
}

#[test]
fn mounting_surfaces_are_chosen_with_tab_and_exchanged() {
    // P3D-042 AC: two panels' surfaces with the Tab preview, the devices are swapped.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, first) = with_panel(tmp.path());
    let ids = two_devices(&mut h, first, (100.0, 600.0), 40.0);
    let panel1 = doc(&h).get(first).unwrap().parent.unwrap();
    let s = &mut h.state_mut().state;
    let space = s.view3d.layout_space.unwrap();
    let far = Rigid {
        translation: v3(1000.0, 0.0, 0.0),
        rotation: Quat::IDENTITY,
    };
    let panel2 = s
        .place_free_panel_at(space, &far, (600.0, 800.0, 3.0))
        .unwrap();
    h.run_steps(3);
    let panels = |h: &Checked| -> Vec<Option<ObjectId>> {
        ids.iter()
            .map(|id| doc(h).get(*id).unwrap().parent)
            .collect()
    };
    let world = |h: &Checked, id| p3::world(doc(h), doc(h).get(id).unwrap()).translation;
    let before = world(&h, ids[0]);
    look(&mut h, Viewpoint::SouthWest);
    command(&mut h, "Mounting aids", "Exchange mounting surface");
    let over = on(&h, first, (400.0, 300.0));
    point(&mut h, over);
    let previewed = |h: &Checked| {
        let id = h.state().state.tools3d.previewed;
        id.and_then(|id| doc(h).get(id).unwrap().parent)
    };
    // The devices' fronts are passed over: two surfaces, round and back.
    let mut seen = Vec::new();
    for _ in 0..3 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        seen.push(previewed(&h).expect("a surface previewed"));
    }
    assert_eq!(seen[0], seen[2]);
    assert_eq!(
        seen[..2].iter().collect::<std::collections::HashSet<_>>(),
        [panel1, panel2].iter().collect()
    );
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(previewed(&h), Some(seen[1]));
    assert_eq!(h.ctx.memory(|m| m.focused()), None, "Tab stays in the view");
    while previewed(&h) != Some(panel1) {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
    }
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(previewed(&h), Some(panel2), "not with itself");
    assert_eq!(panels(&h), [Some(panel1); 2], "a preview only");
    h.key_press(egui::Key::Space);
    h.run_steps(4);
    assert_eq!(panels(&h), [Some(panel2); 2], "{}", h.state().state.status);
    let by = world(&h, ids[0]) - before;
    assert!((by - v3(1000.0, 0.0, 0.0)).length() < 1e-6, "{by:?}");

    // With clicks: on a device it means the surface the device stands on.
    command(&mut h, "Mounting aids", "Exchange mounting surface");
    let device = {
        let body = h.state().state.view3d.picker.body(ids[0]).unwrap();
        let (lo, hi) = body.bounds().unwrap();
        body.at
            .apply(v3((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, hi.z))
    };
    click(&mut h, device);
    let picks = &h.state().state.tools3d.running.as_ref().unwrap().picks;
    let surface = picks[0].surface.unwrap().0;
    assert_eq!(doc(&h).get(surface).unwrap().parent, Some(panel2));
    click_on(&mut h, first, (400.0, 300.0));
    assert_eq!(panels(&h), [Some(panel1); 2], "{}", h.state().state.status);
}

#[test]
fn a_simplified_layout_space_draws_a_rail_as_a_cuboid_that_is_still_picked() {
    // P3D-011, GED-050: the switch on the layout space, and the user's setting.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    command(&mut h, "Place", "Mounting rail");
    click_on(&mut h, panel, (100.0, 300.0));
    click_on(&mut h, panel, (500.0, 300.0));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    let space = h.state().state.view3d.layout_space.unwrap();
    let rail = p3::items_in(doc(&h), space)[1].id;
    let cuboids = |h: &Checked| {
        let view = &h.state().state.view3d;
        assert!(view.labels.is_empty(), "a rail's cuboid has no name");
        // Each block has its box and its place in the key.
        view.items_key.iter().filter(|k| k.0 == "block").count() / 2
    };
    assert_eq!(cuboids(&h), 0);
    command(&mut h, "Tools", "Simplified representation");
    h.run_steps(3);
    assert_eq!(cuboids(&h), 1);
    click_on(&mut h, panel, (300.0, 300.0));
    assert_eq!(h.state().state.selection3d, vec![rail]);
    // The user wants rails in full.
    let s = &mut h.state_mut().state;
    s.set_setting(vs::SIMPLIFIED_MACROS_SETTING, Value::Bool(false))
        .unwrap();
    h.run_steps(3);
    assert_eq!(cuboids(&h), 0);
    command(&mut h, "Tools", "Simplified representation");
    assert!(!seized_core::simplified3d::is_on(doc(&h), space));
}

/// A part of the parts database in use, with its width, height and depth and more values.
fn sized_part(
    h: &mut Checked,
    number: &str,
    size: [f64; 3],
    more: &[(&str, seized_core::value::Value)],
) -> ObjectId {
    use seized_core::value::Value;
    let db = h.state_mut().state.parts.as_mut().unwrap();
    let (id, c) = seized_core::parts::new_part(&db.session.doc, db.root, number, "").unwrap();
    let mut changes = vec![c];
    let keys = [
        seized_core::part_data::WIDTH_KEY,
        seized_core::part_data::HEIGHT_KEY,
        seized_core::devices3d::PART_DEPTH_KEY,
    ];
    let sizes = keys.iter().zip(size).map(|(k, v)| (*k, Value::Dec(v)));
    let values = sizes.chain(more.iter().cloned());
    changes.extend(values.map(|(k, v)| seized_core::command::Change::set(id, k, v)));
    db.session.commit("p", changes).unwrap();
    id
}

/// Chooses `part` for the running command.
fn choose_part_3d(h: &mut Checked, part: ObjectId) {
    h.get_by_role_and_label(Role::Button, "Part…").click();
    h.run_steps(4);
    let (_, chooser) = h.state_mut().state.tools3d.part_chooser.as_mut().unwrap();
    chooser.sel = Some(crate::parts_editor::Sel::Record(part));
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert!(h.state().state.tools3d.part_chooser.is_none());
}

#[test]
fn an_enclosure_is_placed_from_its_part_with_its_equipment() {
    // P3D-014, PART-031: size, doors and mounting panels of the part; everything in it is
    // grouped below it and moves along.
    use seized_core::part_reference as pr;
    use seized_core::part_structure as ps;
    use seized_core::value::Value;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_parts_database(&tmp.path().join("Parts")).unwrap();
    sized_part(&mut h, "DOOR", [400.0, 1000.0, 20.0], &[]);
    let part = sized_part(&mut h, "CAB", [800.0, 1000.0, 300.0], &[]);
    let db = h.state_mut().state.parts.as_mut().unwrap();
    for x in [0.0, 400.0] {
        let row = [
            (ps::DOOR_KEYS[0].0, Value::Dec(x)),
            (ps::DOOR_KEYS[3].0, Value::Text("DOOR".into())),
        ];
        let (_, c) = ps::DOORS.add(&db.session.doc, part, &row);
        db.session.commit("d", vec![c]).unwrap();
    }
    let was: Vec<ObjectId> = doc(&h).iter().map(|o| o.id).collect();
    command(&mut h, "Place", "Enclosure");
    choose_part_3d(&mut h, part);
    h.get_by_role_and_label(Role::CheckBox, "Integrate into enclosure hierarchy")
        .click();
    h.run_steps(3);
    assert_eq!(
        h.state().state.logic_ui.mechanics.enclosure,
        (800.0, 300.0, 1000.0)
    );
    // By its rear right corner.
    let spot = on(&h, panel, (500.0, 400.0));
    point(&mut h, spot);
    h.run_steps(2);
    h.key_press(egui::Key::A);
    h.run_steps(2);
    h.key_press(egui::Key::A);
    h.run_steps(2);
    click_on(&mut h, panel, (500.0, 400.0));
    let status = h.state().state.status.clone();
    h.state_mut().state.cancel_tool3d();
    h.run_steps(3);
    let d = doc(&h);
    let new = |o: &&seized_core::object::Object| !was.contains(&o.id);
    let made = d
        .iter()
        .find(|o| new(o) && seized_core::exchange3d::is_enclosure(o));
    let made = made.unwrap_or_else(|| panic!("{status}"));
    let id = made.id;
    let stands = p3::world(d, made).translation;
    let corner = on(&h, panel, (500.0, 400.0)) - v3(800.0, 300.0, 0.0);
    assert!((stands - corner).length() < 1e-3, "{stands:?}");
    assert_eq!(pr::rows(d, id)[0].number, "CAB");
    let doors: Vec<_> = d
        .children(id)
        .filter(|o| o.text(seized_core::function::DEFINITION_KEY) == m3::DOOR_DEFINITION)
        .collect();
    assert_eq!(doors.len(), 2);
    assert_eq!(pr::rows(d, doors[0].id)[0].number, "DOOR");
    // The check for overlaps finds nothing to refuse in it.
    let space = h.state().state.view3d.layout_space.unwrap();
    let state = &h.state().state;
    let bounds = |o: &seized_core::object::Object| state.item_bounds(d, o);
    let hits = seized_core::collision3d::collisions(d, space, &bounds, false);
    let own = |x: &ObjectId| d.subtree(id).contains(x);
    assert!(!hits.iter().any(|(a, b)| own(a) && own(b)), "{hits:?}");
}

#[test]
fn panels_and_rails_are_placed_from_their_parts() {
    // P3D-015, P3D-016: in the size the part says, which they carry.
    use seized_core::part_reference as pr;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_parts_database(&tmp.path().join("Parts")).unwrap();
    let plate = sized_part(&mut h, "PLATE", [120.0, 90.0, 2.0], &[]);
    let duct = sized_part(&mut h, "DUCT", [2000.0, 50.0, 70.0], &[]);
    let newest = |h: &Checked, was: &[ObjectId]| {
        let d = doc(h);
        let space = h.state().state.view3d.layout_space.unwrap();
        let items = p3::items_in(d, space);
        let new = items.iter().find(|o| !was.contains(&o.id));
        new.unwrap_or_else(|| panic!("{}", h.state().state.status))
            .id
    };
    let all = |h: &Checked| -> Vec<ObjectId> { doc(h).iter().map(|o| o.id).collect() };

    let was = all(&h);
    command(&mut h, "Place", "Free mounting panel");
    choose_part_3d(&mut h, plate);
    h.get_by_role_and_label(Role::CheckBox, "Integrate into enclosure hierarchy")
        .click();
    h.run_steps(3);
    click_on(&mut h, panel, (200.0, 500.0));
    h.state_mut().state.cancel_tool3d();
    h.run_steps(3);
    let id = newest(&h, &was);
    let o = doc(&h).get(id).unwrap();
    assert_eq!(m3::panel_size(o), Some((120.0, 90.0, 2.0)));
    assert_eq!(pr::rows(doc(&h), id)[0].number, "PLATE");

    let was = all(&h);
    command(&mut h, "Place", "Wire duct");
    choose_part_3d(&mut h, duct);
    click_on(&mut h, panel, (100.0, 200.0));
    click_on(&mut h, panel, (400.0, 200.0));
    let id = newest(&h, &was);
    let o = doc(&h).get(id).unwrap();
    assert_eq!(m3::profile_of(o), (50.0, 70.0));
    assert_eq!(pr::rows(doc(&h), id)[0].number, "DUCT");
    // As long as this one, half way to another one below it, and of the same part.
    let below = h.state_mut().state.place_length_item(
        panel,
        LengthKind::WireDuct,
        (50.0, 70.0),
        ((100.0, 50.0), (300.0, 50.0)),
    );
    let below = below.unwrap();
    h.run_steps(3);
    let was = all(&h);
    let middle = h.state_mut().state.place_centred(id, below).unwrap();
    assert!(!was.contains(&middle));
    let o = doc(&h).get(middle).unwrap();
    assert_eq!(m3::length_of(o), 300.0);
    assert_eq!(place_of(&h, middle), (100.0, 100.0));
    assert_eq!(pr::rows(doc(&h), middle)[0].number, "DUCT");
    // Without a part the next one has none.
    h.get_by_role_and_label(Role::Button, "No part").click();
    h.run_steps(3);
    let was = all(&h);
    click_on(&mut h, panel, (100.0, 300.0));
    click_on(&mut h, panel, (400.0, 300.0));
    let id = newest(&h, &was);
    assert!(pr::rows(doc(&h), id).is_empty());
}

#[test]
fn a_surface_the_mouse_rests_on_is_kept_until_it_is_released() {
    // P3D-012: automatic activation, and Go to for another surface.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, left) = with_panel(tmp.path());
    let s = &mut h.state_mut().state;
    let space = s.view3d.layout_space.unwrap();
    let beside = seized_core::edit3d::shift(v3(700.0, 0.0, 0.0));
    s.place_free_panel_at(space, &beside, (600.0, 800.0, 3.0))
        .unwrap();
    h.run_steps(4);
    look(&mut h, Viewpoint::Top);
    let right = surface(&h, "MP2");
    let under = |h: &Checked| {
        let r = h.state().state.tools3d.running.as_ref().unwrap();
        r.under.and_then(|p| p.surface).map(|s| s.0)
    };
    command(&mut h, "Place", "Mounting rail");
    let (at_left, at_right) = (on(&h, left, (200.0, 300.0)), on(&h, right, (200.0, 300.0)));
    // Passing over a surface activates nothing.
    point(&mut h, at_left);
    assert_eq!(h.state().state.tools3d.held_surface, None);
    point(&mut h, at_right);
    assert_eq!(under(&h), Some(right));
    point(&mut h, at_left);
    h.run_steps(6);
    assert_eq!(h.state().state.tools3d.held_surface, Some(left));
    point(&mut h, at_right);
    assert_eq!(under(&h), Some(left));
    h.get_by_label("Release surface").click();
    h.run_steps(2);
    point(&mut h, at_right);
    assert_eq!(under(&h), Some(right));
    h.run_steps(6);
    assert_eq!(h.state().state.tools3d.held_surface, Some(right));
    // Go to (graphic) on another node, and the command goes on.
    let panel = doc(&h).get(left).unwrap().parent.unwrap();
    h.state_mut().state.go_to_items_3d(&[panel]).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().state.tools3d.held_surface, None);
    assert!(h.state().state.tools3d.running.is_some());
}

/// An item drawn by `model`, put on `surface` with its origin at `at`.
fn put_model(
    h: &mut Checked,
    surface: ObjectId,
    model: &seized_geom::model3d::Model,
    at: (f64, f64),
) -> ObjectId {
    let id = h
        .state_mut()
        .state
        .place_built("Place", |doc, store| {
            let s = doc.get(surface).unwrap();
            let on = p3::placement(s).then_inner(&seized_core::edit3d::shift(v3(at.0, at.1, 0.0)));
            let o = p3::new_item(s.parent.unwrap(), "U", &store(model)?, &on, "");
            Ok((o.id, vec![seized_core::command::Change::Insert(o)]))
        })
        .unwrap();
    h.run_steps(4);
    id
}

/// The mounting surfaces of `item`.
fn surfaces_of(h: &Checked, item: ObjectId) -> Vec<ObjectId> {
    use seized_core::logic3d::{self as lg, Kind};
    lg::of_item(doc(h), item)
        .into_iter()
        .filter(|o| lg::kind(o) == Some(Kind::MountingSurface))
        .map(|o| o.id)
        .collect()
}

#[test]
fn a_surface_is_defined_while_placing_and_faces_in_one_plane_are_merged_when_asked() {
    // P3D-027: a U of three cuboids, the tops of its legs in one plane.
    use seized_geom::model3d::Model;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let leg = Model::cuboid(v3(0.0, 0.0, 0.0), v3(100.0, 400.0, 100.0));
    let mut u = leg.clone();
    u.append(&Model::cuboid(v3(100.0, 0.0, 0.0), v3(300.0, 400.0, 20.0)));
    u.append(&Model::cuboid(v3(300.0, 0.0, 0.0), v3(400.0, 400.0, 100.0)));
    let item = put_model(&mut h, panel, &u, (100.0, 100.0));
    look(&mut h, Viewpoint::Top);
    let top = |h: &Checked, x: f64| on(h, panel, (100.0 + x, 300.0)) + v3(0.0, 0.0, 100.0);
    command(&mut h, "Place", "Mounting rail");
    command(&mut h, "Mounting aids", "Mounting surface");
    let left = top(&h, 50.0);
    click(&mut h, left);
    assert!(h.query_by_label("Merge surfaces").is_some());
    assert!(surfaces_of(&h, item).is_empty());
    h.get_by_label("No").click();
    h.run_steps(3);
    let one = surfaces_of(&h, item);
    assert_eq!(one.len(), 1);
    let size = |h: &Checked, id| ar::size_of(doc(h).get(id).unwrap());
    assert_eq!(size(&h, one[0]), (100.0, 400.0));
    // The rail is still in hand and starts on the new surface; no dialog came between.
    assert!(h.state().state.dialog.is_none());
    let running = |h: &Checked| h.state().state.tools3d.running.clone().unwrap();
    assert!(matches!(running(&h).command, Command::Length(_)));
    click(&mut h, left);
    assert_eq!(running(&h).picks[0].surface.unwrap().0, one[0]);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().state.tools3d.running.is_none());
    // By itself: all of them, then its properties.
    command(&mut h, "Mounting aids", "Mounting surface");
    let right = top(&h, 350.0);
    click(&mut h, right);
    h.get_by_label("Yes").click();
    h.run_steps(3);
    let all = surfaces_of(&h, item);
    let merged = all.into_iter().find(|id| *id != one[0]).unwrap();
    assert_eq!(size(&h, merged), (400.0, 400.0));
    assert!(h.state().state.dialog.is_some());
}

#[test]
fn a_mounting_surface_is_selected_by_its_outline_while_the_aids_show() {
    // P3D-033.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    look(&mut h, Viewpoint::Top);
    let edge = on(&h, panel, (0.0, 300.0));
    click(&mut h, edge);
    let item = doc(&h).get(panel).unwrap().parent.unwrap();
    assert_ne!(h.state().state.selection3d, [panel]);
    h.state_mut().state.view3d.show_aids = true;
    h.run_steps(3);
    let edge = on(&h, panel, (0.0, 350.0));
    click(&mut h, edge);
    assert_eq!(h.state().state.selection3d, [panel]);
    click_on(&mut h, panel, (300.0, 300.0));
    assert_eq!(h.state().state.selection3d, [item]);
    click(&mut h, edge);
    h.state_mut().state.delete_selected_3d().unwrap();
    assert!(doc(&h).get(panel).is_none() && doc(&h).get(item).is_some());
}

#[test]
fn an_item_has_a_property_arrangement_bound_to_its_definition_and_shows_its_templates() {
    // P3D-045, DEV-040, DEV-053.
    use seized_core::component as cp;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let first = rail(&mut h, panel, 200.0, (100.0, 400.0));
    let second = rail(&mut h, panel, 500.0, (100.0, 400.0));
    let shown = |h: &Checked, id| -> Vec<String> {
        let a = cp::arrangements(doc(h), doc(h).get(id).unwrap()).unwrap();
        a.shown.properties.into_iter().map(|p| p.property).collect()
    };
    // The default: what the layout space labels its items with.
    let space = h.state().state.view3d.layout_space.unwrap();
    let labels = seized_core::command::Change::set(
        space,
        seized_core::layout_space::LABELS_KEY,
        Value::Text("item_description\npart_number".into()),
    );
    h.state_mut()
        .state
        .commit_3d("Labels", vec![labels])
        .unwrap();
    assert_eq!(shown(&h, first), ["item_description", "part_number"]);
    h.state_mut().state.layout_space_properties(first);
    h.run_steps(3);
    h.get_by_label("Function templates").click();
    h.run_steps(2);
    assert!(h.query_by_label("The item has no part").is_some());
    h.get_by_label("Display").click();
    h.run_steps(2);
    let Some(crate::state::Dialog::Component(d)) = h.state_mut().state.dialog.as_mut() else {
        panic!("no properties");
    };
    let display = d.display.as_mut().unwrap();
    display.arrangement.properties.truncate(1);
    let (subject, one) = (
        display.symbol.clone(),
        display.arrangement.properties.clone(),
    );
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert_eq!(shown(&h, first), ["item_description"]);
    assert_eq!(shown(&h, second).len(), 2);
    // Reset, then one saved as the default for all rails, not for the panel.
    h.state_mut().state.selection3d = vec![first];
    h.state_mut()
        .run("edit.reset_property_arrangement", &mut Default::default());
    assert_eq!(shown(&h, first).len(), 2);
    let root = h.state().state.project.as_ref().unwrap().root;
    let save =
        seized_core::project_arrangements::save(doc(&h), root, "Rails", &subject, &one, true);
    h.state_mut()
        .state
        .commit_3d("Save", save.unwrap())
        .unwrap();
    let of_panel = doc(&h).get(panel).unwrap().parent.unwrap();
    assert_eq!((shown(&h, first).len(), shown(&h, second).len()), (1, 1));
    assert_eq!(shown(&h, of_panel).len(), 2);
}

#[test]
fn a_layer_of_its_own_hides_items_of_the_layout_space() {
    // PDAT-018: a whole layout space or what is selected there; PDAT-014: hidden with it.
    use crate::layer_ui::Scope;
    use seized_core::layers;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let one = rail(&mut h, panel, 200.0, (100.0, 400.0));
    let layer = h.state_mut().state.new_layer().unwrap();
    let s = &mut h.state_mut().state;
    s.selection3d = vec![one];
    let to = |s: &mut crate::state::AppState, scope, from, to| s.reassign_layer(scope, from, to);
    assert_eq!(
        to(s, Scope::SpaceSelection, layers::GRAPHICS_3D, layer),
        Ok(1)
    );
    s.set_layer(layer, layers::VISIBLE_KEY, Some(Value::Bool(false)))
        .unwrap();
    h.run_steps(3);
    assert!(h.state().state.view3d.picker.body(one).is_none());
    let s = &mut h.state_mut().state;
    assert_eq!(to(s, Scope::Space, layer, layers::GRAPHICS_3D), Ok(1));
    h.run_steps(3);
    assert!(h.state().state.view3d.picker.body(one).is_some());
    assert_eq!(
        to(
            &mut h.state_mut().state,
            Scope::Space,
            layers::GRAPHICS_3D,
            layer
        ),
        Ok(2),
        "the rail and its panel"
    );
}

/// Gives device `function` part `number` of the parts database.
fn give_part(h: &mut Checked, function: ObjectId, number: &str) {
    use seized_core::part_reference as pr;
    let s = &mut h.state_mut().state;
    let db = s.parts.as_ref().unwrap().session.doc.clone();
    let project = s.project.as_mut().unwrap();
    let wanted = [(number.to_string(), String::new())];
    let mut changes = pr::store_parts(&project.session.doc, &db, &wanted).unwrap();
    changes.extend(pr::new_references(function, &[pr::Row::new(number, "")]).unwrap());
    project.session.commit_system("part", changes).unwrap();
}

fn part_numbers(h: &Checked, items: &[ObjectId]) -> Vec<String> {
    use seized_core::placement3d as p3;
    let part = |id: &ObjectId| p3::part_of(doc(h), doc(h).get(*id).unwrap());
    let number = |p: &seized_core::object::Object| p.text(seized_core::parts::NUMBER_KEY).into();
    items
        .iter()
        .map(|id| part(id).map_or(String::new(), number))
        .collect()
}

fn mounted(h: &Checked, device: ObjectId) -> seized_core::devices3d::Mounted {
    let groups = h.state().state.mounting_devices();
    let mut all = groups.into_iter().flat_map(|g| g.devices);
    all.find(|d| d.id == device).unwrap()
}

#[test]
fn an_assembly_can_be_placed_in_separate_parts() {
    // PART-023: a main switch split between the panel and the door.
    use seized_core::part_structure as ps;
    use seized_core::value::Value;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let parts = tmp.path().join("Parts");
    h.state_mut().state.create_parts_database(&parts).unwrap();
    sized_part(&mut h, "SWITCH", [60.0, 80.0, 70.0], &[]);
    sized_part(&mut h, "HANDLE", [40.0, 40.0, 30.0], &[]);
    use seized_core::format::Choice;
    let kind = Value::Int(seized_core::parts::RecordType::Assembly.code());
    let more = [
        (seized_core::parts::RECORD_TYPE_KEY, kind),
        (ps::DISTRIBUTED_ASSEMBLY_KEY, Value::Bool(true)),
    ];
    let assembly = sized_part(&mut h, "SET", [60.0, 80.0, 100.0], &more);
    for number in ["SWITCH", "HANDLE"] {
        let db = h.state_mut().state.parts.as_mut().unwrap();
        let row = [(ps::POS_PART_KEY, Value::Text(number.into()))];
        let (_, c) = ps::POSITIONS.add(&db.session.doc, assembly, &row);
        db.session.commit("row", vec![c]).unwrap();
    }
    let q1 = devices(&mut h, &["Q1"])[0];
    give_part(&mut h, q1, "SET");
    h.state_mut().state.mounting_nav.selected = vec![q1];
    command(&mut h, "Place", "Place devices");
    click_on(&mut h, panel, (100.0, 200.0));
    let placed = mounted(&h, q1);
    assert_eq!(part_numbers(&h, &placed.items), ["SWITCH"]);
    assert!(placed.to_place(), "the handle is in hand");
    assert_eq!(h.state().state.mounting_nav.selected, [q1]);
    click_on(&mut h, panel, (300.0, 200.0));
    let placed = mounted(&h, q1);
    let mut numbers = part_numbers(&h, &placed.items);
    numbers.sort();
    assert_eq!(numbers, ["HANDLE", "SWITCH"]);
    assert!(!placed.to_place() && h.state().state.tools3d.running.is_none());
    // The assembly is counted once: the items have no references of their own.
    let refs = |id: &ObjectId| seized_core::part_reference::references(doc(&h), *id).len();
    assert_eq!(placed.items.iter().map(refs).sum::<usize>(), 0);
    // EDT-036: the Go to list of the device leads to both.
    let s = &mut h.state_mut().state;
    s.fill_go_to(q1, seized_core::find::GoTo::CrossReferenced)
        .unwrap();
    assert!(placed.items.iter().all(|id| s.results.go_to.contains(id)));
    // The handle deleted is to be placed again, alone.
    let handle = placed.items.iter().zip(part_numbers(&h, &placed.items));
    let handle = handle.filter(|(_, n)| n == "HANDLE").map(|(id, _)| *id);
    let handle: Vec<ObjectId> = handle.collect();
    let s = &mut h.state_mut().state;
    s.delete_items_3d(&handle).unwrap();
    let left = s.devices_to_place(&[q1]);
    let part = left[0].part(&s.session().unwrap().doc).unwrap();
    assert_eq!(
        (left.len(), part.text(seized_core::parts::NUMBER_KEY)),
        (1, "HANDLE")
    );
    s.place_unit_3d(left[0]).unwrap();
    click_on(&mut h, panel, (300.0, 500.0));
    assert!(!mounted(&h, q1).to_place());
}

#[test]
fn place_in_the_device_navigator_puts_a_mechanical_device_into_the_layout_space() {
    // FUN-015: all unplaced mechanical functions of the device, whichever is chosen.
    use seized_core::{command::Change, function};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let parts = tmp.path().join("Parts");
    h.state_mut().state.create_parts_database(&parts).unwrap();
    let functions = devices(&mut h, &["U1", "U1"]);
    let gland = "mechanics/system_accessories/system_accessories/general/cable_gland";
    let kind = |id: &ObjectId| {
        let gland = seized_core::value::Value::Text(gland.into());
        Change::set(*id, function::DEFINITION_KEY, gland)
    };
    let changes = functions.iter().map(kind).collect();
    let project = h.state_mut().state.project.as_mut().unwrap();
    project.session.commit("kind", changes).unwrap();
    for (f, number) in functions.iter().zip(["LEFT", "RIGHT"]) {
        sized_part(&mut h, number, [30.0, 30.0, 20.0], &[]);
        give_part(&mut h, *f, number);
    }
    let s = &mut h.state_mut().state;
    s.place_functions(vec![functions[1]]).unwrap();
    click_on(&mut h, panel, (100.0, 200.0));
    click_on(&mut h, panel, (200.0, 200.0));
    let device = h.state().state.devices_of(&functions)[0];
    let placed = mounted(&h, device);
    let mut numbers = part_numbers(&h, &placed.items);
    numbers.sort();
    assert_eq!(numbers, ["LEFT", "RIGHT"]);
    assert!(!placed.to_place());
}

#[test]
fn a_busbar_system_goes_between_two_clicks_as_its_part_says() {
    // P3D-017.
    use seized_core::{busbars3d as bb, value::Value};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let parts = tmp.path().join("Parts");
    h.state_mut().state.create_parts_database(&parts).unwrap();
    command(&mut h, "Place", "Busbar system");
    let text = |t: &str| Value::Text(t.into());
    sized_part(&mut h, "RAIL", [1.0, 30.0, 10.0], &[]);
    let mut values = vec![
        ("part.busbars_part_number", text("RAIL")),
        ("part.busbars_number_of_rails", Value::Int(4)),
        ("part.busbars_rail_spacing", Value::Dec(60.0)),
    ];
    let incomplete = sized_part(&mut h, "SHORT", [1.0, 1.0, 1.0], &values);
    choose_part_3d(&mut h, incomplete);
    let told = h.state().state.status.clone();
    assert!(told.contains("no distance to the mounting panel"), "{told}");
    let distance = "part.busbars_distance_between_rails_and_mounting_panel";
    values.push((distance, Value::Dec(40.0)));
    let part = sized_part(&mut h, "SYSTEM", [1.0, 1.0, 1.0], &values);
    choose_part_3d(&mut h, part);
    assert_eq!(h.state().state.place_ui.busbars.poles, 4);
    click_on(&mut h, panel, (100.0, 400.0));
    click_on(&mut h, panel, (500.0, 400.0));
    let system = doc(&h).iter().find(|o| bb::busbars_of(o).is_some());
    let system = system.unwrap().id;
    let poles = doc(&h).children(system).filter(|o| bb::is_pole(o));
    let poles: Vec<ObjectId> = poles.map(|o| o.id).collect();
    assert_eq!(part_numbers(&h, &poles), ["RAIL"; 4]);
    let length = seized_core::mechanics3d::length_of(doc(&h).get(poles[0]).unwrap());
    assert!((length - 400.0).abs() < 1e-6, "{length}");
    // A pole is made shorter alone.
    h.state_mut()
        .state
        .change_length_3d(poles[0], 300.0, false)
        .unwrap();
    let lengths = poles
        .iter()
        .map(|id| seized_core::mechanics3d::length_of(doc(&h).get(*id).unwrap()));
    assert_eq!(lengths.map(f64::round).sum::<f64>(), 1500.0);
}
