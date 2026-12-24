//! DXF and DWG export (T2.26; spec PAGE-028, PAGE-032..038, PDAT-022; ADR-0017): the export
//! dialog, the DXF/DWG schemes with their mapping tables, and DWG through the converter.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::format::LineType;
use seized_core::harness_exchange_prefs as exchange;
use seized_core::object::ObjectId;
use seized_core::page::PageRef;
use seized_core::scheme::SchemeSet;
use seized_core::value::Value;
use seized_io::dxf::{self, Maps};

use crate::i18n::I18n;
use crate::output_ui::file_name;
use crate::state::AppState;

/// Scheme group of DXF/DWG exchange.
pub const SCHEME_GROUP: &str = "exchange.dxf";

/// The setting naming the DWG converter (ADR-0017).
pub const CONVERTER_SETTING: &str = "user.exchange.dwg_converter";

/// How exported files are named (PAGE-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    Number,
    PageName,
    Properties,
}

/// How exported files are put in folders (PAGE-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folders {
    /// One folder named after the project.
    None,
    /// A folder per structure identifier below it.
    Tree,
    /// Folders made of properties ("/" nests them).
    Properties,
}

/// What a DXF/DWG scheme holds (PAGE-032..038).
#[derive(Debug, Clone, PartialEq)]
pub struct DxfScheme {
    pub version: String,
    pub dwg: bool,
    pub output_dir: String,
    pub page_filter: String,
    pub naming: Naming,
    /// Placeholders `{page:key}` and `{project:key}` with free text between.
    pub name_format: String,
    pub folders: Folders,
    pub folder_format: String,
    /// Images copied into an Images folder next to the files and referenced relatively.
    pub copy_images: bool,
    /// One CAD block per placed symbol, its properties as attributes; off: plain graphics
    /// (PAGE-039).
    pub symbol_blocks: bool,
    /// Attributes of properties not placed on the page written too, invisible (PAGE-039).
    pub invisible_attributes: bool,
    /// The plot frame as a block, and on report pages the form's graphics (PAGE-039).
    pub frame_blocks: bool,
    pub form_blocks: bool,
    pub maps: Maps,
    pub import: ImportOptions,
}

/// Where an imported drawing's limits come from (PAGE-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limits {
    /// The smallest rectangle around all coordinates.
    Coordinates,
    /// The drawing's header, when it has sensible limits; else all coordinates.
    Header,
    /// The largest element (a drawing's own frame), so stray far-off elements do not count.
    Largest,
}

impl Limits {
    pub const ALL: [Limits; 3] = [Limits::Coordinates, Limits::Header, Limits::Largest];

    pub fn key(self) -> &'static str {
        match self {
            Limits::Coordinates => "coordinates",
            Limits::Header => "header",
            Limits::Largest => "largest",
        }
    }

    pub fn from_key(k: &str) -> Option<Limits> {
        Limits::ALL.into_iter().find(|l| l.key() == k)
    }

    pub fn label(self) -> &'static str {
        match self {
            Limits::Coordinates => "From all coordinates",
            Limits::Header => "From the drawing header",
            Limits::Largest => "From the largest element",
        }
    }

    /// The limits of drawing `d`.
    pub fn of(self, d: &dxf::Imported) -> Option<(seized_geom::Point, seized_geom::Point)> {
        match self {
            Limits::Coordinates => None,
            Limits::Header => d.header,
            Limits::Largest => d.largest(),
        }
        .or_else(|| d.bounds())
    }
}

/// The choice of limits, as radio buttons.
pub fn limits_ui(ui: &mut egui::Ui, i: &I18n, limits: &mut Limits) {
    ui.horizontal(|ui| {
        ui.label(i.tr("Drawing limits"));
        for l in Limits::ALL {
            ui.radio_value(limits, l, i.tr(l.label()));
        }
    });
}

/// The Import tab (PAGE-034).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportOptions {
    /// Where the file chooser starts (path variables allowed).
    pub dir: String,
    /// Files sorted by the numbers in their names (else alphanumerically).
    pub numeric: bool,
    pub start_page: i64,
    pub increment: i64,
    /// Elements on frozen or hidden layers are left out.
    pub ignore_hidden: bool,
    /// Show the formatting options before importing.
    pub scaling_dialog: bool,
    /// Where the drawing's limits come from.
    pub limits: Limits,
    /// Without the dialog: these factors, the drawing's lower left at `position`.
    pub factor: (f64, f64),
    pub position: (f64, f64),
    /// Large drawings at 1:1, the page scale set to hold them (site plans).
    pub adapt_page_scale: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        ImportOptions {
            dir: String::new(),
            numeric: true,
            start_page: 1,
            increment: 1,
            ignore_hidden: true,
            scaling_dialog: true,
            limits: Limits::Coordinates,
            factor: (1.0, 1.0),
            position: (0.0, 0.0),
            adapt_page_scale: true,
        }
    }
}

impl Default for DxfScheme {
    fn default() -> Self {
        DxfScheme {
            version: "R2018".into(),
            dwg: false,
            output_dir: String::new(),
            page_filter: String::new(),
            naming: Naming::PageName,
            name_format: "{page:page_name}".into(),
            folders: Folders::None,
            folder_format: String::new(),
            copy_images: true,
            symbol_blocks: false,
            invisible_attributes: true,
            frame_blocks: false,
            form_blocks: false,
            maps: Maps::default(),
            import: ImportOptions::default(),
        }
    }
}

