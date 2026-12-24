//! Isolation and interactive visibility on nailboards and cable drawings (T14.23; spec
//! HPRJ-065), and the global search on them (HPRJ-031). Both only change what is drawn for
//! now; what interactive visibility shows or hides stays so.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_board_looks as looks;
use seized_core::harness_doc as hd;
use seized_core::object::{Document, ObjectId};
use seized_io::scene::PageContent;

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// What the open drawing shows for now. Kept for one page at a time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoardView {
    page: Option<ObjectId>,
    /// What alone is drawn, by what it stands for: an Update makes the elements anew.
    isolated: Option<BTreeSet<ObjectId>>,
    pub interactive: bool,
}

impl AppState {
    /// Whether `page` is a drawing in interactive visibility.
    pub(crate) fn board_reveals(&self, page: ObjectId) -> bool {
        self.board_view.page == Some(page) && self.board_view.interactive
    }

    /// Leaves in `content` of `page` what is isolated there.
    pub(crate) fn isolate_on_page(
        &self,
        doc: &Document,
        page: ObjectId,
        content: &mut PageContent,
    ) {
        let v = &self.board_view;
        let Some(only) = v.isolated.as_ref().filter(|_| v.page == Some(page)) else {
            return;
        };
        let stays = |id| doc.get(id).is_some_and(|e| only.contains(&looks::named(e)));
        content.items.retain(|x| stays(x.id));
        content.background.retain(|x| stays(x.id));
    }

    /// Isolation of the selected elements of drawing `board` (HPRJ-065), or its end.
    pub fn toggle_board_isolation(&mut self, board: ObjectId) -> Result<(), String> {
        let page = self.board_page(board)?;
        let doc = self.project_doc()?;
        if self.board_view.page == Some(page) && self.board_view.isolated.is_some() {
            self.board_view.isolated = None;
            return Ok(());
        }
        let ids = self.element_selection.ids.iter();
        let only: BTreeSet<ObjectId> = ids.filter_map(|e| doc.get(*e)).map(looks::named).collect();
        if only.is_empty() {
            return Err("Select what to isolate".into());
        }
        self.board_view = BoardView {
            page: Some(page),
            isolated: Some(only),
            interactive: false,
        };
        Ok(())
    }

    /// Interactive visibility on drawing `board` (HPRJ-065) on or off.
    pub fn set_board_interactive(&mut self, board: ObjectId, on: bool) -> Result<(), String> {
        let page = self.board_page(board)?;
        if self.board_view.page != Some(page) {
            self.board_view = BoardView::default();
        }
        self.board_view.page = Some(page);
        self.board_view.interactive = on;
        self.element_selection.ids.clear();
        Ok(())
    }

    /// The object of `element` on drawing page `page` shown for good, or hidden to reach what
    /// lies behind it (HPRJ-065).
    pub(crate) fn reveal_on_board(
        &mut self,
        page: ObjectId,
        element: ObjectId,
        show: bool,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let along: Vec<ObjectId> = looks::along(doc, page, element, false)
            .into_iter()
            .collect();
        self.set_board_state(&along, hd::HIDDEN_KEY, !show)
    }

    /// While something is isolated, commands reach that alone (HPRJ-065), however the rest was
    /// selected.
    pub(crate) fn keep_to_isolated(&mut self) {
        let isolated = self
            .harness_panel
            .as_ref()
            .filter(|p| p.document.is_some() && p.document == self.view3d.layout_space)
            .and_then(|p| p.view.isolated.as_ref());
        if let (Some(only), Some(s)) = (isolated, self.project.as_ref()) {
            // What belongs to an object goes with it: a path's points, a pin.
            let doc = &s.session.doc;
            let within = |id: &ObjectId| {
                let mut at = Some(*id);
                std::iter::from_fn(|| {
                    let now = at?;
                    at = doc.get(now).and_then(|o| o.parent);
                    Some(now)
                })
                .any(|x| only.contains(&x))
            };
            self.selection3d.retain(within);
        }
        let v = &self.board_view;
        if let (Some(only), Some(s)) = (&v.isolated, self.project.as_ref())
            && v.page == self.element_selection.page
        {
            let doc = &s.session.doc;
            self.element_selection
                .ids
                .retain(|e| doc.get(*e).is_some_and(|e| only.contains(&looks::named(e))));
        }
    }
}

