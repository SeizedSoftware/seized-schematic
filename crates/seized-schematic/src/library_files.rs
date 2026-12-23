//! Symbol libraries as files (T3.15; spec MD-015, MD-016, MD-022; ADR-0029): creating a
//! library and its properties, exporting and importing libraries and symbols through
//! exchange files, and copying a library to another grid.

use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;
use eframe::egui;
use seized_core::symbol::{INCH_STEP_MM, LibraryInfo, Scaling, Symbol, SymbolLibrary};
use seized_store::symbol_store;
use std::path::{Path, PathBuf};

/// The New symbol library dialog (MD-015).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewLibraryDialog {
    pub name: String,
    pub description: String,
    pub version: String,
    pub error: Option<String>,
}

/// The library properties dialog (MD-016): description and version editable, the rest
/// shown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PropertiesDialog {
    pub libraries: Vec<String>,
    pub library: String,
    pub info: LibraryInfo,
    pub symbols: usize,
    pub error: Option<String>,
}

/// Choosing the library to print (PAGE-054).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrintLibraryDialog {
    pub libraries: Vec<String>,
    pub library: String,
    pub error: Option<String>,
}

/// Importing a library exchange file under a name (MD-016).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportLibraryDialog {
    pub file: PathBuf,
    pub name: String,
    pub error: Option<String>,
}

/// How copy-and-scale rounds free texts and placements (MD-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rounding {
    #[default]
    None,
    Millimetres,
    Inches,
}

/// The copy-and-scale dialog (MD-016).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScaleDialog {
    pub libraries: Vec<String>,
    pub source: String,
    pub target: String,
    pub grid_mm: f64,
    /// Free texts and placements scaled (else 1:1), by `factor`.
    pub scale_texts: bool,
    pub factor: u32,
    pub rounding: Rounding,
    pub error: Option<String>,
}

/// Exporting symbols, one exchange file each (MD-022).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportSymbolsDialog {
    pub libraries: Vec<String>,
    pub library: String,
    pub symbols: Vec<(u32, String, String)>,
    pub chosen: Vec<u32>,
    pub error: Option<String>,
}

/// Importing a symbol exchange file into a library (MD-022).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportSymbolDialog {
    pub symbol: Box<Symbol>,
    pub libraries: Vec<String>,
    pub target: String,
    pub number: String,
    pub name: String,
    pub description: String,
    pub error: Option<String>,
}

impl AppState {
    /// Creates library `name` in the symbols folder (MD-015): the user and company as its
    /// creator, now as its creation date, the default grid.
    pub fn create_symbol_library(
        &mut self,
        name: &str,
        description: &str,
        version: &str,
    ) -> Result<(), String> {
        let lib = SymbolLibrary {
            name: name.trim().to_string(),
            info: LibraryInfo {
                description: description.trim().to_string(),
                version: version.trim().to_string(),
                creator: self.editor(),
                company: self.settings.text("company.name").to_string(),
                created: self.env.now(),
                ..LibraryInfo::default()
            },
            symbols: Default::default(),
        };
        symbol_store::create(&self.symbols_dir, &lib)?;
        self.status = format!("{} {}", self.i18n.tr("Created symbol library"), lib.name);
        Ok(())
    }

    /// The properties dialog of library `library`, else the first editable one.
    pub fn library_properties_dialog(&mut self, library: Option<&str>) -> PropertiesDialog {
        let libraries = self.editable_libraries();
        let library = library
            .map(str::to_string)
            .or_else(|| libraries.first().cloned())
            .unwrap_or_default();
        let mut d = PropertiesDialog {
            libraries,
            library: library.clone(),
            ..Default::default()
        };
        match self.library_for_editing(&library) {
            Ok(lib) => {
                d.info = lib.info;
                d.symbols = lib.symbols.len();
            }
            Err(e) => d.error = Some(e),
        }
        d
    }