/// `key=value` lines.
fn lines_of<K: Ord, V>(text: &str, parse: impl Fn(&str, &str) -> Option<(K, V)>) -> BTreeMap<K, V> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter_map(|(k, v)| parse(k.trim(), v.trim()))
        .collect()
}

impl DxfScheme {
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        let t = |s: String| Value::Text(s);
        let join = |rows: Vec<String>| t(rows.join("\n"));
        BTreeMap::from([
            ("version".into(), t(self.version.clone())),
            ("dwg".into(), Value::Bool(self.dwg)),
            ("output_dir".into(), t(self.output_dir.clone())),
            ("page_filter".into(), t(self.page_filter.clone())),
            (
                "naming".into(),
                t(match self.naming {
                    Naming::Number => "number",
                    Naming::PageName => "page",
                    Naming::Properties => "properties",
                }
                .into()),
            ),
            ("name_format".into(), t(self.name_format.clone())),
            (
                "folders".into(),
                t(match self.folders {
                    Folders::None => "none",
                    Folders::Tree => "tree",
                    Folders::Properties => "properties",
                }
                .into()),
            ),
            ("folder_format".into(), t(self.folder_format.clone())),
            ("copy_images".into(), Value::Bool(self.copy_images)),
            ("symbol_blocks".into(), Value::Bool(self.symbol_blocks)),
            ("frame_blocks".into(), Value::Bool(self.frame_blocks)),
            ("form_blocks".into(), Value::Bool(self.form_blocks)),
            (
                "invisible_attributes".into(),
                Value::Bool(self.invisible_attributes),
            ),
            (
                "attributes".into(),
                join(
                    self.maps
                        .attributes
                        .iter()
                        .map(|((e, k), (t, p))| format!("{e}.{k}={t};{p}"))
                        .collect(),
                ),
            ),
            (
                "layers".into(),
                join(
                    self.maps
                        .layers
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect(),
                ),
            ),
            (
                "colors".into(),
                join(
                    self.maps
                        .colors
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect(),
                ),
            ),
            (
                "fonts".into(),
                join(
                    self.maps
                        .fonts
                        .iter()
                        .map(|(k, (f, s))| format!("{k}={f};{s}"))
                        .collect(),
                ),
            ),
            ("import_dir".into(), t(self.import.dir.clone())),
            ("import_numeric".into(), Value::Bool(self.import.numeric)),
            ("import_start".into(), Value::Int(self.import.start_page)),
            ("import_increment".into(), Value::Int(self.import.increment)),
            (
                "import_ignore_hidden".into(),
                Value::Bool(self.import.ignore_hidden),
            ),
            (
                "import_dialog".into(),
                Value::Bool(self.import.scaling_dialog),
            ),
            ("import_limits".into(), t(self.import.limits.key().into())),
            ("import_factor_x".into(), Value::Dec(self.import.factor.0)),
            ("import_factor_y".into(), Value::Dec(self.import.factor.1)),
            ("import_x".into(), Value::Dec(self.import.position.0)),
            ("import_y".into(), Value::Dec(self.import.position.1)),
            (
                "import_adapt_scale".into(),
                Value::Bool(self.import.adapt_page_scale),
            ),
            (
                "line_types".into(),
                join(
                    self.maps
                        .line_types
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect(),
                ),
            ),
        ])
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Self {
        let d = DxfScheme::default();
        let text = |k: &str| v.get(k).and_then(Value::as_text).map(str::to_string);
        let flag = |k: &str, default: bool| v.get(k).and_then(Value::as_bool).unwrap_or(default);
        DxfScheme {
            version: text("version")
                .filter(|s| dxf::VERSIONS.iter().any(|(n, _)| n == s))
                .unwrap_or(d.version),
            dwg: flag("dwg", false),
            output_dir: text("output_dir").unwrap_or_default(),
            page_filter: text("page_filter").unwrap_or_default(),
            naming: match text("naming").as_deref() {
                Some("number") => Naming::Number,
                Some("properties") => Naming::Properties,
                _ => Naming::PageName,
            },
            name_format: text("name_format").unwrap_or(d.name_format),
            folders: match text("folders").as_deref() {
                Some("tree") => Folders::Tree,
                Some("properties") => Folders::Properties,
                _ => Folders::None,
            },
            folder_format: text("folder_format").unwrap_or_default(),
            copy_images: flag("copy_images", true),
            symbol_blocks: flag("symbol_blocks", d.symbol_blocks),
            frame_blocks: flag("frame_blocks", d.frame_blocks),
            form_blocks: flag("form_blocks", d.form_blocks),
            invisible_attributes: flag("invisible_attributes", d.invisible_attributes),
            import: {
                let i = ImportOptions::default();
                let int = |k: &str, d: i64| v.get(k).and_then(Value::as_int).unwrap_or(d);
                let dec = |k: &str, d: f64| v.get(k).and_then(Value::as_dec).unwrap_or(d);
                ImportOptions {
                    dir: text("import_dir").unwrap_or_default(),
                    numeric: flag("import_numeric", i.numeric),
                    start_page: int("import_start", i.start_page).clamp(1, 99_999),
                    increment: int("import_increment", i.increment).max(1),
                    ignore_hidden: flag("import_ignore_hidden", i.ignore_hidden),
                    scaling_dialog: flag("import_dialog", i.scaling_dialog),
                    limits: text("import_limits")
                        .and_then(|k| Limits::from_key(&k))
                        .unwrap_or(i.limits),
                    factor: (dec("import_factor_x", 1.0), dec("import_factor_y", 1.0)),
                    position: (dec("import_x", 0.0), dec("import_y", 0.0)),
                    adapt_page_scale: flag("import_adapt_scale", i.adapt_page_scale),
                }
            },
            maps: Maps {
                layers: lines_of(&text("layers").unwrap_or_default(), |k, v| {
                    Some((k.to_string(), v.to_string()))
                }),
                colors: lines_of(&text("colors").unwrap_or_default(), |k, v| {
                    Some((k.parse().ok()?, v.parse().ok()?))
                }),
                fonts: lines_of(&text("fonts").unwrap_or_default(), |k, v| {
                    let (f, s) = v.split_once(';').unwrap_or((v, "100"));
                    Some((k.to_string(), (f.to_string(), s.parse().unwrap_or(100.0))))
                }),
                line_types: lines_of(&text("line_types").unwrap_or_default(), |k, v| {
                    Some((k.to_string(), v.to_string()))
                }),
                attributes: lines_of(&text("attributes").unwrap_or_default(), |k, v| {
                    let (element, key) = k.split_once('.')?;
                    let (tag, prompt) = v.split_once(';').unwrap_or((v, ""));
                    Some((
                        (element.to_string(), key.to_string()),
                        (tag.to_string(), prompt.to_string()),
                    ))
                }),
            },
        }
    }
}

