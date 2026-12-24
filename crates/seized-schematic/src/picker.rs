//! Native file and folder dialogs, behind a trait so tests never open one (T1.8).

use std::path::{Path, PathBuf};

/// What a file dialog asks for: decides the name filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// Ribbon customization (TOML, UI-028).
    Ribbon,
    /// A ribbon command's own image (UI-029).
    Svg,
    /// Settings of the settings dialog's pages (UI-044).
    SettingsPages,
    /// A settings exchange file (API-026).
    SettingsXml,
    /// A script (ADR-0093).
    Script,
    /// A plugin, a WebAssembly module (ADR-0096).
    Plugin,
    /// An add-on's descriptor (API-005).
    Addon,
    /// A file exported for external editing (PRJ-062).
    ExternalEdit,
    /// A project exchange file (PRJ-011).
    ProjectExchange,
    /// An arrangement container (DEV-041, ADR-0103).
    Arrangements,
    /// Basic project (PRJ-003), or a backup as the basis of a new project (PRJ-006).
    BasicProject,
    /// Any file, e.g. the document of an external document page (PAGE-011).
    Document,
    /// An XML list (project management, PRJ-021).
    Xml,
    /// A layer configuration (TOML, PDAT-020).
    Layers,
    /// A raster image (GED-043).
    Image,
    /// A PDF file (PAGE-045).
    Pdf,
    /// DXF and DWG drawings (PAGE-029).
    Cad,
    /// 3D models to import (P3D-048).
    Step,
    /// A symbol library exchange file (MD-016, ADR-0029).
    SymbolLibrary,
    /// A symbol exchange file (MD-022).
    Symbol,
    /// A named scheme exported as TOML: numbering formats (NUM-023), strip editor columns
    /// (TRM-036).
    Scheme,
    /// A parts database (PART-002, ADR-0064).
    PartsDatabase,
    /// A project management database (PRJ-016).
    ManagementDatabase,
    /// A parts exchange file: archive, XML or CSV (PART-036, ADR-0072).
    PartsExchange,
    /// Files of an ECLASS dictionary release, XML or CSV (PART-039).
    EclassDictionary,
    /// A text log (MD-044: the messages of a form check).
    Log,
    /// The configuration of Generate PLC schematic (TOML, PLC-053).
    PlcGeneration,
    /// A plot frame file (PRJ-007: the standard plot frame from any folder).
    PlotFrame,
    /// The device list: XML, CSV or text (FUN-023).
    DeviceList,
    /// The bill of materials exchanged as a workbook or CSV (PDAT-032).
    BillOfMaterials,
    /// A spreadsheet template (RPT-042).
    Workbook,
    Ifc,
    /// A system message log file (RPT-014).
    SystemLog,
    /// A table: a workbook or CSV (P3D-047: IFC property sets).
    Table,
    /// A table as delimited text (PRE-037).
    TextTable,
    /// A CSV file.
    Csv,
    /// The network tool's settings (SYS-016).
    Json,
    /// A nailboard's or cable drawing's template (HDOC-009).
    HarnessTemplate,
    /// A window, symbol or page macro (MAC-001, ADR-0086).
    Macro,
    /// A pre-planning macro (PRE-019).
    PreplanningMacro,
    /// A dictionary (TRN-001, ADR-0091).
    Dictionary,
    /// A dictionary exchange file or missing-word list (TRN-014).
    DictionaryExchange,
    /// A hose line exchange file: tab-separated Unicode text (FLU-042).
    HoseLines,
    /// A wire harness exchange file (CAB-072, CAB-074).
    HarnessExchange,
    /// What the integration hub reads: an exchange file or a project (HWS-047).
    HubSource,
    /// A complex entity of a harness document (HWS-034).
    ComplexEntity,
    /// Task filter configurations (HWS-037).
    TaskFilters,
    /// Model variables (ECA-033).
    ModelVariables,
    /// Model data of the configurator (ECM-030).
    ModelExchange,
    /// Configurator projects and their templates (ECM-006).
    Imx,
    ExcelWorkbook,
    /// How an import is transformed: a stylesheet or a schema file (ECM-006).
    ImportScheme,
    /// 3D models a harness window reads, and those it writes (HLIB-055, HPRJ-041).
    Model3d,
    Model3dExport,
    /// A page for the browser (HPRJ-051).
    Html,
    /// A harness library export file (HLIB-009).
    HarnessLibrary,
    /// A library connection (HPRJ-016).
    HarnessConnection,
    /// A workspace, workdesk or cablespace as a file (HPRJ-049).
    HarnessDocument,
    /// A template of a harness project (HPRJ-008).
    HarnessProjectTemplate,
    /// A template of an import into a harness document, with its extension (HPRJ-043).
    HarnessImportTemplate(&'static [&'static str]),
    /// A project backup (HPRJ-012).
    ProjectBackup,
    /// A text or CSV file of parts, its header or template file (HLIB-013).
    PartsText,
    /// A library of the project generator (BLD-006).
    GeneratorLibrary,
    /// A configuration of the project generator (BLD-026, BLD-027).
    GeneratorConfiguration,
}

