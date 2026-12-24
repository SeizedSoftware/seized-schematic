//! Alignment, patterns, shapes, auxiliary objects and notes by clicks (T14.23; spec HPRJ-061,
//! HPRJ-070, HPRJ-072, HWS-020, HWS-021).

use super::harness_mouse::{connector, key, look, message, on, workspace};
use super::view3d_mouse::{click, click_at, doc};
use super::*;
use seized_core::harness_auxiliary as ax;
use seized_core::harness_doc as hd;
use seized_core::harness_manipulate as hm;
use seized_core::harness_paths::{self as hpa, PathKind};
use seized_core::harness_pattern as pt;
use seized_core::object::ObjectId;
use seized_geom::view3d::{Vec3, Viewpoint, v3};

fn at(h: &Checked, id: ObjectId) -> Vec3 {
    let [x, y, z] = hd::position(doc(h).get(id).unwrap());
    v3(x, y, z)
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1e-6
}

fn run(h: &mut Checked, id: &str) {
    let s = &mut h.state_mut().state;
    s.run_action(None, id, &mut Default::default()).unwrap();
    h.run_steps(2);
}

fn undo(h: &mut Checked) {
    run(h, "edit.undo");
    h.state_mut().state.selection3d.clear();
    h.run_steps(2);
}

fn draw(h: &mut Checked, points: &[[f64; 3]]) -> ObjectId {
    let s = &mut h.state_mut().state;
    s.start_harness_path(PathKind::Bundle).unwrap();
    for p in points {
        s.harness_path_point(*p).unwrap();
    }
    s.finish_harness_path(None).unwrap()
}

#[test]
fn surfaces_edges_and_points_are_aligned_by_clicks() {
    // HPRJ-070 AC: two connector faces aligned, and flipped with N.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let (a, b) = (connector(&mut h, ws, 0.0), connector(&mut h, ws, 60.0));
    let s = &mut h.state_mut().state;
    s.move_harness_objects(&[b], [0.0, 0.0, 30.0], false)
        .unwrap();
    look(&mut h, Viewpoint::Top);
    run(&mut h, "harness.align_surfaces");
    click(&mut h, v3(1.0, 1.0, 0.0));
    // On itself it is not put.
    click(&mut h, v3(-1.0, 1.0, 0.0));
    assert!(h.state().state.harness_align.is_some());
    click(&mut h, v3(61.0, 1.0, 30.0));
    assert!(h.state().state.harness_align.is_none());
    let up = |h: &Checked| {
        let o = doc(h).get(a).unwrap();
        hm::orientation(o).rotate(v3(0.0, 0.0, 1.0)).z
    };
    // Face against face: turned upside down.
    assert!((up(&h) + 1.0).abs() < 1e-9);
    undo(&mut h);
    // The space bar starts it again; N puts the faces level.
    key(&mut h, egui::Modifiers::NONE, egui::Key::Space);
    click(&mut h, v3(1.0, 1.0, 0.0));
    key(&mut h, egui::Modifiers::NONE, egui::Key::N);
    click(&mut h, v3(61.0, 1.0, 30.0));
    assert!((up(&h) - 1.0).abs() < 1e-9);
    assert!(near(at(&h, a), v3(0.0, 0.0, 30.0)), "{:?}", at(&h, a));
    undo(&mut h);
    // Point on point: origin on origin.
    run(&mut h, "harness.align_points");
    let shapes = h.state_mut().state.harness_shapes().unwrap();
    let (lo, hi) = shapes.bounds(&[a]).unwrap();
    let corner = v3(hi.x, hi.y, hi.z);
    click(&mut h, corner);
    click(&mut h, corner + v3(60.0, 0.0, 30.0));
    assert!(near(at(&h, a), v3(60.0, 0.0, 30.0)), "{:?}", at(&h, a));
    undo(&mut h);
    // Edge on edge.
    run(&mut h, "harness.align_edges");
    let edge = v3(hi.x, (lo.y + hi.y) / 2.0, hi.z);
    click(&mut h, edge);
    click(&mut h, edge + v3(60.0, 0.0, 30.0));
    assert!(h.state().state.harness_align.is_none(), "{:?}", message(&h));
    assert!((at(&h, a) - v3(60.0, 0.0, 30.0)).length() < 1e-6);
}

