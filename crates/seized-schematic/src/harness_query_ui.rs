//! The library's query panel (T10.15; spec HLIB-036, HLIB-037): the stored queries, the
//! name, the types filter and the AND conditions with Clear, Update/save, Delete, Start and
//! Stop; the query command bar's tag filter; the quick search and the part number search.
//! Results stay in the parts list until Stop.

use eframe::egui;
use seized_core::harness_queries::{self as hq, Condition, Op, Query};

use crate::harness_library_ui::{Ask, LibraryWindow};
use crate::state::AppState;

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
        let found = hq::run(doc, q, &self.display_format());
        Ok(if tag.trim().is_empty() {
            found
        } else {
            hq::with_tag(doc, &found, tag)
        })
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

/// The query panel.
pub fn panel(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    ask: &mut Option<Ask>,
) {
    let Some(lib) = state.harness_library.as_ref() else {
        return;
    };
    let doc = &lib.db.session.doc;
    let fmt = state.display_format();
    egui::CollapsingHeader::new(i.tr("Query"))
        .id_salt("harness_query_panel")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let stored = hq::stored(doc);
                egui::ComboBox::from_id_salt("harness_queries")
                    .selected_text(i.tr("Predefined queries"))
                    .show_ui(ui, |ui| {
                        for q in &stored {
                            if ui.selectable_label(false, &q.name).clicked() {
                                w.query = q.clone();
                                // A query chosen starts at once (HLIB-037).
                                w.results = state.run_harness_query(&w.query, &w.tag).ok();
                            }
                        }
                    });
                ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut w.query.name);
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
                if ui
                    .add_enabled(w.results.is_some(), egui::Button::new(i.tr("Stop")))
                    .clicked()
                {
                    w.results = None;
                    w.quick.clear();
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
                    egui::ComboBox::from_id_salt(("harness_query_key", k))
                        .selected_text(crate::harness_library_view_ui::caption_of(&c.key))
                        .show_ui(ui, |ui| {
                            for (key, label) in
                                crate::harness_library_view_ui::CANDIDATES.iter().chain(&[(
                                    seized_core::harness_pins::OUTSIDE_DIAMETER_KEY,
                                    "Outside diameter",
                                )])
                            {
                                ui.selectable_value(&mut c.key, key.to_string(), i.tr(label));
                            }
                        });
                    egui::ComboBox::from_id_salt(("harness_query_op", k))
                        .selected_text(i.tr(c.op.label()))
                        .show_ui(ui, |ui| {
                            for op in Op::ALL {
                                ui.selectable_value(&mut c.op, op, i.tr(op.label()));
                            }
                        });
                    ui.add(egui::TextEdit::singleline(&mut c.value).desired_width(100.0));
                    ui.checkbox(&mut c.linked, i.tr("Linked parts"));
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
    // The query command bar's tag and the quick search (HLIB-037).
    ui.horizontal_wrapped(|ui| {
        let tags = hq::tags(doc);
        egui::ComboBox::from_id_salt("harness_query_tag")
            .selected_text(if w.tag.is_empty() {
                i.tr("Tag").to_string()
            } else {
                w.tag.clone()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut w.tag, String::new(), i.tr("(none)"));
                for t in &tags {
                    ui.selectable_value(&mut w.tag, t.clone(), t);
                }
            });
        ui.label(i.tr("Quick search"));
        let r = ui.text_edit_singleline(&mut w.quick);
        if (r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter)))
            || ui.button(i.tr("Search")).clicked()
        {
            let found = hq::quick_search(doc, &w.quick, &fmt);
            w.results = Some(if w.tag.is_empty() {
                found
            } else {
                hq::with_tag(doc, &found, &w.tag)
            });
        }
        if ui.button(i.tr("Part number search")).clicked() {
            w.results = Some(hq::number_search(doc, &w.quick));
        }
        if let Some(r) = &w.results {
            ui.label(format!("{} {}", r.len(), i.tr("found")));
        }
    });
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