    /// Lays library `library` out on overview pages of the symbol editor's editing project
    /// and opens the print dialog on them (PAGE-054): its preview and printing are the
    /// project pages'.
    pub fn print_symbol_library(&mut self, library: &str) -> Result<(), String> {
        let lib = self.library_for_editing(library)?;
        self.enter_symbol_editor(library)?;
        let (creator, now, st) = self.page_making();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        // A library printed before in this session is laid out afresh.
        let mut changes =
            seized_core::page::delete_pages(doc, &seized_core::symbol_page::overview_pages(doc))
                .map_err(|e| e.to_string())?;
        p.session
            .commit_permanent(std::mem::take(&mut changes))
            .map_err(|e| e.to_string())?;
        let at = seized_core::symbol_page::Opening {
            library,
            grid_mm: lib.info.grid_mm,
            creator: &creator,
            now,
        };
        let (pages, changes) =
            seized_core::symbol_page::overview_changes(&p.session.doc, p.root, &lib, at, &st)?;
        p.session
            .commit_permanent(changes)
            .map_err(|e| e.to_string())?;
        self.open_page(pages[0]);
        self.extra_selection = pages.iter().copied().collect();
        self.dialog = Some(crate::state::Dialog::Print(Box::new(self.print_dialog())));
        Ok(())
    }

    /// Writes the dialog's description and version into the library (MD-016).
    pub fn apply_library_properties(&mut self, d: &PropertiesDialog) -> Result<(), String> {
        let lib = self.library_for_editing(&d.library)?;
        let info = LibraryInfo {
            description: d.info.description.trim().to_string(),
            version: d.info.version.trim().to_string(),
            ..lib.info
        };
        let dir = symbol_store::folder_for_writing(&self.symbols_dir, &d.library)?;
        symbol_store::write_info(&dir, &info)
    }

    /// Writes library `library` as exchange file `file` (MD-016).
    pub fn export_symbol_library(&mut self, library: &str, file: &Path) -> Result<(), String> {
        symbol_store::export_library(&self.symbols_dir, library, file)?;
        self.status = format!("{} {}", self.i18n.tr("Exported to"), file.display());
        Ok(())
    }

    /// Reads exchange file `file` as new library `name` (MD-016).
    pub fn import_symbol_library(&mut self, file: &Path, name: &str) -> Result<(), String> {
        symbol_store::import_library(file, &self.symbols_dir, name.trim())?;
        self.status = format!(
            "{} {}",
            self.i18n.tr("Imported symbol library"),
            name.trim()
        );
        Ok(())
    }

    /// Writes library `source` scaled as new library `target` (MD-016).
    pub fn copy_scale_library(
        &mut self,
        source: &str,
        target: &str,
        scaling: &Scaling,
    ) -> Result<(), String> {
        let now = self.env.now();
        symbol_store::copy_scaled(&self.symbols_dir, source, target.trim(), scaling, now)?;
        self.status = format!(
            "{} {}",
            self.i18n.tr("Created symbol library"),
            target.trim()
        );
        Ok(())
    }

    /// Writes symbols `numbers` of `library` into folder `dir`, one file each (MD-022).
    pub fn export_symbols(
        &mut self,
        library: &str,
        numbers: &[u32],
        dir: &Path,
    ) -> Result<usize, String> {
        if numbers.is_empty() {
            return Err("Choose the symbols to export".into());
        }
        let files = symbol_store::export_symbols(&self.symbols_dir, library, numbers, dir)?;
        self.status = format!("{} {}", files.len(), self.i18n.tr("symbol(s) exported"));
        Ok(files.len())
    }

    /// The Import symbol dialog for exchange file `file`: the first editable library as
    /// target, with its proposals (MD-022).
    pub fn import_symbol_dialog(&mut self, file: &Path) -> Result<ImportSymbolDialog, String> {
        let symbol = symbol_store::read_symbol_file(file)?;
        let libraries = self.editable_libraries();
        let target = libraries
            .first()
            .cloned()
            .ok_or("There is no symbol library to import into")?;
        let mut d = ImportSymbolDialog {
            symbol: Box::new(symbol),
            libraries,
            target: String::new(),
            number: String::new(),
            name: String::new(),
            description: String::new(),
            error: None,
        };
        self.propose_import(&mut d, &target);
        Ok(d)
    }

    /// Fills the dialog's proposals for target `target`: the next free number and the
    /// symbol's name, or "<name> (copy)" when taken there.
    fn propose_import(&self, d: &mut ImportSymbolDialog, target: &str) {
        d.target = target.to_string();
        match self.library_for_editing(target) {
            Ok(lib) => {
                d.number = lib
                    .next_free_number()
                    .map_or_else(String::new, |n| n.to_string());
                d.name = lib.free_name(&d.symbol.name);
                d.description = d.symbol.description.clone();
                d.error = None;
            }
            Err(e) => d.error = Some(e),
        }
    }

