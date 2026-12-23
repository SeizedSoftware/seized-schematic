//! Check runs on part master data in the parts management (T5.32; spec PART-018, PART-019,
//! PART-007): the Run check dialog over the selected parts, the Messages tab, the
//! exclamation marker in the tree and Delete check-run messages. The messages live in the
//! parts database, not in a project.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::check::{self, Message};
use seized_core::object::ObjectId;
use seized_core::parts::{self, Part};

use crate::i18n::I18n;
use crate::parts_editor::{PartsEditor, Sel, Tab};
use crate::state::AppState;

impl AppState {
    /// The check-run messages of the parts database (PART-018).
    pub fn part_messages(&self) -> Vec<Message> {
        self.parts
            .as_ref()
            .map(|db| check::messages(&db.session.doc))
            .unwrap_or_default()
    }

    /// The parts with at least one check-run message (PART-019: marked in the tree).
    pub fn faulty_parts(&self) -> BTreeSet<ObjectId> {
        self.part_messages()
            .into_iter()
            .filter_map(|m| m.object)
            .collect()
    }

    /// The messages the Messages tab shows (PART-018): those of the parts chosen, all of
    /// them on a main node or with nothing chosen.
    pub fn part_message_rows(&self, ed: &PartsEditor) -> Vec<Message> {
        let chosen = match ed.sel {
            Some(Sel::Main(_)) | None => Vec::new(),
            _ => self.parts_chosen(ed),
        };
        self.part_messages()
            .into_iter()
            .filter(|m| chosen.is_empty() || m.object.is_some_and(|o| chosen.contains(&o)))
            .collect()
    }