/// The shipped DXF/DWG scheme.
pub fn default_schemes() -> SchemeSet {
    SchemeSet::new(SCHEME_GROUP, DxfScheme::default().to_values())
}

/// The DXF/DWG export dialog (PAGE-028), and the scheme being edited in its tabs.
#[derive(Debug, Clone, PartialEq)]
pub struct DxfDialog {
    pub scheme: String,
    /// Name typed for New, Copy and Import.
    pub name: String,
    pub values: DxfScheme,
    pub dir: String,
    /// File name of a single page; empty: by the scheme's naming.
    pub file: String,
    pub entire_project: bool,
    /// The scheme's tabs are shown (PAGE-032).
    pub editing: bool,
    pub tab: usize,
    pub error: Option<String>,
}

impl AppState {
    fn dxf_dir_for(&self, s: &DxfScheme) -> String {
        let Some(p) = &self.project else {
            return String::new();
        };
        if s.output_dir.trim().is_empty() {
            return seized_store::documents::documents_dir(&p.path)
                .display()
                .to_string();
        }
        self.project_path_vars()
            .expand(s.output_dir.trim())
            .unwrap_or_else(|_| s.output_dir.trim().to_string())
    }

    pub fn dxf_dialog(&self) -> DxfDialog {
        let scheme = seized_core::scheme::DEFAULT_SCHEME.to_string();
        let values = self
            .dxf_schemes
            .get(&scheme)
            .map(|s| DxfScheme::from_values(&s.values))
            .unwrap_or_default();
        DxfDialog {
            dir: self.dxf_dir_for(&values),
            scheme,
            name: String::new(),
            values,
            file: String::new(),
            entire_project: false,
            editing: false,
            tab: 0,
            error: None,
        }
    }