    /// Adds the dialog's symbol to its target library as its own file (MD-022).
    pub fn import_symbol(&mut self, d: &ImportSymbolDialog) -> Result<u32, String> {
        let number: u32 = d
            .number
            .trim()
            .parse()
            .map_err(|_| "Enter the symbol's number".to_string())?;
        if d.name.trim().is_empty() {
            return Err("Enter the symbol's name".into());
        }
        let mut lib = self.library_for_editing(&d.target)?;
        lib.copy_in(&d.symbol, number, d.name.trim(), d.description.trim(), true)
            .map_err(|e| e.to_string())?;
        let dir = symbol_store::folder_for_writing(&self.symbols_dir, &d.target)?;
        symbol_store::save_symbol(&dir, &lib.symbols[&number])
            .map_err(|e| format!("Symbol {number}: {e}"))?;
        self.status = format!("{} {} {number}", self.i18n.tr("Imported symbol"), d.target);
        Ok(number)
    }
}

/// A drop-down of `libraries` labelled `label`; true when the choice changed.
fn library_choice(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    label: &str,
    libraries: &[String],
    value: &mut String,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(label));
        egui::ComboBox::from_id_salt(id)
            .selected_text(value.as_str())
            .show_ui(ui, |ui| {
                for name in libraries {
                    if ui.selectable_label(name == value, name).clicked() && name != value {
                        *value = name.clone();
                        changed = true;
                    }
                }
            })
            .response
            .labelled_by(l.id);
    });
    changed
}

/// Shows `error` and the OK and Cancel buttons; on OK runs `apply`, keeping the dialog
/// open with its error when it fails. True when the dialog closes.
fn finish(
    ui: &mut egui::Ui,
    i: &I18n,
    ok: &str,
    error: &mut Option<String>,
    apply: impl FnOnce() -> Result<(), String>,
) -> bool {
    crate::backstage::show_error(ui, error);
    match crate::app::ok_cancel(ui, i, ok) {
        Some(true) => match apply() {
            Ok(()) => true,
            Err(e) => {
                *error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The New symbol library dialog; true when it closes.
pub fn new_library_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut NewLibraryDialog,
) -> bool {
    egui::Grid::new("new_symbol_library")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, value) in [
                ("Name", &mut d.name),
                ("Description", &mut d.description),
                ("Version", &mut d.version),
            ] {
                let l = ui.label(i.tr(label));
                ui.text_edit_singleline(value).labelled_by(l.id);
                ui.end_row();
            }
        });
    let (name, description, version) = (d.name.clone(), d.description.clone(), d.version.clone());
    finish(ui, i, "OK", &mut d.error, || {
        state.create_symbol_library(&name, &description, &version)
    })
}

/// The library properties dialog; true when it closes. Export writes the library shown.
pub fn properties_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PropertiesDialog,
) -> bool {
    let mut library = d.library.clone();
    if library_choice(
        ui,
        i,
        "library_properties_name",
        "Symbol library",
        &d.libraries,
        &mut library,
    ) {
        *d = state.library_properties_dialog(Some(&library));
    }
    let created = if d.info.created == 0 {
        "-".to_string()
    } else {
        seized_core::value::Value::DateTime(d.info.created).display(&state.display_format())
    };
    egui::Grid::new("library_properties")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, value) in [
                ("Description", &mut d.info.description),
                ("Version", &mut d.info.version),
            ] {
                let l = ui.label(i.tr(label));
                ui.text_edit_singleline(value).labelled_by(l.id);
                ui.end_row();
            }
            for (label, value) in [
                ("Creator", d.info.creator.clone()),
                ("Company", d.info.company.clone()),
                ("Created", created),
                ("Grid", format!("{} mm", d.info.grid_mm)),
                ("Number of symbols", d.symbols.to_string()),
            ] {
                ui.label(i.tr(label));
                ui.label(value);
                ui.end_row();
            }
        });
    if ui.button(i.tr("Export…")).clicked() {
        let name = format!("{}.{}", d.library, seized_core::symbol::EXCHANGE_EXTENSION);
        if let Some(file) =
            state
                .picker
                .save_file(&state.projects_dir, &name, FileKind::SymbolLibrary)
            && let Err(e) = state.export_symbol_library(&d.library, &file)
        {
            d.error = Some(e);
        }
    }
    let d2 = d.clone();
    finish(ui, i, "OK", &mut d.error, || {
        state.apply_library_properties(&d2)
    })
}

