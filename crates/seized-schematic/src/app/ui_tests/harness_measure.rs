//! Measuring, placing again and cutting planes picked in a harness 3D document (T14.23; spec
//! HPRJ-029, HPRJ-030, HPRJ-066, HPRJ-069, HPRJ-081, HPRJ-087).

use super::harness_mouse::{connector, key, look, right_click, workspace};
use super::view3d_mouse::{click, doc, point};
use super::*;
use seized_core::harness_bookmarks as hb;
use seized_core::harness_cutting as hc;
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_part::NewItem;
use seized_core::harness_paths::{self as hpa, End, PathKind};
use seized_core::harness_pins as pn;
use seized_core::harness_window3d as w3;
use seized_core::value::Value;
use seized_geom::design::Aux;
use seized_geom::view3d::{Viewpoint, v3};

use crate::viewport3d::Mark3d;

fn run(h: &mut Checked, id: &str) {
    let s = &mut h.state_mut().state;
    s.run_action(None, id, &mut Default::default()).unwrap();
    h.run_steps(3);
}

fn press(h: &mut Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(4);
}

fn shows(h: &Checked, text: &str) -> bool {
    h.query_all_by_label(text).next().is_some()
}

#[test]
fn a_chain_is_measured_in_the_view_and_goes_with_the_next_command() {
    // HPRJ-087 AC: three points, their total, ended with the right button.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    look(&mut h, Viewpoint::Top);
    run(&mut h, "harness.measure");
    press(&mut h, "Continued distance");
    for p in [v3(0.0, 0.0, 0.0), v3(30.0, 40.0, 0.0), v3(30.0, 100.0, 0.0)] {
        click(&mut h, p);
    }
    right_click(&mut h, v3(90.0, 0.0, 0.0));
    let links = |h: &Checked| {
        let p = h.state().state.harness_panel.as_ref().unwrap();
        (p.measure.active, p.measure.links.clone())
    };
    let (active, l) = links(&h);
    assert!(active && l.done && l.points.len() == 3);
    let total = seized_geom::primitives::chain(&l.points).1;
    assert!((total - 110.0).abs() < 2.0, "{total}");
    assert!(shows(&h, &format!("Total {total:.2} mm")));
    // Delete takes it away, the command goes on; another command ends it.
    point(&mut h, v3(90.0, 0.0, 0.0));
    key(&mut h, egui::Modifiers::NONE, egui::Key::Delete);
    assert!(links(&h).0 && links(&h).1.points.is_empty());
    click(&mut h, v3(0.0, 0.0, 0.0));
    let s = &mut h.state_mut().state;
    s.start_harness_path(PathKind::Bundle).unwrap();
    h.run_steps(2);
    assert!(!links(&h).0 && links(&h).1.points.is_empty());
}

#[test]
fn a_drawing_is_measured_on_its_page() {
    // HPRJ-087 in a 2D document: the ends of a 100 mm bundle are caught.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _) = workspace(tmp.path());
    let s = &mut h.state_mut().state;
    s.start_harness_path(PathKind::Bundle).unwrap();
    for p in [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0]] {
        s.harness_path_point(p).unwrap();
    }
    let b = s.finish_harness_path(None).unwrap();
    let harness = s.create_wire_harness().unwrap();
    s.assign_wire_harness(b, Some(harness)).unwrap();
    let kind = seized_core::harness_project::DocKind::Nailboard;
    let w = s.nailboard_wizard_from_open(kind).unwrap();
    let board = s.create_nailboard(&w).unwrap();
    let page = s.board_page(board).unwrap();
    s.open_page(page);
    s.harness_window = None;
    let d = s.project_doc().unwrap();
    let l = seized_core::harness_nailboard::layout(d, d.get(board).unwrap());
    let (a, b) = (l.point(l.segments[0].a), l.point(l.segments[0].b));
    h.run_steps(6);
    click_page_at(&mut h, a.x as f32, a.y as f32 + 60.0);
    run(&mut h, "harness.measure");
    press(&mut h, "Continued distance");
    for p in [a, b, a] {
        click_page_at(&mut h, p.x as f32 + 0.3, p.y as f32);
    }
    assert!(shows(&h, "Total 200.00 mm"));
    right_click_page_at(&mut h, a.x as f32, a.y as f32 + 30.0);
    assert!(!shows(&h, "Cancel action"));
    assert!(h.state_mut().state.board_links().unwrap().done);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(h.state_mut().state.board_links().unwrap().points.is_empty());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state_mut().state.board_links().is_none());
    // Nothing of it was stored.
    let d = doc(&h);
    assert!(!seized_core::graphics::elements(d, page).is_empty());
}

