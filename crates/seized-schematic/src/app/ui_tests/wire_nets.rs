//! Phase busbars, net optimisation and wire bundles (T14.10, ADR-0243) through the running
//! application's frame loop.

use super::view3d_mouse::{click, command, doc, look};
use super::*;
use seized_core::command::Change;
use seized_core::connection as cn;
use seized_core::connection_data as cd;
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;
use seized_core::{net_chain, phase_busbar, routing, wire_bundles};
use seized_geom::view3d::Viewpoint;

use crate::routing3d_ui::routing_tests::wired_in;
use crate::viewport3d::Highlight;

const WIRE: &str =
    "general/general_special_functions/connection/connection_definition/conductor_wire";

/// -K1, -K2 and -K3 in a row above a duct, seen from the front, a wire from -K1 to each of the
/// others: their items and the two wires.
fn net(dir: &std::path::Path) -> (Checked, [ObjectId; 3], [ObjectId; 2]) {
    let mut h = harness_sized(dir, 1800.0);
    let s = &mut h.state_mut().state;
    let (_, k) = wired_in(s, dir);
    let doc = &s.session().unwrap().doc;
    let wire = doc.get(k).unwrap();
    let ends = [cn::SOURCE_FUNCTION_KEY, cn::TARGET_FUNCTION_KEY]
        .map(|key| wire.text(key).parse().map(ObjectId).unwrap());
    let copy = |o: ObjectId, sets: &[(&str, &str)]| {
        let old = doc.get(o).unwrap();
        let mut new = Object::new(&old.class);
        new.parent = old.parent;
        new.props = old.props.clone();
        for (key, v) in sets {
            new.props.insert_raw(key, 0, Value::Text((*v).into()));
        }
        new
    };
    let k3 = copy(
        ends[1],
        &[(seized_core::identifier::Block::Device.key(), "K3")],
    );
    let second = copy(
        k,
        &[
            (cn::TARGET_FUNCTION_KEY, &k3.id.to_string()),
            (cd::COLOR_KEY, "RD"),
        ],
    );
    let (f3, l) = (k3.id, second.id);
    let space = s.view3d.layout_space.unwrap();
    let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
    let mut changes = vec![Change::Insert(k3), Change::Insert(second)];
    for id in [k, l] {
        // As the navigators make them: wires no page draws.
        changes.push(Change::set(id, cn::ADMINISTRATION_KEY, Value::Int(2)));
        let wire = Value::Text(WIRE.into());
        changes.push(Change::set(id, cn::DEFINITION_KEY, wire));
    }
    let session = &mut s.project.as_mut().unwrap().session;
    session.commit_system("net", changes).unwrap();
    let size = (40.0, 80.0, 60.0);
    s.place_devices_3d(surface, &[f3], (350.0, 600.0), &Default::default(), |_| {
        size
    })
    .unwrap();
    let c = s.completion();
    let doc = &s.session().unwrap().doc;
    let items = [ends[0], ends[1], f3].map(|f| {
        let (item, _) = seized_core::route3d::placement_of(doc, f, &c).unwrap();
        item.id
    });
    s.connection_nav.selected.clear();
    h.run_steps(4);
    look(&mut h, Viewpoint::Top);
    (h, items, [k, l])
}

fn click_item(h: &mut Checked, item: ObjectId) {
    let body = h.state().state.view3d.picker.body(item).unwrap();
    let corners = body.corners().unwrap();
    click(h, (corners[0] + corners[7]) * 0.5);
}

fn press(h: &mut Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(4);
}

/// The ends of the live wires, by the devices' tags.
fn wires(h: &Checked) -> Vec<(String, String)> {
    let doc = doc(h);
    let tag = |e: Option<cn::End>| {
        let f = e.and_then(|e| doc.get(e.function)).unwrap();
        f.text(seized_core::identifier::Block::Device.key())
            .to_string()
    };
    // Which end is the source follows the devices' order, not the clicks'.
    let mut out: Vec<_> = cn::connections(doc)
        .filter(|k| !net_chain::superseded(k.0))
        .map(|k| (tag(k.source()), tag(k.target())))
        .map(|(a, b)| if a <= b { (a, b) } else { (b, a) })
        .collect();
    out.sort();
    out
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.into(), b.into())
}

