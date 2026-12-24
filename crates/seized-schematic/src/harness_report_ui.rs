//! Harness reports in the desktop (T10.13, ADR-0159; spec HDOC-053, HDOC-055, HDOC-057,
//! HDOC-058): the report wizard from the Reports node or an open workspace or workdesk, the
//! report as a table with its info, source and search, the settings dialog (columns with
//! their order and sorting, filter, the type's options), and the export to txt, csv, xml
//! with its style sheet, and xlsx.

use std::path::Path;

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_groups as hg;
use seized_core::harness_nailboard::Source;
use seized_core::harness_options as opt;
use seized_core::harness_project::{self as hpj, DocKind};
use seized_core::harness_report_content as content;
use seized_core::harness_reports::{self as rep, ReportType, RowKind, Shown, Sort};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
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
    /// The electrical configuration reported; empty: not specified.
    pub configuration: String,
}

/// The report window: the open report, its sort and the export file.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportWindow {
    pub report: ObjectId,
    pub file: String,
    pub message: Option<String>,
    /// Text search (HDOC-054): the text, case-sensitive, find all, add to selection.
    pub search: String,
    pub case_sensitive: bool,
    pub find_all: bool,
    pub add_to_selection: bool,
    /// The selected rows, by place in the shown order.
    pub selected: std::collections::BTreeSet<usize>,
    /// The settings being edited (HDOC-056).
    pub settings: Option<ReportSettings>,
    /// The source being removed, asked about first (HDOC-054).
    pub removing: Option<Source>,
    /// Save as template's file (HDOC-055).
    pub template_file: String,
    /// External processing's output file (HDOC-051).
    pub processed_file: String,
    /// Whether the report is out of date, worked out for a revision of the project: it takes
    /// as long as an update.
    outdated: Option<(u64, bool)>,
}