/// The Print symbol library dialog; true when it closes (the print dialog follows).
pub fn print_library_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PrintLibraryDialog,
) -> bool {
    library_choice(
        ui,
        i,
        "print_library",
        "Symbol library",
        &d.libraries,
        &mut d.library,
    );
    ui.weak(i.tr("The library opens in the symbol editor, laid out on overview pages"));
    let library = d.library.clone();
    finish(ui, i, "OK", &mut d.error, || {
        state.print_symbol_library(&library)
    })
}

/// The Import symbol library dialog; true when it closes.
pub fn import_library_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ImportLibraryDialog,
) -> bool {
    ui.label(d.file.display().to_string());
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    let (file, name) = (d.file.clone(), d.name.clone());
    finish(ui, i, "Import", &mut d.error, || {
        state.import_symbol_library(&file, &name)
    })
}

/// The copy-and-scale dialog; true when it closes.
pub fn scale_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ScaleDialog) -> bool {
    library_choice(
        ui,
        i,
        "scale_source",
        "Source library",
        &d.libraries,
        &mut d.source,
    );
    let source_grid = state
        .library_for_editing(&d.source)
        .map(|l| l.info.grid_mm)
        .ok();
    egui::Grid::new("scale_library")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Source grid"));
            ui.label(source_grid.map_or_else(|| "-".to_string(), |g| format!("{g} mm")));
            ui.end_row();
            let l = ui.label(i.tr("Target library"));
            ui.text_edit_singleline(&mut d.target).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Target grid"));
            ui.add(
                egui::DragValue::new(&mut d.grid_mm)
                    .range(0.1..=100.0)
                    .speed(0.1)
                    .suffix(" mm"),
            )
            .labelled_by(l.id);
            ui.end_row();
        });
    ui.strong(i.tr("Free texts and property placements"));
    ui.radio_value(&mut d.scale_texts, false, i.tr("Do not scale (1:1)"));
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.scale_texts, true, i.tr("Scale by factor"));
        ui.add_enabled(
            d.scale_texts,
            egui::DragValue::new(&mut d.factor).range(1..=100),
        );
    });
    ui.add_enabled_ui(d.scale_texts, |ui| {
        ui.horizontal(|ui| {
            ui.label(i.tr("Round"));
            ui.radio_value(&mut d.rounding, Rounding::None, i.tr("No"));
            ui.radio_value(&mut d.rounding, Rounding::Millimetres, "mm");
            ui.radio_value(&mut d.rounding, Rounding::Inches, i.tr("inch"));
        });
    });
    let scaling = Scaling {
        grid_mm: d.grid_mm,
        text_factor: if d.scale_texts { d.factor } else { 1 },
        round_to: match (d.scale_texts, d.rounding) {
            (true, Rounding::Millimetres) => Some(1.0),
            (true, Rounding::Inches) => Some(INCH_STEP_MM),
            _ => None,
        },
    };
    let (source, target) = (d.source.clone(), d.target.clone());
    finish(ui, i, "OK", &mut d.error, || {
        state.copy_scale_library(&source, &target, &scaling)
    })
}

/// The Export symbols dialog; true when it closes. OK asks for the folder.
pub fn export_symbols_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ExportSymbolsDialog,
) -> bool {
    let mut library = d.library.clone();
    if library_choice(
        ui,
        i,
        "export_symbols_library",
        "Symbol library",
        &d.libraries,
        &mut library,
    ) {
        d.symbols = state.symbol_rows(&library);
        d.library = library;
        d.chosen.clear();
    }
    crate::symbol_editor::symbol_list_ui(
        ui,
        "export_symbol_list",
        &d.symbols,
        &mut d.chosen,
        false,
    );
    let (library, chosen) = (d.library.clone(), d.chosen.clone());
    finish(ui, i, "Export", &mut d.error, || {
        let Some(dir) = state.picker.pick_folder(&state.projects_dir) else {
            return Err("Choose the folder to export to".into());
        };
        state.export_symbols(&library, &chosen, &dir).map(|_| ())
    })
}

