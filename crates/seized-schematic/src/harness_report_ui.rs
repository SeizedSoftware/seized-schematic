//! Harness reports in the desktop (T10.13, ADR-0159; spec HDOC-053, HDOC-055, HDOC-057,
//! HDOC-058): the report wizard from the Reports node or an open workspace or workdesk, the
//! report as a table (main and totals rows coloured, sorting by a header click, column
//! order from the header menu), and the export to txt, csv, xml with its style sheet, and
//! xlsx.

use std::path::Path;

use eframe::egui;
use seized_core::harness_groups as hg;
use seized_core::harness_nailboard::Source;
use seized_core::harness_project::{self as hpj, DocKind};
use seized_core::harness_reports::{self as rep, ReportType, RowKind};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::state::AppState;

/// The report wizard (HDOC-055).
#[derive(Debug, Clone, PartialEq)]
pub struct NewReport {
    pub parent: ObjectId,
    pub name: String,
    pub open_after: bool,
    pub report_type: ReportType,
    pub from_document: Option<ObjectId>,
    pub chosen: Vec<Source>,
    pub step: usize,
    /// A report template file to start from (HDOC-055); empty: the default settings.
    pub template: String,
}

/// The report window: the open report, its sort and the export file.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportWindow {
    pub report: ObjectId,
    /// The column sorted by and whether descending.
    pub sort: Option<(usize, bool)>,
    pub file: String,
    pub message: Option<String>,
    /// Text search (HDOC-054): the text, case-sensitive, find all, add to selection.
    pub search: String,
    pub case_sensitive: bool,
    pub find_all: bool,
    pub add_to_selection: bool,
    /// The selected rows, by place in the shown order.
    pub selected: std::collections::BTreeSet<usize>,
    /// The settings when the window opened, for Defaults (HDOC-056).
    pub opened_settings: Vec<String>,
    /// Save as template's file (HDOC-055).
    pub template_file: String,
    /// External processing's output file (HDOC-051).
    pub processed_file: String,
}

/// The wizard's steps (HDOC-055): no type with a template, no harnesses for the reports
/// covering their variant, the electrical configuration only from the project node.
pub fn steps(w: &NewReport) -> Vec<&'static str> {
    let mut v = vec!["Name", "Base"];
    if w.template.trim().is_empty() {
        v.push("Report type");
    }
    if !w.report_type.project_wide() || !w.template.trim().is_empty() {
        v.push("Harnesses");
    }
    if w.from_document.is_none() {
        v.push("Electrical configuration");
    }
    v
}

fn all_sources(doc: &seized_core::object::Document, docs: &[ObjectId]) -> Vec<Source> {
    docs.iter()
        .flat_map(|d| {
            hg::harnesses(doc, *d).into_iter().map(move |h| Source {
                document: *d,
                harness: h.id,
            })
        })
        .collect()
}

impl AppState {
    /// The wizard from the open workspace or workdesk: its harnesses preselected.
    pub fn report_wizard_from_open(&self) -> Result<NewReport, String> {
        let d = self.required_harness_document()?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let parent = doc.get(d).and_then(|o| o.parent).ok_or("No variant")?;
        Ok(NewReport {
            parent,
            name: hpj::next_name(doc, parent, DocKind::Report),
            open_after: true,
            report_type: ReportType::WireList,
            from_document: Some(d),
            chosen: all_sources(doc, &[d]),
            step: 0,
            template: String::new(),
        })
    }

