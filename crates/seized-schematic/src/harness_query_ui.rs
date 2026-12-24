//! The library's query panel (T10.15; spec HLIB-036, HLIB-037): the stored queries, the
//! name, the types filter and the AND conditions with Clear, Update/save, Delete, Start and
//! Stop; the query command bar's tag filter; the quick search and the part number search.
//! Results stay in the parts list until Stop.

use eframe::egui;
use seized_core::harness_queries::{self as hq, Condition, Op, Query};

use seized_core::object::ObjectId;

use crate::harness_library_ui::{Ask, LibraryWindow};
use crate::state::AppState;
use crate::widgets::text_field;

impl AppState {
    /// Start (HLIB-036): the parts answering `q`, filtered by `tag` when given.
    pub fn run_harness_query(
        &self,
        q: &Query,
        tag: &str,
    ) -> Result<Vec<seized_core::object::ObjectId>, String> {
        let lib = self
            .harness_library
            .as_ref()
            .ok_or("Open a harness library first")?;
        let doc = &lib.db.session.doc;
        let found = hq::run(doc, q, &self.library_format());
        Ok(if tag.trim().is_empty() {
            found
        } else {
            hq::with_tag(doc, &found, tag)
        })
    }

    /// The quick search (HLIB-037), filtered by `tag` when given.
    pub fn quick_harness_search(
        &self,
        text: &str,
        tag: &str,
    ) -> Vec<seized_core::object::ObjectId> {
        let Ok(doc) = self.library_doc() else {
            return Vec::new();
        };
        let found = hq::quick_search(doc, text, &self.library_format());
        if tag.is_empty() {
            found
        } else {
            hq::with_tag(doc, &found, tag)
        }
    }

    /// Update/save (HLIB-036).
    pub fn save_harness_query(&mut self, q: &Query) -> Result<(), String> {
        let lib = self
            .harness_library
            .as_mut()
            .ok_or("Open a harness library first")?;
        let c = hq::save(&lib.db.session.doc, q)?;
        lib.db
            .session
            .commit("Save query", vec![c])
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Delete (HLIB-036): the stored query goes.
    pub fn delete_harness_query(&mut self, name: &str) -> Result<(), String> {
        let lib = self
            .harness_library
            .as_mut()
            .ok_or("Open a harness library first")?;
        let c = hq::delete(&lib.db.session.doc, name)?;
        lib.db
            .session
            .commit("Delete query", vec![c])
            .map(drop)
            .map_err(|e| e.to_string())
    }
}

/// What the search field at the top finds besides commands (HLIB-037).
#[derive(Debug, Clone, PartialEq)]
pub enum FoundItem {
    /// A part of the library whose window is open.
    Part(ObjectId),
    /// An object of the harness 3D document shown.
    Placed(ObjectId),
    /// A row of the nailboard or cable drawing shown: its elements.
    Drawn(ObjectId, Vec<ObjectId>),
}

impl AppState {
    /// The library parts and the objects of the harness document shown that hold `text` in
    /// their part number or a property (HLIB-037), a few of each kind.
    pub fn find_harness_items(&self, text: &str) -> Vec<(String, FoundItem)> {
        /// More would push each other out of sight: type more of the text.
        const MOST: usize = 12;
        let t = text.trim();
        // One character is found everywhere.
        if t.chars().count() < 2 {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.harness_window.is_some()
            && let Ok(doc) = self.library_doc()
        {
            let label = |id: &ObjectId| Some(seized_core::parts::Part(doc.get(*id)?).label());
            out.extend(
                hq::quick_search(doc, t, &self.library_format())
                    .into_iter()
                    .take(MOST)
                    .filter_map(|id| Some((label(&id)?, FoundItem::Part(id)))),
            );
        }
        let Ok(doc) = self.project_doc() else {
            return out;
        };
        if let Some(document) = self.open_harness_document_id() {
            use seized_core::harness_search as hs;
            let found = hs::search(
                doc,
                document,
                &[],
                hs::Field::AnyProperty,
                t,
                hs::Order::Name,
            );
            out.extend(found.into_iter().take(MOST).filter_map(|id| {
                let o = doc.get(id)?;
                let name = o.text(seized_core::harness_doc::NAME_KEY);
                let part = o.text(seized_core::harness_doc::PART_KEY);
                Some((
                    format!("{name} {part}").trim().into(),
                    FoundItem::Placed(id),
                ))
            }));
        }
        if let Some(board) = self.harness_nailboard
            && let Some(o) = doc.get(board)
        {
            let low = t.to_lowercase();
            let rows = seized_core::harness_board::tree(doc, o)
                .into_iter()
                .flat_map(|g| g.rows)
                .filter(|r| {
                    r.label.to_lowercase().contains(&low)
                        || r.source.and_then(|s| doc.get(s)).is_some_and(|s| {
                            s.text(seized_core::harness_doc::PART_KEY)
                                .to_lowercase()
                                .contains(&low)
                        })
                })
                .take(MOST);
            out.extend(rows.map(|r| (r.label, FoundItem::Drawn(board, r.elements))));
        }
        out
    }

    /// Selects a found item and brings it into view; a part's tab opens.
    pub fn show_harness_item(&mut self, item: &FoundItem) {
        let done = match item {
            FoundItem::Part(id) => self.open_harness_part(*id),
            FoundItem::Placed(id) => {
                self.select_harness_results(&[*id], false);
                self.zoom_to_harness(&[*id])
            }
            FoundItem::Drawn(board, elements) => self
                .select_board_elements(*board, elements)
                .and_then(|()| self.zoom_to_board_elements(*board, elements)),
        };
        if let Err(e) = done {
            self.report_error(e);
        }
    }
}

/// The query command bar (HLIB-037): a stored query, which starts when chosen, a tag, the
/// quick search, the part number search and Stop.
pub fn command_bar(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
) {
    let Ok(doc) = state.library_doc() else { return };
    ui.horizontal_wrapped(|ui| {
        let mut start = false;
        egui::ComboBox::from_id_salt("harness_queries")
            .selected_text(if w.query.name.is_empty() {
                i.tr("Predefined queries").to_string()
            } else {
                w.query.name.clone()
            })
            .show_ui(ui, |ui| {
                for q in hq::stored(doc) {
                    if ui.selectable_label(q == w.query, &q.name).clicked() {
                        w.query = q;
                        start = true;
                    }
                }
            })
            .response
            .accessible_name(i.tr("Predefined queries"));
        egui::ComboBox::from_id_salt("harness_query_tag")
            .selected_text(if w.tag.is_empty() {
                i.tr("Tag").to_string()
            } else {
                w.tag.clone()
            })
            .show_ui(ui, |ui| {
                start |= ui
                    .selectable_value(&mut w.tag, String::new(), i.tr("(none)"))
                    .clicked();
                for t in hq::tags(doc) {
                    start |= ui.selectable_value(&mut w.tag, t.clone(), t).clicked();
                }
            })
            .response
            .accessible_name(i.tr("Tag"));
        if start {
            match state.run_harness_query(&w.query, &w.tag) {
                Ok(r) => w.results = Some(r),
                Err(e) => w.message = Some(e),
            }
        }
        let l = ui.label(i.tr("Quick search"));
        let r = ui.add(text_field(&mut w.quick, 140.0)).labelled_by(l.id);
        let entered = r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter));
        if ui.button(i.tr("Search")).clicked() || entered {
            w.results = Some(state.quick_harness_search(&w.quick, &w.tag));
        }
        number_search(ui, i, doc, w);
        if ui
            .add_enabled(
                w.results.is_some() || !w.tag.is_empty(),
                egui::Button::new(i.tr("Stop")),
            )
            .on_hover_text(i.tr("Ends the query and every filter"))
            .clicked()
        {
            w.stop_query();
        }
        if let Some(r) = &w.results {
            ui.label(format!("{} {}", r.len(), i.tr("found")));
        }
    });
}

