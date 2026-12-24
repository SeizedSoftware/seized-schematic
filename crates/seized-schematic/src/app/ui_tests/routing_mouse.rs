//! Changing routes, placing routing aids and bending pipes with the mouse (T14.10, ADR-0243),
//! through the running application's frame loop.

use super::view3d_mouse::{click, click_on, click_with, command, doc, look, option, with_panel};
use super::*;
use seized_core::command::Change;
use seized_core::connection as cn;
use seized_core::free_route3d as fr;
use seized_core::object::{Object, ObjectId};
use seized_core::route_control3d as rc;
use seized_core::routing_aids3d as ra;
use seized_core::routing3d as r3;
use seized_core::value::Value;
use seized_core::{route3d, routing, topology};
use seized_geom::view3d::{Vec3, Viewpoint, v3};

use crate::routing3d_ui::routing_tests::wired_in;

fn status(h: &Checked) -> &str {
    &h.state().state.status
}

fn key(h: &mut Checked, key: egui::Key) {
    h.key_press(key);
    h.run_steps(3);
}

fn escape(h: &mut Checked) {
    key(h, egui::Key::Escape);
}

/// The objects of `class` in the open layout space.
fn all(h: &Checked, class: &str) -> Vec<ObjectId> {
    let space = h.state().state.view3d.layout_space.unwrap();
    let found = doc(h).children(space).filter(|o| o.class == class);
    found.map(|o| o.id).collect()
}

fn object(h: &Checked, id: ObjectId) -> &Object {
    doc(h).get(id).unwrap()
}

/// The points of the only curve.
fn points(h: &Checked) -> Vec<ra::CurvePoint> {
    let curves = all(h, ra::CURVE_CLASS);
    assert_eq!(curves.len(), 1, "{}", status(h));
    ra::curve_points(object(h, curves[0]))
}

/// Types `value` into field `label` of a dialog and leaves it with Tab: Enter would be its OK.
fn fill(h: &mut Checked, label: &str, value: f64) {
    h.get_by_role_and_label(Role::SpinButton, label).click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    let text = egui::Event::Text(value.to_string());
    h.input_mut().events.push(text);
    h.run_steps(1);
    key(h, egui::Key::Tab);
}

/// The front of the panel the tests draw on.
fn front(h: &Checked, panel: ObjectId, (x, y): (f64, f64)) -> Vec3 {
    seized_core::logic3d::world(doc(h), object(h, panel)).apply(v3(x, y, 0.0))
}

/// -K1 wired to -K2 above a duct, seen from the front.
fn wired(dir: &std::path::Path) -> (Checked, ObjectId, ObjectId) {
    let mut h = harness_sized(dir, 1800.0);
    let (duct, k) = wired_in(&mut h.state_mut().state, dir);
    h.run_steps(4);
    look(&mut h, Viewpoint::Top);
    (h, duct, k)
}

/// The items wires run along, start to end, of routed connection `k`.
fn track(h: &Checked, k: ObjectId) -> Vec<ObjectId> {
    topology::track(routing::routing_connection_of(doc(h), k).expect("routed"))
}

fn length(h: &Checked, k: ObjectId) -> f64 {
    let r = routing::routing_connection_of(doc(h), k).expect("routed");
    r.get(routing::LENGTH_KEY).and_then(Value::as_dec).unwrap()
}