    /// The wizard from a variant's Reports node.
    pub fn report_wizard_in(&self, parent: ObjectId) -> Result<NewReport, String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        Ok(NewReport {
            parent,
            name: hpj::next_name(doc, parent, DocKind::Report),
            open_after: true,
            report_type: ReportType::WireList,
            from_document: None,
            chosen: Vec::new(),
            step: 0,
            template: String::new(),
        })
    }

    /// Finish (HDOC-055): the report document with its type, sources and default columns,
    /// or what its template sets. A report covering its variant has no sources.
    pub fn create_report(&mut self, w: &NewReport) -> Result<ObjectId, String> {
        let template = match w.template.trim() {
            "" => None,
            f => Some(rep::template_from_file(
                &std::fs::read_to_string(f).map_err(|e| e.to_string())?,
            )?),
        };
        let id = self.add_harness_document(w.parent, DocKind::Report, &w.name, false)?;
        let chosen = if template.is_none() && w.report_type.project_wide() {
            Vec::new()
        } else {
            w.chosen.clone()
        };
        let mut changes = vec![
            seized_core::command::Change::set(
                id,
                rep::TYPE_KEY,
                Value::Text(w.report_type.key().into()),
            ),
            seized_core::command::Change::set(
                id,
                rep::SOURCES_KEY,
                Value::Text(rep::sources_text(&chosen)),
            ),
            seized_core::command::Change::set(
                id,
                rep::COLUMNS_KEY,
                Value::Text(w.report_type.default_columns().join(",")),
            ),
        ];
        // HDOC-067: the export header as the settings say, unless the template says.
        changes.push(seized_core::command::Change::set(
            id,
            rep::HEADER_KEY,
            Value::Bool(self.settings.bool(rep::HEADER_SETTING)),
        ));
        if let Some(t) = &template {
            changes.extend(rep::from_template(id, t)?);
        }
        self.harness_project_commit("Create report", changes)?;
        if w.open_after {
            self.open_report(id);
        }
        Ok(id)
    }

    pub fn open_report(&mut self, id: ObjectId) {
        let opened_settings = self
            .session()
            .and_then(|s| s.doc.get(id))
            .map(rep::settings)
            .unwrap_or_default();
        self.harness_report = Some(ReportWindow {
            report: id,
            sort: None,
            file: String::new(),
            message: None,
            search: String::new(),
            case_sensitive: false,
            find_all: true,
            add_to_selection: false,
            selected: Default::default(),
            opened_settings,
            template_file: String::new(),
            processed_file: String::new(),
        });
    }

    /// Switches setting `key` of report `id` (HDOC-056).
    pub fn set_report_setting(&mut self, id: ObjectId, key: &str, on: bool) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let c = rep::set_setting(doc.get(id).ok_or("No such report")?, key, on);
        self.harness_project_commit("Report settings", vec![c])
    }

    /// Defaults (HDOC-056): report `id`'s settings back to `keys`.
    pub fn restore_report_settings(&mut self, id: ObjectId, keys: &[String]) -> Result<(), String> {
        let c =
            seized_core::command::Change::set(id, rep::SETTINGS_KEY, Value::Text(keys.join(",")));
        self.harness_project_commit("Report settings", vec![c])
    }

    /// Add and Remove (HDOC-054): report `id`'s sources become `want`.
    pub fn set_report_sources(&mut self, id: ObjectId, want: &[Source]) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let c = rep::set_sources(doc.get(id).ok_or("No such report")?, want)?;
        self.harness_project_commit("Report source", vec![c])
    }

    /// Save as template (HDOC-055): report `id`'s settings to `path`.
    pub fn save_report_template(&self, id: ObjectId, path: &Path) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let t = rep::save_template(doc.get(id).ok_or("No such report")?)?;
        std::fs::write(path, rep::template_to_file(&t)).map_err(|e| e.to_string())
    }

    /// Moves column `k` of report `id` one place by `delta` (HDOC-053: column order).
    pub fn move_report_column(
        &mut self,
        id: ObjectId,
        k: usize,
        delta: isize,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc.get(id).ok_or("No such report")?;
        let mut keys: Vec<&str> = rep::columns(o).iter().map(|c| c.key).collect();
        let to = k as isize + delta;
        if to < 0 || to as usize >= keys.len() {
            return Ok(());
        }
        keys.swap(k, to as usize);
        let c =
            seized_core::command::Change::set(id, rep::COLUMNS_KEY, Value::Text(keys.join(",")));
        self.harness_project_commit("Column order", vec![c])
    }

    /// Export (HDOC-058): report `id` to `path` in the format of its extension, in its
    /// translation language when it has one (HDOC-049).
    pub fn export_report(&mut self, id: ObjectId, path: &Path) -> Result<(), String> {
        let tr = self.harness_translations()?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc.get(id).ok_or("No such report")?;
        seized_io::harness_report::write(doc, o, path, tr.as_deref())
    }

    /// External report processing (HDOC-051, ADR-0170): report `id`'s processing XML in a
    /// temporary file, handed with `out` and the further arguments to the program the
    /// settings name for the report's type, run without a shell and waited for.
    pub fn process_report(&self, id: ObjectId, out: &Path) -> Result<(), String> {
        use seized_core::harness_report_keywords as kw;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc.get(id).ok_or("No such report")?;
        let t = rep::report_type(o).ok_or("The document is no report")?;
        let p = kw::processor_settings(t);
        let program = self.settings.text(p.program);
        if program.trim().is_empty() {
            return Err(format!(
                "No program processes {} reports: set one in the settings, Harness projects, External report processing",
                t.label()
            ));
        }
        let program = self
            .project_path_vars()
            .expand(program.trim())
            .map_err(|e| e.to_string())?;
        let extra = kw::split_arguments(&self.settings.text(p.arguments))?;
        let fmt = seized_core::datetime::DateTimeFormat::os();
        let now = self.env.now();
        let xml = kw::processing_xml(doc, o, &fmt.date(now), &fmt.time(now))?;
        let (file, path) = temporary_xml()?;
        let written = {
            use std::io::Write as _;
            let mut file = file;
            file.write_all(xml.as_bytes())
        };
        let run = written.map_err(|e| e.to_string()).and_then(|()| {
            std::process::Command::new(&program)
                .arg(&path)
                .arg(out)
                .args(&extra)
                .output()
                .map_err(|e| format!("{program}: {e}"))
        });
        // The XML goes whatever became of the program.
        let _ = std::fs::remove_file(&path);
        let output = run?;
        if output.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("{program} failed ({})", output.status)
        } else {
            format!("{program} failed: {err}")
        })
    }
}

