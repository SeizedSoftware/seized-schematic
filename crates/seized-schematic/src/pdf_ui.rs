//! PDF export (T2.23; spec PAGE-045..047, PAGE-051, PAGE-052, PAGE-010, PAGE-011, GED-045):
//! the export dialog with its schemes, the pages it takes, and what the PDF writer needs from
//! the app (fonts, images, where links go).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use eframe::egui;

use seized_core::device_pages::{self as dp, Config as DeviceConfig};
use seized_core::object::ObjectId;
use seized_core::scheme::SchemeSet;
use seized_core::value::Value;
use seized_io::output::{self, ColorMode, Colors};

use crate::output_ui::{OutputResources, Prepared};
use crate::pdf_files_ui::{self as files, FileNames, Folders, NameFormat, Source};
use seized_io::pdf::{self, Margins, OutputSize};

use crate::i18n::I18n;
use crate::state::AppState;

/// Scheme group of PDF export.
pub const SCHEME_GROUP: &str = "export.pdf";

/// What a PDF scheme holds (PAGE-046, PAGE-047).
#[derive(Debug, Clone, PartialEq)]
pub struct PdfScheme {
    /// Folder of the PDF (path variables allowed); empty: the project's documents folder.
    pub output_dir: String,
    /// A page filter scheme the pages must pass; empty: none.
    pub page_filter: String,
    pub color: ColorMode,
    /// In black and white, white elements turn black too (PAGE-045).
    pub invert_white: bool,
    pub use_margins: bool,
    /// PDF/A-1b (PAGE-047).
    pub pdfa: bool,
    /// The file cannot be changed (PAGE-047); not with PDF/A, which allows no encryption.
    pub read_only: bool,
    /// Laid out for quick web display (PAGE-047).
    pub quick_web: bool,
    /// Bookmarks by page type rather than by structure identifier.
    pub outline_by_type: bool,
    /// Copy documents linked from outside the project next to the PDF.
    pub copy_linked: bool,
    /// One file, or several named after what is in them, in the output directory (PAGE-046).
    pub file_names: FileNames,
    /// With several files: the folders they go into (PAGE-046).
    pub folders: Folders,
    /// The formats of names made from properties, by [`NameFormat::key`].
    pub formats: BTreeMap<String, String>,
    /// The models that views on the pages show follow the pages (PAGE-045).
    pub models: bool,
    /// The pages with views of the exported models come with them (PAGE-045).
    pub view_pages: bool,
    /// A component is one link to its first cross-reference instead of three (PAGE-047).
    pub simplified_jumps: bool,
    /// PAGE-047 "use zoom": a jump shows `zoom_mm` of its target's height.
    pub use_zoom: bool,
    pub zoom_mm: f64,
    /// The output languages, comma-separated (PAGE-045): the languages texts show in and,
    /// the first, the bookmarks' language; empty for the project's display languages.
    pub languages: String,
    /// The texts in the PDF (PAGE-047): the names of the fixed terms of bookmarks (page
    /// types), by term, multilingual; a term without one is named by the program.
    pub texts: BTreeMap<String, seized_core::value::MlText>,
    /// The device tree and device pages (PAGE-044, PAGE-048, PAGE-049).
    pub device_pages: DeviceConfig,
}

/// The key prefix of the texts in the PDF among a scheme's values.
const TEXT_PREFIX: &str = "text.";

impl PdfScheme {
    /// The name of term `term` in the PDF (PAGE-047): its text in the first of `languages`
    /// that has one, else in the first language it has; none without a text.
    pub fn text_of(&self, term: &str, languages: &[seized_core::value::Lang]) -> Option<String> {
        let ml = self.texts.get(term).filter(|m| !m.is_empty())?;
        languages
            .iter()
            .find_map(|l| ml.get_exact(l))
            .or_else(|| ml.0.values().next().map(String::as_str))
            .map(str::to_string)
    }
}

impl PdfScheme {
    /// The format names of kind `f` are made by; empty: none chosen.
    pub fn format(&self, f: NameFormat) -> &str {
        self.formats.get(f.key()).map_or("", String::as_str)
    }

    pub fn set_format(&mut self, f: NameFormat, format: String) {
        if format.is_empty() {
            self.formats.remove(f.key());
        } else {
            self.formats.insert(f.key().into(), format);
        }
    }
}