#[test]
fn a_curve_is_drawn_reshaped_and_aligned() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    // RTE-014: control points until the space bar.
    command(&mut h, "Routing aids", "Curve");
    click_on(&mut h, panel, (100.0, 100.0));
    click_on(&mut h, panel, (200.0, 300.0));
    key(&mut h, egui::Key::O);
    // Only along X now: the point stays level with the one before.
    click_on(&mut h, panel, (400.0, 500.0));
    key(&mut h, egui::Key::Space);
    let drawn = points(&h);
    assert_eq!(drawn.len(), 3, "{}", status(&h));
    let y = front(&h, panel, (0.0, 300.0)).y;
    assert!((drawn[2].at.y - y).abs() < 0.01, "{drawn:?}");
    assert!((drawn[2].at.x - drawn[1].at.x - 200.0).abs() < 1.0);
    // It starts again; two points are no curve.
    click_on(&mut h, panel, (100.0, 700.0));
    key(&mut h, egui::Key::Space);
    assert!(h.state().state.tools3d.running.is_some());
    escape(&mut h);
    assert_eq!(all(&h, ra::CURVE_CLASS).len(), 1);

    // RTE-015: a new control point on it, more bent by the key.
    command(&mut h, "Routing aids", "New control point");
    let on = ra::polyline(&points(&h));
    click(&mut h, on[on.len() / 4]);
    assert_eq!(points(&h).len(), 4, "{}", status(&h));
    let before = points(&h);
    key(&mut h, egui::Key::B);
    let after = points(&h);
    let bent = |k: usize| after[k].bending > before[k].bending;
    assert_eq!((0..4).filter(|k| bent(*k)).count(), 1, "{}", status(&h));
    escape(&mut h);

    // Its end moved 50 mm along Y: the point, the arrow, a typed distance.
    command(&mut h, "Routing aids", "Change curve run");
    let end = points(&h)[3].at;
    click(&mut h, end);
    let reach = h.state().state.view3d.reach();
    click(&mut h, end + v3(0.0, reach * 5.0, 0.0));
    h.state_mut().state.tool3d_type("50").unwrap();
    h.run_steps(2);
    let moved = points(&h)[3].at;
    assert!((moved - end - v3(0.0, 50.0, 0.0)).length() < 0.01);
    escape(&mut h);

    // RTE-015 AC: the end leaves along a vertical edge, with Shift the other way.
    let mut aligned = |modifiers: egui::Modifiers| {
        command(&mut h, "Routing aids", "Align curve run tangentially");
        let end = points(&h)[3].at;
        click(&mut h, end);
        let edge = front(&h, panel, (0.0, 600.0));
        click_with(&mut h, edge, modifiers);
        escape(&mut h);
        ra::end_direction(&points(&h), true)
    };
    let (one, other) = (
        aligned(egui::Modifiers::NONE),
        aligned(egui::Modifiers::SHIFT),
    );
    assert!((one.y.abs() - 1.0).abs() < 1e-6, "{one:?}");
    assert!((one + other).length() < 1e-6, "{one:?} {other:?}");
}