/// A new temporary file for a processing XML, created so no other file is overwritten.
fn temporary_xml() -> Result<(std::fs::File, std::path::PathBuf), String> {
    let dir = std::env::temp_dir();
    for n in 0..1000 {
        let path = dir.join(format!("seized-report-{}-{n}.xml", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(f) => return Ok((f, path)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Err(format!("{}: no free file name", dir.display()))
}

/// The wizard (HDOC-055).
pub fn wizard(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_new_report.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut finish = false;
    let st = steps(&w);
    let step = st[w.step.min(st.len() - 1)];
    egui::Window::new(i.tr("Create report"))
        .id(egui::Id::unique("harness_report_wizard"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            let Some(s) = state.session() else { return };
            let doc = &s.doc;
            match step {
                "Name" => {
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Name"));
                        ui.text_edit_singleline(&mut w.name);
                    });
                    ui.checkbox(&mut w.open_after, i.tr("Open after creation"));
                }
                "Base" => {
                    if ui
                        .radio(w.template.is_empty(), i.tr("Default settings"))
                        .clicked()
                    {
                        w.template.clear();
                    }
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Report template"));
                        ui.text_edit_singleline(&mut w.template);
                    });
                }
                "Report type" => {
                    for t in ReportType::ALL {
                        ui.radio_value(&mut w.report_type, t, i.tr(t.label()));
                    }
                }
                "Harnesses" => {
                    let docs: Vec<ObjectId> = match w.from_document {
                        Some(d) => vec![d],
                        None => doc
                            .of_class(hpj::DOCUMENT_CLASS)
                            .filter(|d| hpj::kind(d).is_some_and(DocKind::is_3d))
                            .map(|d| d.id)
                            .collect(),
                    };
                    for src in all_sources(doc, &docs) {
                        let name = |id: ObjectId| {
                            doc.get(id)
                                .map(|o| o.text(hpj::NAME_KEY).to_string())
                                .unwrap_or_default()
                        };
                        let mut on = w.chosen.contains(&src);
                        if ui
                            .checkbox(
                                &mut on,
                                format!("{} ({})", name(src.harness), name(src.document)),
                            )
                            .changed()
                        {
                            if on {
                                w.chosen.push(src);
                            } else {
                                w.chosen.retain(|x| *x != src);
                            }
                        }
                    }
                }
                _ => {
                    ui.label(i.tr("Electrical configuration"));
                    let _ = ui.radio(true, i.tr("Not specified"));
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(w.step > 0, egui::Button::new(i.tr("Back")))
                    .clicked()
                {
                    w.step -= 1;
                }
                if w.step + 1 < st.len() {
                    if ui.button(i.tr("Next")).clicked() {
                        w.step += 1;
                    }
                } else if ui.button(i.tr("Finish")).clicked() {
                    finish = true;
                }
            });
        });
    if finish {
        match state.create_report(&w) {
            Ok(_) => return,
            Err(e) => state.report_error(e),
        }
    }
    if open {
        state.harness_new_report = Some(w);
    }
}