impl Default for PdfScheme {
    fn default() -> Self {
        PdfScheme {
            output_dir: String::new(),
            page_filter: String::new(),
            color: ColorMode::Color,
            invert_white: false,
            use_margins: false,
            pdfa: false,
            read_only: false,
            quick_web: false,
            outline_by_type: false,
            copy_linked: false,
            file_names: FileNames::One,
            folders: Folders::None,
            formats: BTreeMap::new(),
            models: false,
            view_pages: false,
            simplified_jumps: false,
            use_zoom: false,
            zoom_mm: 20.0,
            languages: String::new(),
            texts: BTreeMap::new(),
            device_pages: DeviceConfig::default(),
        }
    }
}

const COLOR_MODES: [(ColorMode, &str, &str); 3] = [
    (ColorMode::Color, "color", "Colour"),
    (ColorMode::BlackWhite, "black_white", "Black and white"),
    (ColorMode::Grayscale, "grayscale", "Grayscale"),
];

impl PdfScheme {
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        let key = COLOR_MODES
            .iter()
            .find(|(m, _, _)| *m == self.color)
            .map_or("color", |(_, k, _)| k);
        BTreeMap::from([
            ("output_dir".into(), Value::Text(self.output_dir.clone())),
            ("page_filter".into(), Value::Text(self.page_filter.clone())),
            ("color".into(), Value::Text(key.into())),
            ("invert_white".into(), Value::Bool(self.invert_white)),
            ("use_margins".into(), Value::Bool(self.use_margins)),
            ("pdfa".into(), Value::Bool(self.pdfa)),
            ("read_only".into(), Value::Bool(self.read_only)),
            ("quick_web".into(), Value::Bool(self.quick_web)),
            ("outline_by_type".into(), Value::Bool(self.outline_by_type)),
            ("copy_linked".into(), Value::Bool(self.copy_linked)),
            (
                "file_names".into(),
                Value::Text(files::code(&FileNames::ALL, self.file_names).into()),
            ),
            (
                "folders".into(),
                Value::Text(files::code(&Folders::ALL, self.folders).into()),
            ),
            ("models".into(), Value::Bool(self.models)),
            ("view_pages".into(), Value::Bool(self.view_pages)),
            (
                "simplified_jumps".into(),
                Value::Bool(self.simplified_jumps),
            ),
            ("use_zoom".into(), Value::Bool(self.use_zoom)),
            ("zoom_mm".into(), Value::Dec(self.zoom_mm)),
            ("languages".into(), Value::Text(self.languages.clone())),
            (
                dp::SCHEME_KEY.into(),
                Value::Text(self.device_pages.to_text()),
            ),
        ])
        .into_iter()
        .chain(
            self.texts
                .iter()
                .filter(|(_, m)| !m.is_empty())
                .map(|(k, m)| (format!("{TEXT_PREFIX}{k}"), Value::MlText(m.clone()))),
        )
        .chain(
            self.formats
                .iter()
                .map(|(k, f)| (k.clone(), Value::Text(f.clone()))),
        )
        .collect()
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Self {
        let text = |k: &str| v.get(k).and_then(Value::as_text).unwrap_or("").to_string();
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let color = text("color");
        PdfScheme {
            output_dir: text("output_dir"),
            page_filter: text("page_filter"),
            color: COLOR_MODES
                .iter()
                .find(|(_, k, _)| *k == color)
                .map_or(ColorMode::Color, |(m, _, _)| *m),
            invert_white: flag("invert_white"),
            use_margins: flag("use_margins"),
            pdfa: flag("pdfa"),
            read_only: flag("read_only"),
            quick_web: flag("quick_web"),
            outline_by_type: flag("outline_by_type"),
            copy_linked: flag("copy_linked"),
            file_names: files::from_code(&FileNames::ALL, &text("file_names")),
            folders: files::from_code(&Folders::ALL, &text("folders")),
            formats: NameFormat::ALL
                .iter()
                .map(|f| (f.key().to_string(), text(f.key())))
                .filter(|(_, f)| !f.is_empty())
                .collect(),
            models: flag("models"),
            view_pages: flag("view_pages"),
            simplified_jumps: flag("simplified_jumps"),
            use_zoom: flag("use_zoom"),
            zoom_mm: v
                .get("zoom_mm")
                .and_then(Value::as_dec)
                .filter(|z| *z > 0.0)
                .unwrap_or(20.0),
            languages: text("languages"),
            device_pages: DeviceConfig::from_text(&text(dp::SCHEME_KEY)),
            texts: v
                .iter()
                .filter_map(|(k, x)| {
                    let term = k.strip_prefix(TEXT_PREFIX)?;
                    Some((term.to_string(), x.as_ml()?.clone()))
                })
                .collect(),
        }
    }
}