#[test]
fn history_and_bookmarks_place_each_part_the_way_of_its_type() {
    // HPRJ-029, HPRJ-030.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    connector(&mut h, ws, 0.0);
    let s = &mut h.state_mut().state;
    let wire = NewItem {
        number: "W-1".into(),
        category: ItemType::Wire.label().into(),
        starters: vec![
            (pn::CROSS_SECTION_KEY.into(), Value::Dec(1.5)),
            (pn::OUTSIDE_DIAMETER_KEY.into(), Value::Dec(2.0)),
        ],
        ..NewItem::default()
    };
    s.create_harness_item(ItemType::Wire, &wire).unwrap();
    s.open_harness_navigator().unwrap();
    look(&mut h, Viewpoint::Top);
    let marks = |h: &Checked| -> Vec<String> {
        let b = &h.state().state.harness_bookmarks.as_ref().unwrap();
        hb::list(&b.session.doc)
            .iter()
            .map(|o| seized_core::parts::Part(o).number().to_string())
            .collect()
    };
    // Add bookmarks: several parts chosen in the list.
    press(&mut h, "Bookmarks (0)");
    press(&mut h, "Add bookmarks");
    press(&mut h, "C-1");
    h.input_mut()
        .events
        .push(egui::Event::ModifiersChanged(egui::Modifiers::COMMAND));
    let p = h.get_all_by_label("W-1").last().unwrap().rect().center();
    h.input_mut().events.push(egui::Event::PointerMoved(p));
    for pressed in [true, false] {
        super::view3d_mouse::button(&mut h, p, pressed, egui::Modifiers::COMMAND);
    }
    h.input_mut()
        .events
        .push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(2);
    press(&mut h, "OK");
    assert_eq!(marks(&h), ["C-1", "W-1"]);
    // The menu of a wire's row draws a wire of it.
    let row = |h: &mut Checked, number: &str, command: &str| {
        // The list's own row comes before the library's.
        let row = h.get_all_by_label(number).next().unwrap();
        let at = row.rect().center();
        row.click_secondary();
        h.run_steps(3);
        // Other buttons have that name too: the menu's is beside the mouse.
        h.get_all_by_label(command)
            .min_by(|a, b| {
                let d = |n: &egui_kittest::Node| n.rect().distance_to_pos(at);
                d(a).total_cmp(&d(b))
            })
            .unwrap()
            .click();
        h.run_steps(4);
    };
    row(&mut h, "W-1", "Place");
    let kind = |h: &Checked| {
        let d = h.state().state.harness_drawing.as_ref();
        d.map(|d| d.draft.kind)
    };
    assert_eq!(kind(&h), Some(PathKind::Wire));
    let s = &mut h.state_mut().state;
    let from = s.add_harness_aux_pin([0.0, 50.0, 0.0]).unwrap();
    let to = s.add_harness_aux_pin([100.0, 50.0, 0.0]).unwrap();
    s.harness_path_end(End::Aux(from)).unwrap();
    let id = s.harness_path_end(End::Aux(to)).unwrap().unwrap();
    assert_eq!(doc(&h).get(id).unwrap().text(hpa::PART_KEY), "W-1");
    // It is in the history now, before the connector; that one is placed by a click.
    let history = &h.state().state.harness_panel.as_ref().unwrap().history.0;
    assert_eq!(
        history.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(),
        ["W-1", "C-1"]
    );
    h.run_steps(3);
    row(&mut h, "C-1", "Place");
    assert!(h.state().state.harness_navigator.as_ref().unwrap().armed);
    click(&mut h, v3(100.0, -100.0, 0.0));
    let placed = |h: &Checked| {
        let d = doc(h);
        d.children(ws)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
            .count()
    };
    assert_eq!(placed(&h), 2);
    h.state_mut()
        .state
        .harness_navigator
        .as_mut()
        .unwrap()
        .armed = false;
    h.run_steps(3);
    row(&mut h, "W-1", "Delete");
    assert_eq!(marks(&h), ["C-1"]);
}

#[test]
fn a_surface_becomes_a_cutting_plane_and_views_get_tiles_of_their_own() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    // The part has a mounting point of its own.
    let l = h.state_mut().state.harness_library.as_mut().unwrap();
    let part = seized_core::parts::find(&l.db.session.doc, "C-1", "").unwrap();
    let mounting = w3::add_aux(
        &l.db.session.doc,
        part.id,
        &Aux::MountingPoint,
        &Default::default(),
        "M1",
    );
    let (_, c) = mounting.unwrap();
    l.db.session.commit("mounting point", c).unwrap();
    connector(&mut h, ws, 0.0);
    look(&mut h, Viewpoint::Top);
    // HPRJ-069: the top of the connector.
    let before = hc::planes(doc(&h).get(ws).unwrap(), hc::PLANES_KEY).len();
    press(&mut h, "Cutting planes");
    press(&mut h, "Pick a surface");
    click(&mut h, v3(1.0, 1.0, 0.0));
    let planes = hc::planes(doc(&h).get(ws).unwrap(), hc::PLANES_KEY);
    assert_eq!(planes.len(), before + 1);
    assert!(h.state().state.harness_cutting_pick.is_none());

    // HPRJ-066: a view of its own.
    press(&mut h, "Cutting planes");
    press(&mut h, "Views");
    press(&mut h, "Add view");
    let views = |h: &Checked| {
        let d = doc(h);
        (1..=20)
            .filter(|n| seized_core::saved_views3d::on_tile(d, ws, *n).is_some())
            .count()
    };
    assert_eq!(views(&h), 1);

    // HPRJ-081: V hides what is shown, then shows it with the parts' coordinate systems.
    let frames = |h: &mut Checked| {
        let ctx = h.ctx.clone();
        let marks = h.state_mut().state.harness_marks(ws, &ctx);
        let thin = |m: &&Mark3d| matches!(m, Mark3d::Line { width, .. } if *width == 1.5);
        marks.iter().filter(thin).count()
    };
    assert_eq!(frames(&mut h), 0);
    run(&mut h, "harness.show_auxiliary");
    assert_eq!(frames(&mut h), 0);
    run(&mut h, "harness.show_auxiliary");
    let find = &h.state().state.harness_panel.as_ref().unwrap().find;
    assert!(find.show_frames && !find.hide_auxiliary);
    assert_eq!(frames(&mut h), 3);
}
