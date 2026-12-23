//! Part comparison (T5.11; spec PART-032): up to ten variants side by side, properties by
//! row, one column per variant, read-only. Opened from the parts editor and every part
//! chooser (they share its toolbar), over the variants marked for comparison (FUN-049).

use egui::RichText;
use seized_core::object::ObjectId;
use seized_core::parts::{self, Part};

use crate::i18n::I18n;
use crate::parts_editor::{COMPARE_LIMIT, PartsEditor, Sel};
use crate::property_panel::{GridDoc, Mode};
use crate::state::AppState;

/// The comparison, open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CompareDialog {
    /// The compared variants, in column order.
    pub parts: Vec<ObjectId>,
    /// All properties, filled only, or those of the Properties tab's scheme.
    pub mode: Mode,
    pub only_differences: bool,
    pub find: String,
    /// The marked column: a part is marked when one of its cells is.
    pub marked: Option<usize>,
    pub message: Option<String>,
}

/// One property row: its name and each variant's value as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareRow {
    pub name: String,
    pub values: Vec<String>,
}

impl CompareRow {
    /// Column `col` differs from the first (PART-032: shaded).
    pub fn differs(&self, col: usize) -> bool {
        col > 0 && self.values[col] != self.values[0]
    }

    fn all_equal(&self) -> bool {
        (1..self.values.len()).all(|c| !self.differs(c))
    }
}

/// What the dialog's buttons ask of the editor behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    GoTo(ObjectId),
    Select(ObjectId),
}

impl CompareDialog {
    /// Adds `ids` behind the compared ones, at most ten in all (PART-032).
    pub fn add(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        for id in ids {
            if self.parts.contains(id) {
                continue;
            }
            if self.parts.len() >= COMPARE_LIMIT {
                return Err(format!("At most {COMPARE_LIMIT} parts are compared"));
            }
            self.parts.push(*id);
        }
        Ok(())
    }

    /// Removes the marked part.
    pub fn remove_marked(&mut self) {
        if let Some(m) = self.marked.take().filter(|m| *m < self.parts.len()) {
            self.parts.remove(m);
        }
    }

    /// Moves the marked part one column left (`-1`) or right (`1`).
    pub fn move_marked(&mut self, by: isize) {
        let Some(m) = self.marked else { return };
        let to = m as isize + by;
        if to < 0 || to as usize >= self.parts.len() {
            return;
        }
        self.parts.swap(m, to as usize);
        self.marked = Some(to as usize);
    }
}

impl AppState {
    /// The comparison's rows (PART-032): the mode's properties over the compared variants,
    /// without identical rows when only differences show, filtered by Find over names and
    /// values.
    pub fn compare_rows(&self, d: &CompareDialog) -> Vec<CompareRow> {
        let fmt = self.display_format();
        let find = d.find.trim().to_lowercase();
        let rows =
            crate::property_panel::rows_for(self, GridDoc::Parts, parts::CLASS, &d.parts, d.mode);
        let columns: Vec<_> = d
            .parts
            .iter()
            .map(|id| {
                crate::property_panel::common_values(
                    self,
                    GridDoc::Parts,
                    &[*id],
                    rows.iter().map(|(def, slot)| (def.key.as_str(), *slot)),
                )
            })
            .collect();
        rows.iter()
            .enumerate()
            .map(|(n, (def, slot))| {
                let name = if *slot > 0 {
                    format!("{} [{slot}]", def.name)
                } else {
                    def.name.clone()
                };
                let values = columns
                    .iter()
                    .map(|c| match &c[n] {
                        Ok(Some(v)) => v.display(&fmt),
                        _ => String::new(),
                    })
                    .collect();
                CompareRow { name, values }
            })
            .filter(|r| !d.only_differences || !r.all_equal())
            .filter(|r| {
                find.is_empty()
                    || r.name.to_lowercase().contains(&find)
                    || r.values.iter().any(|v| v.to_lowercase().contains(&find))
            })
            .collect()
    }

    /// A column's heading: "part number (variant)".
    fn compare_heading(&self, id: ObjectId) -> String {
        self.parts
            .as_ref()
            .and_then(|db| db.session.doc.get(id))
            .map(|o| {
                let p = Part(o);
                match p.variant() {
                    "" => p.number().to_string(),
                    v => format!("{} ({v})", p.number()),
                }
            })
            .unwrap_or_default()
    }
}

/// Opens the comparison over the editor's marked variants.
pub fn open(ed: &mut PartsEditor) {
    ed.comparison = Some(CompareDialog {
        parts: ed.compare.clone(),
        ..Default::default()
    });
}

/// The comparison window, when open. Go to part closes it and selects the part in the
/// editor; in a chooser, Select part closes it and confirms the chooser with that part.
pub fn window(state: &mut AppState, ctx: &egui::Context, i: &I18n, ed: &mut PartsEditor) {
    let Some(mut d) = ed.comparison.take() else {
        return;
    };
    let mut open = true;
    let mut outcome = None;
    egui::Window::new(i.tr("Compare parts"))
        .id(egui::Id::unique("part_comparison"))
        .open(&mut open)
        .default_size([640.0, 420.0])
        .show(ctx, |ui| {
            outcome = contents(state, ui, i, ed, &mut d);
        });
    match outcome {
        Some(Outcome::GoTo(id)) => {
            ed.sel = Some(Sel::Record(id));
            ed.marked.clear();
        }
        Some(Outcome::Select(id)) => {
            ed.sel = Some(Sel::Record(id));
            ed.marked.clear();
            ed.confirmed = true;
        }
        None if open => ed.comparison = Some(d),
        None => {}
    }
}