/// The report as a table (HDOC-053) with its export.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_report.take() else {
        return;
    };
    let i = state.i18n.clone();
    // HDOC-049: an unreadable translation file shows untranslated, with its error.
    let tr = match state.harness_translations() {
        Ok(tr) => tr,
        Err(e) => {
            w.message.get_or_insert(e);
            None
        }
    };
    let Some(s) = state.session() else { return };
    let doc = &s.doc;
    let Some(o) = doc.get(w.report) else {
        return;
    };
    let header = rep::header(o, tr.as_deref());
    let mut rows = rep::display_rows(doc, o, tr.as_deref());
    // Sorting keeps the totals row last.
    if let Some((k, desc)) = w.sort {
        let total = rows
            .iter()
            .position(|r| r.kind == RowKind::Totals)
            .map(|p| rows.remove(p));
        rows.sort_by(|a, b| {
            let (x, y) = (&a.cells[k], &b.cells[k]);
            let c = match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(p), Ok(q)) => p.total_cmp(&q),
                _ => x.cmp(y),
            };
            if desc { c.reverse() } else { c }
        });
        rows.extend(total);
    }
    let title = o.text(hpj::NAME_KEY).to_string();
    // HDOC-053: main rows followed by sub-entity rows are coloured.
    let grouped = rows.iter().any(|r| r.kind == RowKind::Sub);
    let rtype = rep::report_type(o);
    let on: Vec<String> = rep::settings(o);
    let have = rep::sources(o);
    let offered = rep::offered(doc, o);
    let name_of = |id: ObjectId| {
        doc.get(id)
            .map(|x| x.text(hpj::NAME_KEY).to_string())
            .unwrap_or_default()
    };
    let source_label =
        |src: &Source| format!("{} ({})", name_of(src.harness), name_of(src.document));
    let mut open = true;
    let mut ask: Option<crate::harness_library_ui::Ask> = None;
    let id = w.report;
    egui::Window::new(format!("{} – {title}", i.tr("Report")))
        .id(egui::Id::unique("harness_report"))
        .open(&mut open)
        .default_width(900.0)
        .show(ctx, |ui| {
            // HLIB-073: the plug-ins that target reports.
            if let Some(item) = crate::plugins::items_menu(ui, &i, &state.plugin_menu("report")) {
                ask = Some(Box::new(move |s: &mut AppState| {
                    s.run_extension(&item.action);
                    Ok(())
                }));
            }
            egui::ScrollArea::both().max_height(420.0).show(ui, |ui| {
                egui::Grid::new("harness_report_table")
                    .striped(true)
                    .show(ui, |ui| {
                        for (k, h) in header.iter().enumerate() {
                            let mark = match w.sort {
                                Some((c, false)) if c == k => " ^",
                                Some((c, true)) if c == k => " v",
                                _ => "",
                            };
                            let r = ui.button(format!("{h}{mark}"));
                            if r.clicked() {
                                w.sort = match w.sort {
                                    Some((c, false)) if c == k => Some((k, true)),
                                    _ => Some((k, false)),
                                };
                            }
                            // The header menu: column order.
                            r.context_menu(|ui| {
                                if ui.button(i.tr("Move left")).clicked() {
                                    ask = Some(Box::new(move |s: &mut AppState| {
                                        s.move_report_column(id, k, -1)
                                    }));
                                    ui.close();
                                }
                                if ui.button(i.tr("Move right")).clicked() {
                                    ask = Some(Box::new(move |s: &mut AppState| {
                                        s.move_report_column(id, k, 1)
                                    }));
                                    ui.close();
                                }
                            });
                        }
                        ui.end_row();
                        for (k, r) in rows.iter().enumerate() {
                            let bg = if w.selected.contains(&k) {
                                Some(ui.visuals().selection.bg_fill)
                            } else {
                                match r.kind {
                                    RowKind::Main if grouped => {
                                        Some(egui::Color32::from_rgb(0x4c, 0xb0, 0x50))
                                    }
                                    RowKind::Main | RowKind::Sub => None,
                                    RowKind::Totals => {
                                        Some(egui::Color32::from_rgb(0xd9, 0xc8, 0x3a))
                                    }
                                }
                            };
                            for c in &r.cells {
                                let mut t = egui::RichText::new(c);
                                if let Some(col) = bg {
                                    t = t.background_color(col.gamma_multiply(0.35));
                                    if r.kind != RowKind::Sub {
                                        t = t.strong();
                                    }
                                }
                                if ui
                                    .add(egui::Label::new(t).sense(egui::Sense::click()))
                                    .clicked()
                                    && !w.selected.remove(&k)
                                {
                                    w.selected.insert(k);
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
            ui.separator();
            // HDOC-054: text search.
            ui.horizontal(|ui| {
                ui.label(i.tr("Search"));
                ui.text_edit_singleline(&mut w.search);
                ui.checkbox(&mut w.case_sensitive, i.tr("Case-sensitive"));
                ui.checkbox(&mut w.find_all, i.tr("Find all"));
                ui.checkbox(&mut w.add_to_selection, i.tr("Add to selection"));
                if ui.button(i.tr("Find")).clicked() {
                    if !w.add_to_selection {
                        w.selected.clear();
                    }
                    w.selected
                        .extend(rep::search(&rows, &w.search, w.case_sensitive, w.find_all));
                }
            });
            // HDOC-056: the type's settings, Defaults back to how they were on opening.
            if let Some(t) = rtype
                && !t.settings().is_empty()
            {
                ui.horizontal_wrapped(|ui| {
                    for (key, label) in t.settings() {
                        let mut v = on.iter().any(|k| k == key);
                        if ui.checkbox(&mut v, i.tr(label)).changed() {
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.set_report_setting(id, key, v)
                            }));
                        }
                    }
                    if ui.button(i.tr("Defaults")).clicked() {
                        let keys = w.opened_settings.clone();
                        ask = Some(Box::new(move |s: &mut AppState| {
                            s.restore_report_settings(id, &keys)
                        }));
                    }
                });
            }
            // HDOC-054: the report source.
            ui.collapsing(i.tr("Report source"), |ui| {
                if let Some(t) = rtype {
                    ui.label(format!("{}: {}", i.tr("Report type"), i.tr(t.label())));
                }
                ui.label(format!("{}: {}", i.tr("Status"), i.tr("Up to date")));
                if rtype.is_some_and(ReportType::project_wide) {
                    ui.label(i.tr("Covers every workspace and workdesk of the variant"));
                    return;
                }
                for src in &have {
                    ui.horizontal(|ui| {
                        ui.label(source_label(src));
                        if ui.small_button(i.tr("Remove")).clicked() {
                            let want: Vec<Source> =
                                have.iter().copied().filter(|x| x != src).collect();
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.set_report_sources(id, &want)
                            }));
                        }
                    });
                }
                ui.menu_button(i.tr("Add"), |ui| {
                    for src in &offered {
                        if ui.button(source_label(src)).clicked() {
                            let mut want = have.clone();
                            want.push(*src);
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.set_report_sources(id, &want)
                            }));
                            ui.close();
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Save as template"));
                ui.text_edit_singleline(&mut w.template_file);
                if ui.button(i.tr("Save")).clicked() {
                    let path = w.template_file.trim().to_string();
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.save_report_template(id, Path::new(&path))
                    }));
                }
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Export to"));
                ui.text_edit_singleline(&mut w.file);
                if ui.button(i.tr("Export")).clicked() {
                    let path = w.file.trim().to_string();
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.export_report(id, Path::new(&path))
                    }));
                }
            })
            .response
            .on_hover_text(
                i.tr("txt, csv, xml (with its style sheet) or xlsx, by the file's extension"),
            );
            ui.horizontal(|ui| {
                ui.label(i.tr("Process to"));
                ui.text_edit_singleline(&mut w.processed_file);
                if ui.button(i.tr("Process")).clicked() {
                    let path = w.processed_file.trim().to_string();
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.process_report(id, Path::new(&path))
                    }));
                }
            })
            .response
            .on_hover_text(i.tr(
                "Through the program the settings name for this report type (External report processing)",
            ));
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if !open {
        return;
    }
    state.harness_report = Some(w);
    if let Some(a) = ask {
        let r = a(state);
        if let Some(w) = &mut state.harness_report {
            w.message = r.err();
        }
    }
}