#[test]
fn a_net_is_connected_in_the_order_of_the_clicks() {
    // RTE-030 AC: clicking A, C, B gives A-C and C-B.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, [k1, k2, k3], [k, _]) = net(tmp.path());
    h.state_mut().state.connection_nav.selected = vec![k];
    command(&mut h, "Routes", "Optimize nets manually");
    let shown = |h: &Checked, id| h.state().state.net_highlights().unwrap()[&id];
    assert_eq!(shown(&h, k1), Highlight::Open);
    click_item(&mut h, k1);
    click_item(&mut h, k3);
    assert_eq!(shown(&h, k1), Highlight::HalfJoined);
    assert_eq!(shown(&h, k2), Highlight::Open);
    // The placement clicked twice joins nothing.
    click_item(&mut h, k3);
    assert_eq!(h.state().state.status, "The two points are joined already");
    click_item(&mut h, k2);
    assert!(h.state().state.tools3d.running.is_none(), "all joined");
    h.get_by_label("Close last daisy chains into a ring");
    press(&mut h, "OK");
    assert_eq!(wires(&h), [pair("K1", "K3"), pair("K2", "K3")]);
    // Routed at once, the wires they replace no more.
    assert!(routing::routing_connection_of(doc(&h), k).is_none());
    let routed = wire_bundles::routed(doc(&h));
    assert_eq!(routed.len(), 2);

    command(&mut h, "Routes", "Undo net optimization");
    assert_eq!(wires(&h), [pair("K1", "K2"), pair("K1", "K3")]);
}

#[test]
fn nets_are_optimized_after_a_preview() {
    // RTE-029: K1-K3-K2 is shorter than both wires from K1; too large nets are reported.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, _) = net(tmp.path());
    command(&mut h, "Routes", "Optimize nets");
    press(&mut h, "OK");
    assert_eq!(
        h.state().state.status,
        "Select the connections or items of a net"
    );
    press(&mut h, "Apply to entire project");
    let new = |h: &Checked| h.query_all_by_label("New").count();
    let before = new(&h);
    press(&mut h, "OK");
    h.get_by_label("Preview of result");
    assert_eq!(new(&h) - before, 2);
    press(&mut h, "OK");
    let got = wires(&h);
    assert_eq!(got.len(), 2);
    assert!(!got.contains(&pair("K1", "K2")), "{got:?}");
}

#[test]
fn wires_are_bundled_by_schemes_put_together_in_the_dialogs() {
    // RTE-031, RTE-032: a scheme made with the mouse numbers red and black wires apart.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, [k, l]) = net(tmp.path());
    h.state_mut().state.route_3d(None).unwrap();
    command(&mut h, "Routes", "Bundle routing connections");
    press(&mut h, "New");
    h.get_by_label("Scheme 1");
    press(&mut h, "…");
    // The criteria of New bundle on change: a scheme of its own with the colour.
    press(
        &mut h,
        "Edit scheme: New bundle if property value has changed",
    );
    h.get_all_by_role_and_label(Role::TextInput, "Name")
        .last()
        .unwrap()
        .click();
    h.run_steps(2);
    h.input_mut()
        .events
        .push(egui::Event::Text("Colour".into()));
    h.run_steps(2);
    press(&mut h, "New…");
    h.get_all_by(|n| n.role() == Role::ComboBox && n.value().as_deref() == Some("Connection"))
        .last()
        .unwrap()
        .click();
    h.run_steps(4);
    press(&mut h, "Connection color number");
    press(&mut h, "OK");
    let named = |h: &Checked| h.query_all_by_label("Colour").count();
    assert!(named(&h) > 0 || h.query_by_value("Colour").is_some());
    press(&mut h, "OK");
    press(&mut h, "OK");
    // Both connections, a bundle each; the second is moved to bundle 7.
    let second = h.get_by_role_and_label(Role::TextInput, "New 2");
    second.click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::Text("7".into()));
    h.run_steps(2);
    press(&mut h, "OK");
    let bundle = |id| {
        let o = doc(&h).get(id).unwrap();
        assert_eq!(o.text(wire_bundles::GROUP_KEY), "Scheme 1");
        o.text(wire_bundles::BUNDLE_KEY).to_string()
    };
    let mut got = [bundle(k), bundle(l)];
    got.sort();
    assert_eq!(got, ["1", "7"]);
    // The scheme is there the next time.
    command(&mut h, "Routes", "Bundle routing connections");
    h.get_by_label("Scheme 1");
}