fn contents(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &PartsEditor,
    d: &mut CompareDialog,
) -> Option<Outcome> {
    ui.horizontal(|ui| {
        for (mode, label) in [
            (Mode::All, "All properties"),
            (Mode::Filled, "Filled properties"),
            (Mode::Scheme, "From scheme"),
        ] {
            ui.selectable_value(&mut d.mode, mode, i.tr(label));
        }
        ui.checkbox(&mut d.only_differences, i.tr("Show only differences"));
        if ui.button(i.tr("Configure…")).clicked() {
            state.prop_config_open = true;
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    });
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                d.parts.len() < COMPARE_LIMIT,
                egui::Button::new(i.tr("Add part")),
            )
            .on_hover_text(i.tr("Adds the parts selected in the part selection"))
            .clicked()
        {
            d.message = d.add(&state.parts_chosen(ed)).err();
        }
        let marked = d.marked.is_some();
        if ui
            .add_enabled(marked, egui::Button::new(i.tr("Remove part")))
            .clicked()
        {
            d.remove_marked();
        }
        if ui.add_enabled(marked, egui::Button::new("◀")).clicked() {
            d.move_marked(-1);
        }
        if ui.add_enabled(marked, egui::Button::new("▶")).clicked() {
            d.move_marked(1);
        }
    });
    if let Some(m) = &d.message {
        ui.colored_label(ui.visuals().error_fg_color, m);
    }
    let rows = state.compare_rows(d);
    let shade = ui.visuals().warn_fg_color;
    egui::ScrollArea::both()
        .id_salt("part_comparison_rows")
        .max_height(ui.available_height() - 40.0)
        .show(ui, |ui| {
            egui::Grid::new("part_comparison_grid")
                .striped(true)
                .show(ui, |ui| {
                    ui.label(RichText::new(i.tr("Property")).strong());
                    for (c, id) in d.parts.iter().enumerate() {
                        let heading = state.compare_heading(*id);
                        if ui
                            .selectable_label(d.marked == Some(c), RichText::new(heading).strong())
                            .clicked()
                        {
                            d.marked = Some(c);
                        }
                    }
                    ui.end_row();
                    for r in &rows {
                        ui.label(&r.name);
                        for (c, v) in r.values.iter().enumerate() {
                            let text = if r.differs(c) {
                                RichText::new(v).color(shade)
                            } else {
                                RichText::new(v)
                            };
                            if ui.selectable_label(d.marked == Some(c), text).clicked() {
                                d.marked = Some(c);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    ui.separator();
    let target = d.marked.and_then(|m| d.parts.get(m)).copied();
    let mut out = None;
    ui.horizontal(|ui| {
        if ed.choosing
            && ui
                .add_enabled(target.is_some(), egui::Button::new(i.tr("Select part")))
                .clicked()
        {
            out = target.map(Outcome::Select);
        }
        if ui
            .add_enabled(target.is_some(), egui::Button::new(i.tr("Go to part")))
            .clicked()
        {
            out = target.map(Outcome::GoTo);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn only_differences_hides_identical_rows() {
        // PART-032 acceptance: three variants compared with "only differences": identical
        // rows disappear; the differing column is the one shaded.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let mut ids = Vec::new();
        for v in ["1", "2", "3"] {
            let (id, c) = parts::new_part(&db.session.doc, db.root, "K", v).unwrap();
            db.session.commit("p", vec![c]).unwrap();
            ids.push(id);
        }
        for (id, m) in ids.iter().zip(["Acme", "Acme", "Other"]) {
            s.set_part_property(&[*id], "part.order_number", 0, Some(Value::Text(m.into())))
                .unwrap();
        }
        let mut d = CompareDialog {
            parts: ids.clone(),
            mode: Mode::Filled,
            ..Default::default()
        };
        let all = s.compare_rows(&d);
        assert!(all.iter().any(|r| r.values.iter().all(|v| v == "K")));
        d.only_differences = true;
        let rows = s.compare_rows(&d);
        assert!(rows.iter().all(|r| !r.all_equal()));
        let m = rows
            .iter()
            .find(|r| r.values.contains(&"Other".to_string()))
            .expect("the order number differs");
        assert!(!m.differs(1) && m.differs(2));
        // Find over values; at most ten; remove and reorder the marked part.
        d.find = "other".into();
        assert_eq!(s.compare_rows(&d).len(), 1);
        assert_eq!(s.compare_heading(ids[1]), "K (2)");
        d.marked = Some(2);
        d.move_marked(-1);
        assert_eq!(d.parts, [ids[0], ids[2], ids[1]]);
        d.remove_marked();
        assert_eq!(d.parts, [ids[0], ids[1]], "the moved part went");
        let more: Vec<ObjectId> = (0..9).map(|_| ObjectId::new()).collect();
        assert!(d.add(&more).is_err(), "an eleventh is refused");
        assert_eq!(d.parts.len(), COMPARE_LIMIT);
    }
}