#[test]
fn ranges_cutouts_and_accessories_are_placed_and_sized() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    // RTE-016: like a rectangle, as deep as the option says.
    command(&mut h, "Routing aids", "Routing range");
    option(&mut h, "Depth", 80.0);
    click_on(&mut h, panel, (100.0, 100.0));
    click_on(&mut h, panel, (300.0, 200.0));
    escape(&mut h);
    let range = all(&h, ra::RANGE_CLASS)[0];
    let size = |h: &Checked, id: ObjectId| ra::Cuboid::of(object(h, id)).unwrap().size;
    assert_eq!(size(&h, range), v3(200.0, 100.0, 80.0));

    // One corner at a time, along the arrow picked, by a typed distance.
    command(&mut h, "Routing aids", "Change size of range or cut-out");
    let corner = ra::Cuboid::of(object(&h, range))
        .unwrap()
        .corner(true, true);
    click(&mut h, corner);
    let reach = h.state().state.view3d.reach();
    click(&mut h, corner + v3(reach * 5.0, 0.0, 0.0));
    h.state_mut().state.tool3d_type("50").unwrap();
    escape(&mut h);
    assert_eq!(size(&h, range), v3(250.0, 100.0, 80.0), "{}", status(&h));

    // The Format tab, reference bottom left.
    h.state_mut().state.layout_space_properties(range);
    h.run_steps(3);
    fill(&mut h, "Height", 120.0);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert_eq!(size(&h, range), v3(250.0, 120.0, 80.0), "{}", status(&h));

    // RTE-017.
    command(&mut h, "Routing aids", "Wiring cut-out");
    option(&mut h, "Extra length", 5.0);
    click_on(&mut h, panel, (400.0, 100.0));
    click_on(&mut h, panel, (440.0, 130.0));
    escape(&mut h);
    let cutout = all(&h, ra::CUTOUT_CLASS)[0];
    assert_eq!((size(&h, cutout).x, size(&h, cutout).y), (40.0, 30.0));

    // RTE-007: a clamp, and a protection over two paths that touch.
    command(&mut h, "Routing aids", "Clamp");
    click_on(&mut h, panel, (500.0, 300.0));
    escape(&mut h);
    command(&mut h, "Routing", "Draw routing path");
    for at in [(100.0, 600.0), (300.0, 600.0), (300.0, 400.0)] {
        click_on(&mut h, panel, at);
    }
    escape(&mut h);
    command(&mut h, "Routing aids", "Protection");
    click_on(&mut h, panel, (150.0, 600.0));
    click_on(&mut h, panel, (300.0, 450.0));
    escape(&mut h);
    let accessories = all(&h, ra::ACCESSORY_CLASS);
    assert_eq!(accessories.len(), 2, "{}", status(&h));
    let hosts = object(&h, accessories[1]).text(ra::HOSTS_KEY);
    for path in all(&h, r3::PATH_CLASS) {
        assert!(hosts.contains(&path.to_string()), "{hosts}");
    }

    // Selected with a click and deleted.
    let inside = front(&h, panel, (110.0, 110.0));
    click(&mut h, inside);
    assert_eq!(h.state().state.selection3d, [range]);
    h.state_mut().state.delete_selected_3d().unwrap();
    assert!(all(&h, ra::RANGE_CLASS).is_empty());
}

#[test]
fn the_curve_tab_changes_and_deletes_control_points() {
    // RTE-014: numbers only, a bending factor not below 0, one control point stays.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let at = [
        (100.0, 100.0),
        (200.0, 300.0),
        (300.0, 100.0),
        (400.0, 300.0),
    ];
    let at: Vec<ra::CurvePoint> = at
        .iter()
        .map(|p| ra::CurvePoint::at(front(&h, panel, *p)))
        .collect();
    let s = &mut h.state_mut().state;
    let space = s.view3d.layout_space.unwrap();
    let curve = s
        .insert_aid("Curve", ra::curve(space, &at).unwrap())
        .unwrap();
    s.layout_space_properties(curve);
    h.run_steps(3);
    fill(&mut h, "Control point 1 Gradient X", 2.0);
    fill(&mut h, "Control point 1 Bending factor", -1.0);
    h.get_all_by_label("Delete").last().unwrap().click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    let p = points(&h);
    assert_eq!(p.len(), 3, "{}", status(&h));
    assert_eq!((p[1].gradient.x, p[1].bending), (2.0, 0.0));
}