/// The part number search (HLIB-037): a drop-down with the parts whose number contains the
/// text typed; a part chosen is listed and selected.
fn number_search(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    w: &mut LibraryWindow,
) {
    /// More would not help choosing: type more of the number.
    const MOST: usize = 30;
    ui.menu_button(i.tr("Part number search"), |ui| {
        ui.add(text_field(&mut w.number_find, 180.0))
            .accessible_name(i.tr("Part number"));
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                for id in hq::number_search(doc, &w.number_find)
                    .into_iter()
                    .take(MOST)
                {
                    let Some(o) = doc.get(id) else { continue };
                    if ui.button(seized_core::parts::Part(o).label()).clicked() {
                        w.results = Some(vec![id]);
                        w.selected = vec![id];
                        w.accept.clear();
                        ui.close();
                    }
                }
            });
    });
}

/// The query panel (HLIB-036): the name, the types filter and the conditions.
pub fn panel(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Query"))
        .id_salt("harness_query_panel")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.add(text_field(&mut w.query.name, 140.0))
                    .labelled_by(l.id);
                if ui.button(i.tr("Clear")).clicked() {
                    w.query = Query::default();
                }
                if ui.button(i.tr("Update/save")).clicked() {
                    let q = w.query.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| s.save_harness_query(&q)));
                }
                if ui.button(i.tr("Delete")).clicked() {
                    let n = w.query.name.clone();
                    *ask = Some(Box::new(move |s: &mut AppState| s.delete_harness_query(&n)));
                }
                if ui.button(i.tr("Start")).clicked() {
                    match state.run_harness_query(&w.query, &w.tag) {
                        Ok(r) => w.results = Some(r),
                        Err(e) => w.message = Some(e),
                    }
                }
            });
            egui::CollapsingHeader::new(i.tr("Types filter"))
                .id_salt("harness_query_types")
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for t in hq::types() {
                            let mut on = w.query.types.iter().any(|k| k == t.key());
                            if ui.checkbox(&mut on, i.tr(t.label())).changed() {
                                if on {
                                    w.query.types.push(t.key().into());
                                } else {
                                    w.query.types.retain(|k| k != t.key());
                                }
                            }
                        }
                    });
                });
            // One condition per row, all AND-combined (HLIB-036).
            let mut drop_row = None;
            egui::Grid::new("harness_query_conditions").show(ui, |ui| {
                for (k, c) in w.query.conditions.iter_mut().enumerate() {
                    condition_row(state, ui, i, k, c);
                    if ui.small_button(i.tr("Remove")).clicked() {
                        drop_row = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = drop_row {
                w.query.conditions.remove(k);
            }
            if ui.button(i.tr("Add condition")).clicked() {
                w.query.conditions.push(Condition {
                    key: seized_core::parts::NUMBER_KEY.into(),
                    op: Op::Contains,
                    value: String::new(),
                    linked: false,
                });
            }
        });
}

fn condition_row(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    k: usize,
    c: &mut Condition,
) {
    let changed = property_choice(state, ui, i, ("harness_query_key", k), &mut c.key);
    // The comparisons follow the property (HLIB-036).
    let ops = crate::harness_library_view_ui::definition(state, &c.key)
        .map_or(Op::ALL.as_slice(), |d| Op::for_type(d.value_type));
    if changed && !ops.contains(&c.op) {
        c.op = ops[0];
    }
    egui::ComboBox::from_id_salt(("harness_query_op", k))
        .selected_text(i.tr(c.op.label()))
        .show_ui(ui, |ui| {
            for op in ops {
                ui.selectable_value(&mut c.op, *op, i.tr(op.label()));
            }
        })
        .response
        .accessible_name(i.tr("Comparison"));
    ui.add(text_field(&mut c.value, 100.0))
        .accessible_name(i.tr("Value"));
    ui.checkbox(&mut c.linked, i.tr("Linked parts"));
}

/// A drop-down with every part property of the library, the usual ones first, found by
/// typing: harness, master data and user-defined ones (HLIB-036). Whether one was chosen.
pub fn property_choice(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    key: &mut String,
) -> bool {
    use crate::harness_library_view_ui::{CANDIDATES, caption};
    let id = ui.make_persistent_id(("property_find", salt));
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(caption(state, key))
        .height(320.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut find: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
            ui.add(text_field(&mut find, 180.0).hint_text(i.tr("Find")));
            let needle = find.trim().to_lowercase();
            ui.data_mut(|d| d.insert_temp(id, find));
            let registry = state
                .harness_library
                .as_ref()
                .map(|l| &l.db.session.registry);
            let mut rest: Vec<(String, String)> = registry
                .into_iter()
                .flat_map(|r| r.listed(seized_core::parts::CLASS))
                .filter(|d| !CANDIDATES.iter().any(|(k, _)| *k == d.key))
                .map(|d| (d.key.clone(), i.tr(&d.name).to_string()))
                .collect();
            rest.sort_by(|a, b| a.1.cmp(&b.1));
            let first = CANDIDATES
                .iter()
                .map(|(k, l)| ((*k).to_string(), i.tr(l).to_string()));
            for (k, label) in first.chain(rest).filter(|(k, l)| {
                needle.is_empty() || l.to_lowercase().contains(&needle) || k.contains(&needle)
            }) {
                if ui.selectable_label(*key == k, label).clicked() {
                    *key = k;
                    changed = true;
                    ui.close();
                }
            }
        })
        .response
        .accessible_name(i.tr("Property"));
    changed
}