/// The report settings dialog: its page, and the settings as it was opened, which Defaults
/// goes back to.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportSettings {
    page: SettingsPage,
    /// The report's columns, filter and settings, as stored.
    opened: Vec<(&'static str, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsPage {
    Columns,
    Filter,
    Options,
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
            configuration: doc
                .get(d)
                .map(|o| o.text(opt::SELECTED_KEY).to_string())
                .unwrap_or_default(),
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
            configuration: String::new(),
        })
    }

    /// Finish (HDOC-055): the report document with its type, sources and default columns,
    /// or what its template sets. A report covering its variant has no sources.
    pub fn create_report(&mut self, w: &NewReport) -> Result<ObjectId, String> {
        let template = match w.template.trim() {
            "" => None,
            f => Some(rep::template_from_file(
                &std::fs::read_to_string(
                    self.harness_dir(seized_core::harness_prefs::TEMPLATES_DIR_SETTING)
                        .join(f),
                )
                .map_err(|e| e.to_string())?,
            )?),
        };
        let id = self.add_harness_document(w.parent, DocKind::Report, &w.name, false)?;
        let chosen = if template.is_none() && w.report_type.project_wide() {
            Vec::new()
        } else {
            w.chosen.clone()
        };
        let mut columns = w.report_type.default_columns().to_vec();
        // HPRJ-019
        let bom = matches!(
            w.report_type,
            ReportType::BomAggregated | ReportType::BomSingleLine
        );
        if bom && seized_core::harness_bom::in_reports(self.project_doc()?) {
            columns.insert(0, "bom_id");
        }
        let mut changes = vec![
            Change::set(id, rep::TYPE_KEY, Value::Text(w.report_type.key().into())),
            Change::set(
                id,
                rep::SOURCES_KEY,
                Value::Text(rep::sources_text(&chosen)),
            ),
            Change::set(id, rep::COLUMNS_KEY, Value::Text(columns.join(","))),
        ];
        // HDOC-067: the export header as the settings say, unless the template says.
        changes.push(Change::set(
            id,
            rep::HEADER_KEY,
            Value::Bool(self.settings.bool(rep::HEADER_SETTING)),
        ));
        let doc = self.project_doc()?;
        changes.push(opt::select(doc, id, &w.configuration)?);
        if let Some(t) = &template {
            changes.extend(rep::from_template(id, t)?);
        }
        self.commit_harness_report("Create report", id, changes)?;
        if w.open_after {
            self.open_report(id);
        }
        Ok(id)
    }

    /// Commits `changes` of what report `id` asks for, with the update they call for
    /// (ADR-0159), as one step.
    fn commit_harness_report(
        &mut self,
        label: &str,
        id: ObjectId,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        let now = self.env.now();
        let doc = self.project_doc()?;
        let o = doc.get(id).ok_or("No such report")?;
        let changes = content::changed(doc, o, changes, now);
        self.harness_project_commit_system(label, changes)
    }

    /// Update (HDOC-054): report `id` filled again from its sources.
    pub fn update_harness_report(&mut self, id: ObjectId) -> Result<(), String> {
        self.commit_harness_report("Update report", id, Vec::new())
    }

    pub fn open_report(&mut self, id: ObjectId) {
        self.harness_report = Some(ReportWindow {
            report: id,
            file: String::new(),
            message: None,
            search: String::new(),
            case_sensitive: false,
            find_all: true,
            add_to_selection: false,
            selected: Default::default(),
            settings: None,
            removing: None,
            template_file: String::new(),
            processed_file: String::new(),
            outdated: None,
        });
    }

    /// Switches setting `key` of report `id` (HDOC-056).
    pub fn set_report_setting(&mut self, id: ObjectId, key: &str, on: bool) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let c = rep::set_setting(doc.get(id).ok_or("No such report")?, key, on);
        self.commit_harness_report("Report settings", id, vec![c])
    }

    /// The settings dialog of the open report (HDOC-056) on `page`.
    fn open_report_settings(&mut self, page: SettingsPage) -> Result<(), String> {
        let id = self
            .harness_report
            .as_ref()
            .ok_or("No report is open")?
            .report;
        let o = self.project_doc()?.get(id).ok_or("No such report")?;
        let opened = [rep::COLUMNS_KEY, rep::FILTER_KEY, rep::SETTINGS_KEY]
            .map(|k| (k, o.text(k).to_string()))
            .to_vec();
        if let Some(w) = &mut self.harness_report {
            w.settings = Some(ReportSettings { page, opened });
        }
        Ok(())
    }

    /// Defaults (HDOC-056): report `id`'s columns, filter and settings back to `opened`.
    fn restore_report_settings(
        &mut self,
        id: ObjectId,
        opened: Vec<(&'static str, String)>,
    ) -> Result<(), String> {
        let changes = opened
            .into_iter()
            .map(|(k, v)| Change::set(id, k, Value::Text(v)))
            .collect();
        self.commit_harness_report("Report settings", id, changes)
    }

    /// The columns of report `id` changed by `change` (HDOC-053: order, sorting, hiding).
    pub fn change_report_columns(
        &mut self,
        id: ObjectId,
        change: impl FnOnce(&mut Vec<Shown>),
    ) -> Result<(), String> {
        let o = self.project_doc()?.get(id).ok_or("No such report")?;
        let before = rep::shown(o);
        let mut v = before.clone();
        change(&mut v);
        if v == before || v.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Report columns", vec![rep::set_columns(id, &v)])
    }

    /// Add and Remove (HDOC-054): report `id`'s sources become `want`.
    pub fn set_report_sources(&mut self, id: ObjectId, want: &[Source]) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let c = rep::set_sources(doc.get(id).ok_or("No such report")?, want)?;
        self.commit_harness_report("Report source", id, vec![c])
    }

    /// Save as template (HDOC-055): report `id`'s settings to `path`.
    pub fn save_report_template(&self, id: ObjectId, path: &Path) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let t = rep::save_template(doc.get(id).ok_or("No such report")?)?;
        std::fs::write(path, rep::template_to_file(&t)).map_err(|e| e.to_string())
    }

    /// Export (HDOC-058): report `id` to `path` in the format of its extension, in its
    /// translation language when it has one (HDOC-049). It writes the stored rows, and says
    /// when they are out of date.
    pub fn export_report(&mut self, id: ObjectId, path: &Path) -> Result<(), String> {
        let tr = self.harness_translations()?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let o = doc.get(id).ok_or("No such report")?;
        let own = rep::report_type(o)
            .map(|t| {
                self.settings
                    .text(seized_core::harness_project_prefs::style_sheet_setting(t))
            })
            .filter(|p| !p.trim().is_empty())
            .map(|p| self.project_path_vars().expand(p.trim()))
            .transpose()
            .map_err(|e| e.to_string())?;
        seized_io::harness_report::write(doc, o, path, tr.as_deref(), own.as_ref().map(Path::new))?;
        let written = self.i18n.tr("Report written");
        self.status = if content::outdated(doc, o) {
            let old = self.i18n.tr("Out of date");
            format!("{written} ({old}): {}", path.display())
        } else {
            format!("{written}: {}", path.display())
        };
        Ok(())
    }

    /// External report processing (HDOC-051, ADR-0170): report `id`'s processing XML in a
    /// temporary file, handed with `out` and the further arguments to the program the
    /// settings name for the report's type, run without a shell. It runs beside the window:
    /// [`Self::poll_report_processing`] says what became of it.
    pub fn process_report(&mut self, id: ObjectId, out: &Path) -> Result<(), String> {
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
        if let Err(e) = written {
            let _ = std::fs::remove_file(&path);
            return Err(e.to_string());
        }
        let out = out.to_path_buf();
        self.report_processing.push(std::thread::spawn(move || {
            run_processor(&program, &path, out, &extra)
        }));
        Ok(())
    }

    /// Takes over the reports whose programs have ended, or, `wait`, all of them.
    pub fn poll_report_processing(&mut self, wait: bool) {
        let running = std::mem::take(&mut self.report_processing);
        let (done, running): (Vec<_>, Vec<_>) =
            running.into_iter().partition(|t| wait || t.is_finished());
        self.report_processing = running;
        for t in done {
            match t.join() {
                Ok(Ok(out)) => {
                    let written = self.i18n.tr("Report written");
                    self.status = format!("{written}: {}", out.display());
                }
                Ok(Err(e)) => self.report_error(e),
                Err(_) => self.report_error("The report could not be processed".to_string()),
            }
        }
    }
}

