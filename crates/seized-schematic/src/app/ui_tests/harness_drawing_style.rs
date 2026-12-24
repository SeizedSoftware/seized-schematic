//! A hatch for one drawing in the drawing's window (spec HDOC-045).

use super::*;
use crate::actions::tests::Checked as Actions;
use seized_core::harness_board::source_of;
use seized_core::harness_doc as hd;
use seized_core::harness_style as st;
use seized_core::object::ObjectId;

#[test]
fn a_bundle_is_hatched_on_one_drawing_only() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
    let page = s.board_page(board).unwrap();
    let doc = s.project_doc().unwrap();
    let elements = |doc: &seized_core::object::Document, of: ObjectId| -> Vec<ObjectId> {
        seized_core::graphics::elements(doc, page)
            .iter()
            .filter(|e| source_of(e) == Some(of))
            .map(|e| e.id)
            .collect()
    };
    let bundle = seized_core::graphics::elements(doc, page)
        .into_iter()
        .filter_map(source_of)
        .find(|o| doc.get(*o).unwrap().class == hd::PATH_CLASS)
        .unwrap();
    let plain = elements(doc, bundle);
    s.element_selection.page = Some(page);
    s.element_selection.ids = plain.iter().copied().collect();
    let mut h = Harness::builder()
        .with_size([700.0, 1400.0])
        .build_ui_state(
            |ui: &mut egui::Ui, s: &mut Actions| crate::harness_board_ui::window(s, ui.ctx()),
            s,
        );
    h.run();
    let click = |h: &mut Harness<'_, Actions>, role: Role, l: &str| {
        h.get_by_role_and_label(role, l).click();
        h.run();
    };
    let here = |h: &Harness<'_, Actions>| {
        let doc = h.state().project_doc().unwrap();
        st::on_drawing(doc, board, bundle).map(|o| st::hatch_of(doc, o))
    };
    click(&mut h, Role::CheckBox, "Own hatch on this drawing");
    assert_eq!(here(&h), Some(None));
    click(&mut h, Role::Button, "Edit");
    click(&mut h, Role::CheckBox, "First line");
    click(&mut h, Role::Button, "OK");
    assert!(here(&h).flatten().unwrap().first.is_some());
    // The drawing shows it at once, and the bundle with its new lines stays selected.
    let doc = h.state().project_doc().unwrap();
    let hatched = elements(doc, bundle);
    assert!(hatched.len() > plain.len());
    assert_eq!(h.state().element_selection.ids.len(), hatched.len());
    assert!(st::hatch_of(doc, doc.get(bundle).unwrap()).is_none());
    // Switched off, it is drawn as before.
    click(&mut h, Role::CheckBox, "Own hatch on this drawing");
    assert_eq!(here(&h), None);
    let doc = h.state().project_doc().unwrap();
    assert_eq!(elements(doc, bundle).len(), plain.len());
}