impl FileKind {
    fn filter(self) -> (&'static str, &'static [&'static str]) {
        match self {
            FileKind::Ribbon => ("TOML", &["toml"]),
            FileKind::Step => ("STEP", &["step", "stp"]),
            FileKind::Model3d => ("3D model", seized_io::mesh_formats::READ),
            FileKind::Model3dExport => ("3D model", seized_io::mesh_formats::WRITTEN),
            FileKind::Html => ("HTML", &["html", "htm"]),
            FileKind::Svg => ("SVG image", &["svg"]),
            FileKind::SettingsPages => ("Settings", &["toml"]),
            FileKind::SettingsXml => ("Settings", &["xml"]),
            FileKind::Script => ("Script", &["rhai"]),
            FileKind::Plugin => ("Plugin", &["wasm"]),
            FileKind::Addon => ("Add-on descriptor", &["toml"]),
            FileKind::ExternalEdit => ("External editing", &["xlsx", "xlsm", "txt", "xml"]),
            FileKind::ProjectExchange => ("Project exchange", &["sschx"]),
            FileKind::Arrangements => (
                "Property arrangements",
                &[seized_core::project_arrangements::CONTAINER_EXT],
            ),
            FileKind::BasicProject => (
                "Seized Schematic basic project or backup",
                &[
                    seized_store::basic_project::BASIC_EXT,
                    seized_store::backup::BACKUP_EXT,
                ],
            ),
            FileKind::Document => ("All files", &["*"]),
            FileKind::Xml => ("XML", &["xml"]),
            FileKind::Layers => ("Layer configuration", &["toml"]),
            FileKind::Image => ("Images", seized_store::images::EXTENSIONS),
            FileKind::Pdf => ("PDF", &["pdf"]),
            FileKind::Cad => ("DXF/DWG", &["dxf", "dwg"]),
            FileKind::SymbolLibrary => (
                "Seized Schematic symbol library",
                &[seized_core::symbol::EXCHANGE_EXTENSION],
            ),
            FileKind::Symbol => ("Seized Schematic symbol", &["toml"]),
            FileKind::Scheme => ("Scheme", &["toml"]),
            FileKind::PartsExchange => ("Parts exchange", &["spa", "xml", "csv"]),
            FileKind::EclassDictionary => ("ECLASS dictionary", &["xml", "csv"]),
            FileKind::Log => ("Log", &["txt", "log"]),
            FileKind::PlcGeneration => ("PLC generation configuration", &["toml"]),
            FileKind::DeviceList => ("Device list", &["xml", "csv", "txt"]),
            FileKind::BillOfMaterials => ("Bill of materials", &["xlsx", "csv"]),
            FileKind::Workbook => ("Workbook", &["xlsx", "xlsm"]),
            FileKind::Ifc => ("IFC", &["ifc"]),
            FileKind::SystemLog => ("System message log", &["db"]),
            FileKind::Table => ("Table", &["xlsx", "xlsm", "csv"]),
            FileKind::TextTable => ("Text file", &["txt", "csv"]),
            FileKind::Csv => ("CSV", &["csv"]),
            FileKind::Json => ("JSON", &["json"]),
            FileKind::HarnessTemplate => ("Drawing template", &["json"]),
            FileKind::ModelVariables => ("Model variables", &["mdv"]),
            FileKind::ModelExchange => (
                "Model exchange file",
                &[seized_core::config_exchange::EXTENSION],
            ),
            FileKind::Imx => ("IMX", &["imx"]),
            FileKind::ExcelWorkbook => ("Excel", &["xls", "xlsx", "xlsm"]),
            FileKind::ImportScheme => ("Stylesheet or schema", &["xsl", "xslt", "xml"]),
            FileKind::Macro => (
                "Seized Schematic macro",
                &["sschwm", "sschsm", "sschpm", "sschlm"],
            ),
            FileKind::PreplanningMacro => (
                "Seized Schematic pre-planning macro",
                &[seized_store::preplanning_macro::EXTENSION],
            ),
            FileKind::PlotFrame => (
                "Seized Schematic plot frame",
                &[seized_core::plot_frame::EXTENSION],
            ),
            FileKind::DictionaryExchange => (
                "Dictionary exchange",
                &[
                    seized_store::dictionary_exchange::XML_EXTENSION,
                    seized_store::dictionary_exchange::TEXT_EXTENSION,
                ],
            ),
            FileKind::HoseLines => ("Hose lines (tab-separated Unicode text)", &["txt"]),
            FileKind::HarnessExchange => ("Wire harness exchange", &["json"]),
            FileKind::HubSource => (
                "Project or exchange file",
                &[seized_store::project_file::PROJECT_EXT, "json"],
            ),
            FileKind::ComplexEntity => (
                "Complex entity",
                &[seized_core::harness_complex::FILE_EXTENSION],
            ),
            FileKind::TaskFilters => (
                "Task filters",
                &[seized_core::harness_tasks::FILTER_EXTENSION],
            ),
            FileKind::HarnessConnection => ("Library connection", &["toml"]),
            FileKind::HarnessDocument => ("3D document", &["json"]),
            FileKind::HarnessImportTemplate(extension) => ("Import template", extension),
            FileKind::HarnessProjectTemplate => (
                "Project template",
                &[seized_store::harness_files::TEMPLATE_EXT],
            ),
            FileKind::ProjectBackup => ("Project backup", &[seized_store::backup::BACKUP_EXT]),
            FileKind::HarnessLibrary => (
                "Harness library export",
                &[seized_core::harness_library_exchange::EXTENSION],
            ),
            FileKind::GeneratorLibrary => {
                ("Generator library", &[crate::bld_area_ui::LIBRARY_FILE_EXT])
            }
            FileKind::GeneratorConfiguration => ("Configuration", &["xlsx", "xml"]),
            FileKind::PartsText => ("Text and CSV files", &["txt", "csv"]),
            FileKind::Dictionary => (
                "Seized Schematic dictionary",
                &[seized_core::dictionary::EXTENSION],
            ),
            FileKind::ManagementDatabase => ("Project management database", &["db"]),
            FileKind::PartsDatabase => (
                "Seized Schematic parts database",
                &[seized_store::parts_store::EXTENSION],
            ),
        }
    }
}

pub trait FilePicker {
    /// Asks for an existing project file (`*.ssch`).
    fn pick_project(&self, start: &Path) -> Option<PathBuf>;
    /// Asks for a folder.
    fn pick_folder(&self, start: &Path) -> Option<PathBuf>;
    /// Asks where to save a file of `kind`, suggesting `name`.
    fn save_file(&self, start: &Path, name: &str, kind: FileKind) -> Option<PathBuf>;
    /// Asks for an existing file of `kind`.
    fn open_file(&self, start: &Path, kind: FileKind) -> Option<PathBuf>;
    /// Asks for one or more existing files of `kind`.
    fn open_files(&self, start: &Path, kind: FileKind) -> Vec<PathBuf>;
    /// Asks for an existing file matching one of `masks` (`*.csv`), the first chosen at
    /// first (ECU-009).
    fn open_file_masks(&self, start: &Path, masks: &[String]) -> Option<PathBuf>;
}

/// The extension a mask like `*.csv` names, if it names one.
fn mask_extension(mask: &str) -> Option<&str> {
    mask.trim()
        .rsplit_once("*.")
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty() && *e != "*")
}