#[test]
fn one_of_two_wires_is_moved_to_another_path() {
    // RTE-024 AC: only its track and specification change.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, duct, k) = wired(tmp.path());
    let s = &mut h.state_mut().state;
    let mut second = s.session().unwrap().doc.get(k).unwrap().clone();
    second.id = ObjectId::new();
    let other = second.id;
    let project = s.project.as_mut().unwrap();
    project
        .session
        .commit_system("k", vec![Change::Insert(second)])
        .unwrap();
    // A way round above the devices, joined to the duct at both ends.
    let z = {
        let doc = &s.session().unwrap().doc;
        r3::all_paths(doc, s.view3d.layout_space.unwrap(), 5.0)[0]
            .a
            .z
    };
    let p = |x: f64, y: f64| v3(x, y, z);
    let mid = 530.0;
    for (a, b) in [
        (p(20.0, mid), p(20.0, 800.0)),
        (p(20.0, 800.0), p(780.0, 800.0)),
        (p(780.0, 800.0), p(780.0, mid)),
    ] {
        s.add_routing_path(a, b).unwrap();
    }
    s.route_3d(None).unwrap();
    h.run_steps(3);
    let upper = all(&h, r3::PATH_CLASS)[1];
    // Upwards, as odd connection points go.
    assert!(track(&h, k).contains(&upper) && !track(&h, k).contains(&duct));

    command(&mut h, "Routes", "Change route");
    let middle = |h: &Checked, id: ObjectId| {
        let space = h.state().state.view3d.layout_space.unwrap();
        let paths = r3::all_paths(doc(h), space, 5.0);
        let p = paths.into_iter().find(|p| p.source == id).unwrap();
        (p.a + p.b) * 0.5
    };
    let (from, to) = (middle(&h, upper), middle(&h, duct));
    click(&mut h, from);
    click(&mut h, to);
    let choice = h.state().state.tools3d.wiring.wires.as_ref();
    let rows = &choice.unwrap_or_else(|| panic!("{}", status(&h))).rows;
    assert_eq!(rows.len(), 2);
    let first = rows[0].0;
    let stays = if first == k { other } else { k };
    let before = track(&h, stays);
    h.get_all_by_role_and_label(Role::CheckBox, "-K1:A1 – -K2:A1")
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert!(track(&h, first).contains(&duct), "{}", status(&h));
    assert_eq!(track(&h, stays), before);
    let given = |id: ObjectId| {
        let r = routing::routing_connection_of(doc(&h), id).unwrap();
        !r.text(routing::SPECIFICATION_KEY).is_empty()
            || !object(&h, id).text(routing::SPECIFICATION_KEY).is_empty()
    };
    assert!(given(first) && !given(stays));

    // A click on a wire selects its connection.
    h.state_mut().state.view3d.show_network = false;
    let r = routing::routing_connection_of(doc(&h), stays).unwrap();
    let line = route3d::route_points(r);
    let on_top = line
        .windows(2)
        .find(|w| (w[1].y - w[0].y).abs() < 1.0 && (w[1] - w[0]).length() > 50.0)
        .map(|w| (w[0] + w[1]) * 0.5)
        .unwrap();
    click(&mut h, on_top);
    assert_eq!(h.state().state.connection_nav.selected, [stays]);
}

#[test]
fn a_connection_enters_where_it_is_told_and_two_points_are_connected() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, duct, k) = wired(tmp.path());
    let space = h.state().state.view3d.layout_space.unwrap();
    let items = seized_core::placement3d::items_in(doc(&h), space);
    let device = |tag: &str| {
        let named = |o: &&&Object| o.text(seized_core::identifier::Block::Device.key()) == tag;
        items.iter().find(named).unwrap().id
    };
    let (a, b) = (device("K1"), device("K2"));
    drop(items);
    // RTE-023: from the selected device, all of its connections ticked.
    h.state_mut().state.selection3d = vec![a];
    h.run_steps(2);
    command(&mut h, "Routes", "Entry point into routing path network");
    let at = r3::all_paths(doc(&h), space, 5.0)[0].snap_points()[1];
    click(&mut h, at);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert_eq!(track(&h, k).first(), Some(&duct), "{}", status(&h));

    // RTE-022: by a connection point, and by an item whose points are listed.
    let s = &mut h.state_mut().state;
    for item in [a, b] {
        for (n, x) in [("1", 10.0), ("2", 30.0)] {
            let on = seized_core::placement3d::world(
                &s.session().unwrap().doc,
                s.session().unwrap().doc.get(item).unwrap(),
            );
            s.define_connection_point(item, n, on.apply(v3(x, 80.0, 60.0)), v3(0.0, 1.0, 0.0))
                .unwrap();
        }
    }
    command(&mut h, "Routes", "Routing connection");
    h.run_steps(2);
    let drawn = h.state().state.view3d.points.clone();
    let of = |id: ObjectId| {
        drawn
            .iter()
            .filter(move |p| p.0 == id)
            .map(|p| p.1.position)
    };
    click(&mut h, of(a).next().unwrap());
    let corner = of(b).next().unwrap();
    click(&mut h, corner + v3(10.0, -50.0, 0.0));
    h.get_by_role_and_label(Role::Button, "2").click();
    h.run_steps(4);
    let mut inserted = doc(&h).of_class(cn::CLASS).filter(|c| c.id != k);
    let new = inserted.next().unwrap_or_else(|| panic!("{}", status(&h)));
    assert!(new.get(rc::INSERTED_KEY).is_some());
    assert!(!track(&h, new.id).is_empty());
}

