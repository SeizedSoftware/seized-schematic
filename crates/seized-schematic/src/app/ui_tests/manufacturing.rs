//! Manufacturing (T14.13), through the running application's frame loop.

use super::*;
use seized_core::outline::PointKind;
use seized_core::outline_page as op;
use seized_geom::pt;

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
    h.get_by_label("Subcounter");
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