/// Operating-system dialogs (XDG portal on Linux).
pub struct NativePicker;

impl FilePicker for NativePicker {
    fn pick_project(&self, start: &Path) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_directory(start)
            .add_filter(
                "Seized Schematic project",
                &[seized_store::project_file::PROJECT_EXT],
            )
            .pick_file()
    }

    fn pick_folder(&self, start: &Path) -> Option<PathBuf> {
        rfd::FileDialog::new().set_directory(start).pick_folder()
    }

    fn save_file(&self, start: &Path, name: &str, kind: FileKind) -> Option<PathBuf> {
        let (filter, exts) = kind.filter();
        rfd::FileDialog::new()
            .set_directory(start)
            .set_file_name(name)
            .add_filter(filter, exts)
            .save_file()
    }

    fn open_file(&self, start: &Path, kind: FileKind) -> Option<PathBuf> {
        let (filter, exts) = kind.filter();
        rfd::FileDialog::new()
            .set_directory(start)
            .add_filter(filter, exts)
            .pick_file()
    }

    fn open_files(&self, start: &Path, kind: FileKind) -> Vec<PathBuf> {
        let (filter, exts) = kind.filter();
        rfd::FileDialog::new()
            .set_directory(start)
            .add_filter(filter, exts)
            .pick_files()
            .unwrap_or_default()
    }

    fn open_file_masks(&self, start: &Path, masks: &[String]) -> Option<PathBuf> {
        let mut d = rfd::FileDialog::new().set_directory(start);
        for m in masks {
            if let Some(e) = mask_extension(m) {
                d = d.add_filter(m.trim(), &[e]);
            }
        }
        d.pick_file()
    }
}

