//! Parts attached and surface protections laid by clicks in a harness workspace (T14.23; spec
//! HWS-012 to HWS-019, HWS-028, HPRJ-083, HPRJ-084).

use super::harness_mouse::{connector, look, right_click, workspace};
use super::view3d_mouse::{click, doc};
use super::*;
use seized_core::harness_attached as at;
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_paths::PathKind;
use seized_core::harness_protection as pr;
use seized_core::harness_ties as ti;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::view3d::{Viewpoint, v3};

use crate::harness_place_ui::PartNavigator;

/// Library part `n` of type `t` chosen in the part navigator.
fn in_hand(h: &mut Checked, n: &str, t: ItemType) {
    let s = &mut h.state_mut().state;
    let item = seized_core::harness_part::NewItem {
        number: n.into(),
        category: format!("{t:?}"),
        ..Default::default()
    };
    s.create_harness_item(t, &item).unwrap();
    s.harness_navigator = Some(PartNavigator {
        chosen: Some((n.into(), String::new())),
        ..Default::default()
    });
}

/// Runs action `id` and lets its window come up.
fn run(h: &mut Checked, id: &str) {
    let s = &mut h.state_mut().state;
    s.run_action(None, id, &mut Default::default()).unwrap();
    h.run_steps(3);
}

/// A path of `kind` drawn through `points`.
fn drawn(h: &mut Checked, kind: PathKind, points: &[[f64; 2]]) {
    h.state_mut().state.start_harness_path(kind).unwrap();
    h.run_steps(2);
    for [x, y] in points {
        click(h, v3(*x, *y, 0.0));
    }
    right_click(h, v3(0.0, -120.0, 0.0));
}

fn of<'a>(h: &'a Checked, ws: ObjectId, class: &str) -> Vec<&'a seized_core::object::Object> {
    doc(h).children(ws).filter(|o| o.class == class).collect()
}

#[test]
fn a_wrap_is_laid_over_bundles_and_stretched_and_shrunk_by_clicks() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    look(&mut h, Viewpoint::Top);
    drawn(&mut h, PathKind::Bundle, &[[-100.0, 0.0], [0.0, 0.0]]);
    drawn(&mut h, PathKind::Bundle, &[[0.0, 0.0], [100.0, 0.0]]);
    let bundles: Vec<ObjectId> = of(&h, ws, hd::PATH_CLASS).iter().map(|o| o.id).collect();
    assert_eq!(bundles.len(), 2);
    in_hand(&mut h, "WRAP", ItemType::WrapTape);
    h.state_mut().state.start_harness_protection().unwrap();
    h.run_steps(2);
    for x in [-100.0, 100.0] {
        click(&mut h, v3(x, 0.0, 0.0));
    }
    right_click(&mut h, v3(0.0, -120.0, 0.0));
    let covered = |h: &Checked| {
        let p = of(h, ws, pr::CLASS);
        p.first().map_or(0, |p| pr::bundles(p).len())
    };
    assert_eq!(covered(&h), 2, "no bundle of its own is made");
    assert_eq!(of(&h, ws, hd::PATH_CLASS).len(), 2);
    let id = of(&h, ws, pr::CLASS)[0].id;
    h.state_mut().state.harness_reshape = Some(id);
    click(&mut h, v3(50.0, 0.0, 0.0));
    assert_eq!(covered(&h), 1);
    click(&mut h, v3(50.0, 0.0, 0.0));
    assert_eq!(covered(&h), 2);
}

