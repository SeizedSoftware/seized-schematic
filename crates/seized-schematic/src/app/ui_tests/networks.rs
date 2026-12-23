//! Topology networks, wire harness definitions and nets as a user works with them: through
//! the navigators, the dialogs and the mouse on the page.

use super::*;
use seized_core::command::Change;
use seized_core::connection as cn;
use seized_core::object::{Document, ObjectId};
use seized_core::symbol::VariantName;
use seized_core::value::Value;
use seized_core::{harness as hn, net, routing as rt, topology as tp};
use seized_geom::pt;

fn doc(h: &Checked) -> Document {
    h.state().state.session().unwrap().doc.clone()
}

fn ml(text: &str) -> Value {
    Value::MlText(seized_core::value::MlText::single(
        seized_core::value::Lang::new("en"),
        text,
    ))
}

fn run_action(h: &mut Checked, id: &str) {
    h.state_mut().run(id, &mut ActionContext::new());
    h.run();
}

/// Two coils on one line of page 1, connected.
fn two_coils(h: &mut Checked) -> (ObjectId, [ObjectId; 2]) {
    let s = &mut h.state_mut().state;
    let page = s.open_pages()[0];
    let coils = [200.0, 170.0].map(|y| {
        s.place_symbol(page, pt(100.0, y), "IEC_Symbol", 1, VariantName::A)
            .unwrap()
    });
    s.update_connections(true).unwrap();
    (page, coils)
}