/// Runs processor `program` on the XML at `xml` and waits for it: the file it wrote, or what
/// it complained about.
fn run_processor(
    program: &str,
    xml: &Path,
    out: std::path::PathBuf,
    extra: &[String],
) -> Result<std::path::PathBuf, String> {
    let run = std::process::Command::new(program)
        .arg(xml)
        .arg(&out)
        .args(extra)
        .output()
        .map_err(|e| format!("{program}: {e}"));
    // The XML goes whatever became of the program.
    let _ = std::fs::remove_file(xml);
    let output = run?;
    if output.status.success() {
        return Ok(out);
    }
    let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(if err.is_empty() {
        format!("{program} failed ({})", output.status)
    } else {
        format!("{program} failed: {err}")
    })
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
                    crate::harness_nailboard_ui::configuration_choice(
                        ui,
                        &i,
                        doc,
                        w.parent,
                        &mut w.configuration,
                    );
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

/// The report as a table (HDOC-053) with its panels (HDOC-054) and exports.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    state.poll_report_processing(false);
    if !state.report_processing.is_empty() {
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }
    let Some(mut w) = state.harness_report.take() else {
        return;
    };
    let i = state.i18n.clone();
    let fmt = state.display_format();
    // HDOC-049: an unreadable translation file shows untranslated, with its error.
    let tr = match state.harness_translations() {
        Ok(tr) => tr,
        Err(e) => {
            w.message.get_or_insert(e);
            None
        }
    };
    let Ok(doc) = state.project_doc() else { return };
    let Some(o) = doc.get(w.report) else {
        return;
    };
    let header = rep::header(doc, o, tr.as_deref());
    let rows = rep::display_rows(o, tr.as_deref());
    let revision = doc.revision();
    let outdated = match w.outdated {
        Some((of, old)) if of == revision => old,
        _ => content::outdated(doc, o),
    };
    w.outdated = Some((revision, outdated));
    let mut open = true;
    let mut asks: Vec<Ask> = Vec::new();
    let id = w.report;
    egui::Window::new(format!("{} – {}", i.tr("Report"), o.text(hpj::NAME_KEY)))
        .id(egui::Id::unique("harness_report"))
        .open(&mut open)
        .default_width(900.0)
        .show(ctx, |ui| {
            // HLIB-073: the plug-ins that target reports.
            if let Some(item) = crate::plugins::items_menu(ui, &i, &state.plugin_menu("report")) {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.run_extension(&item.action);
                    Ok(())
                }));
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Settings…")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.open_report_settings(SettingsPage::Columns)
                    }));
                }
                let update = ui
                    .button(i.tr("Update"))
                    .on_hover_text(i.tr("Fills the report again from its sources"));
                if update.clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.update_harness_report(id)
                    }));
                }
                if outdated {
                    ui.colored_label(ui.visuals().warn_fg_color, i.tr("Out of date"));
                }
                if let Some(f) = rep::filter(o) {
                    ui.weak(format!("{}: {}", i.tr("Filter"), f.text()));
                }
            });
            egui::ScrollArea::both()
                .max_height(420.0)
                .show(ui, |ui| table(ui, &i, o, &header, &rows, &mut w, &mut asks));
            ui.separator();
            search(ui, &i, &rows, &mut w);
            crate::harness_board_ui::general_info(ui, &i, &fmt, o, false, &mut asks);
            source(ui, doc, o, &i, &fmt, outdated, &mut w, &mut asks);
            files(ui, &i, id, &mut w, &mut asks);
            if !state.report_processing.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(i.tr("The report is being processed"));
                });
            }
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    settings(ctx, o, &i, &rows, tr.as_deref(), &mut w, &mut asks);
    if !open {
        return;
    }
    state.harness_report = Some(w);
    for a in asks {
        let r = a(state);
        if let Some(w) = &mut state.harness_report {
            w.message = r.err();
        }
    }
}