    /// Writes one DXF (or DWG) per page (PAGE-028, PAGE-033); returns the files.
    pub fn export_dxf(&mut self, d: &DxfDialog) -> Result<Vec<PathBuf>, String> {
        self.update_reports_for_output()?;
        let s = &d.values;
        let ids = self.export_pages(d.entire_project, &s.page_filter)?;
        if ids.is_empty() {
            return Err(self.i18n.tr("No pages to export").to_string());
        }
        let converter = self.settings.text(CONVERTER_SETTING);
        if s.dwg && converter.trim().is_empty() {
            return Err(self
                .i18n
                .tr("DWG needs a converter: set it in the settings (Interfaces)")
                .to_string());
        }
        let version = dxf::VERSIONS
            .iter()
            .find(|(n, _)| *n == s.version)
            .map_or(dxf::VERSIONS[6].1, |(_, v)| *v);
        let ext = if s.dwg { "dwg" } else { "dxf" };
        let base = PathBuf::from(d.dir.trim());
        let project_dir = base.join(file_name(&self.project_name()));
        let prepared = self.prepare_output(&ids, false)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let layers: Vec<dxf::LayerInfo> = seized_core::layers::Layers::of(doc)
            .iter()
            .map(|l| dxf::LayerInfo {
                id: l.id,
                name: l.name.clone(),
                color: l.color,
                visible: l.visible,
                print: l.print,
            })
            .collect();
        let fmt = self.display_format();
        let project_obj = self.project.as_ref().and_then(|p| doc.get(p.root));
        let vars = self.project_path_vars();
        let project_path = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        // Where each page goes.
        let mut targets = Vec::new();
        let mut numbers = 0usize;
        for (id, p) in ids.iter().zip(&prepared) {
            let page = doc.get(*id).ok_or("a page is gone")?;
            if ids.len() == 1 && !d.file.trim().is_empty() {
                let f = d.file.trim();
                let has_ext = Path::new(f).extension().is_some();
                targets.push(base.join(if has_ext {
                    f.to_string()
                } else {
                    format!("{f}.{ext}")
                }));
                continue;
            }
            let dir = match s.folders {
                Folders::None => project_dir.clone(),
                Folders::Tree => {
                    let pr = PageRef(page);
                    self.page_structure
                        .identifying
                        .iter()
                        .filter_map(|b| {
                            let v = pr.0.text(b.key());
                            (!v.is_empty())
                                .then(|| format!("{}{v}", self.page_structure.syntax.sign(*b)))
                        })
                        .fold(project_dir.clone(), |dir, level| {
                            dir.join(file_name(&level))
                        })
                }
                Folders::Properties => seized_core::qr::fill_placeholders(
                    &s.folder_format,
                    Some(page),
                    project_obj,
                    &fmt,
                )
                .split('/')
                .filter(|l| !l.trim().is_empty())
                .fold(project_dir.clone(), |dir, level| dir.join(file_name(level))),
            };
            // HDOC-067: a nailboard's or cable drawing's file is told apart from a page's.
            let drawing = seized_core::harness_nailboard::of_page(doc, *id).is_some();
            let name = match s.naming {
                Naming::PageName if drawing => {
                    file_name(&seized_core::harness_exchange_prefs::file_name_2d(
                        &self.settings,
                        p.full_name.trim_start_matches('/'),
                    ))
                }
                Naming::PageName => file_name(p.full_name.trim_start_matches('/')),
                Naming::Properties => file_name(&seized_core::qr::fill_placeholders(
                    &s.name_format,
                    Some(page),
                    project_obj,
                    &fmt,
                )),
                Naming::Number => {
                    // The next number with no file of its name (PAGE-028).
                    loop {
                        numbers += 1;
                        if !dir.join(format!("{numbers}.{ext}")).exists() {
                            break numbers.to_string();
                        }
                    }
                }
            };
            targets.push(dir.join(format!("{name}.{ext}")));
        }
        self.progress.expect(prepared.len());
        // Written once all are drawn: a cancelled export leaves no file behind (MCP-012).
        let mut files = Vec::new();
        for (p, target) in prepared.iter().zip(&targets) {
            let dir = target.parent().unwrap_or(Path::new(".")).to_path_buf();
            let fonts: HashMap<ObjectId, String> = p
                .fonts
                .iter()
                .filter_map(|(id, k)| Some((*id, k.family.clone()?)))
                .collect();
            let blocks = self
                .session()
                .map(|doc_s| {
                    let doc = &doc_s.doc;
                    // PAGE-039: a report page's form graphics in a block named after its form.
                    let form = doc.get(p.id).map(|pg| {
                        let n = pg.text("form_name");
                        (
                            pg.id,
                            if n.is_empty() {
                                "Form".to_string()
                            } else {
                                n.to_string()
                            },
                        )
                    });
                    p.content
                        .items
                        .iter()
                        .filter_map(|it| {
                            if let Some((id, name)) =
                                seized_core::groups::named_block_of(doc, it.id)
                            {
                                return Some((it.id, (id, name.to_string())));
                            }
                            let o = doc.get(it.id)?;
                            let (page, name) = form.clone()?;
                            (s.form_blocks
                                && matches!(
                                    o.get(seized_core::report::FORM_GRAPHIC_KEY),
                                    Some(Value::Bool(true))
                                ))
                            .then_some((it.id, (page, name)))
                        })
                        .collect()
                })
                .unwrap_or_default();
            // PAGE-039: each placed symbol as a block with its properties as attributes.
            let symbols = if s.symbol_blocks
                && let Some(ctx) = self.derived()
            {
                let i18n = &self.i18n;
                let mut ids: Vec<ObjectId> = p.content.items.iter().map(|it| it.id).collect();
                ids.dedup();
                ids.iter()
                    .filter_map(|id| {
                        let f = ctx.doc.get(*id)?;
                        let block =
                            dxf::symbol_block(&ctx, f, &s.maps, &|d| i18n.tr(&d.name).to_string())?;
                        Some((*id, block))
                    })
                    .collect()
            } else {
                HashMap::new()
            };
            let page = dxf::ExportPage {
                content: &p.content,
                frame: Some(&p.frame),
                layers: &layers,
                fonts,
                blocks,
                symbols,
                invisible_attributes: s.invisible_attributes,
                frame_block: s.frame_blocks,
                exact_text_colors: self.board_of_page(p.id).is_some()
                    && !self.settings.bool(exchange::INDEXED_COLORS_SETTING),
            };
            // PAGE-033: images copied next to the files and referenced relatively, or by
            // their full path.
            let mut image = |reference: &str| -> Option<dxf::ImageRef> {
                let file = seized_store::images::resolve(&project_path, reference, &vars);
                let (w, h) = image::image_dimensions(&file).ok()?;
                if !s.copy_images {
                    return Some((file.display().to_string(), w, h));
                }
                let name = file.file_name()?.to_string_lossy().into_owned();
                let images = dir.join("Images");
                std::fs::create_dir_all(&images).ok()?;
                std::fs::copy(&file, images.join(&name)).ok()?;
                Some((format!("Images/{name}"), w, h))
            };
            let bytes = dxf::export(&page, version, &s.maps, &mut image)?;
            let bytes = if s.dwg {
                let name = target.with_extension("dxf");
                let name = name
                    .file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default();
                oda_convert(&converter, &name, &bytes, "DWG", &s.version)?
            } else {
                bytes
            };
            files.push((target.clone(), bytes));
            self.progress.step(&p.full_name)?;
        }
        let written = crate::output_ui::write_files(files)?;
        self.status = format!("Exported {} file(s) to {}", written.len(), base.display());
        Ok(written)
    }
}