#[test]
fn connections_between_framed_devices_become_a_phase_busbar() {
    // RTE-009, RTE-010.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, items, [k, _]) = net(tmp.path());
    h.state_mut().state.selection3d = items.to_vec();
    command(&mut h, "Routes", "Generate phase busbar connections");
    assert_eq!(h.get_all_by_label("-K1:A1").count(), 2);
    h.get_by_label("-K2:A1").click();
    h.run_steps(2);
    press(&mut h, "Generate phase busbar connection");
    assert!(phase_busbar::is_connection(doc(&h).get(k).unwrap()));
    press(&mut h, "Assign phase busbar…");
    h.get_all_by_role_and_label(Role::TextInput, "DT")
        .last()
        .unwrap()
        .click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("-WB1".into()));
    h.run_steps(2);
    press(&mut h, "OK");
    let made: Vec<ObjectId> = doc(&h)
        .of_class(seized_core::function::CLASS)
        .filter(|o| phase_busbar::is_busbar(o))
        .map(|o| o.id)
        .collect();
    assert_eq!(made.len(), 1, "{}", h.state().state.status);
    // Placed without a part, its size is asked for: as long as what it joins lies apart.
    let reach = {
        let busbar = doc(&h).get(made[0]).unwrap();
        phase_busbar::reach(doc(&h), busbar, &h.state().state.completion())
    };
    assert!(reach > 0.0);
    h.state_mut().state.place_generated_3d(&made).unwrap();
    h.run_steps(3);
    assert!(h.query_by_label("Device dimensions").is_some());
    let size = h.state().state.fallback_size(doc(&h), made[0].into());
    assert_eq!(size.0, reach + 20.0);
    press(&mut h, "OK");
    assert!(h.state().state.tools3d.running.is_some());
    assert_eq!(
        h.state().state.tools3d.sizes[&made[0].into()].0,
        reach + 20.0
    );
    h.state_mut().state.cancel_tool3d();
    press(&mut h, "Delete phase busbar connection");
    assert!(!phase_busbar::is_connection(doc(&h).get(k).unwrap()));
}

#[test]
fn framed_connections_are_routed_freely() {
    // RTE-021, MFG-046: selected before the command, or framed after it.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, items, _) = net(tmp.path());
    let curves = |h: &Checked| {
        doc(h)
            .of_class(seized_core::routing_aids3d::CURVE_CLASS)
            .count()
    };
    command(&mut h, "Routing", "Free routing");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.state_mut().state.selection3d = items.to_vec();
    h.run_steps(3);
    assert_eq!(curves(&h), 0, "Escape ends the command");
    h.state_mut().state.selection3d.clear();
    command(&mut h, "Routing", "Free routing");
    h.state_mut().state.selection3d = vec![items[2]];
    h.run_steps(3);
    assert_eq!(curves(&h), 1, "{}", h.state().state.status);
    h.state_mut().state.selection3d = vec![items[0]];
    command(&mut h, "Routing", "Free routing");
    assert_eq!(curves(&h), 2, "{}", h.state().state.status);
}