/// The shipped PDF scheme.
pub fn default_schemes() -> SchemeSet {
    SchemeSet::new(SCHEME_GROUP, PdfScheme::default().to_values())
}

/// What device pages add to a PDF (ADR-0102).
#[derive(Default)]
pub struct DeviceOutput {
    /// The device pages' sheets, after the project's pages.
    pub sheets: Vec<Prepared>,
    /// Each main function's device page.
    pub pages_of: HashMap<ObjectId, ObjectId>,
    /// The device tree's bookmarks.
    pub tree: Vec<pdf::Bookmark>,
}

/// The PDF export dialog (PAGE-045).
#[derive(Debug, Clone, PartialEq)]
pub struct PdfDialog {
    pub scheme: String,
    /// Name typed for New, Copy and Import.
    pub name: String,
    pub values: PdfScheme,
    pub source: Source,
    /// The PDF file.
    pub file: String,
    /// All pages or layout spaces of the project, else the selected ones.
    pub entire_project: bool,
    /// Scale to a paper format rather than original size (PAGE-052).
    pub fit: bool,
    pub paper: (f64, f64),
    pub margins: Margins,
    pub error: Option<String>,
}

impl AppState {
    /// The PDF file a scheme suggests: its folder (the project's documents folder when it
    /// names none) and the project's name.
    fn pdf_file_for(&self, s: &PdfScheme) -> String {
        let Some(p) = &self.project else {
            return String::new();
        };
        let dir = if s.output_dir.trim().is_empty() {
            seized_store::documents::documents_dir(&p.path)
        } else {
            match self.project_path_vars().expand(s.output_dir.trim()) {
                Ok(d) => PathBuf::from(d),
                Err(_) => PathBuf::from(s.output_dir.trim()),
            }
        };
        let name = p
            .path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into());
        dir.join(format!("{name}.pdf")).display().to_string()
    }

    /// The dialog with the last scheme (or Default) and the shared output settings.
    pub fn pdf_dialog(&self) -> PdfDialog {
        let scheme = seized_core::scheme::DEFAULT_SCHEME.to_string();
        let values = self
            .pdf_schemes
            .get(&scheme)
            .map(|s| PdfScheme::from_values(&s.values))
            .unwrap_or_default();
        let s = &self.settings;
        PdfDialog {
            file: self.pdf_file_for(&values),
            scheme,
            name: String::new(),
            values,
            source: Source::Pages,
            entire_project: false,
            fit: s.text("user.pdf.output_size") == "fit",
            paper: (
                s.dec("user.pdf.paper_width"),
                s.dec("user.pdf.paper_height"),
            ),
            margins: Margins {
                left: s.dec("user.print.margin_left"),
                right: s.dec("user.print.margin_right"),
                top: s.dec("user.print.margin_top"),
                bottom: s.dec("user.print.margin_bottom"),
            },
            error: None,
        }
    }

    /// The device pages and device tree of PDF scheme `scheme` (ADR-0102; PAGE-044,
    /// PAGE-048, PAGE-049), named in `languages`.
    pub fn device_output(
        &self,
        scheme: &PdfScheme,
        languages: &seized_core::translation::Display,
    ) -> Result<DeviceOutput, String> {
        use seized_geom::pt;
        use seized_io::device_page::{self, LinkTarget};
        let cfg = &scheme.device_pages;
        let mut out = DeviceOutput::default();
        if !cfg.tree && !cfg.generate {
            return Ok(out);
        }
        let lang = languages
            .languages
            .first()
            .cloned()
            .unwrap_or_else(|| self.lang.clone());
        let ctx = self.derived_in(lang).ok_or("no project is open")?;
        let doc = ctx.doc;
        let i18n = self.output_i18n(languages);
        let term = |t: &str| {
            scheme
                .text_of(t, &languages.languages)
                .unwrap_or_else(|| i18n.tr(t).to_string())
        };
        let names = dp::Names {
            languages: &languages.languages,
            term: &term,
        };
        let pages = if cfg.generate {
            dp::pages(&ctx, cfg, &names)
        } else {
            Vec::new()
        };
        // Where a function or a report entry is shown: its page and anchor.
        let placement = |id: ObjectId| -> Option<(ObjectId, seized_geom::Point)> {
            let o = doc.get(id)?;
            Some((o.parent?, seized_core::boxes::anchor(o)?))
        };
        let (_, sheet_h) = device_page::SHEET;
        let top = pt(0.0, sheet_h);
        for page in &pages {
            let sheets = device_page::sheets(page, &|a| term(a.label()));
            for (n, sheet) in sheets.into_iter().enumerate() {
                let id = ObjectId::new();
                if n == 0 {
                    out.pages_of.insert(page.main, id);
                }
                let jumps = sheet
                    .links
                    .iter()
                    .filter_map(|(area, target)| {
                        let to = match target {
                            LinkTarget::Main => page.main,
                            LinkTarget::Object(o) => *o,
                        };
                        let (page, at) = placement(to)?;
                        Some(output::Jump {
                            area: *area,
                            page,
                            at,
                            frame: (pt(at.x - 5.0, at.y - 5.0), pt(at.x + 5.0, at.y + 5.0)),
                        })
                    })
                    .collect();
                out.sheets.push(Prepared {
                    content: sheet.content,
                    frame: sheet.frame,
                    fonts: HashMap::new(),
                    bookmark: if n == 0 {
                        vec![term("Device pages"), page.tag.clone()]
                    } else {
                        Vec::new()
                    },
                    document: None,
                    full_name: page.tag.clone(),
                    top: None,
                    id,
                    jumps,
                });
            }
        }
        if cfg.tree {
            let root = term("Devices");
            for e in dp::tree(&ctx, &pages, &term) {
                let (page, at) = match e.target {
                    dp::Target::DevicePage(main) => match out.pages_of.get(&main) {
                        Some(p) => (*p, top),
                        None => continue,
                    },
                    dp::Target::Placement(f) => match placement(f) {
                        Some(x) => x,
                        None => continue,
                    },
                };
                out.tree.push(pdf::Bookmark {
                    path: std::iter::once(root.clone()).chain(e.path).collect(),
                    page,
                    at,
                });
            }
        }
        Ok(out)
    }

    /// Writes the PDF or PDFs the dialog describes; returns the first file and the number of
    /// pages with those of the 3D models.
    pub fn export_pdf(&mut self, d: &PdfDialog) -> Result<(PathBuf, usize), String> {
        self.update_reports_for_output()?;
        let contents = self.pdf_contents(d)?;
        let ids = contents.pages;
        if d.file.trim().is_empty() {
            return Err(self.i18n.tr("Enter a PDF file").to_string());
        }
        let file = PathBuf::from(d.file.trim());
        let out_dir = file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let languages = self.output_languages(&d.values.languages);
        let root = d
            .values
            .text_of(files::MODELS_TERM, &languages.languages)
            .unwrap_or_else(|| {
                self.output_i18n(&languages)
                    .tr(files::MODELS_TERM)
                    .to_string()
            });
        let (mut spaces, mut models) = (Vec::new(), Vec::new());
        for id in contents.spaces {
            if let Some(m) = self.pdf_model(id, &root) {
                spaces.push(id);
                models.push(m);
            }
        }
        let count = ids.len() + models.len();
        if count == 0 {
            return Err(self.i18n.tr("No pages to export").to_string());
        }
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let mut prepared =
            self.prepare_output_in(&ids, d.values.outline_by_type, &languages, &d.values)?;
        let devices = match d.source {
            Source::Pages => self.device_output(&d.values, &languages)?,
            Source::LayoutSpaces => DeviceOutput::default(),
        };
        self.add_jumps(&mut prepared, d.values.simplified_jumps, &devices.pages_of);
        prepared.extend(devices.sheets);
        let parts = self.pdf_parts(d, &prepared, &spaces)?;
        let pages: Vec<output::Page<'_>> = prepared.iter().map(Prepared::page).collect();
        let options = pdf::Options {
            title: self.project_name(),
            colors: Colors {
                mode: d.values.color,
                invert_white: d.values.invert_white,
            },
            size: if d.fit {
                OutputSize::Fit {
                    width: d.paper.0,
                    height: d.paper.1,
                    keep_aspect: true,
                }
            } else {
                OutputSize::Original
            },
            margins: d.values.use_margins.then_some(d.margins),
            pdfa: d.values.pdfa,
            read_only: d.values.read_only,
            quick_web: d.values.quick_web,
            draw: self.draw_options(),
            created: self.env.now(),
            jump_zoom_mm: d.values.use_zoom.then_some(d.values.zoom_mm),
            tree: devices.tree,
            models: Vec::new(),
        };
        let project_path = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let vars = self.project_path_vars();
        let mut res = OutputResources {
            fonts: &mut self.fonts,
            vars,
            project: &project_path,
            out_dir: &out_dir,
            copy_linked: d.values.copy_linked,
            copied: HashMap::new(),
            progress: self.progress.clone(),
        };
        self.progress.expect(pages.len());
        // Written once all are drawn: a cancelled export leaves no file behind (MCP-012).
        let mut written = Vec::new();
        for part in &parts {
            let pages: Vec<_> = part.pages.iter().map(|k| pages[*k].clone()).collect();
            let options = pdf::Options {
                models: part.models.iter().map(|k| models[*k].clone()).collect(),
                ..options.clone()
            };
            let bytes = pdf::export(&pages, &options, &mut res)?;
            written.push((part.file.clone(), bytes));
        }
        crate::output_ui::write_files(written)?;
        let first = parts.into_iter().next().map_or(file, |p| p.file);
        // PAGE-051: the margins and size are shared with printing and kept for next time.
        let keep = [
            (
                "user.pdf.output_size",
                Value::Text(if d.fit { "fit" } else { "original" }.into()),
            ),
            ("user.pdf.paper_width", Value::Dec(d.paper.0)),
            ("user.pdf.paper_height", Value::Dec(d.paper.1)),
            ("user.print.margin_left", Value::Dec(d.margins.left)),
            ("user.print.margin_right", Value::Dec(d.margins.right)),
            ("user.print.margin_top", Value::Dec(d.margins.top)),
            ("user.print.margin_bottom", Value::Dec(d.margins.bottom)),
        ];
        for (k, v) in keep {
            self.set_setting(k, v)?;
        }
        self.status = format!("Exported {count} page(s) to {}", first.display());
        Ok((first, count))
    }
}