#[test]
fn a_part_snapped_to_an_auxiliary_object_follows_it() {
    // HWS-020 AC and HWS-021 AC by clicks.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, 0.0);
    look(&mut h, Viewpoint::Top);
    run(&mut h, "harness.auxiliary_plane");
    click(&mut h, v3(40.0, 40.0, 0.0));
    click(&mut h, v3(100.0, 80.0, 0.0));
    key(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(h.state().state.harness_aid.is_none());
    let plane = ax::auxiliaries(doc(&h), ws)[0];
    let (plane, points) = (plane.id, ax::snap_points(plane));
    let [x, y, z] = points[5];
    run(&mut h, "harness.align_points");
    click(&mut h, v3(0.0, 0.0, 0.0));
    click(&mut h, v3(x, y, z));
    assert!(h.state().state.harness_align.is_none());
    let tie = hm::constraints(doc(&h), ws)[0];
    assert_eq!(hm::ends(tie), Some((plane, a)));
    let before = at(&h, a);
    let s = &mut h.state_mut().state;
    s.move_harness_objects(&[plane], [0.0, 10.0, 0.0], false)
        .unwrap();
    assert!(near(at(&h, a), before + v3(0.0, 10.0, 0.0)));
    // A note with a line to the part, one without.
    h.run_steps(2);
    run(&mut h, "harness.annotation");
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Text")
        .focus();
    h.run_steps(2);
    h.input_mut()
        .events
        .push(egui::Event::Text("Check pin 1".into()));
    h.run_steps(2);
    let on_part = at(&h, a);
    click(&mut h, on_part);
    click(&mut h, v3(-60.0, 60.0, 0.0));
    click(&mut h, v3(-60.0, -60.0, 0.0));
    let notes = ax::annotations(doc(&h), ws);
    let lines = notes.iter().filter(|n| ax::leader(doc(&h), n).is_some());
    assert_eq!((notes.len(), lines.count()), (2, 1));
}

#[test]
fn a_shape_is_copied_from_the_end_marked_with_ctrl() {
    // HPRJ-072 AC.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let bent = [
        [-80.0, 0.0, 0.0],
        [-40.0, 0.0, 0.0],
        [-40.0, 40.0, 0.0],
        [0.0, 40.0, 0.0],
    ];
    let from = draw(&mut h, &bent);
    let to = draw(&mut h, &[[-80.0, -80.0, 0.0], [80.0, -80.0, 0.0]]);
    look(&mut h, Viewpoint::Top);
    let points = |h: &Checked, id| -> Vec<Vec3> {
        let doc = doc(h);
        let points = hpa::points(doc, doc.get(id).unwrap());
        points.into_iter().map(|p| p.at).collect()
    };
    h.state_mut().state.selection3d = vec![from];
    run(&mut h, "harness.copy_shape");
    h.state_mut().state.selection3d = vec![to];
    run(&mut h, "harness.paste_shape");
    let shifted: Vec<Vec3> = (points(&h, from).iter())
        .map(|p| *p + v3(0.0, -80.0, 0.0))
        .collect();
    assert_eq!(points(&h, to), shifted);
    undo(&mut h);
    // Read from its other end.
    h.state_mut().state.selection3d = vec![from];
    h.run_steps(2);
    let end = on(&h, v3(0.0, 40.0, 0.0));
    click_at(&mut h, end, egui::Modifiers::COMMAND);
    run(&mut h, "harness.copy_shape");
    h.state_mut().state.selection3d = vec![to];
    run(&mut h, "harness.paste_shape");
    assert!(
        near(points(&h, to)[1], v3(-120.0, -80.0, 0.0)),
        "{:?}",
        points(&h, to)
    );
}

#[test]
fn a_pattern_is_seen_before_it_is_made_and_turned_with_its_ring() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, 0.0);
    look(&mut h, Viewpoint::Top);
    h.state_mut().state.selection3d = vec![a];
    h.run_steps(2);
    let plain = h.state().state.view3d.overlay.len();
    h.get_by_label("Patterns").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Patterns").click();
    h.run_steps(5);
    let s = &mut h.state_mut().state;
    s.harness_panel.as_mut().unwrap().patterns.pattern.offsets = [50.0; 3];
    h.run_steps(3);
    assert!(h.state().state.view3d.overlay.len() > plain);
    // The ring turns the row from X to Y.
    let reach = h.state().state.view3d.points(
        h.state()
            .state
            .settings
            .int(seized_core::harness_prefs::HANDLE_REACH_SETTING) as f64,
    );
    let (from, to) = (on(&h, v3(reach, 0.0, 0.0)), on(&h, v3(0.0, reach, 0.0)));
    drag(&mut h, from, to, egui::Modifiers::COMMAND);
    let turned = h.state().state.harness_panel.as_ref().unwrap();
    assert_eq!(turned.patterns.pattern.rotation, 90.0);
    h.get_by_label("Create pattern").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Create pattern").click();
    h.run_steps(3);
    let node = pt::patterns(doc(&h), ws)[0].id;
    let members = pt::members(doc(&h), ws, node);
    let copy = members.into_iter().find(|m| *m != a).unwrap();
    assert!(near(at(&h, copy), v3(0.0, 50.0, 0.0)));
}

