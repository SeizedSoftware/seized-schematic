//! The keys of the harness windows, through the application (T14.23; spec HPRJ-003 to
//! HPRJ-005, HLIB-004): one key does the same in a 3D document, a drawing and a library part.

use super::harness_mouse::{connector, key, look, workspace};
use super::view3d_mouse::{doc, point};
use super::*;
use seized_core::action::KeyScope;
use seized_core::harness_board_layers as bl;
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_part as hp;
use seized_core::harness_window2d as w2;
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_geom::view3d::{Viewpoint, v3};

use crate::handles3d::Handles;
use crate::harness_window2d_ui::Node;

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const CTRL: egui::Modifiers = egui::Modifiers::COMMAND;
const ALT: egui::Modifiers = egui::Modifiers::ALT;
const SHIFT: egui::Modifiers = egui::Modifiers::SHIFT;

/// The period of the main keys: the test window's own key presses look like the keypad's.
fn period(h: &mut Checked) {
    h.input_mut().events.push(egui::Event::Key {
        key: egui::Key::Period,
        physical_key: Some(egui::Key::Period),
        pressed: true,
        repeat: false,
        modifiers: NONE,
    });
    h.run_steps(2);
}

#[test]
fn the_keys_of_a_3d_document_hide_show_zoom_and_place() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, -80.0);
    let b = connector(&mut h, ws, 80.0);
    look(&mut h, Viewpoint::Top);
    point(&mut h, v3(0.0, 60.0, 0.0));
    let hidden = |h: &Checked| [a, b].map(|id| hd::hidden(doc(h).get(id).unwrap()));
    h.state_mut().state.selection3d = vec![a];
    key(&mut h, NONE, egui::Key::H);
    assert_eq!(hidden(&h), [true, false]);
    // What is hidden stays selected, so that S brings it back.
    key(&mut h, NONE, egui::Key::S);
    assert_eq!(hidden(&h), [false, false]);
    key(&mut h, CTRL, egui::Key::H);
    assert_eq!(hidden(&h), [false, true]);
    key(&mut h, ALT, egui::Key::H);
    assert_eq!(hidden(&h), [false, false]);
    key(&mut h, NONE, egui::Key::M);
    assert_eq!(h.state().state.harness_mouse.handles, Some(Handles::Move));
    key(&mut h, NONE, egui::Key::M);
    // Z zooms, but holds the axis while a path is drawn; in the settings it shows in red.
    key(&mut h, NONE, egui::Key::Z);
    assert!(h.state().state.harness_mouse.zoom_area);
    key(&mut h, NONE, egui::Key::Z);
    key(&mut h, NONE, egui::Key::B);
    assert!(h.state().state.harness_drawing.is_some());
    key(&mut h, NONE, egui::Key::Z);
    let s = &h.state().state;
    assert!(!s.harness_mouse.zoom_area);
    assert!(s.harness_mouse.aids.lock.is_some());
    let red = s.keymap.shadowing("harness.zoom_area");
    assert!(red.iter().any(|id| id == "harness.lock_z"), "{red:?}");
    key(&mut h, NONE, egui::Key::Escape);
    // C opens the navigator for connectors, P for all parts.
    key(&mut h, NONE, egui::Key::C);
    assert!(h.state().state.harness_navigator.is_some());
}

#[test]
fn the_keypad_dot_shows_the_home_view_and_ctrl_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    connector(&mut h, ws, 0.0);
    look(&mut h, Viewpoint::Left);
    point(&mut h, v3(0.0, 60.0, 0.0));
    let view = |h: &Checked| h.state().state.view3d.camera.view;
    h.state_mut()
        .state
        .set_setting(
            seized_core::view3d_settings::ANIMATE_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
    key(&mut h, CTRL, egui::Key::Period);
    key(&mut h, NONE, egui::Key::Num7);
    assert_eq!(view(&h), Viewpoint::Top.view());
    key(&mut h, NONE, egui::Key::Period);
    assert_eq!(view(&h), Viewpoint::Left.view());
    // The period of the main keys is Place control point.
    period(&mut h);
    let status = &h.state().state.status;
    assert!(status.contains("Select a path first"), "{status}");
}