    /// Extras > Delete check-run messages (PART-019): every message and class status of the
    /// database, one step.
    pub fn delete_part_messages(&mut self) -> Result<(), String> {
        let label = self.i18n.tr("Delete check-run messages").to_string();
        let db = self.parts_database()?;
        let doc = &db.session.doc;
        let changes: Vec<_> = doc
            .of_class(check::MESSAGE_CLASS)
            .chain(doc.of_class(check::STATUS_CLASS))
            .map(|o| seized_core::command::Change::Remove(o.id))
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        db.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Flags part messages `ids` completed or not (PART-018), one step.
    pub fn set_part_messages_completed(
        &mut self,
        ids: &[ObjectId],
        on: bool,
    ) -> Result<(), String> {
        let label = self.i18n.tr("Completed").to_string();
        let db = self.parts_database()?;
        db.session
            .commit(&label, check::set_completed(ids, on))
            .map_err(|e| e.to_string())
    }
}

/// The red exclamation mark of a part with check-run messages (PART-019).
pub fn marker(ui: &mut egui::Ui, i: &I18n) {
    crate::icons::badge(
        ui,
        crate::icons::ui::FAULT,
        i.tr("Check run messages available"),
    );
}

/// The Run check dialog of the parts management (PART-019); after the run, the count is
/// shown and the Messages tab opens.
pub fn run_window(state: &mut AppState, ctx: &egui::Context, i: &I18n, ed: &mut PartsEditor) {
    let Some(mut d) = ed.check.take() else {
        return;
    };
    let mut open = true;
    let mut done = false;
    egui::Window::new(i.tr("Check parts"))
        .collapsible(false)
        .open(&mut open)
        .show(ctx, |ui| {
            done = crate::check_ui::run_ui(state, ui, i, &mut d);
        });
    // PART-019: the count shown, then the Messages tab.
    if let Some(n) = d.ran {
        ed.message = Some(format!("{n} {}", i.tr("messages")));
        ed.tab = Tab::Messages;
    }
    if open && !done {
        ed.check = Some(d);
    }
}

/// The Messages tab (PART-018).
pub fn messages_tab(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, ed: &mut PartsEditor) {
    let rows = state.part_message_rows(ed);
    let doc_parts: Vec<(ObjectId, String, String)> = state
        .parts
        .as_ref()
        .map(|db| {
            parts::parts(&db.session.doc)
                .map(|o| {
                    let p = Part(o);
                    (o.id, p.number().to_string(), p.variant().to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    if rows.is_empty() {
        ui.label(i.tr("No check-run messages"));
        return;
    }
    let mut toggle: Option<(ObjectId, bool)> = None;
    let mut go: Option<ObjectId> = None;
    egui::ScrollArea::both()
        .id_salt("part_messages")
        .max_height(380.0)
        .show(ui, |ui| {
            egui::Grid::new("part_messages_grid")
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "",
                        "Category",
                        "Number",
                        "Part number",
                        "Variant",
                        "Message",
                        "Completed",
                        "Generated by",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for m in &rows {
                        let (number, variant) = m
                            .object
                            .and_then(|o| doc_parts.iter().find(|p| p.0 == o))
                            .map(|p| (p.1.clone(), p.2.clone()))
                            .unwrap_or_default();
                        ui.label(crate::messages_ui::icon(m.category));
                        ui.label(i.tr(seized_core::format::Choice::name(m.category)));
                        let text = check::rule(m.number)
                            .map_or_else(String::new, |r| check::render(i.tr(r.text()), &m.args));
                        let r = ui.label(format!("{:06}", m.number));
                        let help = check::rule(m.number).map(|r| i.tr(r.help()).to_string());
                        if let Some(h) = help {
                            r.on_hover_text(h);
                        }
                        ui.label(&number);
                        ui.label(&variant);
                        // PART-018: Go to selects the part in the tree.
                        let r = ui.selectable_label(false, &text);
                        if r.double_clicked() {
                            go = m.object;
                        }
                        r.context_menu(|ui| {
                            if ui
                                .add_enabled(m.object.is_some(), egui::Button::new(i.tr("Go to")))
                                .clicked()
                            {
                                go = m.object;
                                ui.close();
                            }
                        });
                        let mut done = m.completed;
                        if ui.checkbox(&mut done, "").changed() {
                            toggle = Some((m.id, done));
                        }
                        ui.label(&m.generator);
                        ui.end_row();
                    }
                });
        });
    if let Some((id, on)) = toggle {
        ed.message = state.set_part_messages_completed(&[id], on).err();
    }
    if let Some(o) = go {
        ed.sel = Some(Sel::Record(o));
        ed.marked.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::value::Value;

    #[test]
    fn a_part_check_reports_duplicate_erp_numbers_in_the_database() {
        // PART-019 acceptance: two parts with one ERP number; the check over the database
        // reports it there, the part is marked and Go to selects it; Delete clears them.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let path = tmp.path().join("parts.db");
        s.parts = Some(seized_store::parts_store::PartsDb::create(&path, "T").unwrap());
        let mut ids = Vec::new();
        // PART-019: data that bypassed the uniqueness rule, as an old import may have.
        s.parts_database().unwrap().session.set_rules(None);
        for n in ["A", "B"] {
            let db = s.parts_database().unwrap();
            let (id, mut c) = parts::new_part(&db.session.doc, db.root, n, "").unwrap();
            if let Change::Insert(o) = &mut c {
                o.props
                    .insert_raw(parts::ERP_KEY, 1, Value::Text("E1".into()));
            }
            db.session.commit("p", vec![c]).unwrap();
            ids.push(id);
        }
        s.parts_database()
            .unwrap()
            .session
            .set_rules(Some(Box::new(parts::Stamped::system())));
        let mut ed = PartsEditor::default();
        let d = s.part_check_dialog(Vec::new());
        assert!(d.whole);
        let n = s.check_parts(&d.scheme, None).unwrap();
        assert!(n >= 1);
        let m = s
            .part_messages()
            .into_iter()
            .find(|m| m.number == 28003)
            .unwrap();
        assert_eq!(m.object, Some(ids[1]));
        assert!(s.faulty_parts().contains(&ids[1]));
        // No project holds them.
        assert!(
            s.session()
                .is_none_or(|p| check::messages(&p.doc).is_empty())
        );
        // Only the selected part's messages show.
        ed.sel = Some(Sel::Record(ids[0]));
        let rows = s.part_message_rows(&ed);
        assert!(rows.iter().all(|m| m.object == Some(ids[0])));
        assert!(
            !rows.iter().any(|m| m.number == 28003),
            "the duplicate is the second"
        );
        ed.sel = Some(Sel::Main(0));
        assert_eq!(s.part_message_rows(&ed).len(), n);
        // A check of the first part keeps the second's messages.
        s.check_parts(&d.scheme, Some(vec![ids[0]])).unwrap();
        assert!(s.faulty_parts().contains(&ids[1]));
        // The filter criterion.
        ed.only_faulty = true;
        // Both have messages: the second its duplicate, both their empty mandatory
        // properties (RPT-013).
        assert_eq!(s.parts_list(&ed), vec![ids[0], ids[1]]);
        s.set_part_messages_completed(&[m.id], true).unwrap();
        assert!(s.part_messages().iter().any(|x| x.completed));
        s.delete_part_messages().unwrap();
        assert!(s.part_messages().is_empty());
        assert_eq!(s.parts_list(&ed), Vec::<ObjectId>::new());
    }
}
