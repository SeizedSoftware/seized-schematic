//! The assignment list in the app (T4.25, ADR-0061; spec PLC-020, PLC-027, PLC-029, PLC-033):
//! the dialog with every address by CPU, editing, adding, deleting and reassigning rows,
//! returning and using addresses, and the address space export.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::plc;
use seized_core::plc_address as pa;
use seized_core::plc_list::{self as pl, Edit, Row};

use crate::i18n::I18n;
use crate::state::AppState;

/// The Assignment list dialog (PLC-029).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AssignmentDialog {
    /// Only this CPU's rows; none for all.
    pub cpu: Option<String>,
    /// Edited rows by their key (first point or free entry).
    pub edits: BTreeMap<ObjectId, Edit>,
    pub selected: Vec<ObjectId>,
    /// Reassign (PLC-020): the addressing type row of the scheme and the start.
    pub reassign_type: usize,
    pub reassign_start: String,
    /// A row being added (PLC-029: Add row).
    pub adding: Option<Edit>,
    /// The address space export's file (PLC-033).
    pub export_path: String,
    /// The assignment list file to import or export (PLC-030, PLC-031).
    pub list_path: String,
    pub import: seized_core::plc_list_format::ImportOptions,
    pub error: Option<String>,
}

/// A row's key.
pub fn key(r: &Row) -> Option<ObjectId> {
    r.points.first().copied().or(r.free)
}