/// A change of a report's columns.
type ColumnChange = Box<dyn FnOnce(&mut Vec<Shown>)>;

/// The table: a click on a header sorts by it, its menu has the rest (HDOC-053). A main row
/// followed by sub rows is green, an empty row before it; the totals are yellow.
fn table(
    ui: &mut egui::Ui,
    i: &I18n,
    o: &Object,
    header: &[String],
    rows: &[rep::Row],
    w: &mut ReportWindow,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    let shown = rep::shown(o);
    let grouped = rows.iter().any(|r| r.kind == RowKind::Sub);
    let mut change = |f: ColumnChange| {
        asks.push(Box::new(move |s: &mut AppState| {
            s.change_report_columns(id, f)
        }));
    };
    // Sorting by a column from the header sorts by it alone.
    let by = |k: usize, sort: Option<Sort>| -> ColumnChange {
        Box::new(move |v| {
            for (n, c) in v.iter_mut().enumerate() {
                c.sort = sort.filter(|_| n == k);
            }
        })
    };
    let mut open_settings = None;
    let mut go = None;
    egui::Grid::new("harness_report_table")
        .striped(!grouped)
        .show(ui, |ui| {
            for (k, h) in header.iter().enumerate() {
                let sort = shown.get(k).and_then(|c| c.sort);
                let mark = match sort {
                    Some(Sort::Ascending) => " ^",
                    Some(Sort::Descending) => " v",
                    None => "",
                };
                let r = ui.button(format!("{h}{mark}"));
                if r.clicked() {
                    change(by(
                        k,
                        Some(match sort {
                            Some(Sort::Ascending) => Sort::Descending,
                            _ => Sort::Ascending,
                        }),
                    ));
                }
                r.context_menu(|ui| {
                    for (label, sort) in [
                        ("Sort ascending", Some(Sort::Ascending)),
                        ("Sort descending", Some(Sort::Descending)),
                        ("Clear sorting", None),
                    ] {
                        if ui.button(i.tr(label)).clicked() {
                            change(by(k, sort));
                        }
                    }
                    ui.separator();
                    for (label, to) in [("Move left", k.wrapping_sub(1)), ("Move right", k + 1)] {
                        let b = egui::Button::new(i.tr(label));
                        if ui.add_enabled(to < header.len(), b).clicked() {
                            change(Box::new(move |v| v.swap(k, to)));
                        }
                    }
                    let b = egui::Button::new(i.tr("Hide column"));
                    if ui.add_enabled(header.len() > 1, b).clicked() {
                        change(Box::new(move |v| {
                            v.remove(k);
                        }));
                    }
                    ui.separator();
                    for (label, page) in [
                        ("Columns…", SettingsPage::Columns),
                        ("Filter…", SettingsPage::Filter),
                    ] {
                        if ui.button(i.tr(label)).clicked() {
                            open_settings = Some(page);
                        }
                    }
                });
            }
            ui.end_row();
            for (k, r) in rows.iter().enumerate() {
                if grouped && k > 0 && r.kind == RowKind::Main {
                    ui.label("");
                    ui.end_row();
                }
                let bg = if w.selected.contains(&k) {
                    Some(ui.visuals().selection.bg_fill)
                } else {
                    match r.kind {
                        RowKind::Main if grouped => Some(egui::Color32::from_rgb(0x4c, 0xb0, 0x50)),
                        RowKind::Main | RowKind::Sub => None,
                        RowKind::Totals => Some(egui::Color32::from_rgb(0xd9, 0xc8, 0x3a)),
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
                    let cell = ui.add(egui::Label::new(t).sense(egui::Sense::click()));
                    if cell.clicked() && !w.selected.remove(&k) {
                        w.selected.insert(k);
                    }
                    // HDOC-041: a row leads to what it reports in its 3D document.
                    let Some(source) = r.object else { continue };
                    cell.context_menu(|ui| {
                        if ui.button(i.tr("Go to source")).clicked() {
                            go = Some(source);
                            ui.close();
                        }
                    });
                }
                ui.end_row();
            }
        });
    if let Some(source) = go {
        asks.push(Box::new(move |s: &mut AppState| {
            s.board_go_to_source(source)
        }));
    }
    if let Some(page) = open_settings {
        asks.push(Box::new(move |s: &mut AppState| {
            s.open_report_settings(page)
        }));
    }
}

/// Text search (HDOC-054).
fn search(ui: &mut egui::Ui, i: &I18n, rows: &[rep::Row], w: &mut ReportWindow) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Search"));
        ui.text_edit_singleline(&mut w.search).labelled_by(l.id);
        ui.checkbox(&mut w.case_sensitive, i.tr("Case-sensitive"));
        ui.checkbox(&mut w.find_all, i.tr("Find all"));
        ui.checkbox(&mut w.add_to_selection, i.tr("Add to selection"));
        if ui.button(i.tr("Find")).clicked() {
            if !w.add_to_selection {
                w.selected.clear();
            }
            w.selected
                .extend(rep::search(rows, &w.search, w.case_sensitive, w.find_all));
        }
    });
}