/// The application with a new connector C-9 of the library beside the project.
fn part(dir: &std::path::Path) -> (Checked, ObjectId) {
    let (mut h, _) = workspace(dir);
    let data = hp::NewItem {
        number: "C-9".into(),
        category: "Connectors".into(),
        ..hp::NewItem::default()
    };
    let s = &mut h.state_mut().state;
    let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
    s.harness_window = None;
    (h, part)
}

#[test]
fn the_same_keys_work_in_a_library_part_s_3d_window() {
    use seized_geom::primitives::{Placement, Primitive};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, part) = part(tmp.path());
    let s = &mut h.state_mut().state;
    s.open_part_window3d(part).unwrap();
    let mut balls = Vec::new();
    for (name, x) in [("A", -60.0), ("B", 60.0)] {
        let at = Placement {
            t: v3(x, 0.0, 0.0),
            ..Placement::default()
        };
        let (id, cs) = w3::add_primitive(part, &Primitive::Sphere { r: 10.0 }, &at, name).unwrap();
        s.library_commit("ball", cs).unwrap();
        balls.push(id);
    }
    h.run_steps(3);
    look(&mut h, Viewpoint::Top);
    // Below the windows over the view.
    point(&mut h, v3(0.0, -80.0, 0.0));
    let shown = |h: &Checked| {
        let d = h.state().state.library_doc().unwrap();
        balls
            .iter()
            .map(|id| w3::visible(d.get(*id).unwrap()))
            .collect::<Vec<_>>()
    };
    h.state_mut().state.harness_w3d.as_mut().unwrap().selection = vec![balls[0]];
    key(&mut h, NONE, egui::Key::H);
    assert_eq!(shown(&h), [false, true]);
    key(&mut h, NONE, egui::Key::S);
    key(&mut h, CTRL, egui::Key::H);
    assert_eq!(shown(&h), [true, false]);
    key(&mut h, ALT, egui::Key::H);
    assert_eq!(shown(&h), [true, true]);
    // The views are those of the documents: 3 is the rear, not the right.
    key(&mut h, NONE, egui::Key::Num3);
    h.run_steps(8);
    assert_eq!(h.state().state.view3d.camera.view, Viewpoint::Rear.view());
    // All selected, grouped and copied: the group and the two spheres once more.
    let count = |h: &Checked| {
        let d = h.state().state.library_doc().unwrap();
        w3::with_contents(d, part, &[part]).len()
    };
    let before = count(&h);
    key(&mut h, CTRL, egui::Key::A);
    let w = |h: &Checked| {
        h.state()
            .state
            .harness_w3d
            .as_ref()
            .unwrap()
            .selection
            .clone()
    };
    assert_eq!(w(&h).len(), 2);
    key(&mut h, CTRL, egui::Key::G);
    assert_eq!((w(&h).len(), count(&h)), (1, before + 1));
    let s = &mut h.state_mut().state;
    s.run_action(None, "edit.copy", &mut Default::default())
        .unwrap();
    s.run_action(None, "edit.paste", &mut Default::default())
        .unwrap();
    h.run_steps(2);
    assert_eq!(count(&h), before + 4);
    key(&mut h, CTRL | SHIFT, egui::Key::G);
    assert_eq!(
        count(&h),
        before + 3,
        "the pasted group is gone, its spheres not"
    );
    // Ctrl+F2 adds a 2D window and goes there.
    key(&mut h, CTRL, egui::Key::F2);
    assert!(h.state().state.harness_w2d.is_some());
}