/// The coils of page 1 on a topology page, joined by a direct path and by one with a corner.
/// Returns the page and the paths: the direct one, then the two over the corner.
fn topology(h: &mut Checked) -> (ObjectId, [ObjectId; 3]) {
    let (_, coils) = two_coils(h);
    let s = &mut h.state_mut().state;
    s.set_setting(tp::DIALOG_SETTING, Value::Bool(false))
        .unwrap();
    let page = s
        .create_page("2", seized_core::PageType::Topology, "", "", "")
        .unwrap();
    s.open_page(page);
    let (a, b, corner) = (pt(40.0, 100.0), pt(140.0, 100.0), pt(90.0, 150.0));
    s.drop_functions(page, coils.to_vec());
    for at in [a, b] {
        s.pick_with(page, at, 1.0, false).unwrap();
    }
    s.run_action(
        Some(seized_core::action::Channel::Ribbon),
        "insert.routing_point",
        &mut ActionContext::new(),
    )
    .unwrap();
    s.pick_with(page, corner, 1.0, false).unwrap();
    let paths = [(a, b), (a, corner), (corner, b)].map(|(from, to)| {
        s.run_action(
            Some(seized_core::action::Channel::Ribbon),
            "insert.routing_path",
            &mut ActionContext::new(),
        )
        .unwrap();
        s.pick_with(page, from, 1.0, false).unwrap();
        s.pick_with(page, to, 1.0, false).unwrap();
        let middle = pt((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        tp::path_at(&s.session().unwrap().doc, page, middle, 1.0).expect("the path")
    });
    s.tools.cancel();
    h.run();
    (page, paths)
}

#[test]
fn a_dragged_path_changes_the_route_of_its_connections() {
    // CAB-045: Route creates the missing topology connection points and takes the short way;
    // CAB-056: the middle of a path dragged onto another path opens Change route with it.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let (_, [direct, up, down]) = topology(&mut h);
    run_action(&mut h, "topology.route");
    assert_eq!(rt::through_path(&doc(&h), direct).len(), 1);
    assert!(rt::through_path(&doc(&h), up).is_empty());
    let at = |h: &Checked, x, y| h.state().state.canvas.screen_of(egui::pos2(x, y));
    let (from, to) = (at(&h, 90.0, 100.0), at(&h, 65.0, 125.0));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    assert!(
        matches!(h.state().state.dialog, Some(Dialog::Reroute(_))),
        "status {:?}",
        h.state().state.status
    );
    h.get_by_label("Routing connections that change route");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run();
    let d = doc(&h);
    assert!(rt::through_path(&d, direct).is_empty());
    assert_eq!(rt::through_path(&d, up).len(), 1);
    assert_eq!(rt::through_path(&d, down).len(), 1);
}

#[test]
fn the_topology_navigator_filters_its_rows_and_opens_the_connection_filter() {
    // CAB-058: the predefined filters; CAB-054: the project's values offered in a dialog,
    // the switch leaving the choice as it is.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let (_, [direct, up, _]) = topology(&mut h);
    let s = &mut h.state_mut().state;
    s.set_setting(
        rt::FILTER_VALUES_SETTING,
        Value::Text("power;signal".into()),
    )
    .unwrap();
    for (id, name) in [(direct, "DIRECT"), (up, "UPWARD")] {
        let session = &mut s.project.as_mut().unwrap().session;
        session
            .commit(
                "names",
                vec![Change::set(
                    id,
                    "device_identifier",
                    Value::Text(name.into()),
                )],
            )
            .unwrap();
    }
    run_action(&mut h, "data.topology_navigator");
    assert!(h.query_all_by_label_contains("DIRECT").count() >= 1);
    h.state_mut().state.topology_nav.only = Some(tp::NavKind::Target);
    h.run();
    assert_eq!(h.query_all_by_label_contains("DIRECT").count(), 0);
    h.state_mut()
        .state
        .open_connection_filter(vec![direct, up])
        .unwrap();
    h.run();
    h.get_by_label("signal").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run();
    let d = doc(&h);
    for id in [direct, up] {
        assert_eq!(d.get(id).unwrap().text(rt::FILTER_KEY), "signal");
    }
    h.state_mut()
        .state
        .open_connection_filter(vec![direct])
        .unwrap();
    h.run();
    h.get_by_label("Filter active").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run();
    let o = doc(&h).get(direct).unwrap().clone();
    assert_eq!(o.text(rt::FILTER_KEY), "signal", "the choice stays");
    assert_eq!(o.get(rt::FILTER_OFF_KEY), Some(&Value::Bool(true)));
}

#[test]
fn partial_paths_placed_by_command_join_two_levels() {
    // CAB-047, CAB-053: the path up on one point, the path down on another: one pair.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let page = {
        let s = &mut h.state_mut().state;
        s.set_setting(tp::DIALOG_SETTING, Value::Bool(false))
            .unwrap();
        let page = s
            .create_page("2", seized_core::PageType::Topology, "", "", "")
            .unwrap();
        s.open_page(page);
        page
    };
    h.run();
    run_action(&mut h, "insert.routing_point");
    click_page_at(&mut h, 60.0, 100.0);
    click_page_at(&mut h, 60.0, 200.0);
    for (action, y) in [
        ("insert.partial_routing_path_up", 100.0),
        ("insert.partial_routing_path_down", 200.0),
    ] {
        run_action(&mut h, action);
        click_page_at(&mut h, 60.0, y);
        h.key_press(egui::Key::Escape);
        h.run();
    }
    let d = doc(&h);
    let partial: Vec<_> = d.children(page).filter(|o| rt::is_partial(o)).collect();
    assert_eq!(partial.len(), 2, "status {:?}", h.state().state.status);
    let c = h.state().state.completion();
    let key = |o| seized_core::function::Function(o).device_key(&c);
    assert_eq!(key(partial[0]), key(partial[1]), "they belong together");
}

#[test]
fn a_harness_exported_changed_and_synchronized_comes_back() {
    // CAB-074: the export of the definition selected in the navigator; CAB-073: a column per
    // property, only the relevant ones on request; OK writes the file's values.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let (_, [k1, _]) = two_coils(&mut h);
    let file = tmp.path().join("harness.json");
    let set = |h: &mut Checked, id, key: &str, v: Value| {
        let session = &mut h.state_mut().state.project.as_mut().unwrap().session;
        session.commit("t", vec![Change::set(id, key, v)]).unwrap();
    };
    let s = &mut h.state_mut().state;
    let id = s
        .new_harness_definition(&crate::harness_nav::NewDefinition {
            kind: hn::Kind::Harness,
            name: "MOTOR".into(),
            dt: "WH1".into(),
        })
        .unwrap();
    set(
        &mut h,
        k1,
        hn::Kind::Harness.name_key(),
        Value::Text("MOTOR".into()),
    );
    set(
        &mut h,
        k1,
        seized_core::function::FUNCTION_TEXT_KEY,
        ml("Pump"),
    );
    run_action(&mut h, "data.harness_navigator");
    assert!(h.query_all_by_label_contains("MOTOR").count() >= 1);
    h.state_mut().state.harness_nav.selected = vec![id];
    h.state_mut().state.element_selection.ids.clear();
    h.state_mut().state.open_harness_export();
    let mut export = h.state().state.harness_nav.export.clone().unwrap();
    assert_eq!(export.definitions, [id]);
    export.file = file.to_string_lossy().into();
    h.state_mut().state.export_harness(&export, None).unwrap();
    h.state_mut().state.harness_nav.export = None;
    set(
        &mut h,
        k1,
        seized_core::function::FUNCTION_TEXT_KEY,
        ml("Fan"),
    );
    let rows = h.state_mut().state.open_harness_import(&file).unwrap();
    assert!(rows >= 1);
    h.state_mut()
        .state
        .harness_nav
        .sync
        .as_mut()
        .unwrap()
        .functions_tab = true;
    h.run();
    h.get_by_label("Only relevant columns").click();
    h.run();
    let sync = h.state().state.harness_nav.sync.clone().unwrap();
    assert_eq!(
        h.state().state.sync_columns(&sync),
        [seized_core::function::FUNCTION_TEXT_KEY]
    );
    assert!(h.query_all_by_label_contains("Pump").count() >= 1);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run();
    assert!(h.state().state.harness_nav.sync.is_none());
    let d = doc(&h);
    let text = d.get(k1).unwrap();
    assert_eq!(
        text.get(seized_core::function::FUNCTION_TEXT_KEY),
        Some(&ml("Pump"))
    );
}

#[test]
fn a_net_is_defined_by_clicking_and_tracked() {
    // CON-047: the point placed on a line by a click opens its dialog, whose chains are built
    // by clicking the connection points; CON-050: net tracking names and colours the net.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness_sized(tmp.path(), 2200.0);
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let (page, _) = two_coils(&mut h);
    h.run();
    run_action(&mut h, "insert.net_definition_point");
    click_page_with(&mut h, 101.0, 182.0, egui::Modifiers::NONE);
    h.run_steps(8);
    let names: Vec<String> = {
        let d = h.state_mut().state.net_point.as_mut().expect("the dialog");
        d.name = "24V-A".into();
        d.points.iter().map(|p| p.name.clone()).collect()
    };
    let ids: Vec<String> = {
        let d = h.state().state.net_point.as_ref().unwrap();
        d.points.iter().map(|p| p.id.clone()).collect()
    };
    assert_eq!(ids, ["1", "2"], "{names:?}");
    h.get_by_label("Net connections").click();
    h.run();
    if h.state()
        .state
        .net_point
        .as_ref()
        .unwrap()
        .chains
        .is_empty()
    {
        h.get_by_label(&names[0]).click();
        h.run();
        h.get_by_label("Create daisy chain").click();
        h.run();
        h.get_by_label(&names[1]).click();
        h.run();
        h.get_by_label("End daisy chain").click();
        h.run();
    }
    let chains = h.state().state.net_point.as_ref().unwrap().chains.clone();
    assert_eq!(chains, [vec![1, 2]], "{names:?}");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    // A double-click opens the point again.
    let point = doc(&h);
    let point = point.children(page).find(|o| net::is(o)).unwrap();
    let Some(seized_geom::Shape::Point { at }) = seized_core::graphics::shape_of(point) else {
        panic!("a point")
    };
    double_click_page_at(&mut h, at.x as f32, at.y as f32);
    let chains = h.state().state.net_point.as_ref().map(|d| d.chains.len());
    assert_eq!(chains, Some(1));
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run();
    let d = doc(&h);
    assert_eq!(cn::connections(&d).count(), 1, "wired once");
    assert_eq!(
        cn::connections(&d).next().unwrap().0.text(net::NAME_KEY),
        "24V-A"
    );
    run_action(&mut h, "view.net_tracking");
    click_page_at(&mut h, 100.0, 185.0);
    let s = &h.state().state;
    assert_eq!(s.highlight.as_ref().map(|x| x.name.as_str()), Some("24V-A"));
    let (lines, _) = s.tracking_preview(page, seized_core::color::Background::White);
    assert!(!lines.is_empty());
}
