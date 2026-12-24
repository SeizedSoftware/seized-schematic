//! Compare nailboards in the nailboard window (T10.83; spec HDOC-039): choose the second
//! nailboard, the object kinds and the properties; the results with their sortable columns,
//! a row selecting its object on the page, Zoom to, Update, Export and opening the second
//! nailboard.

use eframe::egui;
use seized_core::harness_board_compare::{self as bc, Difference, Kind, Setup};
use seized_core::harness_project::{self as hpj, DocKind};
use seized_core::object::{Document, ObjectId};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// The comparison of the nailboard open in the window: its last results and what is chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareView {
    pub board: ObjectId,
    pub other: Option<ObjectId>,
    pub kinds: Vec<Kind>,
    pub properties: Vec<String>,
    pub results: Vec<Difference>,
    /// The column sorted by and whether descending.
    pub sort: Option<(usize, bool)>,
    pub selected: Option<usize>,
    pub file: String,
    /// The results have come: the section opens.
    pub show: bool,
}

impl CompareView {
    /// The view of `board`, from its stored setup or everything chosen.
    pub fn new(doc: &Document, board: ObjectId) -> Self {
        let s = doc.get(board).and_then(bc::setup);
        let all = Setup::new(board);
        CompareView {
            board,
            other: s.as_ref().map(|s| s.other),
            kinds: s.as_ref().map_or(all.kinds.clone(), |s| s.kinds.clone()),
            properties: s.map_or(all.properties, |s| s.properties),
            results: Vec::new(),
            sort: None,
            selected: None,
            file: String::new(),
            show: false,
        }
    }
}

fn cell(d: &Difference, c: usize) -> &str {
    match c {
        0 => d.kind.label(),
        1 => &d.name,
        2 => &d.property,
        3 => &d.first,
        _ => &d.second,
    }
}

impl AppState {
    /// The view of `board`'s comparison, made when missing or of another nailboard.
    fn compare_view(&mut self, board: ObjectId) -> Result<&mut CompareView, String> {
        if !self.board_compare.contains_key(&board) {
            let v = CompareView::new(self.project_doc()?, board);
            self.board_compare.insert(board, v);
        }
        Ok(self.board_compare.get_mut(&board).expect("just made"))
    }

    /// Compare… in the project tree (HDOC-039): `board` in front, and the wizard.
    pub fn start_board_comparison(&mut self, board: ObjectId) -> Result<(), String> {
        self.open_nailboard(board)?;
        self.board_compare_wizard = Some(board);
        Ok(())
    }

    /// Compare (HDOC-039): `board` with `setup`, kept on `board`, and the results.
    pub fn compare_nailboards(&mut self, board: ObjectId, setup: &Setup) -> Result<(), String> {
        let c = bc::store(board, setup)?;
        self.harness_project_commit("Compare nailboards", vec![c])?;
        self.update_board_comparison(board)
    }

    /// Update (HDOC-039): `board`'s comparison worked out again.
    pub fn update_board_comparison(&mut self, board: ObjectId) -> Result<(), String> {
        let doc = self.project_doc()?;
        let results = bc::compare(doc, doc.get(board).ok_or("No such nailboard")?)?;
        let v = self.compare_view(board)?;
        v.results = results;
        v.selected = None;
        Ok(())
    }