/// The report source (HDOC-054): the type, the electrical configuration, and the harnesses
/// with their documents, and whether the report's last update still holds.
#[allow(clippy::too_many_arguments)]
fn source(
    ui: &mut egui::Ui,
    doc: &Document,
    o: &Object,
    i: &I18n,
    fmt: &seized_core::value::DisplayFormat,
    outdated: bool,
    w: &mut ReportWindow,
    asks: &mut Vec<Ask>,
) {
    let id = o.id;
    let Some(t) = rep::report_type(o) else { return };
    let have = rep::sources(o);
    let covered = rep::query(doc, o, t).sources;
    let name = |id: ObjectId| {
        doc.get(id)
            .map(|x| x.text(hpj::NAME_KEY).to_string())
            .unwrap_or_default()
    };
    let changed = |d: ObjectId| doc.get(d).and_then(|x| x.get(hpj::MODIFIED_KEY));
    egui::CollapsingHeader::new(i.tr("Report source")).show(ui, |ui| {
        egui::Grid::new("harness_report_info").show(ui, |ui| {
            ui.label(i.tr("Report type"));
            ui.label(i.tr(t.label()));
            ui.end_row();
            ui.label(i.tr("Status"));
            ui.label(i.tr(if outdated {
                "Out of date"
            } else {
                "Up to date"
            }));
            ui.end_row();
            ui.label(i.tr("Last report update"));
            let last = o.get(content::UPDATED_KEY);
            ui.label(last.map(|v| v.display(fmt)).unwrap_or_default());
            ui.end_row();
            let l = ui.label(i.tr("Electrical configuration"));
            let current = o.text(opt::SELECTED_KEY).to_string();
            let mut chosen = current.clone();
            egui::ComboBox::from_id_salt("harness_report_configuration")
                .selected_text(if chosen.is_empty() {
                    i.tr(opt::NOT_SPECIFIED).to_string()
                } else {
                    chosen.clone()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, String::new(), i.tr(opt::NOT_SPECIFIED));
                    for c in o
                        .parent
                        .map(|v| opt::configurations(doc, v))
                        .unwrap_or_default()
                    {
                        let n = c.text(opt::NAME_KEY).to_string();
                        ui.selectable_value(&mut chosen, n.clone(), n);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            if chosen != current {
                asks.push(Box::new(move |s: &mut AppState| {
                    let c = opt::select(s.project_doc()?, id, &chosen)?;
                    s.commit_harness_report("Electrical configuration", id, vec![c])
                }));
            }
        });
        if t.project_wide() {
            ui.label(i.tr("Covers every workspace and workdesk of the variant"));
        }
        egui::Grid::new("harness_report_sources")
            .striped(true)
            .show(ui, |ui| {
                for h in ["Name", "Source", "Last update"] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for src in &covered {
                    ui.label(name(src.harness));
                    ui.label(name(src.document));
                    ui.label(
                        changed(src.document)
                            .map(|v| v.display(fmt))
                            .unwrap_or_default(),
                    );
                    if !t.project_wide() {
                        if w.removing == Some(*src) {
                            ui.label(i.tr("Remove from the report?"));
                            if ui.button(i.tr("Yes")).clicked() {
                                let want: Vec<Source> =
                                    have.iter().copied().filter(|x| x != src).collect();
                                w.removing = None;
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.set_report_sources(id, &want)
                                }));
                            }
                            if ui.button(i.tr("No")).clicked() {
                                w.removing = None;
                            }
                        } else if ui.small_button(i.tr("Remove")).clicked() {
                            w.removing = Some(*src);
                        }
                    }
                    ui.end_row();
                }
            });
        if t.project_wide() {
            return;
        }
        ui.menu_button(i.tr("Add"), |ui| {
            // Workspace and workdesk harnesses go together in a report.
            let offered = rep::offered(doc, o);
            for (k, label) in [
                (DocKind::Workspace, "Workspaces"),
                (DocKind::Workdesk, "Workdesks"),
            ] {
                let of: Vec<Source> = offered
                    .iter()
                    .copied()
                    .filter(|s| doc.get(s.document).and_then(hpj::kind) == Some(k))
                    .collect();
                if of.is_empty() {
                    continue;
                }
                ui.weak(i.tr(label));
                for src in of {
                    let text = format!("{} ({})", name(src.harness), name(src.document));
                    if ui.button(text).clicked() {
                        let mut want = have.clone();
                        want.push(src);
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_report_sources(id, &want)
                        }));
                    }
                }
            }
        });
    });
}