#[test]
fn a_pipe_gets_a_bend_pulled_out_of_a_segment() {
    // MFG-046 AC: four elbows more; the length follows.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, k) = wired(tmp.path());
    let def = "general/general_special_functions/connection/connection_definition/pipe";
    let s = &mut h.state_mut().state;
    let project = s.project.as_mut().unwrap();
    let changes = vec![Change::set(k, cn::DEFINITION_KEY, Value::Text(def.into()))];
    project.session.commit_system("pipe", changes).unwrap();
    s.free_route_connections_3d(&[k]).unwrap();
    h.run_steps(3);
    let run = |h: &Checked| fr::Run::of(object(h, all(h, fr::RUN_CLASS)[0]));
    let (elbows, before) = (run(&h).elbows(), length(&h, k));
    command(&mut h, "Routes", "New bending position");
    let l = run(&h).points;
    let long = l
        .windows(2)
        .max_by(|a, b| (a[1] - a[0]).length().total_cmp(&(b[1] - b[0]).length()))
        .unwrap();
    let middle = (long[0] + long[1]) * 0.5;
    click(&mut h, middle);
    let reach = h.state().state.view3d.reach();
    let across = if (long[1] - long[0]).x.abs() > 1.0 {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(1.0, 0.0, 0.0)
    };
    click(&mut h, middle + across * (reach * 5.0));
    h.state_mut().state.tool3d_type("40").unwrap();
    escape(&mut h);
    assert_eq!(run(&h).elbows(), elbows + 4, "{}", status(&h));
    assert!(length(&h, k) > before);
    command(&mut h, "Routes", "Change bend radius");
    let elbow = run(&h).points[2];
    click(&mut h, elbow);
    h.state_mut().state.tool3d_type("15").unwrap();
    escape(&mut h);
    assert_eq!(run(&h).radii[1], 15.0, "{}", status(&h));
    command(&mut h, "Routes", "Change elbow angle");
    option(&mut h, "Angle", 60.0);
    click(&mut h, elbow);
    escape(&mut h);
    let angle = run(&h).angle(1).unwrap();
    assert!((angle - 60.0).abs() < 0.1, "{angle} {}", status(&h));
    command(&mut h, "Routes", "Delete bending position");
    let elbow = run(&h).points[2];
    click(&mut h, elbow);
    escape(&mut h);
    assert_eq!(run(&h).elbows(), elbows + 3, "{}", status(&h));
}

