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

#[test]
fn objects_go_into_the_box_and_the_complex_entity_chosen_in_the_tree() {
    use seized_core::harness_boxes as bx;
    use seized_core::harness_complex as cx;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let (a, b) = (connector(&mut h, ws, -60.0), connector(&mut h, ws, 60.0));
    let s = &mut h.state_mut().state;
    s.create_harness_box(bx::Kind::Device).unwrap();
    let second = s.create_harness_box(bx::Kind::Device).unwrap();
    s.harness_panel.as_mut().unwrap().tab = Tab::Tree;
    let ends = [a, b].map(|p| {
        let is = |r: &Row| match r {
            Row::Pin { placement, pin } if *placement == p => Some(End::Pin {
                placement: p,
                pin: *pin,
            }),
            _ => None,
        };
        rows(&h, ws).iter().find_map(is).unwrap()
    });
    let s = &mut h.state_mut().state;
    // Two boxes: the one meant is clicked in the tree; another row leaves the command be.
    s.selection3d = vec![a];
    s.add_to_harness_group(crate::harness_add_to_ui::Group::Box)
        .unwrap();
    h.run_steps(3);
    let other = ht::label(doc(&h), Row::Object(b));
    press(&mut h, &other);
    assert!(h.state().state.harness_adding.is_some());
    press(&mut h, "DB2");
    assert!(h.state().state.harness_adding.is_none());
    assert_eq!(bx::members(doc(&h), ws, second), [a]);
    // One complex entity: straight into it, asked about the wire that ends there.
    let s = &mut h.state_mut().state;
    let e = s.create_harness_entity(&[], cx::Naming::Index).unwrap();
    s.start_harness_path(hpa::PathKind::Wire).unwrap();
    for end in ends {
        s.harness_path_end(end).unwrap();
    }
    let wire = doc(&h)
        .children(ws)
        .find(|o| o.class == hd::PATH_CLASS)
        .unwrap()
        .id;
    let s = &mut h.state_mut().state;
    s.selection3d = vec![a];
    s.add_to_harness_group(crate::harness_add_to_ui::Group::Entity)
        .unwrap();
    h.run_steps(3);
    let label = ht::label(doc(&h), Row::Object(wire));
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, &label)
        .click();
    h.run_steps(3);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let mut members = cx::members(doc(&h).get(e).unwrap());
    members.sort();
    let mut all = vec![a, b, wire];
    all.sort();
    assert_eq!(members, all, "the wire brought its other end");
}

#[test]
fn a_position_is_typed_in_the_properties_and_the_home_button_keeps_a_view() {
    // HPRJ-034, HPRJ-024.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let id = connector(&mut h, ws, 0.0);
    let s = &mut h.state_mut().state;
    s.harness_structure = None;
    s.selection3d = vec![id];
    s.harness_panel.as_mut().unwrap().tab = crate::harness_workspace_ui::Tab::Properties;
    h.run_steps(4);
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Y");
    field.focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::Text("40".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let at = |h: &Checked| seized_core::harness_doc::position(doc(h).get(id).unwrap());
    assert_eq!(at(&h), [0.0, 40.0, 0.0]);
    let own = seized_geom::view3d::View {
        azimuth: 10.0,
        elevation: -20.0,
        roll: 0.0,
    };
    let view = &mut h.state_mut().state.view3d;
    view.go_to(own, false);
    h.run_steps(2);
    let home = h.get_all_by_label("Home").last().unwrap().rect().center();
    for modifiers in [egui::Modifiers::SHIFT, egui::Modifiers::NONE] {
        super::view3d_mouse::click_at(&mut h, home, modifiers);
        let v = h.state().state.view3d.camera.view;
        assert_eq!(v, own);
        h.state_mut()
            .state
            .view3d
            .go_to(seized_geom::view3d::Viewpoint::Top.view(), false);
        h.run_steps(2);
    }
}