/// Saving as a template (HDOC-055), the export (HDOC-058) and the external processing
/// (HDOC-051).
fn files(ui: &mut egui::Ui, i: &I18n, id: ObjectId, w: &mut ReportWindow, asks: &mut Vec<Ask>) {
    type Run = fn(&mut AppState, ObjectId, &Path) -> Result<(), String>;
    let commands: [(&str, &str, &mut String, &str, Run); 3] = [
        (
            "Save as template",
            "Save",
            &mut w.template_file,
            "The columns, settings and translation, for other reports to start from",
            |s, id, p| s.save_report_template(id, p),
        ),
        (
            "Export to",
            "Export",
            &mut w.file,
            "txt, csv, xml (with its style sheet), xls or xlsx, by the file's extension",
            AppState::export_report,
        ),
        (
            "Process to",
            "Process",
            &mut w.processed_file,
            "Through the program the settings name for this report type (External report processing)",
            |s, id, p| s.process_report(id, p),
        ),
    ];
    egui::Grid::new("harness_report_files").show(ui, |ui| {
        for (label, button, file, hint, run) in commands {
            let l = ui.label(i.tr(label)).on_hover_text(i.tr(hint));
            // In a grid a field is no wider than the space left, which is none here.
            ui.add(egui::TextEdit::singleline(file).min_size(egui::vec2(400.0, 0.0)))
                .labelled_by(l.id);
            if ui.button(i.tr(button)).clicked() {
                let path = file.trim().to_string();
                asks.push(Box::new(move |s: &mut AppState| {
                    run(s, id, Path::new(&path))
                }));
            }
            ui.end_row();
        }
    });
}