#[test]
fn ties_go_on_bundles_and_terminals_on_wire_ends_and_pins() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let _ends = [connector(&mut h, ws, -60.0), connector(&mut h, ws, 60.0)];
    look(&mut h, Viewpoint::Top);
    drawn(&mut h, PathKind::Bundle, &[[-100.0, 80.0], [100.0, 80.0]]);
    let bundle = of(&h, ws, hd::PATH_CLASS)[0].id;
    in_hand(&mut h, "TIE", ItemType::CableTie);
    run(&mut h, "harness.attach");
    // The bundle just drawn is selected and takes the first at its middle. The command stays
    // for the next one until Esc.
    for x in [-50.0, 40.0] {
        click(&mut h, v3(x, 80.0, 0.0));
    }
    let along = |h: &Checked| {
        let mut l: Vec<f64> = of(h, ws, hd::PLACEMENT_CLASS)
            .iter()
            .filter(|o| o.text(ti::ON_PATH_KEY) == bundle.0.to_string())
            .filter_map(|o| o.get(ti::AT_LENGTH_KEY).and_then(Value::as_dec))
            .collect();
        l.sort_by(f64::total_cmp);
        l
    };
    let l = along(&h);
    assert_eq!(l.len(), 3, "{l:?}");
    for (l, want) in l.iter().zip([50.0, 100.0, 140.0]) {
        assert!((l - want).abs() < 1.5, "{l} {want}");
    }
    super::harness_mouse::key(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(h.state().state.harness_attaching.is_none());
    // HWS-018: on the pin while it has no wire, with geometry when asked for.
    in_hand(&mut h, "T-1", ItemType::WireTerminal);
    run(&mut h, "harness.attach_graphical");
    click(&mut h, v3(-60.0, 0.0, 0.0));
    // HWS-014: a grouped pin was clicked; which of its pins is asked.
    assert!(at::all(doc(&h), ws).is_empty());
    let pins = h.get_all_by_role_and_label(egui::accesskit::Role::Button, "2");
    pins.last().unwrap().click();
    h.run_steps(3);
    let t = at::all(doc(&h), ws)[0];
    let shown = ObjectId::parse(t.text(at::SHOWN_KEY)).unwrap();
    assert!((hd::position(doc(&h).get(shown).unwrap())[0] + 60.0).abs() < 1.5);
}

#[test]
fn a_tray_climbs_and_levels_out_and_a_duct_of_no_part_is_a_prototype() {
    use seized_core::harness_ducts as du;
    use seized_core::harness_paths as hpa;
    use seized_core::harness_trays::{self as ct, Mode};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    look(&mut h, Viewpoint::Top);
    let s = &mut h.state_mut().state;
    // The structure's windows would push the path's over the clicks.
    s.harness_structure = None;
    h.run_steps(2);
    let s = &mut h.state_mut().state;
    s.start_harness_path(PathKind::Tray).unwrap();
    h.run_steps(2);
    for x in [-100.0, -50.0] {
        click(&mut h, v3(x, 0.0, 0.0));
    }
    h.get_by_label("Vertical").click();
    h.run_steps(2);
    let s = &mut h.state_mut().state;
    s.harness_path_point([-20.0, 30.0, 40.0]).unwrap();
    h.run_steps(2);
    h.get_by_label("Horizontal").click();
    h.run_steps(2);
    assert_eq!(
        h.state().state.harness_drawing.as_ref().unwrap().mode,
        Mode::Horizontal
    );
    // Aimed aside it goes straight on, level; the one after it may turn.
    click(&mut h, v3(40.0, 60.0, 40.0));
    click(&mut h, v3(40.0, 90.0, 40.0));
    right_click(&mut h, v3(0.0, -120.0, 0.0));
    let d = doc(&h);
    let tray = d.children(ws).find(|o| ct::is_tray(o)).unwrap();
    let p: Vec<_> = hpa::points(d, tray).iter().map(|p| p.at).collect();
    assert_eq!(p.len(), 5, "{p:?}");
    assert!(p[2].y.abs() < 1e-6 && (p[2].z - 40.0).abs() < 1e-6, "{p:?}");
    assert!(p[3].y.abs() < 1e-6 && (p[3].z - 40.0).abs() < 1e-6, "{p:?}");
    assert!(
        (p[4].y - 90.0).abs() < 1.5 && (p[4].z - 40.0).abs() < 1e-6,
        "{p:?}"
    );
    let s = &mut h.state_mut().state;
    s.harness_navigator = None;
    s.start_harness_path(PathKind::Duct).unwrap();
    s.harness_drawing.as_mut().unwrap().tray.width = 30.0;
    h.run_steps(2);
    for x in [-100.0, 100.0] {
        click(&mut h, v3(x, -80.0, 0.0));
    }
    right_click(&mut h, v3(0.0, -120.0, 0.0));
    let open = h.state().state.harness_drawing.as_ref();
    assert!(open.is_none(), "{:?}", open.map(|d| (&d.message, &d.draft)));
    let d = doc(&h);
    let duct = d.children(ws).find(|o| du::is_duct(o)).unwrap();
    assert_eq!(du::dimensions(d, duct), (30.0, 60.0));
}