    /// Export (HDOC-039): the results to the CSV file `path`.
    pub fn export_board_comparison(
        &mut self,
        board: ObjectId,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let name = |id: Option<ObjectId>| {
            id.and_then(|i| doc.get(i))
                .map(|o| o.text(hpj::NAME_KEY).to_string())
                .unwrap_or_default()
        };
        let other = doc.get(board).and_then(bc::setup).map(|s| s.other);
        let (a, b) = (name(Some(board)), name(other));
        let v = self.compare_view(board)?;
        std::fs::write(path, bc::to_csv(&a, &b, &v.results))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The page elements of `board` drawn from source object `object`.
    fn board_elements_of(
        &self,
        board: ObjectId,
        object: ObjectId,
    ) -> Result<Vec<ObjectId>, String> {
        let doc = self.project_doc()?;
        let page = hpj::page_of(doc, board).ok_or("The nailboard has no page")?;
        Ok(doc
            .children(page)
            .filter(|e| seized_core::harness_board::source_of(e) == Some(object))
            .map(|e| e.id)
            .collect())
    }

    /// A result row chosen (HDOC-039): its object on the first nailboard selected, and,
    /// `zoom`, zoomed to.
    pub fn choose_comparison_row(
        &mut self,
        board: ObjectId,
        k: usize,
        zoom: bool,
    ) -> Result<(), String> {
        let v = self.compare_view(board)?;
        let d = v.results.get(k).ok_or("No such result")?.clone();
        v.selected = Some(k);
        // What only the second nailboard has is shown there.
        let (board, object) = match (d.first_object, d.second_object) {
            (Some(o), _) => (board, o),
            (None, Some(o)) => {
                let other = self.project_doc()?.get(board).and_then(bc::setup);
                let other = other
                    .ok_or("The nailboard is not compared with another")?
                    .other;
                self.open_nailboard(other)?;
                (other, o)
            }
            (None, None) => return Err("No such result".into()),
        };
        let elements = self.board_elements_of(board, object)?;
        self.select_board_elements(board, &elements)?;
        if zoom {
            self.zoom_to_board_elements(board, &elements)?;
        }
        Ok(())
    }
}

/// What a comparison is set up with: the second nailboard, the kinds and the properties.
fn choices(
    ui: &mut egui::Ui,
    doc: &Document,
    i: &crate::i18n::I18n,
    v: &mut CompareView,
    asks: &mut Vec<Ask>,
) {
    let board = v.board;
    let others: Vec<(ObjectId, String)> = doc
        .of_class(hpj::DOCUMENT_CLASS)
        .filter(|o| o.id != board && hpj::kind(o) == Some(DocKind::Nailboard))
        .map(|o| (o.id, o.text(hpj::NAME_KEY).to_string()))
        .collect();
    let shown = v
        .other
        .and_then(|o| others.iter().find(|(id, _)| *id == o))
        .map(|(_, n)| n.clone())
        .unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(i.tr("Compare with"));
        egui::ComboBox::from_id_salt("harness_board_compare_other")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (id, n) in &others {
                    ui.selectable_value(&mut v.other, Some(*id), n);
                }
            });
        if let Some(other) = v.other
            && ui.button(i.tr("Open")).clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| s.open_nailboard(other)));
        }
    });
    ui.horizontal_wrapped(|ui| {
        for k in Kind::ALL {
            let mut on = v.kinds.contains(&k);
            if ui.checkbox(&mut on, i.tr(k.label())).changed() {
                v.kinds.retain(|x| *x != k);
                if on {
                    v.kinds.push(k);
                }
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (key, caption) in bc::PROPERTIES {
            let mut on = v.properties.iter().any(|p| p == key);
            if ui.checkbox(&mut on, i.tr(caption)).changed() {
                v.properties.retain(|p| p != key);
                if on {
                    v.properties.push((*key).to_string());
                }
            }
        }
    });
}

/// Compares with what is chosen in `v`.
fn compare(v: &CompareView, asks: &mut Vec<Ask>) {
    let board = v.board;
    let setup = v.other.map(|other| Setup {
        other,
        kinds: v.kinds.clone(),
        properties: v.properties.clone(),
    });
    asks.push(Box::new(move |s: &mut AppState| {
        s.compare_nailboards(board, &setup.ok_or("Choose the nailboard to compare with")?)?;
        s.board_compare_wizard = None;
        s.compare_view(board)?.show = true;
        Ok(())
    }));
}

/// The wizard the project tree's Compare… opens (HDOC-039).
pub fn wizard(state: &mut AppState, ctx: &egui::Context) {
    let Some(board) = state.board_compare_wizard else {
        return;
    };
    let mut v = match state.compare_view(board) {
        Ok(v) => v.clone(),
        Err(_) => {
            state.board_compare_wizard = None;
            return;
        }
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut asks: Vec<Ask> = Vec::new();
    egui::Window::new(i.tr("Compare nailboards"))
        .id(egui::Id::unique("harness_board_compare_wizard"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            let Ok(doc) = state.project_doc() else { return };
            ui.set_max_width(420.0);
            choices(ui, doc, &i, &mut v, &mut asks);
            ui.horizontal(|ui| {
                if ui.button(i.tr("Compare")).clicked() {
                    compare(&v, &mut asks);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.board_compare_wizard = None;
                        Ok(())
                    }));
                }
            });
        });
    state.board_compare.insert(board, v);
    if !open {
        state.board_compare_wizard = None;
    }
    for a in asks {
        if let Err(e) = a(state) {
            let e = i.tr(&e).to_string();
            state.report_error(e);
        }
    }
}

