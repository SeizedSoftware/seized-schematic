//! Model views through their windows (P3D-049 to P3D-053, P3D-057, P3D-058).

use super::view3d_mouse::with_panel;
use super::*;
use crate::model_view_ui::{Manager, ViewDialog};
use seized_core::mechanics3d::LengthKind;
use seized_core::model_view::{self as mv, Kind, Settings};
use seized_core::object::ObjectId;
use seized_geom::view3d::Viewpoint;

fn click(h: &mut Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(4);
}

fn doc(h: &Checked) -> &seized_core::object::Document {
    &h.state().state.session().unwrap().doc
}

fn dialog(h: &mut Checked) -> &mut ViewDialog {
    let d = h.state_mut().state.model_views.view.as_mut();
    d.expect("the view's dialog is open")
}

fn run(h: &mut Checked, action: &str) {
    h.state_mut().run(action, &mut ActionContext::new());
    h.run_steps(4);
}

/// A panel with a rail in a layout space, and an open page to draw views on.
fn prepared(dir: &std::path::Path) -> (Checked, ObjectId, ObjectId) {
    let (mut h, surface) = with_panel(dir);
    let s = &mut h.state_mut().state;
    let rail = s
        .place_length_item(
            surface,
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((50.0, 400.0), (550.0, 400.0)),
        )
        .unwrap();
    let page = s
        .create_page("1", seized_core::PageType::PanelLayout, "", "", "")
        .unwrap();
    s.open_page(page);
    h.run_steps(4);
    (h, page, rail)
}

/// Draws a view's frame with `action`; its dialog is open.
fn draw(h: &mut Checked, action: &str) {
    run(h, action);
    click_page_at(h, 40.0, 40.0);
    click_page_at(h, 240.0, 240.0);
    h.run_steps(4);
}

fn view(h: &Checked, name: &str) -> (ObjectId, Settings) {
    let all = mv::views(doc(h));
    let o = all.into_iter().find(|v| v.text(mv::NAME_KEY) == name);
    let o = o.expect("the view exists");
    (o.id, Settings::of(o).unwrap())
}

#[test]
fn a_frame_drawn_on_the_page_asks_what_it_shows() {
    // P3D-050: two corners, then the dialog; the basic items chosen in the tree; a name
    // that is taken is refused.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page, rail) = prepared(tmp.path());
    draw(&mut h, "insert.model_view");
    assert!(mv::views(doc(&h)).is_empty(), "nothing before OK");
    dialog(&mut h).settings.viewpoint = Viewpoint::Top;
    click(&mut h, "3D object selection");
    let name = h.state().state.item_name_3d(rail);
    click(&mut h, &name);
    click(&mut h, "OK");
    assert_eq!(dialog(&mut h).settings.items, [rail]);
    click(&mut h, "OK");
    assert!(h.state().state.model_views.view.is_none());
    let (id, s) = view(&h, "1");
    assert_eq!((s.items, s.viewpoint), (vec![rail], Viewpoint::Top));
    let d = doc(&h);
    assert_eq!(d.get(id).unwrap().parent, Some(page));
    let frame = mv::frame(d.get(id).unwrap()).unwrap();
    assert_eq!((frame.width(), frame.height()), (200.0, 200.0));
    assert!(!mv::generated(d, id).is_empty(), "drawn at once");

    draw(&mut h, "insert.model_view");
    dialog(&mut h).settings.name = "1".into();
    click(&mut h, "OK");
    let told = "There is already a model view of this name";
    assert_eq!(dialog(&mut h).error.as_deref(), Some(told));
    click(&mut h, "Cancel");
    assert_eq!(mv::views(doc(&h)).len(), 1);
}