/// The settings dialog (HDOC-056): columns, filter and the type's options; each change
/// shows at once, Defaults takes back those made since it was opened.
fn settings(
    ctx: &egui::Context,
    o: &Object,
    i: &I18n,
    rows: &[rep::Row],
    tr: Option<&seized_core::harness_translation::Translations>,
    w: &mut ReportWindow,
    asks: &mut Vec<Ask>,
) {
    let (Some(mut d), Some(t)) = (w.settings.take(), rep::report_type(o)) else {
        return;
    };
    let id = o.id;
    let mut open = true;
    let mut error = None;
    egui::Window::new(i.tr("Report settings"))
        .id(egui::Id::unique("harness_report_settings"))
        .default_size([420.0, 420.0])
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Panel::bottom("harness_report_settings_buttons").show(ui, |ui| {
                if ui
                    .button(i.tr("Defaults"))
                    .on_hover_text(i.tr("Takes back the changes made since this was opened"))
                    .clicked()
                {
                    let opened = d.opened.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.restore_report_settings(id, opened)
                    }));
                }
            });
            ui.horizontal(|ui| {
                for (p, label) in [
                    (SettingsPage::Columns, "Columns"),
                    (SettingsPage::Filter, "Filter"),
                    (SettingsPage::Options, "Options"),
                ] {
                    if p != SettingsPage::Options || !t.settings().is_empty() {
                        ui.selectable_value(&mut d.page, p, i.tr(label));
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match d.page {
                    SettingsPage::Columns => {
                        let mut shown = rep::shown(o);
                        if crate::harness_table_ui::columns_editor(
                            ui,
                            i,
                            "report",
                            t.columns(),
                            &|k| rep::column(t, k),
                            &|c| seized_core::harness_translation::shown(o, tr, c),
                            &mut shown,
                        ) {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.change_report_columns(id, |v| *v = shown)
                            }));
                        }
                    }
                    SettingsPage::Filter => {
                        // A filter names the columns by their captions.
                        let mut cells: Vec<Vec<String>> = vec![
                            rep::columns(o)
                                .iter()
                                .map(|c| c.caption.to_string())
                                .collect(),
                        ];
                        cells.extend(
                            rows.iter()
                                .filter(|r| r.kind != RowKind::Totals)
                                .map(|r| r.cells.clone()),
                        );
                        let columns: Vec<crate::table_filter_ui::Column> =
                            seized_core::table_filter::columns(&cells)
                                .into_iter()
                                // No row passes: nothing says what a column holds.
                                .map(|(c, n)| (c, (cells.len() > 1).then_some(n)))
                                .collect();
                        let mut f = rep::filter(o);
                        if crate::table_filter_ui::builder(
                            ui,
                            i,
                            egui::Id::unique("harness_report_filter"),
                            &columns,
                            &mut f,
                            &mut error,
                        ) {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.harness_project_commit(
                                    "Report filter",
                                    vec![rep::set_filter(id, f.as_ref())],
                                )
                            }));
                        }
                    }
                    SettingsPage::Options => {
                        for (key, label) in t.settings() {
                            let mut v = rep::setting(o, key);
                            if ui.checkbox(&mut v, i.tr(label)).changed() {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.set_report_setting(id, key, v)
                                }));
                            }
                        }
                    }
                });
        });
    if let Some(e) = error {
        w.message = Some(e);
    }
    if open {
        w.settings = Some(d);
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
                configuration: String::new(),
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
        let point = |dt: &str| seized_core::harness_exchange::FileEnd::new(dt, "1");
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
        let rows = rep::rows(doc.get(id).unwrap());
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
        // HDOC-072: the project's own style sheet in its place.
        std::fs::write(tmp.path().join("own.xsl"), "<own/>").unwrap();
        let setting =
            seized_core::harness_project_prefs::style_sheet_setting(rep::ReportType::WireList);
        let own = tmp.path().join("own.xsl").display().to_string();
        s.set_setting(setting, Value::Text(own)).unwrap();
        s.export_report(id, &xml).unwrap();
        let beside = std::fs::read_to_string(tmp.path().join("out/wire_list.xsl")).unwrap();
        assert_eq!(beside, "<own/>");
        let xlsx = tmp.path().join("out/wires.xlsx");
        s.export_report(id, &xlsx).unwrap();
        let cells = seized_io::list_file::read_xlsx(&std::fs::read(&xlsx).unwrap()).unwrap();
        let from_csv: Vec<Vec<String>> = text
            .lines()
            .map(|l| l.split(',').map(String::from).collect())
            .collect();
        assert_eq!(cells, from_csv);
        // HDOC-053: the older workbook, a compound file.
        let xls = tmp.path().join("out/wires.xls");
        s.export_report(id, &xls).unwrap();
        let bytes = std::fs::read(&xls).unwrap();
        assert_eq!(bytes[..4], [0xD0, 0xCF, 0x11, 0xE0]);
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
            s.poll_report_processing(true);
            assert!(s.status.contains("processed.txt"), "{}", s.status);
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
            s.process_report(id, &processed).unwrap();
            s.poll_report_processing(true);
            let err = std::mem::take(&mut s.errors).join("\n");
            assert!(err.contains("broken template"), "{err}");
        }
        // Column order.
        s.change_report_columns(id, |v| v.swap(0, 1)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(rep::header(doc, doc.get(id).unwrap(), None)[1], "Name");
        // T10.74: a connectable object report shows pin rows with its setting, back off with
        // Defaults; its template makes a report with the same columns and no type step.
        let mut w = s.report_wizard_from_open().unwrap();
        w.report_type = ReportType::ConnectableObject;
        w.name = "Objects".into();
        let objects = s.create_report(&w).unwrap();
        assert_eq!(s.harness_report.as_ref().unwrap().report, objects);
        let count = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            rep::rows(doc.get(objects).unwrap()).len()
        };
        let plain = count(&s);
        assert_eq!(plain, 2);
        s.open_report_settings(SettingsPage::Options).unwrap();
        s.set_report_setting(objects, "show_pins", true).unwrap();
        assert!(count(&s) > plain);
        let window = s.harness_report.as_ref().unwrap();
        let opened = window.settings.as_ref().unwrap().opened.clone();
        s.restore_report_settings(objects, opened).unwrap();
        assert_eq!(count(&s), plain);
        s.change_report_columns(objects, |v| v.swap(0, 1)).unwrap();
        let t = tmp.path().join("objects.json");
        s.save_report_template(objects, &t).unwrap();
        let mut w = s.report_wizard_from_open().unwrap();
        w.template = t.display().to_string();
        w.name = "From template".into();
        assert!(!steps(&w).contains(&"Report type"));
        let copy = s.create_report(&w).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            rep::header(doc, doc.get(copy).unwrap(), None),
            rep::header(doc, doc.get(objects).unwrap(), None)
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
        assert_eq!(rep::rows(doc.get(all).unwrap()).len(), 1);
        assert!(s.set_report_sources(all, &have).is_err());
    }

    #[test]
    fn a_report_is_sorted_filtered_and_renamed_in_its_window() {
        // HDOC-053, HDOC-054, HDOC-056: the header sorts, the dialog has the columns and
        // the filter, the info panel the revision.
        use egui_kittest::Harness;
        use egui_kittest::kittest::{NodeT, Queryable};
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::harness_nailboard_ui::tests::project(tmp.path());
        let mut w = s.report_wizard_from_open().unwrap();
        w.report_type = ReportType::WireHarnesses;
        let id = s.create_report(&w).unwrap();
        let mut h = Harness::builder()
            .with_size([1300.0, 900.0])
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| window(s, ui.ctx()),
                s,
            );
        h.run();
        let shown = |h: &Harness<'_, crate::actions::tests::Checked>| {
            rep::shown(h.state().project_doc().unwrap().get(id).unwrap())
        };
        for want in [Sort::Ascending, Sort::Descending] {
            h.get_all_by_label_contains("Name")
                .find(|n| n.accesskit_node().role() == egui::accesskit::Role::Button)
                .unwrap()
                .click();
            h.run();
            assert_eq!(shown(&h)[0].sort, Some(want));
        }
        let rows = |h: &Harness<'_, crate::actions::tests::Checked>| -> Vec<String> {
            let doc = h.state().project_doc().unwrap();
            rep::rows(doc.get(id).unwrap())
                .into_iter()
                .map(|r| r.cells[0].clone())
                .collect()
        };
        assert_eq!(rows(&h), ["WH2", "WH1"]);
        // HDOC-054: a harness renamed in the project leaves the report as it was, and says so.
        assert!(h.query_by_label("Out of date").is_none());
        let doc = h.state().project_doc().unwrap();
        let harness = rep::rows(doc.get(id).unwrap())[1].object.unwrap();
        let rename = Change::set(harness, hpj::NAME_KEY, Value::Text("WH0".into()));
        h.state_mut()
            .harness_project_commit("Rename", vec![rename])
            .unwrap();
        h.run();
        assert_eq!(rows(&h), ["WH2", "WH1"]);
        assert!(h.query_by_label("Out of date").is_some());
        let csv = tmp.path().join("old.csv");
        h.state_mut().export_report(id, &csv).unwrap();
        assert!(h.state().status.contains("Out of date"));
        h.get_by_label("Update").click();
        h.run();
        assert_eq!(rows(&h), ["WH2", "WH0"]);
        assert!(h.query_by_label("Out of date").is_none());
        h.get_by_label("Settings…").click();
        h.run();
        let before = shown(&h).len();
        // Below the fold of the dialog.
        h.get_by_label("ERP number").scroll_to_me();
        h.run();
        h.get_by_label("ERP number").click();
        h.run();
        assert_eq!(shown(&h).len(), before + 1);
        h.get_by_label("Defaults").click();
        h.run();
        assert_eq!(shown(&h).len(), before);
        h.get_by_label("Filter").click();
        h.run();
        h.get_by_label("Add condition").click();
        h.run();
        let f = |h: &Harness<'_, crate::actions::tests::Checked>| {
            rep::filter(h.state().project_doc().unwrap().get(id).unwrap())
        };
        assert_eq!(f(&h).unwrap().text(), "Name IS NOT BLANK");
        h.get_by_label("Clear").click();
        h.run();
        assert_eq!(f(&h), None);
    }
}