/// The ODA File Converter (ADR-0017) run on one file: `name` (with its extension) holding
/// `bytes` becomes `to` ("DWG" or "DXF") of `version` (e.g. "R2018"). Its command line
/// takes an input and an output folder, so the file passes through a scratch folder.
pub(crate) fn oda_convert(
    converter: &str,
    name: &str,
    bytes: &[u8],
    to: &str,
    version: &str,
) -> Result<Vec<u8>, String> {
    let work = std::env::temp_dir().join(format!(
        "seized-schematic-oda-{}-{}",
        std::process::id(),
        ObjectId::new()
    ));
    let (input, output) = (work.join("in"), work.join("out"));
    let run = || -> Result<Vec<u8>, String> {
        std::fs::create_dir_all(&input).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
        let path = Path::new(name);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "drawing".into());
        let from = path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default();
        std::fs::write(input.join(format!("{stem}.{}", from.to_lowercase())), bytes)
            .map_err(|e| e.to_string())?;
        let acad = format!("ACAD{}", version.trim_start_matches('R'));
        let status = std::process::Command::new(converter)
            .arg(&input)
            .arg(&output)
            .arg(&acad)
            .args([to, "0", "1", &format!("*.{from}")])
            .status()
            .map_err(|e| format!("{converter}: {e}"))?;
        let made = output.join(format!("{stem}.{}", to.to_lowercase()));
        if status.success() && made.is_file() {
            std::fs::read(&made).map_err(|e| e.to_string())
        } else {
            Err(format!("the converter did not make {}", made.display()))
        }
    };
    let result = run();
    let _ = std::fs::remove_dir_all(&work);
    result
}

const TABS: [&str; 7] = [
    "Export",
    "Import",
    "Layers",
    "Colours",
    "Fonts",
    "Line types",
    "Attributes",
];

/// The dialog (PAGE-028) with the scheme's tabs (PAGE-032); true when it closes.
pub fn dxf_dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut DxfDialog) -> bool {
    use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    if let Some(cmd) = scheme_bar(ui, i, "dxf_scheme", &state.dxf_schemes, &d.scheme) {
        let current = d.values.to_values();
        let config_root = state.config.root.clone();
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.dxf_schemes,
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
                    .dxf_schemes
                    .get(&n)
                    .map(|s| DxfScheme::from_values(&s.values))
                    .unwrap_or_default();
                d.dir = state.dxf_dir_for(&d.values);
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                state.save_user_schemes(&state.dxf_schemes)?;
            }
            Ok(())
        });
        d.error = result.err();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
        ui.toggle_value(&mut d.editing, i.tr("Edit scheme…"));
    });
    ui.separator();
    if d.editing {
        tab_bar(ui, i, &mut d.tab);
        ui.separator();
        scheme_tab(state, ui, i, d.tab, &mut d.values);
        ui.separator();
    }
    let single = state.selection_len() == 1 && !d.entire_project;
    egui::Grid::new("dxf_export").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Source"));
        ui.label(state.project_name()).labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Output directory"));
        let vars = state.project_path_vars();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut d.dir).desired_width(320.0))
                .labelled_by(l.id);
            crate::widgets::path_variable_menu(ui, i, &vars, &mut d.dir);
        });
        ui.end_row();
        let l = ui.label(i.tr("File name"));
        ui.add_enabled(single, egui::TextEdit::singleline(&mut d.file))
            .labelled_by(l.id);
        ui.end_row();
    });
    ui.checkbox(&mut d.entire_project, i.tr("Apply to entire project"));
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.export_dxf(d) {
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

/// Tab `tab` of the scheme (PAGE-032).
pub fn scheme_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, tab: usize, s: &mut DxfScheme) {
    match tab {
        1 => import_tab(ui, i, &state.project_path_vars(), &mut s.import),
        2 => layers_tab(state, ui, i, &mut s.maps),
        3 => colors_tab(ui, i, &mut s.maps),
        4 => fonts_tab(ui, i, &mut s.maps),
        5 => line_types_tab(ui, i, &mut s.maps),
        6 => attributes_tab(ui, i, &mut s.maps),
        _ => export_tab(state, ui, i, s),
    }
}

/// The scheme's tab bar.
pub fn tab_bar(ui: &mut egui::Ui, i: &I18n, tab: &mut usize) {
    ui.horizontal(|ui| {
        for (k, t) in TABS.iter().enumerate() {
            ui.selectable_value(tab, k, i.tr(t));
        }
    });
}