/// The dialog's contents (PAGE-045); true when it closes.
pub fn pdf_dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PdfDialog) -> bool {
    use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    if let Some(cmd) = scheme_bar(ui, i, "pdf_scheme", &state.pdf_schemes, &d.scheme) {
        let current = d.values.to_values();
        let config_root = state.config.root.clone();
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.pdf_schemes,
                selected: &d.scheme,
                origin: SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || current,
            i,
        )
        .and_then(|out| {
            if let Some(n) = out.selected {
                d.values = state
                    .pdf_schemes
                    .get(&n)
                    .map(|s| PdfScheme::from_values(&s.values))
                    .unwrap_or_default();
                d.file = state.pdf_file_for(&d.values);
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                state.save_user_schemes(&state.pdf_schemes)?;
            }
            Ok(())
        });
        d.error = result.err();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    ui.separator();
    egui::Grid::new("pdf_export").num_columns(2).show(ui, |ui| {
        files::source_ui(state, ui, i, d);
        let l = ui.label(i.tr("PDF file"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut d.file).desired_width(320.0))
                .labelled_by(l.id);
            if ui.button(i.tr("Browse…")).clicked() {
                let start = PathBuf::from(&d.file);
                let name = start
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(f) = state.picker.save_file(
                    start.parent().unwrap_or(Path::new(".")),
                    &name,
                    crate::picker::FileKind::Pdf,
                ) {
                    d.file = f.display().to_string();
                }
            }
        });
        ui.end_row();
        let l = ui.label(i.tr("Output directory"));
        let vars = state.project_path_vars();
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut d.values.output_dir)
                .labelled_by(l.id);
            crate::widgets::path_variable_menu(ui, i, &vars, &mut d.values.output_dir);
        });
        ui.end_row();
        let l = ui.label(i.tr("Output"));
        egui::ComboBox::from_id_salt("pdf_color")
            .selected_text(
                COLOR_MODES
                    .iter()
                    .find(|(m, _, _)| *m == d.values.color)
                    .map_or("", |(_, _, n)| i.tr(n)),
            )
            .show_ui(ui, |ui| {
                for (m, _, n) in COLOR_MODES {
                    ui.selectable_value(&mut d.values.color, m, i.tr(n));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Page filter"));
        let filters: Vec<String> = state
            .page_filter
            .schemes
            .names()
            .map(str::to_string)
            .collect();
        let none = i.tr("- Not activated -").to_string();
        egui::ComboBox::from_id_salt("pdf_filter")
            .selected_text(if d.values.page_filter.is_empty() {
                none.clone()
            } else {
                d.values.page_filter.clone()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.values.page_filter, String::new(), &none);
                for f in filters {
                    ui.selectable_value(&mut d.values.page_filter, f.clone(), f);
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
    });
    ui.add_enabled(
        d.values.color == ColorMode::BlackWhite,
        egui::Checkbox::new(
            &mut d.values.invert_white,
            i.tr("Invert white graphical elements"),
        ),
    );
    files::models_ui(ui, i, d.source, &mut d.values);
    ui.checkbox(&mut d.entire_project, i.tr("Apply to entire project"));
    ui.checkbox(&mut d.values.use_margins, i.tr("Use print margins"));
    if d.values.use_margins {
        ui.horizontal(|ui| {
            for (label, v) in [
                ("Left", &mut d.margins.left),
                ("Right", &mut d.margins.right),
                ("Top", &mut d.margins.top),
                ("Bottom", &mut d.margins.bottom),
            ] {
                let l = ui.label(i.tr(label));
                ui.add(egui::DragValue::new(v).range(0.0..=200.0).suffix(" mm"))
                    .labelled_by(l.id);
            }
        });
    }
    // PAGE-052: original size, or scaled to a paper format.
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.fit, false, i.tr("Original size"));
        ui.radio_value(&mut d.fit, true, i.tr("Scale to page"));
    });
    if d.fit {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Paper format"));
            let current = seized_core::paper::FORMATS
                .iter()
                .find(|(_, w, h)| (*w, *h) == d.paper || (*h, *w) == d.paper)
                .map_or_else(
                    || i.tr("User-defined").to_string(),
                    |(n, _, _)| (*n).to_string(),
                );
            egui::ComboBox::from_id_salt("pdf_paper")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (n, w, h) in seized_core::paper::FORMATS {
                        if ui
                            .selectable_label(false, format!("{n} ({w} x {h} mm)"))
                            .clicked()
                        {
                            // Keep the orientation the paper had.
                            d.paper = if d.paper.0 > d.paper.1 {
                                (h, w)
                            } else {
                                (w, h)
                            };
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            let l = ui.label(i.tr("Width"));
            ui.add(
                egui::DragValue::new(&mut d.paper.0)
                    .range(10.0..=5000.0)
                    .suffix(" mm"),
            )
            .labelled_by(l.id);
            let l = ui.label(i.tr("Height"));
            ui.add(
                egui::DragValue::new(&mut d.paper.1)
                    .range(10.0..=5000.0)
                    .suffix(" mm"),
            )
            .labelled_by(l.id);
        });
    }
    ui.collapsing(i.tr("General"), |ui| {
        egui::CollapsingHeader::new(i.tr("Output languages"))
            .id_salt("pdf_languages")
            .show(ui, |ui| {
                ui.weak(i.tr("In order; the first names the bookmarks too"));
                crate::pdf_device_ui::languages_list(state, ui, i, &mut d.values.languages);
            });
        if ui
            .checkbox(&mut d.values.pdfa, i.tr("Archiving format PDF/A-1b"))
            .changed()
            && d.values.pdfa
        {
            d.values.read_only = false;
        }
        ui.add_enabled(
            !d.values.pdfa,
            egui::Checkbox::new(&mut d.values.read_only, i.tr("Read-only")),
        )
        .on_disabled_hover_text(i.tr("PDF/A allows no protection against changes"))
        .on_hover_text(i.tr("The PDF can be read and printed, not changed"));
        ui.checkbox(
            &mut d.values.quick_web,
            i.tr("Optimise for quick web display"),
        );
        ui.checkbox(
            &mut d.values.simplified_jumps,
            i.tr("Simplified jump function"),
        );
        ui.horizontal(|ui| {
            ui.checkbox(&mut d.values.use_zoom, i.tr("Use zoom"));
            let l = ui.label(i.tr("Zoom level (mm)"));
            ui.add_enabled(
                d.values.use_zoom,
                egui::DragValue::new(&mut d.values.zoom_mm).range(1.0..=1000.0),
            )
            .labelled_by(l.id)
            .on_hover_text(i.tr("The height of the section a jump shows"));
        });
        ui.checkbox(
            &mut d.values.copy_linked,
            i.tr("Copy externally linked documents to the output directory"),
        );
        files::files_ui(state, ui, i, d);
        ui.horizontal(|ui| {
            ui.label(i.tr("Bookmarks"));
            ui.radio_value(
                &mut d.values.outline_by_type,
                false,
                i.tr("By structure identifier"),
            );
            ui.radio_value(&mut d.values.outline_by_type, true, i.tr("By page type"));
        });
        // PAGE-047: the names of the bookmarks' fixed terms, in the first output language.
        egui::CollapsingHeader::new(i.tr("Texts in PDF"))
            .id_salt("pdf_texts")
            .show(ui, |ui| {
                let lang = state
                    .output_languages(&d.values.languages)
                    .languages
                    .first()
                    .cloned()
                    .unwrap_or_else(|| state.lang.clone());
                egui::Grid::new("pdf_texts_grid")
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        let term_header = ui.strong(i.tr("Term"));
                        let name_header = ui.strong(format!("{} ({})", i.tr("Name"), lang.0));
                        ui.end_row();
                        let terms = seized_core::page::PageType::ALL.map(|t| t.label());
                        for term in terms.into_iter().chain([files::MODELS_TERM]) {
                            ui.label(i.tr(term)).labelled_by(term_header.id);
                            let ml = d.values.texts.entry(term.to_string()).or_default();
                            let mut name = ml.get_exact(&lang).unwrap_or("").to_string();
                            if ui
                                .add(egui::TextEdit::singleline(&mut name).hint_text(i.tr(term)))
                                .labelled_by(name_header.id)
                                .changed()
                            {
                                if name.trim().is_empty() {
                                    ml.0.remove(&lang);
                                } else {
                                    ml.set(lang.clone(), name);
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
    });
    ui.collapsing(i.tr("Device tree and device pages"), |ui| {
        let lang = state
            .output_languages(&d.values.languages)
            .languages
            .first()
            .cloned()
            .unwrap_or_else(|| state.lang.clone());
        crate::pdf_device_ui::device_tabs(state, ui, i, &mut d.values.device_pages, &lang);
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.export_pdf(d) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::device_pages::{Area, Target};
    use seized_core::page::PageType;
    use seized_geom::pt;

    fn texts(p: &Prepared) -> Vec<String> {
        p.content
            .items
            .iter()
            .filter_map(|it| it.text.as_ref().map(|t| t.lines.join(" ")))
            .collect()
    }

    #[test]
    fn device_pages_and_the_device_tree_reach_the_device() {
        // PAGE-044 acceptance: a device in the tree opens its page with all three areas;
        // PAGE-049: an empty property's line is left out; PAGE-048: an area switched off is
        // not output.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut ids = Vec::new();
        for (x, number) in [(100.0, 1), (200.0, 4)] {
            ids.push(
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    "IEC_Symbol",
                    number,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap(),
            );
        }
        s.set_property(
            &ids,
            seized_core::identifier::Block::Device.key(),
            0,
            Some(Value::Text("K1".into())),
        )
        .unwrap();
        let text = seized_core::value::MlText::single(s.lang.clone(), "Contactor");
        s.set_property(
            &ids[..1],
            seized_core::function::FUNCTION_TEXT_KEY,
            0,
            Some(Value::MlText(text)),
        )
        .unwrap();
        let mut scheme = PdfScheme::default();
        scheme.device_pages.tree = true;
        scheme.device_pages.generate = true;
        let languages = s.output_languages("");
        let out = s.device_output(&scheme, &languages).unwrap();
        assert_eq!(out.sheets.len(), 1, "one device, one sheet");
        let sheet = &out.sheets[0];
        assert_eq!(
            out.pages_of.get(&ids[0]),
            Some(&sheet.id),
            "the coil is main"
        );
        let t = texts(sheet);
        for want in [
            "-K1",
            "Device properties",
            "Contactor",
            "Part properties",
            "References",
        ] {
            assert!(t.iter().any(|x| x.contains(want)), "{want} in {t:?}");
        }
        assert!(
            !t.iter().any(|x| x.contains("Object description")),
            "empty values are left out: {t:?}"
        );
        // The header jumps to the coil; each placement is referenced and jumps to it.
        let to_page: Vec<ObjectId> = sheet.jumps.iter().map(|j| j.page).collect();
        assert_eq!(to_page, [page, page, page]);
        // The tree: the device and its representation type open the device page, the
        // functions their placements.
        let device = out
            .tree
            .iter()
            .find(|b| b.path.last().is_some_and(|l| l == "-K1"))
            .unwrap();
        assert_eq!(device.page, sheet.id);
        assert_eq!(out.tree.iter().filter(|b| b.page == page).count(), 2);
        // The core tree says the same.
        let ctx = s.derived().unwrap();
        let pages = seized_core::device_pages::pages(
            &ctx,
            &scheme.device_pages,
            &seized_core::device_pages::Names {
                languages: &languages.languages,
                term: &|t: &str| t.to_string(),
            },
        );
        let tree = seized_core::device_pages::tree(&ctx, &pages, &|t: &str| t.to_string());
        assert!(matches!(tree[0].target, Target::DevicePage(m) if m == ids[0]));
        drop(ctx);
        // The part properties area switched off.
        for a in &mut scheme.device_pages.areas {
            if a.area == Area::PartProperties {
                a.on = false;
            }
        }
        let out = s.device_output(&scheme, &languages).unwrap();
        assert!(
            !texts(&out.sheets[0])
                .iter()
                .any(|x| x.contains("Part properties"))
        );
        // Without device pages the tree reaches the placements only.
        scheme.device_pages.generate = false;
        let out = s.device_output(&scheme, &languages).unwrap();
        assert!(out.sheets.is_empty());
        assert!(out.tree.iter().all(|b| b.page == page));
        // The PDF: the schematic page, then the device page, with both trees of bookmarks.
        scheme.device_pages.generate = true;
        let mut d = s.pdf_dialog();
        d.values = scheme;
        d.entire_project = true;
        d.file = tmp.path().join("out.pdf").display().to_string();
        let (file, n) = s.export_pdf(&d).unwrap();
        assert_eq!(n, 1, "one project page");
        let bytes = std::fs::read(file).unwrap();
        let count = |what: &[u8]| bytes.windows(what.len()).filter(|w| *w == what).count();
        assert_eq!(
            count(b"/Type/Pages/Count 2/"),
            1,
            "the project page and the device page"
        );
        assert_eq!(count(b"/Title(Devices)"), 1);
        assert_eq!(count(b"/Title(Device pages)"), 1);
    }

    #[test]
    fn the_device_configuration_survives_the_scheme() {
        let mut v = PdfScheme::default();
        v.device_pages.generate = true;
        v.device_pages.up_to_level = 3;
        v.device_pages.areas.reverse();
        let back = PdfScheme::from_values(&v.to_values());
        assert_eq!(back, v);
    }

    #[test]
    fn the_project_s_pdf_languages_stand_in_for_an_empty_list() {
        // PAGE-050 acceptance: an alternative list [German, English] outputs in that order.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            seized_core::translation::PDF_LANGUAGES_SETTING,
            Value::Text("de, en".into()),
        )
        .unwrap();
        let l = s.output_languages("");
        assert_eq!(
            l.languages,
            [
                seized_core::value::Lang::new("de"),
                seized_core::value::Lang::new("en")
            ]
        );
        assert_eq!(
            s.output_languages("fr").languages,
            [seized_core::value::Lang::new("fr")],
            "the scheme's own list first"
        );
    }
}
