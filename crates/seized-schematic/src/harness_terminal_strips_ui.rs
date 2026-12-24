//! Terminal strips in the app (T10.51; spec HWS-035): the document panel's Terminal strips
//! section. Create; Add to and Remove from for the selected terminals; for a selected strip,
//! its terminals with their device positions (positions held twice in the warning colour),
//! its part sorting, Move to center and Place all accessories. Move and Rotate take a selected strip with its members about its position.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_terminal_strips as ts;
use seized_core::object::ObjectId;

use crate::harness_add_to_ui as add_to;
use crate::harness_library_ui::Ask;
use crate::state::AppState;

impl AppState {
    fn harness_strip_commit(
        &mut self,
        what: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
            ObjectId,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = f(self.project_doc()?, document)?;
        self.harness_project_commit(what, cs)
    }

    /// Create (HWS-035): an empty strip, selected.
    pub fn create_harness_strip(&mut self) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, c) = ts::create(self.project_doc()?, document, None)?;
        self.harness_project_commit("Create terminal strip", vec![c])?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Add to (HWS-035).
    pub fn add_to_harness_strip(&mut self, s: ObjectId, ids: &[ObjectId]) -> Result<(), String> {
        self.harness_strip_commit("Add to terminal strip", |doc, d| ts::add(doc, d, s, ids))
    }

    /// Remove from (HWS-035).
    pub fn remove_from_harness_strip(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        self.harness_strip_commit("Remove from terminal strip", |doc, _| {
            Ok(ts::remove(doc, ids))
        })
    }

    /// A terminal's device position (HWS-035).
    pub fn set_harness_terminal_position(&mut self, id: ObjectId, n: i64) -> Result<(), String> {
        self.harness_strip_commit("Terminal device position", |doc, _| {
            ts::set_device_position(doc, id, n).map(|c| vec![c])
        })
    }

    /// Move to center (HWS-035).
    pub fn harness_strip_to_center(&mut self, s: ObjectId) -> Result<(), String> {
        self.harness_strip_commit("Move to center", |doc, d| ts::move_to_center(doc, d, s))
    }

    /// The strip's part sorting, which Place all follows (HWS-035).
    pub fn sort_harness_strip(&mut self, s: ObjectId, by: ts::Sorting) -> Result<(), String> {
        self.harness_strip_commit("Part sorting", |_, _| {
            let v = seized_core::value::Value::Text(by.key().into());
            Ok(vec![seized_core::command::Change::set(
                s,
                ts::SORTING_KEY,
                v,
            )])
        })
    }

    /// Place all accessories (HWS-035).
    pub fn place_harness_strip_accessories(&mut self, s: ObjectId) -> Result<(), String> {
        self.harness_strip_commit("Place all accessories", |doc, d| {
            ts::place_all_accessories(doc, d, s)
        })
    }
}

/// The document panel's Terminal strips section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    egui::CollapsingHeader::new(i.tr("Terminal strips"))
        .id_salt("harness_strips_section")
        .show(ui, |ui| {
            if ui.button(i.tr("Create terminal strip")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.create_harness_strip().map(drop)
                }));
            }
            let selected = state.selection3d.clone();
            if let Some(st) = selected
                .first()
                .and_then(|id| doc.get(*id))
                .filter(|o| o.class == ts::CLASS)
            {
                let s = st.id;
                let dup: Vec<ObjectId> = ts::duplicate_positions(doc, document, s)
                    .into_iter()
                    .flat_map(|(_, v)| v)
                    .collect();
                egui::Grid::new(("harness_strip_grid", s)).show(ui, |ui| {
                    for t in ts::terminals(doc, document, s) {
                        let Some(o) = doc.get(t) else { continue };
                        let name = egui::RichText::new(o.text(hd::NAME_KEY));
                        ui.label(if dup.contains(&t) {
                            name.color(ui.visuals().warn_fg_color)
                        } else {
                            name
                        });
                        let mut n = ts::device_position(o);
                        let r = ui.add(egui::DragValue::new(&mut n).range(1..=9999));
                        if (r.drag_stopped() || r.lost_focus()) && n != ts::device_position(o) {
                            asks.push(Box::new(move |st: &mut AppState| {
                                st.set_harness_terminal_position(t, n)
                            }));
                        }
                        if ui
                            .small_button(i.tr("Remove from terminal strip"))
                            .clicked()
                        {
                            asks.push(Box::new(move |st: &mut AppState| {
                                st.remove_from_harness_strip(&[t])
                            }));
                        }
                        ui.end_row();
                    }
                });
                if !dup.is_empty() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        i.tr("Device positions must be unique within the strip"),
                    );
                }
                ui.horizontal(|ui| {
                    let label = ui.label(i.tr("Part sorting"));
                    let now = ts::Sorting::of(st);
                    egui::ComboBox::from_id_salt("harness_strip_sorting")
                        .selected_text(i.tr(now.label()))
                        .show_ui(ui, |ui| {
                            for x in ts::Sorting::ALL {
                                if ui.selectable_label(x == now, i.tr(x.label())).clicked() {
                                    asks.push(Box::new(move |st: &mut AppState| {
                                        st.sort_harness_strip(s, x)
                                    }));
                                }
                            }
                        })
                        .response
                        .labelled_by(label.id);
                });
                ui.horizontal(|ui| {
                    if ui.button(i.tr("Move to center")).clicked() {
                        asks.push(Box::new(move |st: &mut AppState| {
                            st.harness_strip_to_center(s)
                        }));
                    }
                    if ui.button(i.tr("Place all accessories")).clicked() {
                        asks.push(Box::new(move |st: &mut AppState| {
                            st.place_harness_strip_accessories(s)
                        }));
                    }
                });
                return;
            }
            if selected.is_empty() || ts::strips(doc, document).is_empty() {
                return;
            }
            ui.horizontal(|ui| {
                add_to::button(state, ui, i, add_to::Group::Strip, asks);
                let ids = selected.clone();
                if ui.button(i.tr("Remove from terminal strip")).clicked() {
                    asks.push(Box::new(move |st: &mut AppState| {
                        st.remove_from_harness_strip(&ids)
                    }));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_project as hpj;

    #[test]
    fn a_strip_with_terminals_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let mut ts_ids = Vec::new();
        for x in [0.0, 10.0] {
            let (id, c) = hd::new_placement(
                ws,
                "T",
                "",
                ItemType::Terminal,
                &format!("T{x}"),
                [x, 0.0, 0.0],
            );
            s.harness_project_commit("t", vec![c]).unwrap();
            ts_ids.push(id);
        }
        let strip = s.create_harness_strip().unwrap();
        s.add_to_harness_strip(strip, &ts_ids).unwrap();
        s.set_harness_terminal_position(ts_ids[1], 1).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(ts::duplicate_positions(doc, ws, strip).len(), 1);
        s.harness_strip_to_center(strip).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(ts::position(doc.get(strip).unwrap()), Some([5.0, 0.0, 0.0]));
        s.remove_from_harness_strip(&[ts_ids[0]]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(ts::terminals(doc, ws, strip), vec![ts_ids[1]]);
    }
}
