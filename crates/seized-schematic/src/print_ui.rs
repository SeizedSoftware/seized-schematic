//! Printing (T2.25; spec PAGE-053..056, PAGE-010, PAGE-051; ADR-0016): the print dialog with
//! its preview, print settings, and documents linked from pages.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::page::{PageRef, PageType};
use seized_core::text::Link;
use seized_core::value::Value;
use seized_io::output::{ColorMode, Colors, Sheet};
use seized_io::pdf::{self, Margins, OutputSize, Position};

use crate::i18n::I18n;
use crate::output_ui::OutputResources;
use crate::spool::{SheetPaper, SystemDialog};
use crate::state::AppState;

/// Which pages print (PAGE-054).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The page in the editor.
    Current,
    /// The pages selected in the navigator (the filtered ones when the project is).
    Marked,
    /// Every page, whatever the filter.
    Project,
    /// Pages changed since they were last printed.
    Changed,
}

/// What prints (PAGE-056).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Pages,
    Attached,
    Both,
}

/// A document linked from the pages (PAGE-056).
#[derive(Debug, Clone, PartialEq)]
pub struct Attached {
    pub file: PathBuf,
    /// The pages linking to it and the parts it was entered at, comma-separated.
    pub pages: String,
    pub print: bool,
}

/// The print settings (PAGE-055), kept in the user settings.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintSettings {
    pub paper: (f64, f64),
    pub exact: bool,
    pub keep_aspect: bool,
    pub page_scale: bool,
    pub factor: (f64, f64),
    pub position: Position,
    pub margins: Margins,
    pub black_white: bool,
    pub invert_white: bool,
}

const POSITIONS: [(Position, &str, &str); 5] = [
    (Position::Center, "center", "Centred"),
    (Position::TopLeft, "top_left", "Top left"),
    (Position::TopRight, "top_right", "Top right"),
    (Position::BottomLeft, "bottom_left", "Bottom left"),
    (Position::BottomRight, "bottom_right", "Bottom right"),
];

impl PrintSettings {
    fn load(s: &seized_core::settings::Settings) -> Self {
        let position = s.text("user.print.position");
        PrintSettings {
            paper: (
                s.dec("user.print.paper_width"),
                s.dec("user.print.paper_height"),
            ),
            exact: s.text("user.print.size") == "exact",
            keep_aspect: s.bool("user.print.keep_aspect"),
            page_scale: s.bool("user.print.page_scale"),
            factor: (s.dec("user.print.factor_x"), s.dec("user.print.factor_y")),
            position: POSITIONS
                .iter()
                .find(|(_, k, _)| *k == position)
                .map_or(Position::Center, |(p, _, _)| *p),
            margins: Margins {
                left: s.dec("user.print.margin_left"),
                right: s.dec("user.print.margin_right"),
                top: s.dec("user.print.margin_top"),
                bottom: s.dec("user.print.margin_bottom"),
            },
            black_white: s.bool("user.print.black_white"),
            invert_white: s.bool("user.print.invert_white"),
        }
    }

    fn values(&self) -> Vec<(&'static str, Value)> {
        let position = POSITIONS
            .iter()
            .find(|(p, _, _)| *p == self.position)
            .map_or("center", |(_, k, _)| k);
        vec![
            ("user.print.paper_width", Value::Dec(self.paper.0)),
            ("user.print.paper_height", Value::Dec(self.paper.1)),
            (
                "user.print.size",
                Value::Text(if self.exact { "exact" } else { "fit" }.into()),
            ),
            ("user.print.keep_aspect", Value::Bool(self.keep_aspect)),
            ("user.print.page_scale", Value::Bool(self.page_scale)),
            ("user.print.factor_x", Value::Dec(self.factor.0)),
            ("user.print.factor_y", Value::Dec(self.factor.1)),
            ("user.print.position", Value::Text(position.into())),
            ("user.print.margin_left", Value::Dec(self.margins.left)),
            ("user.print.margin_right", Value::Dec(self.margins.right)),
            ("user.print.margin_top", Value::Dec(self.margins.top)),
            ("user.print.margin_bottom", Value::Dec(self.margins.bottom)),
            ("user.print.black_white", Value::Bool(self.black_white)),
            ("user.print.invert_white", Value::Bool(self.invert_white)),
        ]
    }

    /// How pages sit on the paper.
    pub fn size(&self) -> OutputSize {
        if self.exact {
            OutputSize::Exact {
                width: self.paper.0,
                height: self.paper.1,
                factor: self.factor,
                position: self.position,
                // 1:1 prints the frame at its own size; to page scale, sheet mm as paper mm.
                frame_size: !self.page_scale,
            }
        } else {
            OutputSize::Fit {
                width: self.paper.0,
                height: self.paper.1,
                keep_aspect: self.keep_aspect,
            }
        }
    }

