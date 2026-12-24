//! Manufacturing (T14.13), through the running application's frame loop.

use super::*;
use seized_core::drilling::DrillType;
use seized_core::outline::PointKind;
use seized_core::outline_page as op;
use seized_geom::{pt, view3d::v3};

#[test]
fn an_outline_is_drawn_with_the_mouse_and_given_its_points() {
    // MD-054…056 (ADR-0250): the dialog, a rectangle by two clicks, a pair of definition
    // points, their dialog and the check, on the page the editor opens.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    s.macros_dir = tmp.path().join("macros");
    h.run_steps(8);
    h.state_mut()
        .run("master.new_outline", &mut ActionContext::new());
    h.run_steps(8);
    h.get_by_role_and_label(Role::TextInput, "Name").focus();
    h.run_steps(8);
    h.input_mut()
        .events
        .push(egui::Event::Text("Profile".into()));
    h.run_steps(8);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(8);
    let (page, header) = h
        .state()
        .state
        .current_outline()
        .expect("the editor's page");
    let off = header.offset;
    let at = |x: f64, y: f64| {
        let p = off + pt(x, y);
        (p.x as f32, p.y as f32)
    };
    let click = |h: &mut Checked, x: f64, y: f64| {
        let (x, y) = at(x, y);
        click_page_with(h, x, y, egui::Modifiers::NONE);
        h.run_steps(8);
    };
    h.state_mut()
        .run("draw.rectangle", &mut ActionContext::new());
    h.run_steps(8);
    click(&mut h, 0.0, 0.0);
    click(&mut h, 100.0, 48.0);
    h.state_mut()
        .run("insert.outline_mounting_surface", &mut ActionContext::new());
    h.run_steps(8);
    // Clockwise along the top.
    click(&mut h, 12.0, 48.0);
    click(&mut h, 88.0, 48.0);
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    let s = &h.state().state;
    let o = op::outline_of(&s.session().unwrap().doc, page).unwrap();
    assert_eq!(o.elements.len(), 1);
    assert_eq!(o.points.len(), 2);
    assert!(
        o.points
            .iter()
            .all(|p| p.kind == PointKind::MountingSurface)
    );
    assert!(seized_core::outline::check(&o).is_empty());
    // A double-click on a point opens its dialog.
    let (x, y) = at(12.0, 48.0);
    double_click_page_at(&mut h, x, y);
    h.run_steps(8);
    h.get_by_role_and_label(Role::SpinButton, "Subcounter");
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    // Closing reads the project's settings again, the macros folder with them.
    let macros = h.state().state.macros_dir.clone();
    h.state_mut()
        .run("master.close_outline_editor", &mut ActionContext::new());
    h.run_steps(8);
    let files = seized_store::outline_file::list(&macros);
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("Profile.sscho2"));
}

#[test]
fn a_double_click_on_a_cut_out_opens_it_and_beside_it_the_panel() {
    // P3D-019: the cut-out under the mouse while the drilling view draws it.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, surface) = view3d_mouse::with_panel(tmp.path());
    let s = &mut h.state_mut().state;
    let c = &mut s.cutout_ui.cutout;
    c.kind = DrillType::Rectangle;
    c.dimensions = [80.0, 40.0, 0.0];
    let id = s.place_cutouts(surface, (200.0, 200.0), false).unwrap()[0];
    let mut opens = |drilling_view: bool, x: f64| {
        h.state_mut().state.view3d.drilling_view = drilling_view;
        h.run_steps(4);
        let on = {
            let doc = view3d_mouse::doc(&h);
            let surface = doc.get(surface).unwrap();
            seized_core::logic3d::world(doc, surface).apply(v3(x, 200.0, 0.0))
        };
        let at = view3d_mouse::point(&mut h, on);
        double_click_at(&mut h, at);
        h.run_steps(4);
        match h.state_mut().state.dialog.take() {
            Some(crate::state::Dialog::Area(d)) => Some(d.id),
            _ => None,
        }
    };
    assert_eq!(opens(true, 235.0), Some(id));
    assert_eq!(opens(true, 245.0), None, "beside it");
    assert_eq!(opens(false, 235.0), None, "not drawn");
}
