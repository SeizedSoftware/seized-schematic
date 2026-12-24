//! A whole harness built with the mouse, through the application (T14.23): connectors, a
//! bundle with a branch, a wire in it, a cable tray and a ribbon cable.

use super::harness_mouse::{look, message, right_click, workspace};
use super::view3d_mouse::{click, doc};
use super::*;
use seized_core::harness_doc as hd;
use seized_core::harness_library::{ItemType, item_type};
use seized_core::harness_organizers as ho;
use seized_core::harness_paths::{self as hpa, End, EndSide, PathKind};
use seized_core::harness_trays as ct;
use seized_core::object::{Object, ObjectId};
use seized_geom::view3d::{Viewpoint, v3};

/// Starts command `id` as its button does.
fn run(h: &mut Checked, id: &str) {
    h.state_mut().run(id, &mut ActionContext::new());
    h.run_steps(3);
}

/// Clicks the points and ends the path with the right button. The levels of a cable then wait
/// for their pins, and each click with the right button leaves one in the open (HWS-003).
#[track_caller]
fn through(h: &mut Checked, points: &[[f64; 2]]) {
    for [x, y] in points {
        click(h, v3(*x, *y, 0.0));
    }
    let aside = v3(0.0, -120.0, 0.0);
    right_click(h, aside);
    let levels = |h: &Checked| {
        let d = h.state().state.harness_drawing.as_ref();
        d.is_some_and(|d| d.levels.is_some())
    };
    for _ in 0..40 {
        if levels(h) {
            right_click(h, aside);
        }
    }
    let s = &h.state().state;
    let open = s.harness_drawing.as_ref();
    assert!(open.is_none(), "{:?}", open.map(|d| (&d.message, &d.draft)));
}

fn paths(h: &Checked, ws: ObjectId, kind: PathKind) -> Vec<&Object> {
    doc(h)
        .children(ws)
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == kind.key())
        .collect()
}

#[test]
fn a_harness_with_a_branch_a_tray_and_a_ribbon_cable_is_built_by_clicks() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    look(&mut h, Viewpoint::Top);
    let s = &mut h.state_mut().state;
    // Its windows would push the commands' over the clicks.
    s.harness_structure = None;
    // The connectors, one click each with the part in hand.
    s.harness_navigator = Some(crate::harness_place_ui::PartNavigator {
        chosen: Some(("C-1".into(), String::new())),
        armed: true,
        ..Default::default()
    });
    h.run_steps(2);
    for x in [-120.0, 120.0] {
        click(&mut h, v3(x, 0.0, 0.0));
    }
    right_click(&mut h, v3(0.0, -120.0, 0.0));
    h.state_mut().state.harness_navigator = None;
    h.run_steps(2);
    let ends: Vec<ObjectId> = doc(&h)
        .children(ws)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .map(|o| o.id)
        .collect();
    assert_eq!(ends.len(), 2);

    // The trunk, and a second bundle merged onto it: a branch.
    run(&mut h, "harness.draw_bundle");
    through(&mut h, &[[-90.0, 30.0], [90.0, 30.0]]);
    run(&mut h, "harness.draw_bundle");
    through(&mut h, &[[20.0, 100.0], [20.0, 60.0]]);
    h.state_mut().state.selection3d.clear();
    run(&mut h, "harness.merge_points");
    click(&mut h, v3(20.0, 60.0, 0.0));
    click(&mut h, v3(20.0, 30.0, 0.0));
    super::harness_mouse::key(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert_eq!(ho::shared_points(doc(&h), ws).len(), 1);

    // A wire from pin to pin.
    run(&mut h, "harness.draw_wire");
    for x in [-120.0, 120.0] {
        click(&mut h, v3(x, 0.0, 0.0));
    }
    assert!(h.state().state.harness_drawing.is_none());
    let wire = paths(&h, ws, PathKind::Wire)[0];
    for (side, to) in [(EndSide::A, ends[0]), (EndSide::B, ends[1])] {
        let end = hpa::end(wire, side);
        assert!(matches!(end, End::Pin { placement, .. } if placement == to));
    }

    // The tray, and a ribbon cable of no part beside it.
    run(&mut h, "harness.place_cable_tray");
    through(&mut h, &[[-90.0, -50.0], [90.0, -50.0]]);
    let tray = doc(&h).children(ws).find(|o| ct::is_tray(o)).unwrap();
    assert_eq!(hpa::points(doc(&h), tray).len(), 2);
    run(&mut h, "harness.prototype_ribbon_cable");
    h.get_by_label("Continue").click();
    h.run_steps(3);
    through(&mut h, &[[-100.0, 60.0], [-20.0, 60.0]]);
    let ribbon = paths(&h, ws, PathKind::Cable)
        .into_iter()
        .find(|o| {
            let part = seized_core::part_reference::stored(doc(&h), o.text(hpa::PART_KEY), "");
            part.is_some_and(|p| item_type(p) == Some(ItemType::RibbonCable))
        })
        .expect("the ribbon cable");
    assert!(!seized_core::harness_cable_place::content(doc(&h), ws, ribbon.id).is_empty());
    assert_eq!(message(&h), None);
}