    pub fn colors(&self) -> Colors {
        Colors {
            mode: if self.black_white {
                ColorMode::BlackWhite
            } else {
                ColorMode::Color
            },
            invert_white: self.invert_white,
        }
    }
}

/// The print dialog (PAGE-054).
#[derive(Debug, Clone, PartialEq)]
pub struct PrintDialog {
    pub printer: String,
    pub which: Which,
    pub copies: u32,
    pub collate: bool,
    pub reverse: bool,
    pub to_file: bool,
    pub file: String,
    pub scope: Scope,
    /// The documents linked from the pages, chosen in "Select attached documents".
    pub attached: Vec<Attached>,
    pub choosing_attached: bool,
    pub settings: PrintSettings,
    /// The page shown in the preview, by position among the printed pages.
    pub preview: usize,
    /// Driver options chosen in Properties (PAGE-054), different from the driver's defaults.
    pub driver: crate::spool::DriverChoices,
    /// The Properties panel of the driver's options is open.
    pub properties: bool,
    pub error: Option<String>,
}

/// What a print job sends, in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrintJob {
    /// Pages drawn into the job's PDF, in print order.
    pub pages: Vec<ObjectId>,
    /// External document pages, printed after as separate jobs (PAGE-056).
    pub external: Vec<PathBuf>,
    /// Attached documents, printed after too.
    pub attached: Vec<PathBuf>,
}

/// One sheet of paper of a print job: a page, or a part of one that a print frame prints
/// (HDOC-047).
#[derive(Debug, Clone, PartialEq)]
pub struct PrintSheet {
    pub page: ObjectId,
    pub sheet: Option<Sheet>,
    /// The printer and its driver's choices, where the print frame names them.
    pub to: Option<(String, crate::spool::DriverChoices)>,
    /// The print frame's paper; for a whole page the driver's own settings say.
    pub paper: Option<SheetPaper>,
}

impl PrintSheet {
    /// The sheets of print frame `f` on `page`.
    pub fn of_frame(page: ObjectId, f: &seized_core::harness_board_print::PrintFrame) -> Vec<Self> {
        let paper = SheetPaper::of(f);
        let to = (!f.printer.is_empty()).then(|| (f.printer.clone(), f.driver.clone()));
        Sheet::of(f)
            .into_iter()
            .map(|s| PrintSheet {
                page,
                sheet: Some(s),
                to: to.clone(),
                paper: Some(paper),
            })
            .collect()
    }
}

impl AppState {
    pub fn print_dialog(&self) -> PrintDialog {
        let printer = self
            .spooler
            .printers()
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        PrintDialog {
            printer,
            which: if self.selection_len() > 1 {
                Which::Marked
            } else {
                Which::Current
            },
            copies: 1,
            collate: true,
            reverse: false,
            to_file: false,
            file: self
                .project
                .as_ref()
                .map(|p| {
                    seized_store::documents::documents_dir(&p.path)
                        .join(format!("{}.print.pdf", self.project_name()))
                        .display()
                        .to_string()
                })
                .unwrap_or_default(),
            scope: Scope::Pages,
            attached: Vec::new(),
            choosing_attached: false,
            settings: PrintSettings::load(&self.settings),
            preview: 0,
            driver: Default::default(),
            properties: false,
            error: None,
        }
    }