#[test]
fn the_views_show_where_wires_may_run_and_how_full_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, duct, _) = wired(tmp.path());
    let s = &mut h.state_mut().state;
    s.route_3d(None).unwrap();
    let filters = Value::Text("Red;Blue".into());
    s.set_setting(routing::FILTER_VALUES_SETTING, filters)
        .unwrap();
    let filter = Change::set(duct, route3d::FILTER_KEY, Value::Text("Red".into()));
    let project = s.project.as_mut().unwrap();
    project.session.commit_system("f", vec![filter]).unwrap();
    let see_through = |h: &Checked| {
        let models = &h.state().state.view3d.scene.models;
        models.iter().filter(|m| m.color[3] < 0.9).count()
    };
    h.run_steps(2);
    assert_eq!(see_through(&h), 0);
    // RTE-020: all but the duct.
    let items = h.state().state.view3d.scene.models.len();
    command(&mut h, "Routing", "Routing path view");
    assert_eq!(see_through(&h), items - 1);
    // Limited to blue wires the duct is closed too.
    h.get_by_role_and_label(Role::Button, "Connection filter")
        .click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, "Blue").click();
    h.run_steps(3);
    assert_eq!(see_through(&h), items);
    escape(&mut h);
    h.state_mut().state.view3d.show_paths = false;
    // RTE-026: the duct 80 % transparent.
    command(&mut h, "Routing", "Update fill capacity");
    h.run_steps(2);
    let models = &h.state().state.view3d.scene.models;
    let clear = models.iter().filter(|m| (m.color[3] - 0.2).abs() < 1e-3);
    assert_eq!(clear.count(), 1, "{}", status(&h));
}

#[test]
fn a_clamp_drawn_by_its_parts_macro_guides_wires() {
    // RTE-007: the 3D macro holds the clamp and the path through it.
    use seized_core::{part_macro as pm, parts};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, panel) = with_panel(tmp.path());
    let [a, b] = [(100.0, 210.0), (180.0, 210.0)].map(|at| front(&h, panel, at));
    let s = &mut h.state_mut().state;
    let rail = seized_core::mechanics3d::LengthKind::MountingRail;
    let ends = ((100.0, 200.0), (180.0, 200.0));
    let body = s.place_length_item(panel, rail, (35.0, 7.5), ends).unwrap();
    let path = s.add_routing_path(a, b).unwrap();
    let file = tmp.path().join("macros").join("Clamp.sschlm");
    s.open_layout_space(s.view3d.layout_space.unwrap()).unwrap();
    crate::macro3d_ui::tests::save_as(s, &[body, path], &file, 'A', a);
    s.create_parts_database(&tmp.path().join("Parts")).unwrap();
    let db = s.parts.as_mut().unwrap();
    let (part, made) = parts::new_part(&db.session.doc, db.root, "CL", "").unwrap();
    let drawn = Value::Text(file.display().to_string());
    let changes = vec![made, Change::set(part, pm::GRAPHICAL_KEY, drawn)];
    db.session.commit("p", changes).unwrap();
    s.take_accessory_part(("CL".into(), String::new()));
    let counts = |h: &Checked| {
        let of = |class: &str| doc(h).of_class(class).count();
        (of(seized_core::function::CLASS), of(r3::PATH_CLASS))
    };
    let before = counts(&h);

    command(&mut h, "Routing aids", "Clamp");
    click_on(&mut h, panel, (500.0, 700.0));
    escape(&mut h);
    // The device, its item in the layout space, and the path.
    assert_eq!(counts(&h), (before.0 + 2, before.1 + 1), "{}", status(&h));
    let space = h.state().state.view3d.layout_space.unwrap();
    let paths = r3::manual_paths(doc(&h), space);
    let through = paths.iter().find(|p| p.source != path).unwrap();
    let at = front(&h, panel, (500.0, 700.0));
    assert!((through.a - at).length() < 100.0, "{:?} {at:?}", through.a);
    assert!((through.b - through.a).length() > 79.0);
}

#[test]
fn a_ducts_filter_is_set_in_its_properties() {
    // RTE-018: in the Part placement (3D) tab.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, duct, _) = wired(tmp.path());
    h.state_mut().state.layout_space_properties(duct);
    h.run_steps(3);
    h.get_by_label("Filter active").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    let path = object(&h, duct);
    let off = path.get(route3d::FILTER_OFF_KEY);
    assert_eq!(off, Some(&Value::Bool(true)), "{}", status(&h));
}