/// The switches of drawing `board` over its tree.
pub fn switches(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    board: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let page = state.board_page(board).ok();
    let own = Some(&state.board_view).filter(|v| v.page == page);
    let isolating = own.is_some_and(|v| v.isolated.is_some());
    ui.horizontal(|ui| {
        if ui.selectable_label(isolating, i.tr("Isolation")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.toggle_board_isolation(board)
            }));
        }
        let mut on = own.is_some_and(|v| v.interactive);
        if ui
            .checkbox(&mut on, i.tr("Interactive visibility"))
            .changed()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_board_interactive(board, on)
            }));
        }
    });
}

/// The global search on drawing `board` (HPRJ-031).
pub fn search(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    board: ObjectId,
    d: &mut crate::harness_search_ui::Search,
    asks: &mut Vec<Ask>,
) {
    use crate::harness_search_ui::Place;
    let Ok(doc) = state.project_doc() else { return };
    let Some(o) = doc.get(board) else { return };
    let selected = |ids: &[ObjectId]| ids.iter().any(|e| state.element_selection.contains(*e));
    let place = Place {
        doc,
        all: &|| seized_core::harness_search::of_drawing(doc, o),
        selected: &selected,
        select: |s, ids, add| {
            let mut all = ids.to_vec();
            if add {
                all.extend(s.element_selection.ids.iter().copied());
            }
            let board = s
                .harness_nailboard
                .ok_or("Open a nailboard or cable drawing")?;
            s.select_board_elements(board, &all)
        },
        zoom: |s, ids| {
            let board = s
                .harness_nailboard
                .ok_or("Open a nailboard or cable drawing")?;
            s.zoom_to_board_elements(board, ids)
        },
        menu: &|ui, hit, asks| {
            crate::harness_board_tree_ui::element_menu(state, ui, board, &hit.ids, asks)
        },
    };
    crate::harness_search_ui::search(ui, i, d, &place, asks);
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::harness_search as hs;

    #[test]
    fn a_drawing_is_searched_isolated_and_shown_again_by_clicks() {
        // HPRJ-065, HPRJ-031 for 2D documents.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let page = s.board_page(board).unwrap();
        let doc = s.project_doc().unwrap();
        let all = hs::of_drawing(doc, doc.get(board).unwrap());
        let found = hs::search(doc, all, Some("Bundles"), hs::Field::Name, "");
        let bundle = found[0].ids.clone();
        let drawn = |s: &AppState| -> BTreeSet<ObjectId> {
            let c = s.page_content(page).unwrap();
            c.items.iter().chain(&c.background).map(|x| x.id).collect()
        };
        let whole = drawn(&s);
        assert!(s.toggle_board_isolation(board).is_err(), "nothing selected");
        s.select_board_elements(board, &bundle).unwrap();
        s.toggle_board_isolation(board).unwrap();
        let own: BTreeSet<ObjectId> = bundle.iter().copied().collect();
        assert!(!drawn(&s).is_empty() && drawn(&s).is_subset(&own));
        // Commands reach the isolated alone.
        let every: Vec<ObjectId> = whole.iter().copied().collect();
        s.select_board_elements(board, &every).unwrap();
        s.keep_to_isolated();
        assert!(s.element_selection.ids.iter().all(|e| own.contains(e)));
        // The elements are new after an Update, the isolation holds.
        s.update_nailboard(board).unwrap();
        assert!(!drawn(&s).is_empty() && drawn(&s).len() < whole.len());
        s.toggle_board_isolation(board).unwrap();
        assert_eq!(drawn(&s).len(), whole.len());

        // Hidden, drawn again in interactive visibility, and a click shows it for good.
        let doc = s.project_doc().unwrap();
        let bundles = hs::of_drawing(doc, doc.get(board).unwrap());
        let bundle = hs::search(doc, bundles, Some("Bundles"), hs::Field::Name, "")[0]
            .ids
            .clone();
        s.set_board_state(&bundle, hd::HIDDEN_KEY, true).unwrap();
        assert!(!drawn(&s).contains(&bundle[0]));
        s.set_board_interactive(board, true).unwrap();
        assert!(drawn(&s).contains(&bundle[0]));
        s.reveal_on_board(page, bundle[0], true).unwrap();
        s.set_board_interactive(board, false).unwrap();
        assert!(drawn(&s).contains(&bundle[0]));
        assert!(!seized_core::harness_board::all(
            s.project_doc().unwrap(),
            &bundle,
            hd::HIDDEN_KEY
        ));
    }
}