#[test]
fn bundles_are_split_joined_into_one_branched_and_looped_by_clicks() {
    use seized_core::harness_organizers as ho;
    use seized_core::harness_paths as hpa;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    look(&mut h, Viewpoint::Top);
    drawn(&mut h, PathKind::Bundle, &[[-100.0, 0.0], [100.0, 0.0]]);
    let paths = |h: &Checked| of(h, ws, hd::PATH_CLASS).len();
    run(&mut h, "harness.split");
    click(&mut h, v3(30.0, 0.0, 0.0));
    assert_eq!(paths(&h), 2);
    let shared = ho::shared_points(doc(&h), ws);
    assert_eq!(shared.len(), 1);
    run(&mut h, "harness.merge_bundles");
    click(&mut h, v3(30.0, 0.0, 0.0));
    assert_eq!(paths(&h), 1);
    let trunk = of(&h, ws, hd::PATH_CLASS)[0].id;
    // A second bundle's end onto the first, in the open: a branch.
    drawn(&mut h, PathKind::Bundle, &[[-40.0, 80.0], [-40.0, 30.0]]);
    h.state_mut().state.selection3d.clear();
    run(&mut h, "harness.merge_points");
    click(&mut h, v3(-40.0, 30.0, 0.0));
    let said = &h.state().state.harness_points;
    assert!(h.state().state.harness_first_spot().is_some(), "{said:?}");
    click(&mut h, v3(-40.0, 0.0, 0.0));
    let said = h.state().state.harness_points.as_ref().unwrap();
    assert!(h.state().state.harness_first_spot().is_none(), "{said:?}");
    let shared = ho::shared_points(doc(&h), ws);
    assert_eq!(shared.len(), 1);
    // Extra length on the trunk, on a new point where it was clicked.
    let points = |h: &Checked| hpa::points(doc(h), doc(h).get(trunk).unwrap()).len();
    let before = points(&h);
    run(&mut h, "harness.place_loop");
    click(&mut h, v3(70.0, 0.0, 0.0));
    assert_eq!(points(&h), before + 1);
    let picked = h.state().state.selection3d.clone();
    let l = doc(&h).get(picked[0]).unwrap();
    assert_eq!(l.class, seized_core::harness_loops::CLASS);
    super::harness_mouse::key(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(h.state().state.harness_points.is_none());
}

#[test]
fn prototypes_are_placed_by_clicks_a_splice_on_the_bundle_it_is_clicked_on() {
    use seized_core::harness_merge as hm;
    use seized_core::harness_prototypes as pt;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    look(&mut h, Viewpoint::Top);
    let part = |h: &Checked, number: &str| {
        let p = seized_core::part_reference::stored(doc(h), number, "").unwrap();
        assert!(pt::is_prototype(p));
        p.id
    };
    // HWS-052: its settings first, then a cable through points, no library needed.
    run(&mut h, "harness.prototype_cable");
    h.get_by_label("Continue").click();
    h.run_steps(3);
    for x in [-100.0, 100.0] {
        click(&mut h, v3(x, 60.0, 0.0));
    }
    right_click(&mut h, v3(0.0, -120.0, 0.0));
    let cables = |h: &Checked| -> Vec<String> {
        let all = of(h, ws, hd::PATH_CLASS);
        let top = all.iter().filter(|o| o.text(hd::PATH_KIND_KEY) == "cable");
        let n = seized_core::harness_paths::PART_KEY;
        top.map(|o| o.text(n).to_string())
            .filter(|n| !n.is_empty())
            .collect()
    };
    let first = cables(&h);
    assert!(!first.is_empty(), "{:?}", h.state().state.status);
    part(&h, &first[0]);
    drawn(&mut h, PathKind::Bundle, &[[-100.0, 0.0], [100.0, 0.0]]);
    // Without asking: a splice where the bundle is clicked parts it there.
    let s = &mut h.state_mut().state;
    let show = seized_core::harness_prefs::PROTOTYPE_SHOW_SETTING;
    s.set_setting(show, Value::Bool(false)).unwrap();
    run(&mut h, "harness.prototype_splice");
    click(&mut h, v3(20.0, 0.0, 0.0));
    click(&mut h, v3(20.0, -70.0, 0.0));
    let placed = of(&h, ws, hd::PLACEMENT_CLASS);
    assert_eq!(placed.len(), 2, "{:?}", h.state().state.harness_prototype);
    let joined: Vec<usize> = placed.iter().map(|o| hm::joins(o).len()).collect();
    assert_eq!(joined, [2, 0]);
    // Each is a part of its own.
    let numbers = [0, 1].map(|k| placed[k].text(hd::PART_KEY).to_string());
    assert_ne!(part(&h, &numbers[0]), part(&h, &numbers[1]));
}