#[test]
fn the_same_keys_work_in_a_library_part_s_2d_window() {
    use seized_geom::{Shape, pt};
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, part) = part(tmp.path());
    let s = &mut h.state_mut().state;
    let window = s.add_window2d(part).unwrap();
    let mut two = Vec::new();
    for x in [0.0, 5.0] {
        let shape = Shape::rect(pt(x, 0.0), pt(x + 20.0, 20.0));
        let (id, c) = seized_core::graphics::new_element(window, shape);
        s.library_commit("box", vec![c]).unwrap();
        two.push(id);
    }
    s.open_part_window2d(part).unwrap();
    h.run_steps(4);
    let middle = h.ctx.content_rect().center();
    h.hover_at(middle);
    h.run_steps(2);
    assert!(h.state().state.harness_w2d.as_ref().unwrap().hovered);
    let w = |h: &Checked| {
        h.state()
            .state
            .harness_w2d
            .as_ref()
            .unwrap()
            .selection
            .clone()
    };
    h.state_mut().state.harness_w2d.as_mut().unwrap().selection = vec![Node::Object(two[0])];
    key(&mut h, NONE, egui::Key::H);
    let hidden = |h: &Checked| h.state().state.harness_w2d.as_ref().unwrap().hidden.len();
    assert_eq!(hidden(&h), 1);
    key(&mut h, ALT, egui::Key::H);
    assert_eq!(hidden(&h), 0);
    // The first drawn comes to the front.
    let order = |h: &Checked| {
        let d = h.state().state.library_doc().unwrap();
        let all = seized_core::graphics::elements(d, window);
        all.iter()
            .map(|e| e.id)
            .filter(|id| two.contains(id))
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&h), two);
    key(&mut h, CTRL | ALT, egui::Key::Plus);
    assert_eq!(order(&h), [two[1], two[0]]);
    key(&mut h, CTRL, egui::Key::Minus);
    assert_eq!(order(&h), two);
    let mode = |h: &Checked| {
        let d = h.state().state.library_doc().unwrap();
        d.get(window).unwrap().text(w2::GRID_MODE_KEY).to_string()
    };
    key(&mut h, ALT, egui::Key::C);
    assert_eq!(mode(&h), "invisible_grid");
    key(&mut h, ALT, egui::Key::K);
    assert_eq!(mode(&h), "key_points");
    key(&mut h, CTRL, egui::Key::A);
    assert_eq!(w(&h).len(), 2);
    let s = &mut h.state_mut().state;
    s.run_action(None, "edit.copy", &mut Default::default())
        .unwrap();
    s.run_action(None, "edit.paste", &mut Default::default())
        .unwrap();
    h.run_steps(2);
    let d = h.state().state.library_doc().unwrap();
    assert_eq!(seized_core::graphics::elements(d, window).len(), 4);
    let windows = |h: &Checked| w2::windows(h.state().state.library_doc().unwrap(), part).len();
    let before = windows(&h);
    key(&mut h, CTRL, egui::Key::F2);
    assert_eq!(windows(&h), before + 1);
    key(&mut h, CTRL | SHIFT, egui::Key::F2);
    assert_eq!(windows(&h), before);
}

#[test]
fn save_all_saves_every_changed_part_of_the_library() {
    // HPRJ-003 AC: Ctrl+Shift+S with two edited documents saves both.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, first) = part(tmp.path());
    let data = hp::NewItem {
        number: "C-10".into(),
        category: "Connectors".into(),
        ..hp::NewItem::default()
    };
    let s = &mut h.state_mut().state;
    s.create_harness_item(ItemType::Connector, &data).unwrap();
    s.harness_window = None;
    assert!(s.harness_drafts().contains(&first));
    assert_eq!(s.harness_drafts().len(), 2);
    h.run_steps(2);
    key(&mut h, CTRL | SHIFT, egui::Key::S);
    let s = &h.state().state;
    let waits = s.harness_window.as_ref().and_then(|w| w.saving.clone());
    // Those that lack something are kept and shown with what is wrong; none is passed over.
    assert_eq!(
        s.harness_drafts().len(),
        waits.map_or(0, |v| v.len()),
        "{}",
        s.status
    );
    assert!(s.status.starts_with("Parts saved"), "{}", s.status);
}