/// The section of nailboard `board`.
pub fn section(
    ui: &mut egui::Ui,
    doc: &Document,
    i: &crate::i18n::I18n,
    board: ObjectId,
    v: &mut CompareView,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Compare"))
        .id_salt("harness_board_compare")
        .open(std::mem::take(&mut v.show).then_some(true))
        .show(ui, |ui| {
            choices(ui, doc, i, v, asks);
            ui.horizontal(|ui| {
                if ui.button(i.tr("Compare")).clicked() {
                    compare(v, asks);
                }
                if ui.button(i.tr("Update")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.update_board_comparison(board)
                    }));
                }
            });
            let mut order: Vec<usize> = (0..v.results.len()).collect();
            if let Some((c, desc)) = v.sort {
                order.sort_by(|a, b| {
                    let o = cell(&v.results[*a], c).cmp(cell(&v.results[*b], c));
                    if desc { o.reverse() } else { o }
                });
            }
            egui::ScrollArea::both().max_height(240.0).show(ui, |ui| {
                egui::Grid::new("harness_board_compare_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        for (c, h) in ["Kind", "Name", "Property", "This nailboard", "Other"]
                            .iter()
                            .enumerate()
                        {
                            let mark = match v.sort {
                                Some((s, desc)) if s == c => {
                                    if desc {
                                        " ⏷"
                                    } else {
                                        " ⏶"
                                    }
                                }
                                _ => "",
                            };
                            if ui.button(format!("{}{mark}", i.tr(h))).clicked() {
                                v.sort = match v.sort {
                                    Some((s, false)) if s == c => Some((c, true)),
                                    _ => Some((c, false)),
                                };
                            }
                        }
                        ui.end_row();
                        for k in order {
                            let d = &v.results[k];
                            for c in 0..5 {
                                let text = if c < 3 {
                                    i.tr(cell(d, c)).to_string()
                                } else {
                                    cell(d, c).to_string()
                                };
                                let r = ui.selectable_label(v.selected == Some(k), text);
                                if r.clicked() || r.double_clicked() {
                                    let zoom = r.double_clicked();
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.choose_comparison_row(board, k, zoom)
                                    }));
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
            if v.results.is_empty() {
                ui.weak(i.tr("No differences"));
            }
            ui.horizontal(|ui| {
                if let Some(k) = v.selected
                    && ui.button(i.tr("Zoom to")).clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.choose_comparison_row(board, k, true)
                    }));
                }
                ui.label(i.tr("Export to"));
                ui.text_edit_singleline(&mut v.file);
                if ui.button(i.tr("Export")).clicked() {
                    let path = std::path::PathBuf::from(v.file.trim());
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.export_board_comparison(board, &path)
                    }));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_select_update_and_export_from_the_nailboard_window() {
        // HDOC-039: a nailboard of WH1 and WH2 against one of WH2 alone, which lacks the
        // bundle; choosing the row selects the bundle's elements on the first page.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, first) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let mut w = s.nailboard_wizard_from_open(DocKind::Nailboard).unwrap();
        let doc = s.project_doc().unwrap();
        let wh1 = *w
            .chosen
            .iter()
            .find(|x| !seized_core::harness_groups::members(doc, x.document, x.harness).is_empty())
            .unwrap();
        w.chosen.remove(&wh1);
        w.name = "Only WH2".into();
        let second = s.create_nailboard(&w).unwrap();
        let mut setup = Setup::new(second);
        assert!(
            s.compare_nailboards(
                first,
                &Setup {
                    kinds: Vec::new(),
                    ..setup.clone()
                }
            )
            .is_err()
        );
        setup.kinds = vec![Kind::Bundle];
        s.compare_nailboards(first, &setup).unwrap();
        let v = s.board_compare[&first].clone();
        assert_eq!(v.board, first);
        assert_eq!(v.results.len(), 1);
        assert_eq!(v.results[0].property, bc::PRESENT);
        assert_eq!(v.results[0].second, "No");
        s.choose_comparison_row(first, 0, false).unwrap();
        assert!(!s.element_selection.ids.is_empty());
        let file = tmp.path().join("diff.csv");
        s.export_board_comparison(first, &file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(",Present,Yes,No"), "{text}");
        // The setup stays with the nailboard: a new view reads it back.
        let doc = s.project_doc().unwrap();
        assert_eq!(CompareView::new(doc, first).other, Some(second));
        assert_eq!(CompareView::new(doc, first).kinds, [Kind::Bundle]);
        s.update_board_comparison(first).unwrap();
        assert_eq!(s.board_compare[&first].results.len(), 1);
        // Turned round, the bundle is only on the second: choosing it goes there.
        let mut back = Setup::new(first);
        back.kinds = vec![Kind::Bundle];
        s.start_board_comparison(second).unwrap();
        assert_eq!(s.board_compare_wizard, Some(second));
        s.compare_nailboards(second, &back).unwrap();
        assert_eq!(s.board_compare[&second].results[0].first, "No");
        s.choose_comparison_row(second, 0, false).unwrap();
        assert_eq!(s.harness_nailboard, Some(first));
        assert_eq!(s.element_selection.page, s.board_page(first).ok());
        assert!(!s.element_selection.ids.is_empty());
    }
}