/// The Import tab (PAGE-034).
fn import_tab(
    ui: &mut egui::Ui,
    i: &I18n,
    vars: &seized_core::settings::PathVars,
    o: &mut ImportOptions,
) {
    egui::Grid::new("dxf_import_tab")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Initial directory"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut o.dir).labelled_by(l.id);
                crate::widgets::path_variable_menu(ui, i, vars, &mut o.dir);
            });
            ui.end_row();
            let l = ui.label(i.tr("Sorting"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut o.numeric, true, i.tr("Numeric"));
                ui.radio_value(&mut o.numeric, false, i.tr("Alphanumeric"));
            })
            .response
            .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Start page"));
            ui.add(egui::DragValue::new(&mut o.start_page).range(1..=99_999))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Increment"));
            ui.add(egui::DragValue::new(&mut o.increment).range(1..=1000))
                .labelled_by(l.id);
            ui.end_row();
        });
    ui.checkbox(
        &mut o.ignore_hidden,
        i.tr("Ignore frozen and hidden layers"),
    );
    ui.checkbox(&mut o.scaling_dialog, i.tr("Scaling dialog"));
    ui.add_enabled_ui(o.scaling_dialog, |ui| limits_ui(ui, i, &mut o.limits));
    ui.add_enabled_ui(!o.scaling_dialog, |ui| {
        ui.horizontal(|ui| {
            ui.label(i.tr("Fixed scaling"));
            let l = ui.label(i.tr("Horizontal"));
            ui.add(
                egui::DragValue::new(&mut o.factor.0)
                    .speed(0.01)
                    .range(0.0001..=10000.0),
            )
            .labelled_by(l.id);
            let l = ui.label(i.tr("Vertical"));
            ui.add(
                egui::DragValue::new(&mut o.factor.1)
                    .speed(0.01)
                    .range(0.0001..=10000.0),
            )
            .labelled_by(l.id);
        });
        ui.horizontal(|ui| {
            ui.label(i.tr("Lower left"));
            let l = ui.label("X");
            ui.add(egui::DragValue::new(&mut o.position.0).suffix(" mm"))
                .labelled_by(l.id);
            let l = ui.label("Y");
            ui.add(egui::DragValue::new(&mut o.position.1).suffix(" mm"))
                .labelled_by(l.id);
        });
    });
    ui.checkbox(&mut o.adapt_page_scale, i.tr("Adapt page scale"));
}

/// The Export tab (PAGE-033).
fn export_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, s: &mut DxfScheme) {
    egui::Grid::new("dxf_export_tab")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("File type"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.dwg, false, "DXF");
                ui.radio_value(&mut s.dwg, true, "DWG");
            })
            .response
            .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Version"));
            egui::ComboBox::from_id_salt("dxf_version")
                .selected_text(&s.version)
                .show_ui(ui, |ui| {
                    for (n, _) in dxf::VERSIONS {
                        ui.selectable_value(&mut s.version, n.to_string(), n);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Output directory"));
            let vars = state.project_path_vars();
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut s.output_dir).labelled_by(l.id);
                crate::widgets::path_variable_menu(ui, i, &vars, &mut s.output_dir);
            });
            ui.end_row();
            let l = ui.label(i.tr("Page filter"));
            let none = i.tr("- Not activated -").to_string();
            egui::ComboBox::from_id_salt("dxf_filter")
                .selected_text(if s.page_filter.is_empty() {
                    none.clone()
                } else {
                    s.page_filter.clone()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.page_filter, String::new(), &none);
                    for f in state.page_filter.schemes.names() {
                        ui.selectable_value(&mut s.page_filter, f.to_string(), f);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Generate file names"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.naming, Naming::Number, i.tr("Consecutive number"));
                ui.radio_value(&mut s.naming, Naming::PageName, i.tr("Page names"));
                ui.radio_value(&mut s.naming, Naming::Properties, i.tr("From properties"));
            })
            .response
            .labelled_by(l.id);
            ui.end_row();
            if s.naming == Naming::Properties {
                let l = ui.label(i.tr("File name format"));
                ui.text_edit_singleline(&mut s.name_format)
                    .labelled_by(l.id);
                ui.end_row();
            }
            let l = ui.label(i.tr("Generate subdirectories"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.folders, Folders::None, i.tr("None"));
                ui.radio_value(&mut s.folders, Folders::Tree, i.tr("From page tree"));
                ui.radio_value(&mut s.folders, Folders::Properties, i.tr("From properties"));
            })
            .response
            .labelled_by(l.id);
            ui.end_row();
            if s.folders == Folders::Properties {
                let l = ui.label(i.tr("Folder format"));
                ui.text_edit_singleline(&mut s.folder_format)
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    ui.checkbox(
        &mut s.copy_images,
        i.tr("Copy image files to output directory"),
    );
    // PAGE-039: block definition.
    ui.checkbox(&mut s.symbol_blocks, i.tr("One block per placed symbol"))
        .on_hover_text(i.tr(
            "Off: symbols are written as plain graphics. On: as blocks with their properties as attributes",
        ));
    ui.add_enabled(
        s.symbol_blocks,
        egui::Checkbox::new(
            &mut s.invisible_attributes,
            i.tr("Export invisible attributes"),
        ),
    )
    .on_hover_text(i.tr("Properties not placed on the page are written as invisible attributes"));
    ui.checkbox(&mut s.frame_blocks, i.tr("Block for plot frames"));
    ui.checkbox(&mut s.form_blocks, i.tr("Block for standard forms"))
        .on_hover_text(
            i.tr("The graphics of a report page's form in one block named after the form"),
        );
    ui.weak(i.tr(
        "Formats use {page:property} and {project:property}; \"/\" in a folder format nests folders.",
    ));
}