impl AppState {
    /// The assignment list's rows (PLC-029).
    pub fn assignment_rows(&self) -> Vec<Row> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let opts = seized_core::plc_symbolic::Options::from_settings(&self.settings);
        let settings = &self.settings;
        let doc = &s.doc;
        pl::rows(doc, &self.completion(), &self.lang, &opts, &|cpu| {
            pa::scheme_for(settings, pa::cpu_box(doc, cpu)).1
        })
    }

    /// The scheme of CPU `cpu` (its own, else the project's).
    pub fn scheme_of_cpu(&self, cpu: &str) -> pa::PlcScheme {
        let doc = self.session().map(|s| &s.doc);
        pa::scheme_for(&self.settings, doc.and_then(|d| pa::cpu_box(d, cpu))).1
    }

    /// Writes the dialog's edits and the row being added (PLC-029), one step.
    pub fn apply_assignment(&mut self, d: &AssignmentDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let rows = self.assignment_rows();
        let s = self.session().ok_or("no project is open")?;
        let mut changes = Vec::new();
        for r in &rows {
            if let Some(e) = key(r).and_then(|k| d.edits.get(&k)) {
                changes.extend(pl::apply_edit(&s.doc, r, e, &self.lang));
            }
        }
        if let Some(e) = &d.adding {
            if let Some(err) = pl::new_free_error(e) {
                return Err(err);
            }
            let root = self.project.as_ref().ok_or("no project is open")?.root;
            let cpu = d.cpu.clone().unwrap_or_default();
            changes.push(pl::new_free(root, &cpu, e, &self.lang).1);
        }
        self.commit_list(changes, "Assignment list")
    }

    fn commit_list(
        &mut self,
        changes: Vec<seized_core::command::Change>,
        label: &str,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// Deletes the selected free rows (PLC-029).
    pub fn delete_assignment_rows(&mut self, keys: &[ObjectId]) -> Result<(), String> {
        let rows = self.assignment_rows();
        let chosen: Vec<&Row> = rows
            .iter()
            .filter(|r| key(r).is_some_and(|k| keys.contains(&k)))
            .collect();
        let changes = pl::delete(&chosen)?;
        self.commit_list(changes, "Delete addresses")
    }

    /// Reassigns the selected rows (PLC-020) with addressing type `t` of their CPU's scheme
    /// from `start`.
    pub fn reassign_rows(
        &mut self,
        keys: &[ObjectId],
        t: usize,
        start: &str,
    ) -> Result<usize, String> {
        let rows = self.assignment_rows();
        let chosen: Vec<&Row> = rows
            .iter()
            .filter(|r| key(r).is_some_and(|k| keys.contains(&k)))
            .collect();
        let Some(first) = chosen.first() else {
            return Err("Select the addresses to reassign first".into());
        };
        if chosen.iter().any(|r| r.cpu != first.cpu) {
            return Err("Reassign the addresses of one CPU at a time".into());
        }
        let scheme = self.scheme_of_cpu(&first.cpu);
        let row = scheme
            .types
            .get(t)
            .ok_or("The scheme has no such addressing type")?
            .clone();
        let proposals = pl::reassign(&scheme, &row, &chosen, start)?;
        self.apply_addresses(&proposals)
    }

    /// Returns the address of PLC point `id` to the assignment list (PLC-027).
    pub fn return_plc_address(&mut self, id: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(id).ok_or("the point no longer exists")?;
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let opts = seized_core::plc_symbolic::Options::from_settings(&self.settings);
        let changes = pl::return_address(&s.doc, o, root, &self.completion(), &self.lang, &opts)?;
        self.commit_list(changes, "Return address")
    }

    /// Point `id` takes the address of row `row_key` (PLC-027).
    pub fn use_plc_address(&mut self, id: ObjectId, row_key: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let rows = self.assignment_rows();
        let r = rows
            .iter()
            .find(|r| key(r) == Some(row_key))
            .ok_or("The address is gone")?;
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(id).ok_or("the point no longer exists")?;
        let changes = pl::use_address(&s.doc, r, o, &self.completion(), &self.lang);
        self.commit_list(changes, "Use address")
    }

    /// The rows of CPU `cpu` for a list file (PLC-031): every addressed point of the CPU and
    /// its free addresses, whatever the dialog shows.
    fn export_rows(&self, cpu: &str) -> Vec<Row> {
        self.assignment_rows()
            .into_iter()
            .filter(|r| r.cpu == cpu)
            .collect()
    }

    /// Writes the assignment list of CPU `cpu` to `path` in its scheme's list format
    /// (PLC-031): an XLSX workbook for `.xlsx`, else text in the scheme's character set.
    pub fn export_assignment_list(&self, cpu: &str, path: &str) -> Result<usize, String> {
        use seized_core::plc_list_format as lf;
        let s = self.session().ok_or("no project is open")?;
        let scheme = self.scheme_of_cpu(cpu);
        if let Some(e) = scheme.list.error() {
            return Err(e);
        }
        let rows = self.export_rows(cpu);
        let opts = seized_core::plc_symbolic::Options::from_settings(&self.settings);
        let c = self.completion();
        let doc = &s.doc;
        let langs = vec![self.lang.clone()];
        let tracking = seized_core::plc_symbolic::Tracking::new(doc, &c, &opts);
        let export: Vec<lf::ExportRow<'_>> = rows
            .iter()
            .map(|r| {
                let point = r.points.first().and_then(|id| doc.get(*id));
                let free = r.free.and_then(|id| doc.get(id));
                let text = r.function_text.clone();
                lf::ExportRow {
                    address: r.address.clone(),
                    symbolic: r.symbolic.clone(),
                    determined: point.map(|o| tracking.determined(o)).unwrap_or_default(),
                    group: r.group.clone(),
                    data_type: r.data_type.clone(),
                    // The text in each language, else the shown one (PLC-032).
                    texts: Box::new(move |l| {
                        point
                            .or(free)
                            .and_then(|o| o.get(seized_core::function::FUNCTION_TEXT_KEY))
                            .and_then(seized_core::value::Value::as_ml)
                            .and_then(|m| m.get_exact(l).map(str::to_string))
                            .filter(|t| !t.is_empty())
                            .unwrap_or_else(|| text.clone())
                    }),
                }
            })
            .collect();
        let bytes = if path.to_lowercase().ends_with(".xlsx") {
            let mut cells = Vec::new();
            if scheme.list.header_row {
                cells.push(lf::header_cells(&scheme.list));
            }
            cells.extend(lf::cells(&scheme.list, &scheme, &export, &langs));
            seized_io::list_file::write_xlsx(&[("Assignment list", cells)])
        } else {
            let text = lf::text(&scheme.list, &scheme, &export, &langs);
            seized_io::list_file::encode(&text, scheme.list.charset)
        };
        std::fs::write(path, bytes).map_err(|e| e.to_string())?;
        Ok(rows.len())
    }

    /// Reads the assignment list `path` into CPU `cpu` (PLC-030): rows matching existing ones
    /// overwrite them, others become free addresses; one step. Returns the rows overwritten
    /// and added.
    pub fn import_assignment_list(
        &mut self,
        cpu: &str,
        path: &str,
        o: &seized_core::plc_list_format::ImportOptions,
    ) -> Result<(usize, usize), String> {
        use seized_core::plc_list_format as lf;
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let scheme = self.scheme_of_cpu(cpu);
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        // PLC-030: the texts go to the language the list is in.
        let lang = if o.language.is_empty() {
            self.lang.clone()
        } else {
            seized_core::value::Lang::new(o.language.as_str())
        };
        let langs = vec![lang.clone()];
        let cells = if path.to_lowercase().ends_with(".xlsx") {
            let mut rows = seized_io::list_file::read_xlsx(&bytes)?;
            if scheme.list.header_row && !rows.is_empty() {
                rows.remove(0);
            }
            rows
        } else {
            let text = seized_io::list_file::decode(&bytes, scheme.list.charset);
            lf::read_text(&scheme.list, &text)
        };
        let imported = lf::read_cells(&scheme.list, &scheme, &cells, &langs);
        let existing = self.assignment_rows();
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let s = self.session().ok_or("no project is open")?;
        let (changes, over, added) = lf::synchronise(
            &s.doc,
            &lf::Target {
                root,
                cpu,
                scheme: &scheme,
                existing: &existing,
            },
            &imported,
            o,
            &lang,
        );
        self.commit_list(changes, "Import assignment list")?;
        Ok((over, added))
    }

    /// Writes the address space assignment of `cpu` to `path` (PLC-033): CSV for `.csv`,
    /// else tab-separated text.
    pub fn export_address_space(&self, cpu: &str, path: &str) -> Result<usize, String> {
        let s = self.session().ok_or("no project is open")?;
        let lines = pl::address_space(&s.doc, &self.completion(), cpu);
        let csv = path.to_lowercase().ends_with(".csv");
        std::fs::write(path, pl::address_space_text(&lines, csv)).map_err(|e| e.to_string())?;
        Ok(lines.len())
    }
}

