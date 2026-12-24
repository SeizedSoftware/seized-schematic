//! The tree view of a harness workspace worked with, through the application (T14.23; spec
//! HPRJ-026, HPRJ-071, HWS-002).

use super::harness_mouse::{connector, look, workspace};
use super::view3d_mouse::{doc, point};
use super::*;
use seized_core::harness_doc as hd;
use seized_core::harness_manipulate as hm;
use seized_core::harness_paths::{self as hpa, End, EndSide};
use seized_core::harness_tree::{self as ht, Group, Node, Row};
use seized_geom::view3d::{Viewpoint, v3};

use crate::harness_workspace_ui::Tab;

fn rows(h: &Checked, ws: seized_core::object::ObjectId) -> Vec<Row> {
    let groups = ht::tree(doc(h), ws);
    let nodes = groups.iter().flat_map(|g: &Group| &g.nodes);
    nodes.flat_map(Node::rows).collect()
}

/// The label of `row` as the panel shows it.
fn press(h: &mut Checked, name: &str) {
    let row = h.get_all_by_label(name).next().unwrap();
    row.scroll_to_me();
    // Scrolling takes its time.
    h.run_steps(8);
    h.get_all_by_label(name).next().unwrap().click();
    h.run_steps(3);
}

#[test]
fn a_wire_is_drawn_from_pin_to_pin_in_the_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let (a, b) = (connector(&mut h, ws, -60.0), connector(&mut h, ws, 60.0));
    look(&mut h, Viewpoint::Top);
    h.state_mut().state.harness_panel.as_mut().unwrap().tab = Tab::Tree;
    h.run_steps(2);
    let pins: Vec<Row> = rows(&h, ws)
        .into_iter()
        .filter(|r| matches!(r, Row::Pin { .. }))
        .collect();
    let of = |p| *pins.iter().find(|r| r.object() == p).unwrap();
    // The connectors unfold with `+` while they are selected.
    for id in [a, b] {
        h.state_mut().state.selection3d = vec![id];
        h.run_steps(2);
        h.input_mut().events.push(egui::Event::Text("+".into()));
        h.run_steps(3);
    }
    let names = [a, b].map(|p| ht::label(doc(&h), of(p)));
    point(&mut h, v3(100.0, 100.0, 0.0));
    h.key_press(egui::Key::W);
    h.run_steps(2);
    for name in &names {
        press(&mut h, name);
    }
    let s = &h.state().state;
    let m = s.harness_drawing.as_ref().map(|d| (&d.message, &d.draft));
    assert!(m.is_none(), "{m:?}");
    let wire = doc(&h).get(s.selection3d[0]).unwrap();
    assert_eq!(wire.class, hd::PATH_CLASS);
    let mut ends = [EndSide::A, EndSide::B].map(|side| match hpa::end(wire, side) {
        End::Pin { placement, .. } => placement,
        e => panic!("{e:?}"),
    });
    ends.sort();
    assert_eq!(ends, [a, b]);
    // HDOC-061: the tree shows what is selected; the wire's row is there to be clicked.
    let wire = wire.id;
    let label = ht::label(doc(&h), Row::Object(wire));
    h.state_mut().state.selection3d.clear();
    h.run_steps(2);
    press(&mut h, &label);
    assert_eq!(h.state().state.selection3d, [wire]);
    // Every category closes with `/`.
    h.input_mut().events.push(egui::Event::Text("/".into()));
    h.run_steps(3);
    assert_eq!(h.query_all_by_label(&names[0]).count(), 0);
}

#[test]
fn an_anchored_object_keeps_its_button_in_the_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, 0.0);
    h.state_mut().state.harness_panel.as_mut().unwrap().tab = Tab::Tree;
    h.run_steps(2);
    let near = |h: &Checked| h.query_all_by_label("Anchored").count();
    assert_eq!(near(&h), 0);
    h.state_mut()
        .state
        .anchor_harness_objects(&[a], true)
        .unwrap();
    h.run_steps(3);
    press(&mut h, "Anchored");
    assert!(!hm::anchored(doc(&h).get(a).unwrap()));
}