/// Registers the report actions.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    r.register(
        ActionDef::new(
            "harness.report_create",
            "Create report",
            "Create a report over the harnesses of the open workspace or workdesk",
        ),
        |s: &mut AppState, _| {
            let w = s.report_wizard_from_open().map_err(ActionError::Failed)?;
            s.harness_new_report = Some(w);
            Ok(())
        },
    );
    const NEW: &[Param] = &[
        Param::required("Name", "The report's name"),
        Param::optional("Type", "The report type", "wire_list"),
        Param::optional("Template", "A report template file to start from", ""),
    ];
    r.register(
        ActionDef::new(
            "harness.report_new",
            "New report",
            "Create a report over every harness of the first variant, without a dialog",
        )
        .params(NEW),
        |s: &mut AppState, ctx| {
            let t = ReportType::of(ctx.get("Type").unwrap_or("wire_list"))
                .ok_or_else(|| ActionError::Failed("Unknown report type".into()))?;
            let doc = &s
                .session()
                .ok_or_else(|| ActionError::Failed("No project is open".into()))?
                .doc;
            let parent = hpj::variants(doc)
                .first()
                .map(|v| v.id)
                .ok_or_else(|| ActionError::Failed("Open a harness project first".into()))?;
            let docs: Vec<ObjectId> = doc
                .of_class(hpj::DOCUMENT_CLASS)
                .filter(|d| hpj::kind(d).is_some_and(DocKind::is_3d))
                .map(|d| d.id)
                .collect();
            let w = NewReport {
                parent,
                name: ctx.get("Name").unwrap_or("").to_string(),
                open_after: false,
                report_type: t,
                from_document: None,
                chosen: all_sources(doc, &docs),
                step: 0,
                template: ctx.get("Template").unwrap_or("").to_string(),
            };
            s.create_report(&w).map(drop).map_err(ActionError::Failed)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator::At;

    #[test]
    fn a_wire_list_from_the_open_workspace_and_its_exports() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("h.json");
        let point = |dt: &str| seized_core::harness_exchange::FileEnd {
            dt: dt.into(),
            point: "1".into(),
        };
        let f = seized_core::harness_exchange::File {
            functions: ["-X1", "-X2"]
                .iter()
                .map(|dt| seized_core::harness_exchange::FileFunction {
                    dt: (*dt).into(),
                    wire_harness_name: "H1".into(),
                    points: vec!["1".into()],
                    ..Default::default()
                })
                .collect(),
            connections: vec![seized_core::harness_exchange::FileConnection {
                source: point("-X1"),
                target: point("-X2"),
                wire_harness_name: "H1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&file, f.write()).unwrap();
        s.new_harness_project_from_schematic(&tmp.path().join("w"), "Car", &file)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.place_from_hub("-X1", At::Free([0.0; 3])).unwrap();
        s.place_from_hub("-X2", At::Free([300.0, 0.0, 0.0]))
            .unwrap();
        let w = s.report_wizard_from_open().unwrap();
        assert!(!steps(&w).contains(&"Electrical configuration"));
        assert_eq!(w.chosen.len(), 1);
        // HDOC-067: off in the settings, a new report exports no header row.
        s.settings
            .set(rep::HEADER_SETTING, Value::Bool(false))
            .unwrap();
        let bare = s.create_report(&NewReport {
            name: "Bare".into(),
            ..w.clone()
        });
        let doc = &s.session().unwrap().doc;
        let bare = doc.get(bare.unwrap()).unwrap();
        assert!(!rep::to_csv(doc, bare, None).starts_with("Name"));
        s.settings
            .set(rep::HEADER_SETTING, Value::Bool(true))
            .unwrap();
        let id = s.create_report(&w).unwrap();
        let doc = &s.session().unwrap().doc;
        let rows = rep::rows(doc, doc.get(id).unwrap());
        // One wire, then the totals.
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cells[3], "-X1");
        // Exports: csv as the core writes it, xml with its style sheet beside, xlsx with
        // the same cells as the csv.
        let csv = tmp.path().join("out/wires.csv");
        std::fs::create_dir_all(csv.parent().unwrap()).unwrap();
        s.export_report(id, &csv).unwrap();
        let text = std::fs::read_to_string(&csv).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(text, rep::to_csv(doc, doc.get(id).unwrap(), None));
        let xml = tmp.path().join("out/wires.xml");
        s.export_report(id, &xml).unwrap();
        assert!(tmp.path().join("out/wire_list.xsl").is_file());
        let xlsx = tmp.path().join("out/wires.xlsx");
        s.export_report(id, &xlsx).unwrap();
        let cells = seized_io::list_file::read_xlsx(&std::fs::read(&xlsx).unwrap()).unwrap();
        let from_csv: Vec<Vec<String>> = text
            .lines()
            .map(|l| l.split(',').map(String::from).collect())
            .collect();
        assert_eq!(cells, from_csv);
        assert!(
            s.export_report(id, &tmp.path().join("out/wires.doc"))
                .is_err()
        );
        // HDOC-051 (ADR-0170): external processing runs the type's program with the XML, the
        // output and the further arguments, and removes the XML afterwards.
        #[cfg(unix)]
        {
            use seized_core::harness_report_keywords as kw;
            use std::os::unix::fs::PermissionsExt as _;
            let processed = tmp.path().join("out/processed.txt");
            assert!(s.process_report(id, &processed).is_err(), "no program set");
            let script = tmp.path().join("processor.sh");
            std::fs::write(
                &script,
                "#!/bin/sh\ncp \"$1\" \"$2\"\necho \"$3\" >> \"$2\"\n",
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let p = kw::processor_settings(rep::ReportType::WireList);
            s.settings
                .set(p.program, Value::Text(script.display().to_string()))
                .unwrap();
            s.settings
                .set(p.arguments, Value::Text("\"a b\"".into()))
                .unwrap();
            s.process_report(id, &processed).unwrap();
            let text = std::fs::read_to_string(&processed).unwrap();
            assert!(text.contains("<report type=\"wire_list\""), "{text}");
            assert!(text.contains("<from_object>-X1</from_object>"));
            assert!(text.ends_with("a b\n"));
            let left = std::fs::read_dir(std::env::temp_dir())
                .unwrap()
                .filter_map(Result::ok)
                .any(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with(&format!("seized-report-{}-", std::process::id()))
                });
            assert!(!left, "the temporary XML is removed");
            std::fs::write(&script, "#!/bin/sh\necho broken template >&2\nexit 3\n").unwrap();
            let err = s.process_report(id, &processed).unwrap_err();
            assert!(err.contains("broken template"), "{err}");
        }
        // Column order.
        s.move_report_column(id, 0, 1).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(rep::header(doc.get(id).unwrap(), None)[1], "Name");
        // T10.74: a connectable object report shows pin rows with its setting, back off with
        // Defaults; its template makes a report with the same columns and no type step.
        let mut w = s.report_wizard_from_open().unwrap();
        w.report_type = ReportType::ConnectableObject;
        w.name = "Objects".into();
        let objects = s.create_report(&w).unwrap();
        assert_eq!(s.harness_report.as_ref().unwrap().report, objects);
        let count = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            rep::rows(doc, doc.get(objects).unwrap()).len()
        };
        let plain = count(&s);
        assert_eq!(plain, 2);
        s.set_report_setting(objects, "show_pins", true).unwrap();
        assert!(count(&s) > plain);
        let opened = s.harness_report.as_ref().unwrap().opened_settings.clone();
        s.restore_report_settings(objects, &opened).unwrap();
        assert_eq!(count(&s), plain);
        s.move_report_column(objects, 0, 1).unwrap();
        let t = tmp.path().join("objects.json");
        s.save_report_template(objects, &t).unwrap();
        let mut w = s.report_wizard_from_open().unwrap();
        w.template = t.display().to_string();
        w.name = "From template".into();
        assert!(!steps(&w).contains(&"Report type"));
        let copy = s.create_report(&w).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            rep::header(doc.get(copy).unwrap(), None),
            rep::header(doc.get(objects).unwrap(), None)
        );
        // Sources: removed and added again; refused for a report covering its variant.
        let have = rep::sources(doc.get(copy).unwrap());
        s.set_report_sources(copy, &[]).unwrap();
        s.set_report_sources(copy, &have).unwrap();
        let mut w = s.report_wizard_from_open().unwrap();
        w.report_type = ReportType::WireHarnesses;
        w.name = "Harnesses".into();
        assert!(!steps(&w).contains(&"Harnesses"));
        let all = s.create_report(&w).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(rep::sources(doc.get(all).unwrap()).is_empty());
        assert_eq!(rep::rows(doc, doc.get(all).unwrap()).len(), 1);
        assert!(s.set_report_sources(all, &have).is_err());
    }
}