#[test]
fn the_arms_of_a_simple_fold_turn_one_side_of_a_ribbon_cable() {
    // HPRJ-078: the way in and the way out are turned on their own.
    use seized_core::command::Change;
    use seized_core::harness_ribbon::Fold;
    use seized_core::object::Object;
    use seized_core::value::Value;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let points = [[-80.0, 0.0, 0.0], [0.0, 0.0, 0.0], [80.0, 0.0, 0.0]];
    let path = draw(&mut h, &points);
    let mut part = Object::new("part");
    part.props.insert_raw(
        seized_core::parts::NUMBER_KEY,
        0,
        Value::Text("RC-1".into()),
    );
    let ribbon = seized_core::harness_library::ItemType::RibbonCable;
    let ribbon = Value::Text(ribbon.key().into());
    part.props
        .insert_raw(seized_core::harness_library::TYPE_KEY, 0, ribbon);
    let mut store = Object::new(seized_core::parts::DATABASE_CLASS);
    store.parent = doc(&h).of_class("project").next().map(|p| p.id);
    part.parent = Some(store.id);
    let s = &mut h.state_mut().state;
    let cs = vec![
        Change::Insert(store),
        Change::Insert(part),
        Change::set(path, hpa::PART_KEY, Value::Text("RC-1".into())),
    ];
    s.harness_project_commit_system("ribbon", cs).unwrap();
    let cp = hpa::control_points(doc(&h), path)[0].id;
    let s = &mut h.state_mut().state;
    s.set_harness_fold(cp, Fold::Simple { up: true }).unwrap();
    look(&mut h, Viewpoint::Top);
    h.state_mut().state.selection3d = vec![path];
    h.run_steps(2);
    click(&mut h, v3(0.0, 0.0, 0.0));
    let s = &h.state().state;
    let reach = s
        .settings
        .int(seized_core::harness_prefs::HANDLE_REACH_SETTING);
    let arm = s.view3d.points(reach as f64) * 1.4;
    let (from, to) = (on(&h, v3(arm, 0.0, 0.0)), on(&h, v3(0.0, arm, 0.0)));
    drag(&mut h, from, to, egui::Modifiers::COMMAND);
    let doc = doc(&h);
    let now: Vec<Vec3> = hpa::points(doc, doc.get(path).unwrap())
        .iter()
        .map(|p| p.at)
        .collect();
    let want = [v3(-80.0, 0.0, 0.0), v3(0.0, 0.0, 0.0), v3(0.0, 80.0, 0.0)];
    assert!(now.iter().zip(want).all(|(a, b)| near(*a, b)), "{now:?}");
}

#[test]
fn the_offset_of_a_part_on_a_surface_is_typed_in_the_panel() {
    // HPRJ-060: an offset constraint's Offset, 0 at first.
    use seized_core::harness_navigator::At;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, 0.0);
    let s = &mut h.state_mut().state;
    let on = At::Surface {
        on: a,
        point: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        offset: 0.0,
    };
    let library = crate::harness_place_ui::Source::Library;
    let b = s.place_harness_part(ws, library, "C-1", "", on).unwrap();
    s.selection3d = vec![b];
    h.run_steps(3);
    let before = at(&h, b);
    // The panel's Properties tab; its Constraints are folded at first.
    h.get_all_by_label("Properties").last().unwrap().click();
    h.run_steps(3);
    h.get_by_label("Constraints").click_accesskit();
    h.run_steps(3);
    h.get_all_by_label("Offset").next().unwrap().scroll_to_me();
    h.run_steps(3);
    let mut fields = h.get_all_by_role_and_label(egui::accesskit::Role::TextInput, "Offset");
    let field = fields.next().unwrap();
    field.focus();
    drop(fields);
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("7.5".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(near(at(&h, b), before + v3(0.0, 0.0, 7.5)));
}