    /// The pages `which` takes, in page order (PAGE-054, PAGE-010).
    pub fn print_pages(&self, which: Which) -> Result<Vec<ObjectId>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let all = seized_core::page::pages(doc, &self.page_structure);
        Ok(match which {
            Which::Current => self.selected_page.into_iter().collect(),
            Which::Marked => {
                // The navigator only offers pages that pass the filter.
                let chosen: std::collections::HashSet<ObjectId> =
                    self.selection().into_iter().collect();
                all.iter()
                    .filter(|p| chosen.contains(&p.id()) && self.page_visible(p.0))
                    .map(PageRef::id)
                    .collect()
            }
            Which::Project => all.iter().map(PageRef::id).collect(),
            Which::Changed => all
                .iter()
                .filter(|p| {
                    let date = |k: &str| match p.0.get(k) {
                        Some(Value::DateTime(t)) => Some(*t),
                        _ => None,
                    };
                    match (
                        date("modification_date_automatic"),
                        date(seized_core::page::PRINT_DATE_KEY),
                    ) {
                        (_, None) => true,
                        (Some(changed), Some(printed)) => changed > printed,
                        (None, Some(_)) => false,
                    }
                })
                .map(PageRef::id)
                .collect(),
        })
    }

    /// The documents linked from hyperlinks on `pages` and entered at the parts of their
    /// functions (PAGE-056): files only, not web pages; not from report pages; each once with
    /// the pages and part numbers naming it.
    pub fn attached_documents(&self, pages: &[ObjectId]) -> Vec<Attached> {
        let (Some(s), Some(p)) = (self.session(), self.project.as_ref()) else {
            return Vec::new();
        };
        let vars = self.project_path_vars();
        let mut found: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
        for id in pages {
            let Some(page) = s.doc.get(*id) else { continue };
            if PageRef(page).page_type() == PageType::Report {
                continue;
            }
            let name = PageRef(page).full_name(&self.page_structure);
            for o in seized_core::graphics::elements(&s.doc, *id) {
                let Some(d) = seized_core::text::hyperlink_of(o) else {
                    continue;
                };
                if let Link::File(f) = Link::of(d) {
                    let file = seized_store::documents::resolve(&p.path, &f, &vars);
                    let names = found.entry(file).or_default();
                    if !names.contains(&name) {
                        names.push(name.clone());
                    }
                }
            }
            // The documents entered at the parts of the page's functions, named by part
            // number; report pages are left out above since their parts are covered here.
            for f in s
                .doc
                .children(*id)
                .filter(|o| o.class == seized_core::function::CLASS)
            {
                for row in seized_core::part_reference::rows(&s.doc, f.id) {
                    let Some(part) =
                        seized_core::part_reference::stored(&s.doc, &row.number, &row.variant)
                    else {
                        continue;
                    };
                    for d in seized_core::part_data::documents(part) {
                        if let Link::File(f) = Link::of(&d) {
                            let file = seized_store::documents::resolve(&p.path, &f, &vars);
                            let names = found.entry(file).or_default();
                            if !names.contains(&row.number) {
                                names.push(row.number.clone());
                            }
                        }
                    }
                }
            }
        }
        found
            .into_iter()
            .map(|(file, pages)| Attached {
                file,
                pages: pages.join(", "),
                print: true,
            })
            .collect()
    }

    /// What the dialog prints (PAGE-054, PAGE-056): pages in print order, external
    /// documents and attached documents.
    pub fn print_job(&self, d: &PrintDialog) -> Result<PrintJob, String> {
        let ids = self.print_pages(d.which)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let project = &self.project.as_ref().ok_or("no project is open")?.path;
        let vars = self.project_path_vars();
        let mut job = PrintJob::default();
        if d.scope != Scope::Attached {
            for id in &ids {
                let Some(p) = doc.get(*id).map(PageRef) else {
                    continue;
                };
                if p.page_type() == PageType::External {
                    let r = p.0.text(seized_core::page::EXTERNAL_DOCUMENT_KEY);
                    if !r.is_empty() {
                        job.external
                            .push(seized_store::documents::resolve(project, r, &vars));
                    }
                } else {
                    job.pages.push(*id);
                }
            }
            // Reverse order is Seized Schematic's: not every printer does it (PAGE-053).
            if d.reverse {
                job.pages.reverse();
            }
        }
        if d.scope != Scope::Pages {
            let chosen = if d.attached.is_empty() {
                self.attached_documents(&ids)
            } else {
                d.attached.clone()
            };
            job.attached = chosen
                .into_iter()
                .filter(|a| a.print)
                .map(|a| a.file)
                .collect();
        }
        Ok(job)
    }

    /// The sheets `pages` are printed on, in their order: one each, or those of its plot
    /// frames for a nailboard or cable drawing that has some (HDOC-047).
    pub fn print_sheets(&self, pages: &[ObjectId], reverse: bool) -> Vec<PrintSheet> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for page in pages {
            let frames = seized_core::harness_board_print::of_page(doc, *page);
            if frames.is_empty() {
                out.push(PrintSheet {
                    page: *page,
                    sheet: None,
                    to: None,
                    paper: None,
                });
                continue;
            }
            let mut sheets: Vec<PrintSheet> = frames
                .iter()
                .flat_map(|(_, f)| PrintSheet::of_frame(*page, f))
                .collect();
            if reverse {
                sheets.reverse();
            }
            out.extend(sheets);
        }
        out
    }

    /// The PDF of `sheets`, laid out for the paper (ADR-0016).
    fn print_pdf(&mut self, sheets: &[PrintSheet], s: &PrintSettings) -> Result<Vec<u8>, String> {
        let mut pages: Vec<ObjectId> = Vec::new();
        for p in sheets {
            if !pages.contains(&p.page) {
                pages.push(p.page);
            }
        }
        let prepared = self.prepare_output(&pages, false)?;
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let draw = self.draw_options();
        let created = self.env.now();
        let title = self.project_name();
        let vars = self.project_path_vars();
        let mut res = OutputResources {
            fonts: &mut self.fonts,
            vars,
            project: &project,
            out_dir: &project,
            copy_linked: false,
            copied: HashMap::new(),
            progress: self.progress.clone(),
        };
        let options = pdf::Options {
            title,
            colors: s.colors(),
            size: s.size(),
            margins: Some(s.margins),
            pdfa: false,
            read_only: false,
            quick_web: false,
            draw,
            created,
            jump_zoom_mm: None,
            tree: Vec::new(),
            models: Vec::new(),
        };
        let pages: Vec<_> = sheets
            .iter()
            .filter_map(|s| {
                let p = prepared.iter().find(|p| p.id == s.page)?;
                Some(seized_io::output::Page {
                    sheet: s.sheet.clone(),
                    ..p.page()
                })
            })
            .collect();
        self.progress.expect(pages.len());
        pdf::export(&pages, &options, &mut res)
    }

    /// Sends `sheets` to their printers, each with a job of its own; `printer` with `driver`
    /// gets those that name none.
    fn send_sheets(
        &mut self,
        sheets: Vec<PrintSheet>,
        s: &PrintSettings,
        (printer, driver): (&str, &crate::spool::DriverChoices),
        (copies, collate): (u32, bool),
    ) -> Result<(), String> {
        type Job = (String, crate::spool::DriverChoices, Option<SheetPaper>);
        let mut jobs: Vec<(Job, Vec<PrintSheet>)> = Vec::new();
        for sheet in sheets {
            let (p, d) = sheet
                .to
                .clone()
                .unwrap_or_else(|| (printer.to_string(), driver.clone()));
            if p.is_empty() {
                return Err(self.i18n.tr("Choose a printer").to_string());
            }
            let job = (p, d, sheet.paper);
            match jobs.iter_mut().find(|j| j.0 == job) {
                Some(j) => j.1.push(sheet),
                None => jobs.push((job, vec![sheet])),
            }
        }
        for ((printer, mut driver, paper), sheets) in jobs {
            if let Some(p) = paper {
                driver = self
                    .spooler
                    .with_paper(&printer, &driver, p)?
                    .ok_or_else(|| p.refused_by(&printer))?;
            }
            let bytes = self.print_pdf(&sheets, s)?;
            // Two prints in one second must not share a file: the first to end deletes it.
            let file = std::env::temp_dir().join(format!(
                "seized-schematic-print-{}.pdf",
                uuid::Uuid::new_v4()
            ));
            std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
            let sent = self
                .spooler
                .print(&printer, &file, copies, collate, &driver);
            let _ = std::fs::remove_file(&file);
            sent?;
        }
        Ok(())
    }

    /// Prints print frame `f` of `page` on its own printer (HDOC-047).
    pub fn print_frame(
        &mut self,
        page: ObjectId,
        f: &seized_core::harness_board_print::PrintFrame,
    ) -> Result<(), String> {
        let sheets = PrintSheet::of_frame(page, f);
        let n = sheets.len();
        let settings = PrintSettings::load(&self.settings);
        self.send_sheets(sheets, &settings, ("", &Default::default()), (1, true))?;
        self.stamp_printed(&[page])?;
        self.status = format!("Printed {n} page(s), 0 document(s)");
        Ok(())
    }

    /// PAGE-054: what was printed is no longer "changed".
    fn stamp_printed(&mut self, pages: &[ObjectId]) -> Result<(), String> {
        let now = self.env.now();
        let changes: Vec<_> = pages
            .iter()
            .map(|id| {
                seized_core::command::Change::set(
                    *id,
                    seized_core::page::PRINT_DATE_KEY,
                    Value::DateTime(now),
                )
            })
            .collect();
        if let Some(p) = self.project.as_mut()
            && !changes.is_empty()
        {
            p.session
                .commit_system("Print", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Prints the dialog's job: the pages as one job (or to a file), then external and
    /// attached documents as jobs of their own; stamps the pages' print date.
    pub fn print(&mut self, d: &PrintDialog) -> Result<PrintJob, String> {
        self.update_reports_for_output()?;
        let job = self.print_job(d)?;
        if job.pages.is_empty() && job.external.is_empty() && job.attached.is_empty() {
            return Err(self.i18n.tr("Nothing to print").to_string());
        }
        if !d.to_file && d.printer.is_empty() {
            return Err(self.i18n.tr("Choose a printer").to_string());
        }
        let sheets = self.print_sheets(&job.pages, d.reverse);
        let count = sheets.len();
        if !sheets.is_empty() && d.to_file {
            let bytes = self.print_pdf(&sheets, &d.settings)?;
            let file = PathBuf::from(d.file.trim());
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
        } else {
            self.send_sheets(
                sheets,
                &d.settings,
                (&d.printer, &d.driver),
                (d.copies, d.collate),
            )?;
        }
        // PAGE-056: external and attached documents last, each its own job; reverse order,
        // copies and collation do not apply.
        if !d.to_file {
            for f in job.external.iter().chain(&job.attached) {
                self.spooler.print(&d.printer, f, 1, false, &d.driver)?;
            }
        }
        self.stamp_printed(&job.pages)?;
        for (k, v) in d.settings.values() {
            self.set_setting(k, v)?;
        }
        self.status = format!(
            "Printed {} page(s), {} document(s)",
            count,
            job.external.len() + job.attached.len()
        );
        Ok(job)
    }

    /// The preview of page `id` as the printer gets it (PAGE-054): its pixels, and where it
    /// sits on the paper.
    fn print_preview(
        &mut self,
        id: ObjectId,
        sheet: Option<&Sheet>,
        s: &PrintSettings,
    ) -> Result<(Pixels, pdf::Placement), String> {
        let prepared = self.prepare_output(&[id], false)?;
        let p = prepared.first().ok_or("the page is gone")?;
        let place = sheet.map_or_else(
            || pdf::placement(p.frame.size_mm, p.frame.scale, s.size(), Some(s.margins)),
            |s| s.place,
        );
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let draw = self.draw_options();
        let vars = self.project_path_vars();
        let mut res = OutputResources {
            fonts: &mut self.fonts,
            vars,
            project: &project,
            out_dir: &project,
            copy_linked: false,
            copied: HashMap::new(),
            progress: self.progress.clone(),
        };
        let mut r = seized_io::raster::Renderer::new(&mut res)?;
        let pixels = r.rgba(
            &p.page(),
            &seized_io::raster::Options {
                area: None,
                width: 900,
                format: seized_io::raster::Format::Png,
                compression: "default".into(),
                depth: 24,
                colors: s.colors(),
                draw,
            },
        )?;
        Ok((pixels, place))
    }
}

/// An image's pixels (RGBA), width and height.
type Pixels = (Vec<u8>, u32, u32);

/// The preview's texture, kept while the page and settings stay the same.
type PreviewKey = (ObjectId, u64, String);

/// The dialog's contents (PAGE-054, PAGE-055, PAGE-056); true when it closes.
pub fn print_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PrintDialog,
) -> bool {
    if d.choosing_attached {
        return attached_ui(ui, i, d);
    }
    let mut close = false;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(380.0);
            close = options_ui(state, ui, i, d);
        });
        ui.separator();
        preview_ui(state, ui, i, d);
    });
    close
}