/// The open-file requests a [`NoPicker`] was asked, shared with whoever set it up: their
/// folder and masks (none for a request by file kind).
pub type Asked = std::sync::Arc<std::sync::Mutex<Vec<(PathBuf, Vec<String>)>>>;

/// Never shows a dialog; returns preset answers (tests, headless use).
#[derive(Default)]
pub struct NoPicker {
    pub project: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    /// Answer to save and open file requests.
    pub file: Option<PathBuf>,
    /// Answer to requests for several files; empty: the single file, if any.
    pub files: Vec<PathBuf>,
    /// The open-file requests asked: their folder and masks.
    pub asked: Asked,
}

impl FilePicker for NoPicker {
    fn pick_project(&self, _start: &Path) -> Option<PathBuf> {
        self.project.clone()
    }

    fn pick_folder(&self, _start: &Path) -> Option<PathBuf> {
        self.folder.clone()
    }

    fn save_file(&self, _start: &Path, _name: &str, _kind: FileKind) -> Option<PathBuf> {
        self.file.clone()
    }

    fn open_file(&self, start: &Path, _kind: FileKind) -> Option<PathBuf> {
        if let Ok(mut a) = self.asked.lock() {
            a.push((start.to_path_buf(), Vec::new()));
        }
        self.file.clone()
    }

    fn open_files(&self, _start: &Path, _kind: FileKind) -> Vec<PathBuf> {
        if self.files.is_empty() {
            self.file.iter().cloned().collect()
        } else {
            self.files.clone()
        }
    }

    fn open_file_masks(&self, start: &Path, masks: &[String]) -> Option<PathBuf> {
        if let Ok(mut a) = self.asked.lock() {
            a.push((start.to_path_buf(), masks.to_vec()));
        }
        self.file.clone()
    }
}