/// A table of text pairs with remove buttons and an add row.
fn pairs_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    titles: [&str; 2],
    rows: &mut Vec<(String, String)>,
) {
    let mut remove = None;
    egui::Grid::new(id)
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr(titles[0]));
            ui.strong(i.tr(titles[1]));
            ui.end_row();
            for (k, (a, b)) in rows.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(a).desired_width(160.0))
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::TextInput,
                            true,
                            format!("{} {k}", i.tr(titles[0])),
                        )
                    });
                ui.add(egui::TextEdit::singleline(b).desired_width(160.0))
                    .widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::TextInput,
                            true,
                            format!("{} {k}", i.tr(titles[1])),
                        )
                    });
                if crate::icons::icon_button(ui, crate::icons::ui::REMOVE, i.tr("Remove")).clicked()
                {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        rows.remove(k);
    }
    if ui.button(i.tr("Add")).clicked() {
        rows.push(Default::default());
    }
}

/// The Layers tab (PAGE-035, PDAT-022): internal layer, description, CAD name.
fn layers_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, m: &mut Maps) {
    let mut rows: Vec<(String, String)> = m.layers.clone().into_iter().collect();
    if ui.button(i.tr("Add all layers")).clicked()
        && let Some(s) = state.session()
    {
        for l in seized_core::layers::Layers::of(&s.doc).iter() {
            if !rows.iter().any(|(n, _)| *n == l.name) {
                rows.push((l.name.clone(), l.name.clone()));
            }
        }
    }
    pairs_ui(ui, i, "dxf_layers", ["Layer", "CAD name"], &mut rows);
    m.layers = rows
        .into_iter()
        .filter(|(k, _)| !k.trim().is_empty())
        .collect();
}

/// The Colours tab (PAGE-036): internal colour index to CAD colour number.
fn colors_tab(ui: &mut egui::Ui, i: &I18n, m: &mut Maps) {
    let mut rows: Vec<(String, String)> = m
        .colors
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    pairs_ui(ui, i, "dxf_colors", ["Colour", "CAD colour"], &mut rows);
    m.colors = rows
        .into_iter()
        .filter_map(|(k, v)| Some((k.trim().parse().ok()?, v.trim().parse().ok()?)))
        .collect();
}

/// The Fonts tab (PAGE-037): internal font, CAD font, scale in percent.
fn fonts_tab(ui: &mut egui::Ui, i: &I18n, m: &mut Maps) {
    let mut rows: Vec<(String, String)> = m
        .fonts
        .iter()
        .map(|(k, (f, s))| (k.clone(), format!("{f};{s}")))
        .collect();
    ui.weak(i.tr("CAD font and scale in percent, separated by \";\" (Standard;100). An empty font is the built-in one."));
    pairs_ui(ui, i, "dxf_fonts", ["Font", "CAD font;scale"], &mut rows);
    m.fonts = rows
        .into_iter()
        .map(|(k, v)| {
            let (f, s) = v.split_once(';').unwrap_or((&v, "100"));
            (
                k.trim().to_string(),
                (f.trim().to_string(), s.trim().parse().unwrap_or(100.0)),
            )
        })
        .collect();
}

/// What the Attributes tab is choosing: the category shown, the property picked on the
/// left, and the attribute definition being entered for it.
#[derive(Debug, Clone, Default)]
struct AttributePick {
    category: String,
    /// Shows only properties whose name or key contains it.
    find: String,
    property: Option<String>,
    defining: Option<(String, String, String)>,
}