#[test]
fn hidden_items_and_the_frame_are_changed_in_the_views_windows() {
    // P3D-050, P3D-051, P3D-057: Toggle visibility, the Rectangle and Format tabs.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page, rail) = prepared(tmp.path());
    draw(&mut h, "insert.model_view");
    dialog(&mut h).settings.viewpoint = Viewpoint::Top;
    click(&mut h, "OK");
    let (id, _) = view(&h, "1");
    let drawn = |h: &Checked| mv::generated(doc(h), id).len();
    let all = drawn(&h);
    let s = &mut h.state_mut().state;
    s.element_selection.page = Some(page);
    s.element_selection.ids = [id].into();
    run(&mut h, "edit.model_view_visibility");
    let d = h.state_mut().state.model_views.toggle.as_mut().unwrap();
    assert!(d.1.hidden.is_empty());
    d.1.hidden.insert(rail);
    h.run_steps(2);
    click(&mut h, "OK");
    let (_, s) = view(&h, "1");
    assert_eq!(
        (s.hidden.as_slice(), s.selection.as_str()),
        (&[rail][..], "")
    );
    assert!(drawn(&h) < all, "the rail is no longer drawn");

    run(&mut h, "edit.model_view_properties");
    for tab in ["Display", "Rectangle", "Format"] {
        click(&mut h, tab);
    }
    dialog(&mut h).frame.2 = 180.0;
    click(&mut h, "OK");
    let frame = mv::frame(doc(&h).get(id).unwrap()).unwrap();
    assert_eq!(frame.max.x, 180.0);
}

#[test]
fn each_kind_of_view_has_its_manager() {
    // P3D-053, MFG-017, MFG-028: the views by layout space, updated, frozen and deleted.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, _) = prepared(tmp.path());
    for (action, kind, name) in [
        ("insert.model_view", Kind::ModelView, "Mv"),
        ("insert.drilling_view", Kind::DrillingView, "Dv"),
    ] {
        draw(&mut h, action);
        dialog(&mut h).settings.viewpoint = Viewpoint::Top;
        dialog(&mut h).settings.name = name.into();
        assert_eq!(Kind::of(&dialog(&mut h).settings), kind);
        click(&mut h, "OK");
    }
    let (drilling, _) = view(&h, "Dv");
    run(&mut h, "tools.drilling_views");
    h.get_by_label("2D drilling views");
    assert!(h.query_by_label("Mv").is_none(), "only its own kind");
    click(&mut h, "Dv");
    let selected = |h: &Checked| {
        let m: Option<&Manager> = h.state().state.model_views.manager.as_ref();
        m.unwrap().selected
    };
    assert_eq!(selected(&h), Some(drilling));
    click(&mut h, "Frozen");
    assert!(mv::frozen(doc(&h).get(drilling).unwrap()));
    click(&mut h, "Update");
    let m = h.state().state.model_views.manager.as_ref().unwrap();
    assert_eq!(
        m.error.as_deref(),
        Some("Frozen model views are not updated")
    );
    click(&mut h, "Delete");
    assert_eq!(mv::views(doc(&h)).len(), 1);
    assert_eq!(mv::generated(doc(&h), drilling).len(), 0);
}

#[test]
fn an_items_text_is_moved_and_reset_and_go_to_finds_its_picture() {
    // P3D-058: a text of the view dragged, kept by the next update, and reset; P3D-049: Go
    // to selects what shows the item, and leads back to it.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, page, rail) = prepared(tmp.path());
    draw(&mut h, "insert.model_view");
    let d = dialog(&mut h);
    d.settings.viewpoint = Viewpoint::Top;
    d.settings.labeling = seized_core::view_schemes::DEFAULT.into();
    click(&mut h, "OK");
    let (id, _) = view(&h, "1");
    let text = |h: &Checked| {
        let d = doc(h);
        let of = mv::representation(d, id, &[rail]);
        let t = of
            .into_iter()
            .filter_map(|t| d.get(t))
            .find(|t| t.class == seized_core::props::class::TEXT)
            .expect("the rail is labelled");
        let at = seized_core::graphics::shape_of(t).unwrap().bounds().min;
        (t.id, at)
    };
    let (t, at) = text(&h);
    let select = |h: &mut Checked, id: ObjectId| {
        let s = &mut h.state_mut().state;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [id].into();
    };
    select(&mut h, t);
    let s = &mut h.state_mut().state;
    s.move_view_texts(page, &[rail], seized_geom::Point { x: 7.0, y: 3.0 })
        .unwrap();
    s.update_model_view(id).unwrap();
    let (t, moved) = text(&h);
    assert_eq!((moved.x - at.x, moved.y - at.y), (7.0, 3.0));

    let s = &mut h.state_mut().state;
    s.fill_go_to(t, seized_core::find::GoTo::CrossReferenced)
        .unwrap();
    let k = s.results.go_to.iter().position(|x| *x == id);
    s.go_to_entry(k.expect("the view is listed")).unwrap();
    assert!(s.element_selection.ids.contains(&t));
    assert!(!s.element_selection.ids.contains(&id));

    select(&mut h, t);
    run(&mut h, "edit.model_view_reset_texts");
    assert_eq!(text(&h).1, at);
}