/// The Assignment list dialog (PLC-029). Returns true when it closes.
pub fn assignment_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut AssignmentDialog,
) -> bool {
    let rows = state.assignment_rows();
    let mut cpus: Vec<String> = rows.iter().map(|r| r.cpu.clone()).collect();
    cpus.dedup();
    ui.horizontal(|ui| {
        ui.label(i.tr("CPU"));
        let shown = d.cpu.clone().map_or_else(
            || i.tr("All").to_string(),
            |c| if c.is_empty() { "-".into() } else { c },
        );
        egui::ComboBox::from_id_salt("assignment_cpu")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.cpu, None, i.tr("All"));
                for c in &cpus {
                    ui.selectable_value(
                        &mut d.cpu,
                        Some(c.clone()),
                        if c.is_empty() { "-" } else { c },
                    );
                }
            });
    });
    let yellow = egui::Color32::from_rgb(0xe0, 0xc0, 0x40);
    egui::ScrollArea::both().max_height(380.0).show(ui, |ui| {
        egui::Grid::new("assignment_list")
            .num_columns(10)
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "",
                    "CPU",
                    "DT",
                    "Connection point",
                    "Direction",
                    "PLC address",
                    "Data type",
                    "Symbolic address",
                    "Symbolic address group",
                    "Function text",
                ] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for r in rows
                    .iter()
                    .filter(|r| d.cpu.as_ref().is_none_or(|c| *c == r.cpu))
                {
                    let Some(k) = key(r) else {
                        continue;
                    };
                    let on = d.selected.contains(&k);
                    let mark = match (r.planned, r.is_free()) {
                        (true, _) => i.tr("planned"),
                        (_, true) => i.tr("free"),
                        _ => "",
                    };
                    if ui
                        .selectable_label(
                            on,
                            if r.marked {
                                format!("{mark} {}", i.tr("(to delete)"))
                            } else {
                                mark.to_string()
                            },
                        )
                        .clicked()
                    {
                        if on {
                            d.selected.retain(|x| *x != k);
                        } else {
                            d.selected.push(k);
                        }
                    }
                    ui.label(&r.cpu);
                    ui.label(&r.dt);
                    ui.label(&r.point);
                    ui.label(i.tr(r.direction.label()));
                    let e = d.edits.entry(k).or_insert_with(|| Edit::of(r));
                    for (v, old, w) in [
                        (&mut e.address, &r.address, 80.0),
                        (&mut e.data_type, &r.data_type, 60.0),
                        (&mut e.symbolic, &r.symbolic, 120.0),
                        (&mut e.group, &r.group, 80.0),
                        (&mut e.function_text, &r.function_text, 160.0),
                    ] {
                        let changed = v != old;
                        let mut t = egui::TextEdit::singleline(v);
                        if changed {
                            // PLC-029: new values yellow, the old one on hover.
                            t = t.text_color(yellow);
                        }
                        let resp = ui.add_sized([w, ui.spacing().interact_size.y], t);
                        if changed {
                            resp.on_hover_text(old.as_str());
                        }
                    }
                    ui.end_row();
                }
            });
    });
    // Drop edits that change nothing, so a repaint does not keep stale ones.
    d.edits.retain(|k, e| {
        rows.iter()
            .find(|r| key(r) == Some(*k))
            .is_some_and(|r| *e != Edit::of(r))
    });
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button(i.tr("Add row")).clicked() {
            d.adding = Some(Edit::default());
        }
        if ui.button(i.tr("Delete row")).clicked() {
            let keys = d.selected.clone();
            d.error = state.delete_assignment_rows(&keys).err();
            d.selected.clear();
        }
        if ui.button(i.tr("Mark for deletion")).clicked() {
            for k in &d.selected {
                if let Some(r) = rows.iter().find(|r| key(r) == Some(*k)) {
                    d.edits.entry(*k).or_insert_with(|| Edit::of(r)).marked = !r.marked;
                }
            }
        }
    });
    if let Some(e) = &mut d.adding {
        ui.horizontal(|ui| {
            ui.label(i.tr("New row"));
            for (v, hint, w) in [
                (&mut e.address, "PLC address", 80.0),
                (&mut e.data_type, "Data type", 60.0),
                (&mut e.symbolic, "Symbolic address", 120.0),
                (&mut e.function_text, "Function text", 160.0),
            ] {
                ui.add_sized(
                    [w, ui.spacing().interact_size.y],
                    egui::TextEdit::singleline(v).hint_text(i.tr(hint)),
                );
            }
        });
    }
    // PLC-020: reassign the selected rows.
    let scheme = state.scheme_of_cpu(d.cpu.as_deref().unwrap_or(""));
    ui.horizontal(|ui| {
        ui.label(i.tr("Addressing"));
        egui::ComboBox::from_id_salt("assignment_type")
            .selected_text(
                scheme
                    .types
                    .get(d.reassign_type)
                    .map_or(String::new(), |t| {
                        format!("{} ({})", i.tr(t.width.label()), t.code)
                    }),
            )
            .show_ui(ui, |ui| {
                for (k, t) in scheme.types.iter().enumerate() {
                    ui.selectable_value(
                        &mut d.reassign_type,
                        k,
                        format!(
                            "{} {} ({})",
                            i.tr(t.io.label()),
                            i.tr(t.width.label()),
                            t.code
                        ),
                    );
                }
            });
        ui.label(i.tr("Start address"));
        ui.add_sized(
            [80.0, ui.spacing().interact_size.y],
            egui::TextEdit::singleline(&mut d.reassign_start),
        );
        if ui.button(i.tr("Address")).clicked() {
            let keys = d.selected.clone();
            match state.reassign_rows(&keys, d.reassign_type, &d.reassign_start) {
                Ok(_) => {
                    d.edits.clear();
                    d.error = None;
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    // PLC-033: the address space of the CPU shown.
    ui.horizontal(|ui| {
        ui.label(i.tr("Export address space assignment"));
        ui.add_sized(
            [220.0, ui.spacing().interact_size.y],
            egui::TextEdit::singleline(&mut d.export_path).hint_text("…/address-space.csv"),
        );
        let one_cpu = d.cpu.clone();
        if ui
            .add_enabled(
                one_cpu.is_some() && !d.export_path.is_empty(),
                egui::Button::new(i.tr("Export")),
            )
            .on_disabled_hover_text(i.tr("Filter the list to one CPU first"))
            .clicked()
        {
            match state.export_address_space(one_cpu.as_deref().unwrap_or(""), &d.export_path) {
                Ok(n) => state.status = format!("{n} {}", i.tr("bytes exported")),
                Err(e) => d.error = Some(e),
            }
        }
    });
    // PLC-030, PLC-031: import into and export from the CPU shown.
    ui.horizontal(|ui| {
        ui.label(i.tr("Assignment list file"));
        ui.add_sized(
            [220.0, ui.spacing().interact_size.y],
            egui::TextEdit::singleline(&mut d.list_path).hint_text("…/list.seq, …/list.xlsx"),
        );
        let ready = d.cpu.is_some() && !d.list_path.is_empty();
        let cpu = d.cpu.clone().unwrap_or_default();
        if ui
            .add_enabled(ready, egui::Button::new(i.tr("Export assignment list")))
            .on_disabled_hover_text(i.tr("Filter the list to one CPU first"))
            .clicked()
        {
            match state.export_assignment_list(&cpu, &d.list_path) {
                Ok(n) => state.status = format!("{n} {}", i.tr("addresses exported")),
                Err(e) => d.error = Some(e),
            }
        }
        if ui
            .add_enabled(ready, egui::Button::new(i.tr("Import assignment list")))
            .on_disabled_hover_text(i.tr("Filter the list to one CPU first"))
            .clicked()
        {
            match state.import_assignment_list(&cpu, &d.list_path, &d.import) {
                Ok((o, a)) => {
                    d.edits.clear();
                    state.status = format!("{o} {}, {a} {}", i.tr("overwritten"), i.tr("added"));
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    ui.horizontal(|ui| {
        use seized_core::plc_list_format::Reference;
        ui.label(i.tr("Reference value"));
        ui.selectable_value(&mut d.import.reference, Reference::Address, i.tr("Address"));
        ui.selectable_value(
            &mut d.import.reference,
            Reference::Symbolic,
            i.tr("Symbolic address"),
        );
        ui.checkbox(
            &mut d.import.all_identifiers,
            i.tr("Import / synchronize all identifiers"),
        );
        ui.checkbox(
            &mut d.import.keep_line_breaks,
            i.tr("Keep line breaks in the project"),
        );
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Language of the list"));
        let dialog = i.tr("Dialog language").to_string();
        let shown = if d.import.language.is_empty() {
            dialog.clone()
        } else {
            d.import.language.clone()
        };
        egui::ComboBox::from_id_salt("assignment_language")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.import.language, String::new(), dialog);
                for lang in state.translation_languages() {
                    ui.selectable_value(&mut d.import.language, lang.clone(), lang);
                }
            })
            .response
            .labelled_by(l.id);
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_assignment(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The address buttons of a PLC point's fields (PLC-027): return its address, or use a free
/// one of its CPU.
pub fn point_address_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, id: ObjectId) {
    let rows = state.assignment_rows();
    let Some(o) = state.session().and_then(|s| s.doc.get(id)) else {
        return;
    };
    let has = !o.text(plc::ADDRESS_KEY).is_empty();
    let cpu = state
        .session()
        .and_then(|s| plc::cpu(&s.doc, o, &state.completion()))
        .unwrap_or_default();
    let mut ask_return = false;
    let mut ask_use = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(has, egui::Button::new(i.tr("Return address")))
            .clicked()
        {
            ask_return = true;
        }
        ui.menu_button(i.tr("Use free address"), |ui| {
            let free: Vec<&Row> = rows
                .iter()
                .filter(|r| r.is_free() && r.cpu == cpu)
                .collect();
            if free.is_empty() {
                ui.weak(i.tr("No free addresses"));
            }
            for r in free {
                if ui.button(format!("{} {}", r.address, r.symbolic)).clicked() {
                    ask_use = key(r);
                    ui.close();
                }
            }
        });
    });
    let result = if ask_return {
        Some(state.return_plc_address(id))
    } else {
        ask_use.map(|k| state.use_plc_address(id, k))
    };
    if let Some(Err(e)) = result {
        state.status = e;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::symbol::VariantName;
    use seized_geom::pt;

    #[test]
    fn edits_reassigning_and_returning_through_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let x = s
            .place_symbol(page, pt(40.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        s.dialog = None;
        let rows = s.assignment_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].address, "I0.0");
        // An edit and a new free row, one OK.
        let mut d = AssignmentDialog::default();
        let mut e = Edit::of(&rows[0]);
        e.symbolic = "Start".into();
        d.edits.insert(x, e);
        d.adding = Some(Edit {
            address: "I3.0".into(),
            data_type: "BOOL".into(),
            ..Edit::default()
        });
        s.apply_assignment(&d).unwrap();
        let rows = s.assignment_rows();
        assert_eq!(rows.len(), 2);
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(x).unwrap().text(plc::SYMBOLIC_ADDRESS_KEY), "Start");
        // Reassign the used row from I8.0.
        s.reassign_rows(&[x], 0, "I8.0").unwrap();
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .get(x)
                .unwrap()
                .text(plc::ADDRESS_KEY),
            "I8.0"
        );
        // Return it, then use the other free address.
        s.return_plc_address(x).unwrap();
        let rows = s.assignment_rows();
        assert!(rows.iter().all(Row::is_free));
        let other = rows
            .iter()
            .find(|r| r.address == "I3.0")
            .and_then(key)
            .unwrap();
        s.use_plc_address(x, other).unwrap();
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .get(x)
                .unwrap()
                .text(plc::ADDRESS_KEY),
            "I3.0"
        );
        assert_eq!(s.assignment_rows().len(), 2, "I3.0 used, I8.0 free");
        // The address space of a card.
        let path = tmp.path().join("space.csv");
        assert_eq!(
            s.export_address_space("", path.to_str().unwrap()).unwrap(),
            0
        );
    }

    #[test]
    fn a_list_exported_and_imported_again() {
        // PLC-031, PLC-030: text and XLSX round trips; an edited symbolic address comes back.
        use seized_core::plc_list_format::{ImportOptions, Reference};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let x = s
            .place_symbol(page, pt(40.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        s.dialog = None;
        for name in ["list.seq", "list.xlsx"] {
            let path = tmp.path().join(name);
            let path = path.to_str().unwrap();
            // The point, and from the second round the free row the first import added.
            assert!(s.export_assignment_list("", path).unwrap() >= 1);
            // The file, edited outside: another symbolic address for I0.0, and a new row.
            if name.ends_with(".seq") {
                std::fs::write(
                    path,
                    "I0.0\tStart\tBOOL\tStart button\nI1.0\tSpare\tBOOL\t\n",
                )
                .unwrap();
            } else {
                let rows = vec![
                    vec![
                        "Address".into(),
                        "Symbolic address".into(),
                        "Data type".into(),
                        "Function text".into(),
                    ],
                    vec![
                        "I0.0".to_string(),
                        "Run".into(),
                        "BOOL".into(),
                        String::new(),
                    ],
                ];
                std::fs::write(
                    path,
                    seized_io::list_file::write_xlsx(&[("Assignment list", rows)]),
                )
                .unwrap();
            }
            let o = ImportOptions {
                reference: Reference::Address,
                ..ImportOptions::default()
            };
            s.import_assignment_list("", path, &o).unwrap();
        }
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(x).unwrap().text(plc::SYMBOLIC_ADDRESS_KEY), "Run");
        assert!(
            s.assignment_rows()
                .iter()
                .any(|r| r.is_free() && r.address == "I1.0")
        );
        // PLC-030: a list in German puts its function texts into German.
        let path = tmp.path().join("de.seq");
        std::fs::write(&path, "I0.0\tRun\tBOOL\tStartknopf\n").unwrap();
        let o = ImportOptions {
            reference: Reference::Address,
            language: "de".into(),
            ..ImportOptions::default()
        };
        s.import_assignment_list("", path.to_str().unwrap(), &o)
            .unwrap();
        let text = s
            .session()
            .unwrap()
            .doc
            .get(x)
            .and_then(|o| o.get(seized_core::function::FUNCTION_TEXT_KEY))
            .and_then(seized_core::value::Value::as_ml)
            .and_then(|m| m.get_exact(&seized_core::value::Lang::new("de")))
            .map(str::to_string);
        assert_eq!(text.as_deref(), Some("Startknopf"));
    }
}

/// Using addresses blockwise (PLC-027): the selected points in graphical order (*To*) and the
/// addresses chosen for them, slot by slot (*From*).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UseAddressesDialog {
    pub to: Vec<ObjectId>,
    /// Row keys chosen, in the order ticked.
    pub picked: Vec<ObjectId>,
    pub error: Option<String>,
}

impl AppState {
    /// The blockwise dialog for the selected PLC points (PLC-027).
    pub fn use_addresses_dialog(&self) -> Result<UseAddressesDialog, String> {
        let s = self.session().ok_or("no project is open")?;
        let mut ids: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        if ids.is_empty() {
            ids = self.plc_nav.selected.clone();
        }
        let mut to: Vec<&seized_core::object::Object> = ids
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .filter(|o| plc::is_point(o))
            .collect();
        if to.is_empty() {
            return Err("Select PLC connection points first".into());
        }
        seized_core::xref::graphic_order(&s.doc, &self.page_structure, &mut to);
        Ok(UseAddressesDialog {
            to: to.iter().map(|o| o.id).collect(),
            picked: Vec::new(),
            error: None,
        })
    }

    /// Gives each point of `to` the address picked for it, pair by pair, one step (PLC-027).
    pub fn use_addresses(&mut self, to: &[ObjectId], picked: &[ObjectId]) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let rows = self.assignment_rows();
        let s = self.session().ok_or("no project is open")?;
        let c = self.completion();
        let mut changes = Vec::new();
        let mut n = 0;
        for (p, k) in to.iter().zip(picked) {
            let (Some(o), Some(r)) = (s.doc.get(*p), rows.iter().find(|r| key(r) == Some(*k)))
            else {
                continue;
            };
            changes.extend(pl::use_address(&s.doc, r, o, &c, &self.lang));
            n += 1;
        }
        self.commit_list(changes, "Use addresses")?;
        Ok(n)
    }
}

/// The blockwise Use addresses dialog (PLC-027). Returns true when it closes.
pub fn use_addresses_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut UseAddressesDialog,
) -> bool {
    let rows = state.assignment_rows();
    let c = state.completion();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    ui.columns(2, |cols| {
        cols[0].strong(i.tr("To"));
        egui::Grid::new("use_addresses_pairs")
            .num_columns(2)
            .striped(true)
            .show(&mut cols[0], |ui| {
                for (k, id) in d.to.iter().enumerate() {
                    let name = doc
                        .get(*id)
                        .map(|o| {
                            format!(
                                "{} {}",
                                seized_core::device_tag::shown(doc, o, &c),
                                seized_core::plc_views::label(doc, o)
                            )
                        })
                        .unwrap_or_default();
                    ui.label(name);
                    let from = d
                        .picked
                        .get(k)
                        .and_then(|p| rows.iter().find(|r| key(r) == Some(*p)))
                        .map(|r| format!("{} {}", r.address, r.symbolic))
                        .unwrap_or_default();
                    ui.label(from);
                    ui.end_row();
                }
            });
        // The Select dialog (PLC-027): free addresses first, then used ones, by CPU.
        cols[1].strong(i.tr("Addresses"));
        egui::ScrollArea::vertical()
            .id_salt("use_addresses_pick")
            .max_height(300.0)
            .show(&mut cols[1], |ui| {
                let mut ordered: Vec<&Row> = rows.iter().collect();
                ordered.sort_by_key(|r| (!r.is_free(), r.cpu.clone()));
                for r in ordered {
                    let Some(k) = key(r) else {
                        continue;
                    };
                    let mut on = d.picked.contains(&k);
                    let text = if r.is_free() {
                        format!("{} {} {} {}", r.cpu, r.address, r.symbolic, r.function_text)
                    } else {
                        format!("{} {} ({} {})", r.cpu, r.address, r.dt, r.point)
                    };
                    if ui.checkbox(&mut on, text).changed() {
                        if on {
                            d.picked.push(k);
                        } else {
                            d.picked.retain(|x| *x != k);
                        }
                    }
                }
            });
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let (to, picked) = (d.to.clone(), d.picked.clone());
            match state.use_addresses(&to, &picked) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod blockwise_tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::symbol::VariantName;
    use seized_geom::pt;

    #[test]
    fn free_addresses_go_to_points_in_graphical_order() {
        // PLC-027 blockwise.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        s.set_setting(
            seized_core::numbering::PLC_ADDRESSES_SETTING,
            seized_core::value::Value::Bool(false),
        )
        .unwrap();
        let right = s
            .place_symbol(page, pt(120.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        let left = s
            .place_symbol(page, pt(40.0, 160.0), "IEC_Symbol", 35, VariantName::A)
            .unwrap();
        s.dialog = None;
        let mut d = AssignmentDialog {
            adding: Some(Edit {
                address: "I7.0".into(),
                ..Edit::default()
            }),
            ..AssignmentDialog::default()
        };
        s.apply_assignment(&d).unwrap();
        d.adding = Some(Edit {
            address: "I7.1".into(),
            ..Edit::default()
        });
        s.apply_assignment(&d).unwrap();
        s.element_selection.ids = [right, left].into_iter().collect();
        let mut u = s.use_addresses_dialog().unwrap();
        assert_eq!(u.to, vec![left, right]);
        let rows = s.assignment_rows();
        u.picked = rows.iter().filter_map(key).collect();
        assert_eq!(s.use_addresses(&u.to, &u.picked).unwrap(), 2);
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(left).unwrap().text(plc::ADDRESS_KEY), "I7.0");
        assert_eq!(doc.get(right).unwrap().text(plc::ADDRESS_KEY), "I7.1");
        assert!(s.assignment_rows().iter().all(|r| !r.is_free()));
    }
}