#[test]
fn a_drawing_has_its_grid_order_and_visibility_on_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
    let page = s.board_page(board).unwrap();
    s.open_page(page);
    s.view3d.hovered = false;
    s.canvas.has_keys = true;
    let run = |s: &mut AppState, id: &str| {
        s.run_action(None, id, &mut Default::default())
            .unwrap_or_else(|e| panic!("{id}: {e}"))
    };
    let grid = |s: &AppState| s.board_grid(page).map(|g| (g.shown, g.snaps)).unwrap();
    for (id, want) in [
        ("harness.free_grid", (true, false)),
        ("harness.invisible_grid", (false, true)),
        ("harness.visible_grid", (true, true)),
        ("harness.free_drawing", (false, false)),
    ] {
        run(&mut s, id);
        assert_eq!(grid(&s), want, "{id}");
    }
    run(&mut s, "harness.select_all");
    let all = s.element_selection.ids.clone();
    assert!(all.len() > 1);
    run(&mut s, "harness.hide");
    let hidden = |s: &AppState| {
        let d = s.project_doc().unwrap();
        all.iter()
            .filter(|id| hd::hidden(d.get(**id).unwrap()))
            .count()
    };
    assert_eq!(hidden(&s), all.len());
    run(&mut s, "harness.show_all");
    assert_eq!(hidden(&s), 0);
    // HPRJ-004 AC: one layer forward puts the element over the next one.
    let order = |s: &AppState| -> Vec<ObjectId> {
        let d = s.project_doc().unwrap();
        let v = seized_core::graphics::elements(d, page);
        v.iter().map(|e| e.id).collect()
    };
    let before = order(&s);
    s.element_selection.ids = [before[0]].into_iter().collect();
    run(&mut s, "harness.to_front");
    assert_eq!(order(&s).last(), Some(&before[0]));
    run(&mut s, "harness.to_back");
    assert_eq!(order(&s).first(), Some(&before[0]));
    let o = s.project_doc().unwrap().get(board).unwrap();
    assert!(!bl::global_grid(o));
    // Moving a segment, A changes the base point.
    run(&mut s, "harness.move_segment");
    use crate::harness_board_tools::BoardTool;
    use crate::tools::Tool;
    run(&mut s, "harness.segment_base");
    assert!(matches!(
        s.tools.active,
        Tool::Harness(BoardTool::MoveSegment {
            about_far: true,
            ..
        })
    ));
}

#[test]
fn no_two_commands_of_one_environment_share_a_key() {
    let tmp = tempfile::tempdir().unwrap();
    let h = harness(tmp.path());
    let s = &h.state().state;
    assert_eq!(s.keymap.conflicts(), []);
    // A key taken is named with its holder; another environment may have it too.
    let holders = s.keymap.holders("H", KeyScope::Harness);
    assert_eq!(holders, ["harness.hide"]);
}

#[test]
fn f2_renames_the_document_chosen_in_the_structure() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    h.state_mut().state.show_harness_structure();
    h.run_steps(3);
    let t = h.state_mut().state.harness_structure.as_mut().unwrap();
    t.selected = Some(seized_core::harness_project::Node::Document(ws));
    let name = |h: &Checked| {
        let o = doc(h).get(ws).unwrap();
        o.text(seized_core::harness_project::NAME_KEY).to_string()
    };
    let before = name(&h);
    h.run_steps(2);
    let over = h.get_by_label("Open after creation").rect().center();
    h.hover_at(over);
    h.run_steps(2);
    for (last, want) in [
        (egui::Key::Escape, before.as_str()),
        (egui::Key::Enter, "Front door"),
    ] {
        key(&mut h, NONE, egui::Key::F2);
        key(&mut h, CTRL, egui::Key::A);
        h.event(egui::Event::Text("Front door".into()));
        h.run_steps(2);
        key(&mut h, NONE, last);
        assert_eq!(name(&h), want);
    }
    key(&mut h, CTRL, egui::Key::N);
    assert!(h.query_by_label_contains("New harness project").is_some());
}