#[test]
fn a_views_schemes_are_edited_from_its_dialog() {
    // P3D-057: the item labeling and the selection scheme, each with its dialog.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, _) = prepared(tmp.path());
    draw(&mut h, "insert.model_view");
    click(&mut h, "Item labeling…");
    h.get_by_label("From layout space");
    click(&mut h, "New");
    click(&mut h, "OK");
    let schemes = |h: &Checked| {
        let s = &h.state().state.settings;
        let rows = |v: Option<usize>| v.unwrap_or_default();
        (
            rows(
                seized_core::view_schemes::labeling_schemes(s)
                    .get("Default")
                    .map(|s| s.value.rows.len()),
            ),
            rows(
                seized_core::view_schemes::selection_schemes(s)
                    .get("Default")
                    .map(|s| s.value.rows.len()),
            ),
        )
    };
    let after = schemes(&h);
    assert!(after.0 > 0);
    click(&mut h, "Selection scheme…");
    click(&mut h, "New");
    click(&mut h, "OK");
    assert_eq!(schemes(&h), (after.0, after.1 + 1));
}

#[test]
fn a_dimensioning_scheme_is_edited_and_its_misses_are_told() {
    // P3D-056.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, _) = prepared(tmp.path());
    draw(&mut h, "insert.model_view");
    click(&mut h, "Automatic dimensioning…");
    click(&mut h, "Dimension cut-outs");
    click(&mut h, "Items");
    h.get_by_label("Up to hierarchy level 1");
    click(&mut h, "New");
    click(&mut h, "OK");
    assert_eq!(dialog(&mut h).settings.dimensioning, "Default");
    let all = seized_core::view_dimensions::schemes(&h.state().state.settings);
    let scheme = &all["Default"].value;
    assert!(scheme.cutouts);
    assert_eq!(scheme.rows.len(), 3);
    // The panel lies on its back: from the front its rail is seen from the side.
    click(&mut h, "OK");
    let told = seized_core::view_dimensions::MISSED;
    assert_eq!(h.state().state.status, told);
}

#[test]
fn drilling_views_and_unfolds_have_fields_of_their_own() {
    // MFG-017, MFG-030.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, rail) = prepared(tmp.path());
    draw(&mut h, "insert.drilling_view");
    assert!(h.query_by_label("Style").is_none());
    h.get_by_label("Legend form");
    click(&mut h, "Display item silhouettes");
    click(&mut h, "OK");
    let (_, s) = view(&h, "1");
    assert!(!s.silhouettes);
    // Nothing is drilled yet: the empty frame is explained.
    assert!(h.state().state.status.contains("nothing is drilled"));

    draw(&mut h, "insert.copper_unfold");
    click(&mut h, "OK");
    let told = "Choose the busbars or copper bundles to unfold";
    assert_eq!(dialog(&mut h).error.as_deref(), Some(told));
    click(&mut h, "3D object selection");
    let name = h.state().state.item_name_3d(rail);
    assert!(h.query_by_label(&name).is_none(), "only copper is offered");
}

#[test]
fn a_page_template_is_made_renamed_and_run_in_its_tab() {
    // P3D-054: name counted from 1, descriptions put together, a page per rail.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _, _) = prepared(tmp.path());
    run(&mut h, "tools.model_views");
    click(&mut h, "Templates");
    click(&mut h, "New");
    let name = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Name");
    name.focus();
    name.type_text("Panels ");
    h.run_steps(4);
    let automatic = h.get_all_by_label("Automatic").last().unwrap();
    automatic.click();
    h.run_steps(4);
    click(&mut h, "Generate report");
    let state = &h.state().state;
    let templates = state.model_view_templates();
    let names: Vec<&String> = templates.keys().collect();
    assert_eq!(names.len(), 1);
    assert!(names[0].contains("Panels"), "{names:?}");
    let doc = doc(&h);
    let v = mv::views(doc)[0];
    assert_eq!(
        v.text(seized_core::view_template::TEMPLATE_KEY),
        names[0].as_str()
    );
    let page = doc.get(v.parent.unwrap()).unwrap();
    let lang = &state.lang;
    let described = seized_core::page::PageRef(page).description(lang, lang);
    assert!(described.starts_with("Model view "), "{described}");
}