/// The Attributes tab (PAGE-040): the properties of placed symbols on the left by category,
/// moved right with a designation (the attribute's name in CAD) and a command prompt. A
/// property not listed is still exported, named by its key.
fn attributes_tab(ui: &mut egui::Ui, i: &I18n, m: &mut Maps) {
    let id = egui::Id::unique("dxf_attributes_tab");
    let mut pick: AttributePick = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let registry = seized_core::props::PropertyRegistry::shared();
    let defs: Vec<&seized_core::props::PropertyDef> = registry
        .class(dxf::SYMBOL_ELEMENT)
        .filter(|d| d.value_type != seized_core::value::ValueType::Shape)
        .collect();
    let mut categories: Vec<&str> = defs.iter().map(|d| d.category.as_str()).collect();
    categories.sort_unstable();
    categories.dedup();
    let element = i.tr("Symbol").to_string();
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.strong(i.tr("Available properties"));
        let all = i.tr("All").to_string();
        egui::ComboBox::from_id_salt("dxf_attribute_category")
            .selected_text(if pick.category.is_empty() {
                all.clone()
            } else {
                i.tr(&pick.category).to_string()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut pick.category, String::new(), &all);
                for c in &categories {
                    ui.selectable_value(&mut pick.category, c.to_string(), i.tr(c));
                }
            });
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut pick.find).labelled_by(l.id);
        });
        let find = pick.find.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("dxf_attribute_properties")
            .max_height(260.0)
            .show(ui, |ui| {
                for d in defs
                    .iter()
                    .filter(|d| pick.category.is_empty() || d.category == pick.category)
                    .filter(|d| {
                        find.is_empty()
                            || i.tr(&d.name).to_lowercase().contains(&find)
                            || d.key.contains(&find)
                    })
                {
                    let picked = pick.property.as_deref() == Some(d.key.as_str());
                    if ui.selectable_label(picked, i.tr(&d.name)).clicked() {
                        pick.property = Some(d.key.clone());
                    }
                }
            });
        if ui
            .add_enabled(pick.property.is_some(), egui::Button::new(i.tr("Add >")))
            .clicked()
            && let Some(key) = pick.property.clone()
        {
            let (tag, prompt) = m
                .attributes
                .get(&(dxf::SYMBOL_ELEMENT.to_string(), key.clone()))
                .cloned()
                .unwrap_or_else(|| (dxf::attribute_tag(&key), String::new()));
            pick.defining = Some((key, tag, prompt));
        }
        let ui = &mut cols[1];
        ui.strong(i.tr("Defined attributes"));
        let mut remove = None;
        egui::Grid::new("dxf_attributes_table")
            .num_columns(5)
            .striped(true)
            .show(ui, |ui| {
                for t in ["Element", "Property", "Designation", "Command prompt"] {
                    ui.strong(i.tr(t));
                }
                ui.end_row();
                for ((e, k), (tag, prompt)) in &m.attributes {
                    ui.label(if e == dxf::SYMBOL_ELEMENT {
                        &element
                    } else {
                        e
                    });
                    ui.label(registry.get(e, k).map_or(k.as_str(), |d| i.tr(&d.name)));
                    if ui.link(tag).on_hover_text(i.tr("Edit")).clicked() {
                        pick.defining = Some((k.clone(), tag.clone(), prompt.clone()));
                    }
                    ui.label(prompt);
                    if ui.small_button("x").on_hover_text(i.tr("Remove")).clicked() {
                        remove = Some((e.clone(), k.clone()));
                    }
                    ui.end_row();
                }
            });
        if let Some(k) = remove {
            m.attributes.remove(&k);
        }
    });
    // The attribute definition (PAGE-040).
    if let Some((key, mut tag, mut prompt)) = pick.defining.take() {
        let mut answer = None;
        egui::Window::new(i.tr("Attribute definition"))
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                let name = registry
                    .get(dxf::SYMBOL_ELEMENT, &key)
                    .map_or(key.as_str(), |d| i.tr(&d.name));
                ui.label(format!("{element}: {name}"));
                egui::Grid::new("dxf_attribute_definition")
                    .num_columns(2)
                    .show(ui, |ui| {
                        let l = ui.label(i.tr("Attribute designation"));
                        ui.text_edit_singleline(&mut tag).labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Command prompt"));
                        ui.text_edit_singleline(&mut prompt).labelled_by(l.id);
                        ui.end_row();
                    });
                answer = crate::app::ok_cancel(ui, i, "OK");
            });
        match answer {
            Some(true) => {
                let tag = dxf::attribute_tag(&tag);
                if !tag.is_empty() {
                    m.attributes
                        .insert((dxf::SYMBOL_ELEMENT.to_string(), key), (tag, prompt));
                }
            }
            Some(false) => {}
            None => pick.defining = Some((key, tag, prompt)),
        }
    }
    ui.data_mut(|d| d.insert_temp(id, pick));
}

/// The Line types tab (PAGE-038): each internal line type and its CAD name.
fn line_types_tab(ui: &mut egui::Ui, i: &I18n, m: &mut Maps) {
    use seized_core::format::Choice as _;
    egui::Grid::new("dxf_line_types")
        .num_columns(2)
        .show(ui, |ui| {
            ui.strong(i.tr("Line type"));
            ui.strong(i.tr("CAD line type"));
            ui.end_row();
            for t in [
                LineType::Solid,
                LineType::Dashed,
                LineType::Dotted,
                LineType::DashDot,
                LineType::DashDotDot,
                LineType::LongDash,
            ] {
                let l = ui.label(i.tr(t.name()));
                let key = dxf::line_type_key(t).to_string();
                let mut name = m.line_type(t);
                if ui
                    .text_edit_singleline(&mut name)
                    .labelled_by(l.id)
                    .changed()
                {
                    m.line_types.insert(key, name);
                }
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use dxf_crate::entities::EntityType;

    #[test]
    fn placed_symbols_export_as_blocks_with_mapped_attributes() {
        // PAGE-039 acceptance: with "block per symbol" off, no block references appear;
        // PAGE-040 acceptance: designation TAG for the device tag names its attribute TAG.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s.open_pages()[0];
        s.place_symbol(
            page,
            seized_geom::pt(100.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        let inserts = |file: &Path| {
            let cad = dxf_crate::Drawing::load_file(file).unwrap();
            cad.entities()
                .filter_map(|e| match &e.specific {
                    EntityType::Insert(i) => Some(i.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut d = s.dxf_dialog();
        d.dir = tmp.path().join("cad").display().to_string();
        assert!(!d.values.symbol_blocks, "plain graphics by default");
        let files = s.export_dxf(&d).unwrap();
        assert!(inserts(&files[0]).is_empty());

        d.values.symbol_blocks = true;
        d.values.maps.attributes.insert(
            (dxf::SYMBOL_ELEMENT.into(), "dt_displayed".into()),
            ("TAG".into(), "Device tag".into()),
        );
        // The mapping survives the scheme's storage.
        let stored = DxfScheme::from_values(&d.values.to_values());
        assert_eq!(stored, d.values);
        let files = s.export_dxf(&d).unwrap();
        let ins = inserts(&files[0]);
        assert_eq!(ins.len(), 1);
        let tag = ins[0]
            .attributes()
            .find(|a| a.attribute_tag == "TAG")
            .expect("the device tag named TAG");
        assert!(tag.value.contains('K'), "{}", tag.value);
        assert!(
            ins[0].attributes().any(|a| a.is_invisible()),
            "properties not placed, invisible"
        );
        d.values.invisible_attributes = false;
        let files = s.export_dxf(&d).unwrap();
        assert!(
            inserts(&files[0])[0]
                .attributes()
                .all(|a| !a.is_invisible())
        );
    }
}