/// The `options` of a printer's driver (PAGE-054 Properties), set in `chosen`; a choice equal
/// to the driver's default is not sent.
pub(crate) fn driver_options_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    options: &[crate::spool::DriverOption],
    chosen: &mut crate::spool::DriverChoices,
) {
    if options.is_empty() {
        ui.weak(i.tr("The printer's driver lists no options."));
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("print_driver_options")
        .max_height(200.0)
        .show(ui, |ui| {
            egui::Grid::new("print_driver_grid")
                .num_columns(2)
                .show(ui, |ui| {
                    for o in options {
                        let l = ui.label(&o.label);
                        let mut value = chosen
                            .get(&o.key)
                            .cloned()
                            .unwrap_or_else(|| o.default.clone());
                        egui::ComboBox::from_id_salt(("print_driver", &o.key))
                            .selected_text(value.as_str())
                            .show_ui(ui, |ui| {
                                for c in &o.choices {
                                    ui.selectable_value(&mut value, c.clone(), c);
                                }
                            })
                            .response
                            .labelled_by(l.id);
                        if value == o.default {
                            chosen.remove(&o.key);
                        } else {
                            chosen.insert(o.key.clone(), value);
                        }
                        ui.end_row();
                    }
                });
        });
}

fn options_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PrintDialog) -> bool {
    let printers = state.spooler.printers();
    egui::Grid::new("print_printer")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Printer"));
            egui::ComboBox::from_id_salt("print_printer")
                .selected_text(if d.printer.is_empty() {
                    i.tr("(no printer)").to_string()
                } else {
                    d.printer.clone()
                })
                .show_ui(ui, |ui| {
                    for p in &printers {
                        // Another printer's driver has options of its own.
                        if ui
                            .selectable_value(&mut d.printer, p.name.clone(), &p.name)
                            .changed()
                        {
                            d.driver.clear();
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            if ui
                .add_enabled(
                    !d.printer.is_empty(),
                    egui::Button::new(i.tr("Properties…")),
                )
                .clicked()
            {
                // PAGE-054: the system's own dialog where it has one, else the driver's
                // options listed here.
                match state.spooler.system_dialog(&d.printer, &d.driver, None) {
                    Ok(SystemDialog::None) => d.properties = !d.properties,
                    Ok(SystemDialog::Cancelled) => {}
                    Ok(SystemDialog::Chosen { options, .. }) => d.driver = options,
                    Err(e) => d.error = Some(e),
                }
            }
            ui.end_row();
            if let Some(p) = printers.iter().find(|p| p.name == d.printer) {
                ui.label(i.tr("Status"));
                ui.weak(&p.status);
                ui.end_row();
            }
        });
    if d.properties && !d.printer.is_empty() {
        driver_options_ui(ui, i, &state.spooler.options(&d.printer), &mut d.driver);
    }
    ui.separator();
    ui.label(egui::RichText::new(i.tr("Pages")).strong());
    for (w, label) in [
        (Which::Current, "Current page"),
        (Which::Marked, "Marked"),
        (Which::Project, "Entire project"),
        (Which::Changed, "Changed pages only"),
    ] {
        if ui.radio_value(&mut d.which, w, i.tr(label)).changed() {
            d.preview = 0;
            d.attached.clear();
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Copies"));
        ui.add(egui::DragValue::new(&mut d.copies).range(1..=999))
            .labelled_by(l.id);
        ui.add_enabled(
            d.copies > 1,
            egui::Checkbox::new(&mut d.collate, i.tr("Collate")),
        );
    });
    ui.checkbox(&mut d.reverse, i.tr("Reverse print order"));
    ui.checkbox(&mut d.to_file, i.tr("Print to file"));
    if d.to_file {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("File"));
            ui.add(egui::TextEdit::singleline(&mut d.file).desired_width(280.0))
                .labelled_by(l.id);
        });
    }
    ui.separator();
    ui.label(egui::RichText::new(i.tr("Scope of printing")).strong());
    ui.radio_value(&mut d.scope, Scope::Pages, i.tr("Only project or pages"));
    ui.radio_value(
        &mut d.scope,
        Scope::Attached,
        i.tr("Only attached documents"),
    );
    ui.radio_value(
        &mut d.scope,
        Scope::Both,
        i.tr("Project or pages and attached documents"),
    );
    if ui
        .add_enabled(
            d.scope != Scope::Pages,
            egui::Button::new(i.tr("Select attached documents…")),
        )
        .clicked()
    {
        if d.attached.is_empty()
            && let Ok(pages) = state.print_pages(d.which)
        {
            d.attached = state.attached_documents(&pages);
        }
        d.choosing_attached = true;
    }
    ui.collapsing(i.tr("Settings"), |ui| settings_ui(ui, i, &mut d.settings));
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "Print") {
        Some(true) => match state.print(d) {
            Ok(_) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Print size, margins, position and colour (PAGE-055).
fn settings_ui(ui: &mut egui::Ui, i: &I18n, s: &mut PrintSettings) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Paper format"));
        let current = seized_core::paper::FORMATS
            .iter()
            .find(|(_, w, h)| (*w, *h) == s.paper || (*h, *w) == s.paper)
            .map_or_else(
                || i.tr("User-defined").to_string(),
                |(n, _, _)| (*n).to_string(),
            );
        egui::ComboBox::from_id_salt("print_paper")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (n, w, h) in seized_core::paper::FORMATS {
                    if ui
                        .selectable_label(false, format!("{n} ({w} x {h} mm)"))
                        .clicked()
                    {
                        s.paper = if s.paper.0 > s.paper.1 {
                            (h, w)
                        } else {
                            (w, h)
                        };
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if ui.button(i.tr("Turn")).clicked() {
            s.paper = (s.paper.1, s.paper.0);
        }
    });
    ui.radio_value(&mut s.exact, false, i.tr("Scale to page"));
    ui.add_enabled(
        !s.exact,
        egui::Checkbox::new(&mut s.keep_aspect, i.tr("Keep aspect ratio")),
    );
    ui.radio_value(&mut s.exact, true, i.tr("Print to scale 1:1"));
    ui.add_enabled_ui(s.exact, |ui| {
        ui.checkbox(&mut s.page_scale, i.tr("To page scale"));
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Horizontal factor"));
            ui.add(
                egui::DragValue::new(&mut s.factor.0)
                    .speed(0.0001)
                    .range(0.5..=2.0),
            )
            .labelled_by(l.id);
            let l = ui.label(i.tr("Vertical factor"));
            ui.add(
                egui::DragValue::new(&mut s.factor.1)
                    .speed(0.0001)
                    .range(0.5..=2.0),
            )
            .labelled_by(l.id);
        });
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Print position"));
            egui::ComboBox::from_id_salt("print_position")
                .selected_text(
                    POSITIONS
                        .iter()
                        .find(|(p, _, _)| *p == s.position)
                        .map_or("", |(_, _, n)| i.tr(n)),
                )
                .show_ui(ui, |ui| {
                    for (p, _, n) in POSITIONS {
                        ui.selectable_value(&mut s.position, p, i.tr(n));
                    }
                })
                .response
                .labelled_by(l.id);
        });
    });
    ui.horizontal(|ui| {
        for (label, v) in [
            ("Left", &mut s.margins.left),
            ("Right", &mut s.margins.right),
            ("Top", &mut s.margins.top),
            ("Bottom", &mut s.margins.bottom),
        ] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).range(0.0..=200.0).suffix(" mm"))
                .labelled_by(l.id);
        }
    });
    ui.checkbox(&mut s.black_white, i.tr("Print in black and white"));
    ui.add_enabled(
        s.black_white,
        egui::Checkbox::new(&mut s.invert_white, i.tr("Invert white graphical elements")),
    );
}