/// The Import symbol dialog; true when it closes.
pub fn import_symbol_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ImportSymbolDialog,
) -> bool {
    let mut target = d.target.clone();
    if library_choice(
        ui,
        i,
        "import_symbol_target",
        "Target library",
        &d.libraries,
        &mut target,
    ) {
        state.propose_import(d, &target);
    }
    egui::Grid::new("import_symbol")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, value) in [
                ("Symbol number", &mut d.number),
                ("Symbol name", &mut d.name),
                ("Description", &mut d.description),
            ] {
                let l = ui.label(i.tr(label));
                ui.text_edit_singleline(value).labelled_by(l.id);
                ui.end_row();
            }
        });
    let d2 = d.clone();
    finish(ui, i, "Import", &mut d.error, || {
        state.import_symbol(&d2).map(|_| ())
    })
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::symbol::{Scaling, SymbolLibrary};
    use seized_store::symbol_store;

    #[test]
    fn libraries_and_symbols_go_out_and_come_back() {
        // MD-015, MD-016, MD-022 through the application: a new library records its
        // creator; its properties change; it exports and imports under another name; a
        // symbol exports and imports with a "(copy)" name; a library copies to 2 mm.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.create_symbol_library("Mine", "my symbols", "1").unwrap();
        assert!(s.create_symbol_library("Mine", "", "").is_err(), "exists");
        let mut d = s.library_properties_dialog(Some("Mine"));
        assert_eq!(d.info.creator, s.editor());
        assert_eq!((d.info.version.as_str(), d.symbols), ("1", 0));
        d.info.version = "2".into();
        s.apply_library_properties(&d).unwrap();
        assert_eq!(s.library_properties_dialog(Some("Mine")).info.version, "2");
        // Library exchange.
        let file = tmp.path().join("iec.sschsymx");
        s.export_symbol_library("IEC_Symbol", &file).unwrap();
        s.import_symbol_library(&file, "Imported").unwrap();
        assert!(s.editable_libraries().contains(&"Imported".to_string()));
        // Symbol exchange: coil 1 into Imported, which has it already.
        let out = tmp.path().join("out");
        std::fs::create_dir(&out).unwrap();
        assert_eq!(s.export_symbols("IEC_Symbol", &[1], &out).unwrap(), 1);
        let one = out.join(symbol_store::symbol_file_name("IEC_Symbol", 1));
        let mut d = s.import_symbol_dialog(&one).unwrap();
        s.propose_import(&mut d, "Imported");
        assert_eq!((d.number.as_str(), d.name.as_str()), ("0", "K (copy)"));
        assert_eq!(s.import_symbol(&d).unwrap(), 0);
        let imported =
            symbol_store::load(&symbol_store::library_dir(&s.symbols_dir, "Imported")).unwrap();
        assert_eq!(imported.symbols[&0].variants, imported.symbols[&1].variants);
        // Copy-and-scale.
        let scaling = Scaling {
            grid_mm: 2.0,
            text_factor: 2,
            round_to: None,
        };
        s.copy_scale_library("Imported", "Small", &scaling).unwrap();
        let small = s.library_for_editing("Small").unwrap();
        assert_eq!(small.info.grid_mm, 2.0);
        assert_eq!(small.symbols.len(), imported.symbols.len());
        assert_ne!(small, SymbolLibrary::default());
    }

    #[test]
    fn a_library_prints_on_overview_pages() {
        // PAGE-054: printing a library lays it out on overview pages and prints them through
        // the print dialog, here to a file.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        symbol_store::install_delivered(&symbols).unwrap();
        s.print_symbol_library(seized_core::symbol_starter::NAME)
            .unwrap();
        let Some(crate::state::Dialog::Print(mut d)) = s.dialog.take() else {
            panic!("the print dialog opens")
        };
        assert_eq!(d.which, crate::print_ui::Which::Marked);
        let pages = seized_core::symbol_page::overview_pages(&s.session().unwrap().doc);
        assert!(pages.len() >= 2);
        d.to_file = true;
        let file = tmp.path().join("library.pdf");
        d.file = file.display().to_string();
        let job = s.print(&d).unwrap();
        assert_eq!(job.pages.len(), pages.len());
        assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF"));
        // Printing again lays it out afresh.
        s.print_symbol_library(seized_core::symbol_starter::NAME)
            .unwrap();
        let again = seized_core::symbol_page::overview_pages(&s.session().unwrap().doc);
        assert_eq!(again.len(), pages.len());
        s.close_symbol_editor().unwrap();
    }
}