impl LibraryWindow {
    /// Stop (HLIB-036, HLIB-037): the tree and the list show everything again.
    pub fn stop_query(&mut self) {
        self.results = None;
        self.quick.clear();
        self.tag.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;

    #[test]
    fn a_stored_query_runs_and_a_rename_stores_a_second() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = |n: &str| hp::NewItem {
            number: n.into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let a = s
            .create_harness_item(ItemType::Connector, &data("FES-1"))
            .unwrap();
        s.create_harness_item(ItemType::Connector, &data("ABC-2"))
            .unwrap();
        let mut q = Query {
            name: "FES".into(),
            types: Vec::new(),
            conditions: vec![Condition {
                key: seized_core::parts::NUMBER_KEY.into(),
                op: Op::Like,
                value: "FES*".into(),
                linked: false,
            }],
        };
        assert_eq!(s.run_harness_query(&q, "").unwrap(), vec![a]);
        s.save_harness_query(&q).unwrap();
        q.name = "FES parts".into();
        s.save_harness_query(&q).unwrap();
        let doc = &s.harness_library.as_ref().unwrap().db.session.doc;
        assert_eq!(hq::stored(doc).len(), 2);
        s.delete_harness_query("FES").unwrap();
        let doc = &s.harness_library.as_ref().unwrap().db.session.doc;
        assert_eq!(hq::stored(doc).len(), 1);
        assert!(s.run_harness_query(&q, "missing-tag").unwrap().is_empty());
    }
}