/// The preview (PAGE-054): the paper, the printable area and the page on it, as printed.
fn preview_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PrintDialog) {
    let pages = state
        .print_job(d)
        .map(|j| state.print_sheets(&j.pages, d.reverse))
        .unwrap_or_default();
    ui.vertical(|ui| {
        ui.set_width(420.0);
        if pages.is_empty() {
            ui.weak(i.tr("No pages to print"));
            return;
        }
        d.preview = d.preview.min(pages.len() - 1);
        ui.horizontal(|ui| {
            if ui
                .button("◀")
                .on_hover_text(i.tr("Previous page"))
                .clicked()
            {
                d.preview = d.preview.saturating_sub(1);
            }
            let mut n = d.preview + 1;
            let l = ui.label(i.tr("Page"));
            if ui
                .add(egui::DragValue::new(&mut n).range(1..=pages.len()))
                .labelled_by(l.id)
                .changed()
            {
                d.preview = n - 1;
            }
            ui.label(format!("/ {}", pages.len()));
            if ui.button("▶").on_hover_text(i.tr("Next page")).clicked() {
                d.preview = (d.preview + 1).min(pages.len() - 1);
            }
        });
        let PrintSheet {
            page: id, sheet, ..
        } = &pages[d.preview];
        let (id, sheet) = (*id, sheet.as_ref());
        let name = state
            .session()
            .and_then(|s| s.doc.get(id))
            .map(|o| PageRef(o).full_name(&state.page_structure))
            .unwrap_or_default();
        ui.label(name);
        let revision = state.session().map_or(0, |s| s.doc.revision());
        let key: PreviewKey = (id, revision, format!("{:?} {sheet:?}", d.settings));
        let cached = ui.ctx().data(|m| {
            m.get_temp::<(PreviewKey, egui::TextureHandle, pdf::Placement)>(egui::Id::unique(
                "print_preview",
            ))
        });
        let (texture, place) = match cached {
            Some((k, t, p)) if k == key => (t, p),
            _ => match state.print_preview(id, sheet, &d.settings) {
                Ok(((pixels, w, h), place)) => {
                    let image = egui::ColorImage::from_rgba_premultiplied(
                        [w as usize, h as usize],
                        &pixels,
                    );
                    let t =
                        ui.ctx()
                            .load_texture("print_preview", image, egui::TextureOptions::LINEAR);
                    ui.ctx().data_mut(|m| {
                        m.insert_temp(egui::Id::unique("print_preview"), (key, t.clone(), place))
                    });
                    (t, place)
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                    return;
                }
            },
        };
        // The paper, scaled into the pane.
        let (pw, ph) = place.paper;
        let k = (400.0 / pw).min(400.0 / ph) as f32;
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(pw as f32 * k, ph as f32 * k),
            egui::Sense::hover(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
        let at =
            |x: f64, y: f64| egui::pos2(rect.left() + x as f32 * k, rect.bottom() - y as f32 * k);
        let ((ax, ay), (bx, by)) = place.area;
        let area = egui::Rect::from_two_pos(at(ax, ay), at(bx, by));
        let (sw, sh) = (
            f64::from(texture.size()[0] as u32),
            f64::from(texture.size()[1] as u32),
        );
        // The sheet in mm: the texture's aspect ratio times the placement's scale.
        let sheet_w = state
            .session()
            .and_then(|s| Some(PageRef(s.doc.get(id)?).sheet_mm(&s.doc).0))
            .unwrap_or(1.0);
        let sheet_h = sheet_w * sh / sw;
        let page = egui::Rect::from_two_pos(
            at(place.offset.0, place.offset.1),
            at(
                place.offset.0 + sheet_w * place.scale.0,
                place.offset.1 + sheet_h * place.scale.1,
            ),
        );
        painter.with_clip_rect(area.intersect(rect)).image(
            texture.id(),
            page,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        for n in sheet.iter().flat_map(|s| &s.notes) {
            painter.text(
                at(n.at.x, n.at.y),
                egui::Align2::LEFT_TOP,
                &n.text,
                egui::FontId::proportional((n.em * f64::from(k)) as f32),
                egui::Color32::BLACK,
            );
        }
        painter.rect_stroke(
            area,
            0.0,
            egui::Stroke::new(1.0, egui::Color32::LIGHT_BLUE),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, egui::Color32::GRAY),
            egui::StrokeKind::Inside,
        );
    });
}

/// "Select attached documents" (PAGE-056): document, pages, print; select or deselect all.
fn attached_ui(ui: &mut egui::Ui, i: &I18n, d: &mut PrintDialog) -> bool {
    if d.attached.is_empty() {
        ui.weak(i.tr("The pages link to no documents"));
    }
    let mut all: Option<bool> = None;
    egui::Grid::new("print_attached")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Document"));
            ui.strong(i.tr("Page"));
            ui.strong(i.tr("Print"));
            ui.end_row();
            for a in &mut d.attached {
                let r = ui.label(a.file.display().to_string());
                r.context_menu(|ui| {
                    if ui.button(i.tr("Select all")).clicked() {
                        all = Some(true);
                        ui.close();
                    }
                    if ui.button(i.tr("Deselect all")).clicked() {
                        all = Some(false);
                        ui.close();
                    }
                });
                ui.label(&a.pages);
                let shown = a.file.display().to_string();
                ui.checkbox(&mut a.print, "").widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::CheckBox,
                        true,
                        a.print,
                        format!("{} {shown}", i.tr("Print")),
                    )
                });
                ui.end_row();
            }
        });
    if let Some(v) = all {
        for a in &mut d.attached {
            a.print = v;
        }
    }
    if ui.button(i.tr("OK")).clicked() {
        d.choosing_attached = false;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;

    #[test]
    fn documents_entered_at_parts_are_attached_documents() {
        // PAGE-056: the documents entered at the parts of a page's devices print with it,
        // named by part number; web links among them are not printed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let mut central = seized_core::object::Document::new();
        let db = seized_core::parts::new_database("C");
        let root = db.id;
        central.insert(db);
        let (_, Change::Insert(mut p)) =
            seized_core::parts::new_part(&central, root, "SIE.1", "").unwrap()
        else {
            panic!()
        };
        let manual = tmp.path().join("manual.pdf");
        for (slot, d) in [
            (1, manual.display().to_string()),
            (2, "https://example.com/sheet".to_string()),
        ] {
            p.props
                .insert_raw(seized_core::part_data::DOCUMENT_KEY, slot, Value::Text(d));
        }
        central.insert(p);
        let doc = &s.session().unwrap().doc;
        let mut c = seized_core::part_reference::store_parts(
            doc,
            &central,
            &[("SIE.1".to_string(), String::new())],
        )
        .unwrap();
        c.extend(
            seized_core::part_reference::set_rows(
                doc,
                k,
                &[seized_core::part_reference::Row::new("SIE.1", "")],
            )
            .unwrap(),
        );
        s.project.as_mut().unwrap().session.commit("p", c).unwrap();
        let attached = s.attached_documents(&[page]);
        assert_eq!(attached.len(), 1, "{attached:?}");
        assert_eq!(attached[0].file, manual);
        assert_eq!(attached[0].pages, "SIE.1");
    }
}
