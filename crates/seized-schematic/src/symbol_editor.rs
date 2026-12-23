//! The symbol editor (T3.15; spec MD-014…024; ADR-0027): symbols of a library opened as the
//! pages of an editing project beside the real one, edited with the graphical editor's
//! tools, saved back one file per symbol, and the real project current again on closing.

use std::path::PathBuf;

use crate::i18n::I18n;
use crate::state::AppState;
use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::symbol::{MAX_NUMBER, Symbol, SymbolLibrary, Variant, VariantName};
use seized_core::symbol_page;
use seized_store::symbol_store;

/// The symbol editor while symbols are open.
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolEditor {
    pub library: String,
    /// The library's folder, where saving writes.
    pub library_dir: PathBuf,
    /// The editing project's file.
    pub editing: PathBuf,
    /// The project to return to.
    pub real: PathBuf,
    /// Where paging through the symbols stands when it reached a symbol without the variant
    /// paged with (MD-019): that symbol's number and the variant, and the page selected
    /// then; choosing another page ends it.
    pub paging: Option<(u32, VariantName, Option<ObjectId>)>,
}

/// The New symbol dialog (MD-018): library, number (the next free one), name, description.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewSymbolDialog {
    /// The editable libraries, read when the dialog opens.
    pub libraries: Vec<String>,
    pub library: String,
    pub number: String,
    pub name: String,
    pub description: String,
    pub error: Option<String>,
}

/// The symbol properties dialog (MD-018): what applies to every variant of the symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolPropertiesDialog {
    pub number: u32,
    pub name: String,
    pub description: String,
    /// The function definition's key; none for graphics-only symbols (corners, T-nodes).
    pub function: Option<String>,
    pub default_variant: Option<VariantName>,
    pub prevent_placement: bool,
    /// The PCT type whose loops it draws (PRE-044).
    pub pct_type: Option<u32>,
    /// The page scale a topology symbol is sized for (CAB-043); none for other symbols.
    pub topology: Option<f64>,
    /// The symbol's own connection point logic as edited; empty: the definition's.
    pub logic: Vec<seized_core::point_logic::PointLogic>,
    /// The logic dialog, open with its selected cells.
    pub logic_open: Option<Vec<(seized_core::point_logic::Field, usize)>>,
    /// The function definitions dialog, choosing.
    pub choosing: Option<crate::function_definitions_ui::DefinitionsDialog>,
    /// The block property formats placed components take (EDT-049).
    pub block_formats: Vec<seized_core::symbol::SymbolFormat>,
    /// The format editor on one of them, by index.
    pub format_editing: Option<(u16, Box<crate::format_editor::FormatEditor>)>,
    pub error: Option<String>,
}

/// The arrangements of the variant on the selected page (MD-021, ADR-0028).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArrangementsDialog {
    pub page: ObjectId,
    /// The variant's arrangements besides its own placeholders.
    pub names: Vec<String>,
    /// The one the page shows; empty: the variant's own.
    pub shown: String,
    pub default: Option<String>,
    pub new_name: String,
    /// A new arrangement starts as a copy of the one shown, else empty.
    pub copy_shown: bool,
    pub error: Option<String>,
}

/// What the arrangements dialog does to the variant (each one undoable step).
#[derive(Debug, Clone, PartialEq)]
pub enum ArrangementOp {
    /// Show this arrangement; empty: the variant's own placeholders.
    Show(String),
    Add {
        name: String,
        copy_shown: bool,
    },
    Delete(String),
    Default(Option<String>),
}

/// A connection point of the symbol being edited, opened by a double-click (MD-020).
#[derive(Debug, Clone, PartialEq)]
pub struct PointDialog {
    pub id: ObjectId,
    pub number: i64,
    pub direction: seized_core::symbol::Direction,
}

/// The contact image a symbol variant gives its components (MD-021): its alignment and
/// position; how it looks is the project's or the component's.
#[derive(Debug, Clone, PartialEq)]
pub struct ContactImageDialog {
    pub page: ObjectId,
    pub image: Option<seized_core::contact_image::ContactImage>,
}

/// The symbol contact image dialog: none, in path or on component, and its position. True
/// when it closes.
pub fn contact_image_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ContactImageDialog,
) -> bool {
    use seized_core::contact_image::{Alignment, ContactImage};
    use seized_core::format::Choice;
    let mut choice = d.image.as_ref().map(ContactImage::alignment);
    ui.horizontal(|ui| {
        ui.radio_value(&mut choice, None, i.tr("None"));
        for a in Alignment::ALL {
            ui.radio_value(&mut choice, Some(*a), i.tr(a.name()));
        }
    });
    match (choice, d.image.as_mut()) {
        (None, _) => d.image = None,
        (Some(a), Some(c)) => c.alignment = a.code(),
        (Some(a), None) => {
            d.image = Some(ContactImage {
                alignment: a.code(),
                ..ContactImage::default()
            })
        }
    }
    if let Some(c) = d.image.as_mut() {
        ui.checkbox(&mut c.auto, i.tr("Align automatically"));
        ui.add_enabled_ui(!c.auto, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label("X");
                ui.add(egui::DragValue::new(&mut c.offset.0).suffix(" mm"))
                    .labelled_by(l.id);
                let l = ui.label("Y");
                ui.add(egui::DragValue::new(&mut c.offset.1).suffix(" mm"))
                    .labelled_by(l.id);
            });
        });
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let value = d
                .image
                .as_ref()
                .map(|c| seized_core::value::Value::Text(c.to_text()));
            let label = i.tr("Contact image of the symbol").to_string();
            let change = seized_core::command::Change::SetProp {
                id: d.page,
                key: symbol_page::CONTACT_IMAGE_KEY.into(),
                slot: 0,
                value,
            };
            if let Err(e) = state.commit_on_page(d.page, label, vec![change]) {
                state.status = e;
                return false;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// Choosing the property the Place property tool places (MD-021).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlacePropertyDialog {
    pub property: String,
    pub slot: u16,
}

/// The Copy symbols dialog (MD-022).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CopySymbolsDialog {
    pub libraries: Vec<String>,
    pub source: String,
    pub symbols: Vec<(u32, String, String)>,
    pub chosen: Vec<u32>,
    pub target: String,
    /// For a single symbol: its number, name and description in the target.
    pub number: String,
    pub name: String,
    pub description: String,
    /// The symbol and target the three fields were proposed for.
    pub proposed_for: Option<(u32, String)>,
    pub with_variants: bool,
    pub error: Option<String>,
}

/// The New variant dialog (MD-019).
#[derive(Debug, Clone, PartialEq)]
pub struct NewVariantDialog {
    pub number: u32,
    pub existing: Vec<VariantName>,
    pub source: VariantName,
    pub target: VariantName,
    /// Degrees: 0, 90, 180 or 270.
    pub angle: u16,
    pub flip: bool,
    pub turn_designations: bool,
    pub turn_properties: bool,
    pub error: Option<String>,
}

/// Where the symbols of `library` open: on the graphics grid, by `creator` at `now`.
fn opening<'a>(library: &'a str, creator: &'a str, now: i64) -> symbol_page::Opening<'a> {
    symbol_page::Opening {
        library,
        grid_mm: seized_core::PageType::Graphics.default_grid_mm(),
        creator,
        now,
    }
}

/// The Open symbol dialog (MD-017): a library and its symbols, several to open.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OpenSymbolDialog {
    /// The editable libraries, read when the dialog opens.
    pub libraries: Vec<String>,
    /// The chosen library's symbols: number, name, description.
    pub symbols: Vec<(u32, String, String)>,
    pub library: String,
    pub chosen: Vec<u32>,
    pub entry: String,
    pub error: Option<String>,
}

impl AppState {
    fn editing_dir(&self) -> PathBuf {
        self.config.root.join("symbol-editing")
    }

    /// Whether the editing project is the current one.
    pub fn editing_symbols(&self) -> bool {
        match (&self.symbol_editor, &self.project) {
            (Some(e), Some(p)) => p.path == e.editing,
            _ => false,
        }
    }

    /// The libraries that may be edited (not the special ones, DEV-017), the delivered
    /// ones installed first.
    pub fn editable_libraries(&mut self) -> Vec<String> {
        if let Err(e) = symbol_store::install_delivered(&self.symbols_dir) {
            self.report_error(format!(
                "Installing the delivered symbol libraries failed: {e}"
            ));
        }
        symbol_store::available(&self.symbols_dir)
            .into_iter()
            .filter(|n| symbol_store::open_for_editing(&self.symbols_dir, n).is_ok())
            .collect()
    }

    /// The Open symbol dialog, its first library chosen.
    pub fn open_symbol_dialog(&mut self) -> OpenSymbolDialog {
        let mut d = OpenSymbolDialog {
            libraries: self.editable_libraries(),
            ..Default::default()
        };
        if let Some(first) = d.libraries.first().cloned() {
            self.choose_library(&mut d, &first);
        }
        d
    }

    /// Shows library `name`'s symbols in the Open symbol dialog.
    fn choose_library(&self, d: &mut OpenSymbolDialog, name: &str) {
        d.library = name.to_string();
        d.chosen.clear();
        d.symbols = self.symbol_rows(name);
    }

    /// Library `name`'s symbols as (number, name, description), for choosing.
    pub(crate) fn symbol_rows(&self, library: &str) -> Vec<(u32, String, String)> {
        self.library_for_editing(library)
            .map(|lib| {
                lib.symbols
                    .into_values()
                    .map(|s| (s.number, s.name, s.description))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The Copy symbols dialog (MD-022), its first library as source and target.
    pub fn copy_symbols_dialog(&mut self) -> CopySymbolsDialog {
        let libraries = self.editable_libraries();
        let first = libraries.first().cloned().unwrap_or_default();
        CopySymbolsDialog {
            symbols: self.symbol_rows(&first),
            source: first.clone(),
            target: first,
            libraries,
            with_variants: true,
            ..Default::default()
        }
    }

    /// The proposals for copying symbol `number` of `source` into `target` (MD-022): the
    /// next free number and the original name, or "<name> (copy)" when taken there.
    pub fn copy_proposal(
        &self,
        source: &str,
        number: u32,
        target: &str,
    ) -> Result<(u32, String, String), String> {
        let from = self.library_for_editing(source)?;
        let to = self.library_for_editing(target)?;
        let s = from
            .symbols
            .get(&number)
            .ok_or_else(|| format!("{source} has no symbol {number}"))?;
        let free = to
            .next_free_number()
            .ok_or_else(|| format!("{target} has no free symbol number"))?;
        Ok((free, to.free_name(&s.name), s.description.clone()))
    }

    /// Copies symbols `numbers` of library `source` into `target` (MD-022), each written
    /// as its own file; `first` gives the first one's number, name and description, the
    /// others take the proposals. Returns the new numbers.
    pub fn copy_symbols(
        &mut self,
        source: &str,
        numbers: &[u32],
        target: &str,
        first: Option<(u32, String, String)>,
        with_variants: bool,
    ) -> Result<Vec<u32>, String> {
        if numbers.is_empty() {
            return Err("Choose the symbols to copy".into());
        }
        let from = self.library_for_editing(source)?;
        let mut to = self.library_for_editing(target)?;
        let dir = symbol_store::folder_for_writing(&self.symbols_dir, target)?;
        let mut first = first;
        let mut made = Vec::new();
        for n in numbers {
            let s = from
                .symbols
                .get(n)
                .ok_or_else(|| format!("{source} has no symbol {n}"))?;
            let (number, name, description) = match first.take() {
                Some(given) => given,
                None => (
                    to.next_free_number()
                        .ok_or_else(|| format!("{target} has no free symbol number"))?,
                    to.free_name(&s.name),
                    s.description.clone(),
                ),
            };
            if number > MAX_NUMBER {
                return Err(format!("Symbol numbers go from 0 to {MAX_NUMBER}"));
            }
            if name.trim().is_empty() {
                return Err("Enter the symbol's name".into());
            }
            to.copy_in(s, number, name.trim(), description.trim(), with_variants)
                .map_err(|e| e.to_string())?;
            symbol_store::save_symbol(&dir, &to.symbols[&number])
                .map_err(|e| format!("Symbol {number}: {e}"))?;
            made.push(number);
        }
        self.status = format!("{} {}", made.len(), self.i18n.tr("symbol(s) copied"));
        Ok(made)
    }

    /// The New symbol dialog, its first library and that library's next number chosen.
    pub fn new_symbol_dialog(&mut self) -> NewSymbolDialog {
        let libraries = self.editable_libraries();
        let library = libraries.first().cloned().unwrap_or_default();
        NewSymbolDialog {
            number: self.next_symbol_number(&library).to_string(),
            libraries,
            library,
            ..Default::default()
        }
    }

    /// Library `name` as it is on disk, else as delivered, for editing.
    pub fn library_for_editing(&self, name: &str) -> Result<SymbolLibrary, String> {
        symbol_store::open_for_editing(&self.symbols_dir, name)
    }

    /// Makes the editing project for `library` current, creating it beside the open project
    /// (ADR-0027): with the project's settings, the library loaded, and not in the recent
    /// projects.
    pub(crate) fn enter_symbol_editor(&mut self, library: &str) -> Result<(), String> {
        if let Some(e) = &self.symbol_editor {
            if e.library != library {
                return Err(format!(
                    "Symbols of {} are open: close the symbol editor first",
                    e.library
                ));
            }
            let editing = e.editing.clone();
            return self.make_current(&editing);
        }
        let lib = self.library_for_editing(library)?;
        let library_dir = symbol_store::folder_for_writing(&self.symbols_dir, library)?;
        let dir = self.editing_dir();
        let (editing, real) =
            self.create_editing_project(&dir, library, "the symbol editor uses its settings")?;
        self.symbol_editor = Some(SymbolEditor {
            library: library.to_string(),
            library_dir,
            editing,
            real,
            paging: None,
        });
        // A failure from here on leaves no half-made editing project behind.
        if let Err(e) = self.load_edited_library(&lib) {
            let _ = self.close_symbol_editor();
            return Err(e);
        }
        Ok(())
    }

    /// The editing project takes the library being edited.
    fn load_edited_library(&mut self, lib: &SymbolLibrary) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        // A new project may hold the library already (the delivered one): its copies are
        // replaced by the library as it is on disk.
        let changes = match seized_core::project_symbols::libraries(doc)
            .into_iter()
            .find(|l| l.name == lib.name)
        {
            Some(loaded) => seized_core::project_symbols::replace(doc, loaded.id, lib),
            None => seized_core::project_symbols::add(doc, p.root, lib)?.1,
        };
        p.session
            .commit_permanent(changes)
            .map_err(|e| e.to_string())
    }

    /// Opens symbols `numbers` of `library` in the symbol editor, one page per variant
    /// (MD-015, MD-017); the first opens.
    pub fn open_symbols(&mut self, library: &str, numbers: &[u32]) -> Result<(), String> {
        self.enter_symbol_editor(library)?;
        let lib = self.library_for_editing(library)?;
        let mut first = None;
        for n in numbers {
            let doc = &self.session().ok_or("no project is open")?.doc;
            if let Some(page) = symbol_page::page_of(doc, *n, VariantName::A) {
                first.get_or_insert(page);
                continue;
            }
            let symbol = lib
                .symbols
                .get(n)
                .ok_or_else(|| format!("{library} has no symbol {n}"))?;
            let page = self.open_symbol_pages(library, symbol)?;
            first.get_or_insert(page);
        }
        if let Some(page) = first {
            self.open_page(page);
        }
        Ok(())
    }

    /// Who opens editing pages when, and the page structure they are made in.
    pub(crate) fn page_making(&self) -> (String, i64, seized_core::page::PageStructure) {
        (self.editor(), self.env.now(), self.page_structure.clone())
    }

    /// Opens `symbol`'s variants as pages; the first page's id. The editing project's copy
    /// of the symbol becomes `symbol` first: the library may have gained or changed it
    /// since the editor opened (a copy, MD-022).
    fn open_symbol_pages(&mut self, library: &str, symbol: &Symbol) -> Result<ObjectId, String> {
        use seized_core::project_symbols;
        let (creator, now, st) = self.page_making();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut changes = match project_symbols::find(doc, library, symbol.number) {
            Some(_) => project_symbols::update_symbol(doc, library, symbol)?,
            None => vec![project_symbols::add_symbol(doc, library, symbol)?],
        };
        let at = opening(library, &creator, now);
        let (pages, opened) = symbol_page::open_changes(doc, p.root, symbol, at, &st)?;
        changes.extend(opened);
        p.session
            .commit_permanent(changes)
            .map_err(|e| e.to_string())?;
        pages
            .first()
            .copied()
            .ok_or("the symbol has no variant".into())
    }

    /// The number a new symbol of `library` gets: the first free from 0 (MD-018).
    pub fn next_symbol_number(&self, library: &str) -> u32 {
        self.library_for_editing(library)
            .ok()
            .and_then(|l| l.next_free_number())
            .unwrap_or(0)
    }

    /// Creates symbol `number` named `name` in `library` with an empty variant A and opens
    /// it (MD-018); it is written when saved.
    pub fn new_symbol(
        &mut self,
        library: &str,
        number: u32,
        name: &str,
        description: &str,
    ) -> Result<(), String> {
        if number > MAX_NUMBER {
            return Err(format!("Symbol numbers go from 0 to {MAX_NUMBER}"));
        }
        if name.trim().is_empty() {
            return Err("Enter the symbol's name".into());
        }
        let lib = self.library_for_editing(library)?;
        if lib.symbols.contains_key(&number) {
            return Err(format!("{library} has a symbol {number} already"));
        }
        self.enter_symbol_editor(library)?;
        let symbol = Symbol {
            number,
            name: name.trim().to_string(),
            description: description.trim().to_string(),
            function: None,
            point_descriptions: Vec::new(),
            default_variant: None,
            prevent_placement: false,
            logic: Vec::new(),
            arrangements: Vec::new(),
            default_arrangements: Default::default(),
            block_formats: Vec::new(),
            connection: None,
            pct_type: None,
            topology: None,
            variants: [(VariantName::A, Variant::default())].into_iter().collect(),
        };
        let page = self.open_symbol_pages(library, &symbol)?;
        self.open_page(page);
        Ok(())
    }

    /// Writes every open symbol into its library, one file each (MD-018, DEV-017); how many.
    pub fn save_symbols(&mut self) -> Result<usize, String> {
        self.check_master_data_right()?;
        let e = self
            .symbol_editor
            .clone()
            .ok_or("the symbol editor is not open")?;
        if !self.editing_symbols() {
            self.make_current(&e.editing)?;
        }
        // MD-024: symbols are checked whenever they are saved.
        self.check_symbols()?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut n = 0;
        for number in symbol_page::open_numbers(doc) {
            let symbol = symbol_page::symbol_of(doc, &e.library, number)?;
            symbol_store::save_symbol(&e.library_dir, &symbol)
                .map_err(|err| format!("Symbol {number}: {err}"))?;
            n += 1;
        }
        self.status = format!("{n} {}", self.i18n.tr("symbol(s) saved"));
        Ok(n)
    }

    /// Closes the symbol editor (MD-015): its editing project goes and the project it was
    /// opened from is current again. Saving is the caller's to ask first.
    pub fn close_symbol_editor(&mut self) -> Result<(), String> {
        let e = self
            .symbol_editor
            .take()
            .ok_or("the symbol editor is not open")?;
        let dir = self.editing_dir();
        self.close_editing_project(&e.editing, &e.real, &dir)
    }

    /// The symbol and variant whose editing page is the selected page.
    pub fn current_variant(&self) -> Option<(u32, VariantName)> {
        if !self.editing_symbols() {
            return None;
        }
        let doc = &self.session()?.doc;
        let page = doc.get(self.selected_page?)?;
        symbol_page::parse_page_name(seized_core::page::PageRef(page).name())
    }

    /// Pages to the next (`step` 1) or previous (-1) open symbol, showing the same variant
    /// (MD-019). A symbol without it is reported, and paging goes on from it with that
    /// variant. Stays put at either end.
    pub fn step_symbol(&mut self, step: i64) -> Result<(), String> {
        let selected = self.selected_page;
        let at = self
            .symbol_editor
            .as_ref()
            .and_then(|e| e.paging)
            .filter(|(.., page)| *page == selected)
            .map(|(n, v, _)| (n, v))
            .or_else(|| self.current_variant())
            .ok_or("Open a symbol's page first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let numbers = symbol_page::open_numbers(doc);
        let next = if step > 0 {
            numbers.iter().find(|n| **n > at.0)
        } else {
            numbers.iter().rev().find(|n| **n < at.0)
        };
        let Some(&next) = next else {
            return Ok(());
        };
        let page = symbol_page::page_of(doc, next, at.1);
        let editor = self
            .symbol_editor
            .as_mut()
            .ok_or("the symbol editor is not open")?;
        match page {
            Some(page) => {
                editor.paging = None;
                self.open_page(page);
            }
            None => {
                editor.paging = Some((next, at.1, selected));
                self.status = format!(
                    "{} {next}: {} {}",
                    self.i18n.tr("Symbol"),
                    self.i18n.tr("variant not available:"),
                    at.1.label()
                );
            }
        }
        Ok(())
    }

    /// The symbol whose editing page is the selected page.
    pub fn current_symbol(&self) -> Option<u32> {
        self.current_variant().map(|(n, _)| n)
    }

    /// The New variant dialog for the symbol being edited (MD-019); none when it has every
    /// variant.
    pub fn new_variant_dialog(&self) -> Result<NewVariantDialog, String> {
        let (number, variant) = self.current_variant().ok_or("Open a symbol's page first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let existing = symbol_page::variants_of(doc, number);
        let target = VariantName::LETTERS
            .into_iter()
            .find(|v| !existing.contains(v))
            .ok_or("The symbol has every variant")?;
        Ok(NewVariantDialog {
            number,
            existing,
            source: variant,
            target,
            angle: 0,
            flip: false,
            turn_designations: true,
            turn_properties: false,
            error: None,
        })
    }

    /// Adds a variant to symbol `number` on a page of its own, which opens (MD-019);
    /// undoable.
    pub fn new_variant(&mut self, number: u32, d: symbol_page::Derivation) -> Result<(), String> {
        let e = self
            .symbol_editor
            .clone()
            .ok_or("the symbol editor is not open")?;
        let (creator, now, st) = self.page_making();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let at = opening(&e.library, &creator, now);
        let (page, changes) =
            symbol_page::new_variant_changes(&p.session.doc, p.root, number, d, at, &st)?;
        p.session
            .commit(&format!("New variant {}", d.target.label()), changes)
            .map_err(|e| e.to_string())?;
        self.open_page(page);
        Ok(())
    }

    /// Asks to delete the variant on the selected page (MD-019): its page goes, after
    /// confirmation.
    pub fn delete_variant(&mut self) -> Result<(), String> {
        let (number, variant) = self.current_variant().ok_or("Open a symbol's page first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let page = symbol_page::deletable_variant(doc, number, variant)?;
        self.confirm_delete_pages(vec![page]);
        Ok(())
    }

    /// Numbers the connection points of the selected variant page in `order` (MD-020).
    pub fn number_symbol_points(&mut self, order: symbol_page::Numbering) -> Result<(), String> {
        self.current_variant().ok_or("Open a symbol's page first")?;
        let page = self.selected_page.ok_or("no page is selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = symbol_page::number_points(doc, page, order);
        let label = self.i18n.tr("Number connection points").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The properties dialog of the symbol being edited (MD-018).
    pub fn symbol_properties_dialog(&self) -> Result<SymbolPropertiesDialog, String> {
        let e = self
            .symbol_editor
            .as_ref()
            .ok_or("the symbol editor is not open")?;
        let number = self.current_symbol().ok_or("Open a symbol's page first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = symbol_page::symbol_of(doc, &e.library, number)?;
        Ok(SymbolPropertiesDialog {
            number,
            name: s.name,
            description: s.description,
            function: s.function,
            default_variant: s.default_variant,
            prevent_placement: s.prevent_placement,
            pct_type: s.pct_type,
            topology: s.topology,
            logic: s.logic,
            logic_open: None,
            choosing: None,
            block_formats: s.block_formats,
            format_editing: None,
            error: None,
        })
    }

    /// Gives the symbol the dialog's properties (MD-018).
    pub fn apply_symbol_properties(&mut self, d: &SymbolPropertiesDialog) -> Result<(), String> {
        let e = self
            .symbol_editor
            .clone()
            .ok_or("the symbol editor is not open")?;
        if d.name.trim().is_empty() {
            return Err("Enter the symbol's name".into());
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut s = symbol_page::symbol_of(&p.session.doc, &e.library, d.number)?;
        s.name = d.name.trim().to_string();
        s.description = d.description.trim().to_string();
        s.function = d.function.clone();
        s.default_variant = d.default_variant;
        s.prevent_placement = d.prevent_placement;
        s.pct_type = d.pct_type;
        s.topology = d.topology;
        s.logic = d.logic.clone();
        s.block_formats = d.block_formats.clone();
        let changes = seized_core::project_symbols::update_symbol(&p.session.doc, &e.library, &s)?;
        p.session
            .commit_system("Symbol properties", changes)
            .map_err(|e| e.to_string())
    }

    /// Checks the open symbols (MD-024): repairs what it can as one step, and reports the
    /// rest in the system messages; the messages.
    pub fn check_symbols(&mut self) -> Result<Vec<String>, String> {
        let e = self
            .symbol_editor
            .clone()
            .ok_or("the symbol editor is not open")?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut repairs = Vec::new();
        let mut messages = Vec::new();
        for number in symbol_page::open_numbers(&p.session.doc) {
            let found = symbol_page::check(&p.session.doc, &e.library, number)?;
            repairs.extend(found.repairs);
            messages.extend(
                found
                    .messages
                    .into_iter()
                    .map(|m| format!("{} {number}: {m}", e.library)),
            );
        }
        p.session
            .commit_system("Check symbols", repairs)
            .map_err(|e| e.to_string())?;
        for m in &messages {
            self.report_error(m.clone());
        }
        self.status = if messages.is_empty() {
            self.i18n.tr("The symbols are in order").to_string()
        } else {
            format!(
                "{} {}",
                messages.len(),
                self.i18n.tr("message(s) about the symbols")
            )
        };
        Ok(messages)
    }

    /// The arrangements dialog of the selected variant page (MD-021).
    /// The contact image dialog of the variant page shown (MD-021).
    pub fn contact_image_dialog(&self) -> Result<ContactImageDialog, String> {
        self.current_variant().ok_or("Open a symbol's page first")?;
        let page = self.selected_page.ok_or("no page is selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let image = doc
            .get(page)
            .and_then(|p| p.get(symbol_page::CONTACT_IMAGE_KEY))
            .and_then(seized_core::value::Value::as_text)
            .and_then(|t| toml::from_str(t).ok());
        Ok(ContactImageDialog { page, image })
    }

    pub fn arrangements_dialog(&self) -> Result<ArrangementsDialog, String> {
        let e = self
            .symbol_editor
            .as_ref()
            .ok_or("the symbol editor is not open")?;
        let (number, variant) = self.current_variant().ok_or("Open a symbol's page first")?;
        let page = self.selected_page.ok_or("no page is selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = symbol_page::symbol_of(doc, &e.library, number)?;
        Ok(ArrangementsDialog {
            page,
            names: s
                .arrangement_names(variant)
                .into_iter()
                .map(str::to_string)
                .collect(),
            shown: symbol_page::shown_arrangement(doc, page),
            default: s.default_arrangements.get(&variant).cloned(),
            copy_shown: true,
            ..Default::default()
        })
    }

    /// Applies `op` to the arrangements of the variant on `page` (MD-021, ADR-0028).
    pub fn arrangement_op(&mut self, page: ObjectId, op: &ArrangementOp) -> Result<(), String> {
        let e = self
            .symbol_editor
            .clone()
            .ok_or("the symbol editor is not open")?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let lib = e.library.as_str();
        let (label, changes) = match op {
            ArrangementOp::Show(name) => (
                "Show arrangement",
                symbol_page::switch_arrangement(doc, lib, page, name)?,
            ),
            ArrangementOp::Add { name, copy_shown } => (
                "New arrangement",
                symbol_page::add_arrangement(doc, lib, page, name, *copy_shown)?,
            ),
            ArrangementOp::Delete(name) => (
                "Delete arrangement",
                symbol_page::delete_arrangement(doc, lib, page, name)?,
            ),
            ArrangementOp::Default(name) => (
                "Default arrangement",
                symbol_page::set_default_arrangement(doc, lib, page, name.as_deref())?,
            ),
        };
        // The page's arrangement is the system's to set: it follows the elements.
        p.session
            .commit_system(label, changes)
            .map_err(|e| e.to_string())
    }

    /// The dialog of connection point element `id` (MD-020).
    pub fn point_dialog(&self, id: ObjectId) -> Option<PointDialog> {
        let o = self.session()?.doc.get(id)?;
        (o.class == symbol_page::POINT_CLASS).then(|| PointDialog {
            id,
            number: o
                .get(symbol_page::NUMBER_KEY)
                .and_then(seized_core::value::Value::as_int)
                .unwrap_or(0),
            direction: symbol_page::direction_of(o),
        })
    }

    /// Gives a connection point the dialog's number and direction (MD-020).
    pub fn apply_point_dialog(&mut self, d: &PointDialog) -> Result<(), String> {
        use seized_core::command::Change;
        use seized_core::value::Value;
        if d.number < 1 {
            return Err("Connection points are numbered from 1".into());
        }
        let page = self
            .session()
            .and_then(|s| s.doc.get(d.id))
            .and_then(|o| o.parent)
            .ok_or("the connection point is gone")?;
        let label = self.i18n.tr("Connection point").to_string();
        self.commit_on_page(
            page,
            label,
            vec![
                Change::set(d.id, symbol_page::NUMBER_KEY, Value::Int(d.number)),
                Change::set(
                    d.id,
                    symbol_page::DIRECTION_KEY,
                    symbol_page::direction_value(d.direction),
                ),
            ],
        )
    }

    /// Places property `property` (index `slot`, 0 for a plain one) at `at` on symbol page
    /// `page` (MD-021): the component shows that property there.
    pub fn insert_symbol_property(
        &mut self,
        page: ObjectId,
        at: seized_geom::Point,
        property: &str,
        slot: u16,
    ) -> Result<(), String> {
        let def = seized_core::props::PropertyRegistry::shared()
            .get(seized_core::function::CLASS, property)
            .ok_or_else(|| format!("{property} is not a property of functions"))?;
        if !def.slots.accepts(slot) {
            return Err(format!("{} takes no index {slot}", def.name));
        }
        let label = self.i18n.tr("Place property").to_string();
        let mut change = symbol_page::new_placeholder(page, at, property, slot);
        // MD-020: placed in the rotated view, it is the property's rotated placement.
        if self.settings.bool(symbol_page::SHOW_ROTATED_SETTING)
            && let seized_core::command::Change::Insert(o) = &mut change
        {
            o.props.insert_raw(
                symbol_page::ROTATED_KEY,
                0,
                seized_core::value::Value::Bool(true),
            );
        }
        self.commit_on_page(page, label, vec![change])
    }

    /// A connection point at `at` on symbol page `page`, numbered after the others (MD-020).
    pub fn insert_symbol_point(
        &mut self,
        page: ObjectId,
        at: seized_geom::Point,
        direction: seized_core::symbol::Direction,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let next = doc
            .children(page)
            .filter(|o| o.class == symbol_page::POINT_CLASS)
            .filter_map(|o| {
                o.get(symbol_page::NUMBER_KEY)
                    .and_then(seized_core::value::Value::as_int)
            })
            .max()
            .unwrap_or(0)
            + 1;
        let label = self.i18n.tr("Connection point").to_string();
        self.commit_on_page(
            page,
            label,
            vec![symbol_page::new_point(page, at, direction, next)],
        )
    }
}

/// The Open symbol dialog; true when it closes.
pub fn open_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut OpenSymbolDialog,
) -> bool {
    if d.libraries.is_empty() {
        ui.weak(format!(
            "{} {}",
            i.tr("No symbol library to edit in"),
            state.symbols_dir.display()
        ));
    }
    let l = ui.label(i.tr("Symbol library"));
    let mut picked = None;
    egui::ComboBox::from_id_salt("open_symbol_library")
        .selected_text(&d.library)
        .show_ui(ui, |ui| {
            for name in &d.libraries {
                if ui.selectable_label(*name == d.library, name).clicked() {
                    picked = Some(name.clone());
                }
            }
        })
        .response
        .labelled_by(l.id);
    if let Some(name) = picked {
        state.choose_library(d, &name);
    }
    // MD-017: the direct entry selects the first symbol whose name begins with it.
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Direct entry"));
        let r = ui.text_edit_singleline(&mut d.entry).labelled_by(l.id);
        if r.changed() && !d.entry.is_empty() {
            let typed = d.entry.to_lowercase();
            if let Some((number, ..)) = d
                .symbols
                .iter()
                .find(|(_, name, _)| name.to_lowercase().starts_with(&typed))
            {
                d.chosen = vec![*number];
            }
        }
    });
    symbol_list_ui(
        ui,
        "open_symbol_list",
        &d.symbols,
        &mut d.chosen,
        !d.entry.is_empty(),
    );
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Open") {
        Some(true) => match state.open_symbols(&d.library.clone(), &d.chosen.clone()) {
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

/// The Copy symbols dialog (MD-022); true when it closes.
pub fn copy_symbols_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CopySymbolsDialog,
) -> bool {
    let library_box = |ui: &mut egui::Ui, id: &str, label: &str, value: &mut String| {
        let mut changed = false;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr(label));
            egui::ComboBox::from_id_salt(id)
                .selected_text(value.as_str())
                .show_ui(ui, |ui| {
                    for name in &d.libraries {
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
    };
    let mut source = d.source.clone();
    if library_box(ui, "copy_symbol_source", "Source library", &mut source) {
        d.symbols = state.symbol_rows(&source);
        d.source = source;
        d.chosen.clear();
    }
    symbol_list_ui(ui, "copy_symbol_list", &d.symbols, &mut d.chosen, false);
    let mut target = d.target.clone();
    if library_box(ui, "copy_symbol_target", "Target library", &mut target) {
        d.target = target;
    }
    // One symbol: its number, name and description are proposed and can be changed.
    let single = match d.chosen.as_slice() {
        [n] => Some(*n),
        _ => None,
    };
    if let Some(n) = single {
        if d.proposed_for != Some((n, d.target.clone())) {
            match state.copy_proposal(&d.source, n, &d.target) {
                Ok((number, name, description)) => {
                    d.number = number.to_string();
                    d.name = name;
                    d.description = description;
                    d.error = None;
                }
                Err(e) => d.error = Some(e),
            }
            d.proposed_for = Some((n, d.target.clone()));
        }
        egui::Grid::new("copy_symbol_fields")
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
    } else if d.chosen.len() > 1 {
        ui.weak(i.tr("Each copy takes the next free number and its own name"));
    }
    ui.checkbox(&mut d.with_variants, i.tr("With variants"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Copy") {
        Some(true) => {
            let first = match single {
                Some(_) => match d.number.trim().parse::<u32>() {
                    Ok(n) => Some((n, d.name.clone(), d.description.clone())),
                    Err(_) => {
                        d.error = Some(format!("Symbol numbers go from 0 to {MAX_NUMBER}"));
                        return false;
                    }
                },
                None => None,
            };
            let (source, chosen, target) = (d.source.clone(), d.chosen.clone(), d.target.clone());
            match state.copy_symbols(&source, &chosen, &target, first, d.with_variants) {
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

/// A library's symbols as (number, name, description), `chosen` the selected numbers;
/// Ctrl adds to the selection. `follow` scrolls the selection into view.
pub(crate) fn symbol_list_ui(
    ui: &mut egui::Ui,
    id: &str,
    symbols: &[(u32, String, String)],
    chosen: &mut Vec<u32>,
    follow: bool,
) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(320.0)
        .show(ui, |ui| {
            for (number, name, description) in symbols {
                let on = chosen.contains(number);
                let r = ui.selectable_label(on, format!("{number}  {name}  {description}"));
                if r.clicked() {
                    if ui.input(|inp| inp.modifiers.command) {
                        if on {
                            chosen.retain(|n| n != number);
                        } else {
                            chosen.push(*number);
                        }
                    } else {
                        *chosen = vec![*number];
                    }
                }
                if follow && on {
                    r.scroll_to_me(None);
                }
            }
        });
}

/// The New variant dialog (MD-019); true when it closes.
pub fn new_variant_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut NewVariantDialog,
) -> bool {
    egui::Grid::new("new_variant")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Variant"));
            egui::ComboBox::from_id_salt("new_variant_target")
                .selected_text(d.target.label())
                .show_ui(ui, |ui| {
                    for v in VariantName::LETTERS {
                        if !d.existing.contains(&v) {
                            ui.selectable_value(&mut d.target, v, v.label());
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Source variant"));
            egui::ComboBox::from_id_salt("new_variant_source")
                .selected_text(d.source.label())
                .show_ui(ui, |ui| {
                    for v in &d.existing {
                        ui.selectable_value(&mut d.source, *v, v.label());
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Rotation"));
            ui.horizontal(|ui| {
                for a in [0, 90, 180, 270] {
                    ui.radio_value(&mut d.angle, a, format!("{a}°"));
                }
            });
            ui.end_row();
        });
    ui.checkbox(&mut d.flip, i.tr("Flip the graphic across the Y axis"));
    ui.checkbox(
        &mut d.turn_designations,
        i.tr("Rotate connection point designations"),
    );
    ui.checkbox(&mut d.turn_properties, i.tr("Rotate placed properties"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let derivation = symbol_page::Derivation {
                source: d.source,
                target: d.target,
                angle: f64::from(d.angle),
                flip: d.flip,
                turn_texts: (d.turn_designations, d.turn_properties),
            };
            match state.new_variant(d.number, derivation) {
                Ok(()) => true,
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

/// The arrangements dialog (MD-021); true when it closes. Every change applies at once,
/// as its own undoable step.
pub fn arrangements_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ArrangementsDialog,
) -> bool {
    let mut op = None;
    egui::Grid::new("symbol_arrangements")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Arrangement"));
            ui.strong(i.tr("Default"));
            ui.label("");
            ui.end_row();
            let own = std::iter::once((String::new(), i.tr("Default setting").to_string()));
            let rows = own.chain(d.names.iter().map(|n| (n.clone(), n.clone())));
            for (name, label) in rows {
                if ui.radio(d.shown == name, &label).clicked() && d.shown != name {
                    op = Some(ArrangementOp::Show(name.clone()));
                }
                let is_default = d.default.as_deref().unwrap_or("") == name;
                if ui
                    .radio(is_default, "")
                    .on_hover_text(i.tr("What new components of the variant show"))
                    .clicked()
                    && !is_default
                {
                    op = Some(ArrangementOp::Default(
                        (!name.is_empty()).then(|| name.clone()),
                    ));
                }
                if !name.is_empty() && ui.small_button(i.tr("Delete")).clicked() {
                    op = Some(ArrangementOp::Delete(name.clone()));
                }
                ui.end_row();
            }
        });
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New arrangement"));
        ui.text_edit_singleline(&mut d.new_name).labelled_by(l.id);
        ui.checkbox(&mut d.copy_shown, i.tr("Copy the one shown"));
        if ui
            .add_enabled(
                !d.new_name.trim().is_empty(),
                egui::Button::new(i.tr("Add")),
            )
            .clicked()
        {
            op = Some(ArrangementOp::Add {
                name: d.new_name.trim().to_string(),
                copy_shown: d.copy_shown,
            });
        }
    });
    crate::backstage::show_error(ui, &d.error);
    if let Some(op) = op {
        match state.arrangement_op(d.page, &op) {
            Ok(()) => {
                if let Ok(fresh) = state.arrangements_dialog() {
                    *d = ArrangementsDialog {
                        copy_shown: d.copy_shown,
                        ..fresh
                    };
                }
            }
            Err(e) => d.error = Some(e),
        }
    }
    ui.button(i.tr("Close")).clicked()
}

/// The connection point dialog (MD-020); true when it closes.
pub fn point_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PointDialog,
) -> bool {
    use seized_core::symbol::Direction;
    egui::Grid::new("symbol_point")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Connection point number"));
            ui.add(egui::DragValue::new(&mut d.number).range(1..=9999))
                .labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Direction"));
            ui.horizontal(|ui| {
                for (v, label) in [
                    (Direction::Up, "Up"),
                    (Direction::Down, "Down"),
                    (Direction::Left, "Left"),
                    (Direction::Right, "Right"),
                ] {
                    ui.radio_value(&mut d.direction, v, i.tr(label));
                }
            });
            ui.end_row();
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.apply_point_dialog(d) {
                state.report_error(e);
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The Place property dialog (MD-021): which property, then the tool places it; true
/// when it closes.
pub fn place_property_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PlacePropertyDialog,
) -> bool {
    use seized_core::props::{PropertyRegistry, Slots};
    let reg = PropertyRegistry::shared();
    let mut defs: Vec<_> = reg.listed(seized_core::function::CLASS).collect();
    defs.sort_by_key(|x| i.tr(&x.name).to_lowercase());
    let chosen = reg.get(seized_core::function::CLASS, &d.property);
    egui::Grid::new("place_property")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Property"));
            egui::ComboBox::from_id_salt("place_property_key")
                .selected_text(chosen.map_or("-", |x| i.tr(&x.name)))
                .height(300.0)
                .show_ui(ui, |ui| {
                    for x in &defs {
                        ui.selectable_value(&mut d.property, x.key.clone(), i.tr(&x.name));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let indexed = chosen.is_some_and(|x| x.slots != Slots::Single);
            if indexed && d.slot == 0 {
                d.slot = 1;
            } else if !indexed {
                d.slot = 0;
            }
            // An index only for indexed properties, such as a connection point's designation.
            if indexed {
                let l = ui.label(i.tr("Index"));
                ui.add(egui::DragValue::new(&mut d.slot).range(1..=999))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) if chosen.is_some() => {
            state.start_tool(crate::tools::Tool::SymbolProperty {
                property: d.property.clone(),
                slot: d.slot,
            });
            true
        }
        Some(true) | None => false,
        Some(false) => true,
    }
}

/// The connection point numbering dialog (MD-020); true when it closes.
pub fn numbering_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    order: &mut symbol_page::Numbering,
) -> bool {
    use symbol_page::Numbering;
    ui.radio_value(
        order,
        Numbering::Columns,
        i.tr("Horizontal/vertical: top to bottom, then left to right"),
    );
    ui.radio_value(
        order,
        Numbering::Rows,
        i.tr("Vertical/horizontal: left to right, then top to bottom"),
    );
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.number_symbol_points(*order) {
                state.report_error(e);
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The symbol properties dialog (MD-018); true when it closes.
pub fn properties_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SymbolPropertiesDialog,
) -> bool {
    use seized_core::function_definitions::library as definitions;
    let points = state
        .symbol_editor
        .as_ref()
        .and_then(|e| {
            let doc = &state.session()?.doc;
            symbol_page::symbol_of(doc, &e.library, d.number).ok()
        })
        .map_or(0, |s| s.point_count());
    let def = d.function.as_deref().and_then(|k| definitions().get(k));
    egui::Grid::new("symbol_properties")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Symbol number"));
            ui.label(d.number.to_string());
            ui.end_row();
            for (label, value) in [
                ("Symbol name", &mut d.name),
                ("Description", &mut d.description),
            ] {
                let l = ui.label(i.tr(label));
                ui.text_edit_singleline(value).labelled_by(l.id);
                ui.end_row();
            }
            let l = ui.label(i.tr("Function definition"));
            ui.horizontal(|ui| {
                ui.label(def.map_or("-", |x| x.name()));
                if ui
                    .button("…")
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Choose the function definition"))
                    .clicked()
                {
                    d.choosing = Some(crate::function_definitions_ui::DefinitionsDialog {
                        choosing: true,
                        offer: crate::function_definitions_ui::Offer {
                            min_points: Some(points),
                            ..Default::default()
                        },
                        selected: definitions()
                            .definitions
                            .iter()
                            .position(|x| Some(x.key.as_str()) == d.function.as_deref()),
                        ..Default::default()
                    });
                }
                if d.function.is_some() && ui.button(i.tr("None")).clicked() {
                    d.function = None;
                    d.logic.clear();
                }
            });
            ui.end_row();
            ui.label(i.tr("Number of connection points"));
            ui.label(points.to_string());
            ui.end_row();
            let l = ui.label(i.tr("Default variant"));
            egui::ComboBox::from_id_salt("symbol_default_variant")
                .selected_text(
                    d.default_variant
                        .map_or_else(|| i.tr("Library's").to_string(), |v| v.label().to_string()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.default_variant, None, i.tr("Library's"));
                    for v in VariantName::LETTERS {
                        ui.selectable_value(&mut d.default_variant, Some(v), v.label());
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut d.prevent_placement, i.tr("Prevent new placement"));
            ui.end_row();
            // PRE-044: a symbol without a function and connection points can draw loops.
            if d.function.is_none() && points == 0 {
                crate::loop_symbol_ui::type_choice(ui, i, &mut d.pct_type);
                ui.end_row();
            }
            ui.label("");
            let mut topology = d.topology.is_some();
            // A symbol has a topology connection point or ordinary ones (CAB-043).
            ui.add_enabled(
                topology || points == 0,
                egui::Checkbox::new(&mut topology, i.tr("Topology symbol")),
            )
            .on_hover_text(i.tr(
                "Routing paths end at its insertion point. A topology symbol has no other connection points.",
            ))
            .on_disabled_hover_text(i.tr(
                "Routing paths end at its insertion point. A topology symbol has no other connection points.",
            ));
            ui.end_row();
            if topology != d.topology.is_some() {
                d.topology = topology.then_some(1.0);
            }
            if let Some(scale) = &mut d.topology {
                let l = ui.label(i.tr("For page scale 1:"));
                ui.add(egui::DragValue::new(scale).range(0.001..=100_000.0))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    // MD-018: the symbol's own logic, adapting the definition's.
    let defaults = def.map_or_else(
        || vec![seized_core::point_logic::PointLogic::default(); points],
        |x| x.logic(points),
    );
    if ui
        .add_enabled(def.is_some(), egui::Button::new(i.tr("Logic…")))
        .clicked()
    {
        if d.logic.len() != defaults.len() {
            d.logic = defaults.clone();
        }
        d.logic_open = Some(Vec::new());
    }
    if let Some(mut selected) = d.logic_open.take() {
        if crate::component_ui::logic_window(ui.ctx(), i, &mut d.logic, &defaults, &mut selected) {
            d.logic_open = Some(selected);
        } else if d.logic == defaults {
            // The definition's logic needs no copy.
            d.logic.clear();
        }
        return false;
    }
    if let Some(mut c) = d.choosing.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Function definitions"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                match crate::function_definitions_ui::dialog_ui(ui, i, &mut c) {
                    crate::function_definitions_ui::Answer::Open => {}
                    crate::function_definitions_ui::Answer::Closed => keep = false,
                    crate::function_definitions_ui::Answer::Chosen(key) => {
                        // MD-018: a new definition replaces the symbol's own logic,
                        // unless it is to be kept (FUN-012); OK checks that it fits.
                        if !c.keep_logic && d.function.as_deref() != Some(key.as_str()) {
                            d.logic.clear();
                        }
                        d.function = Some(key);
                        keep = false;
                    }
                }
            });
        if keep {
            d.choosing = Some(c);
        }
        return false;
    }
    if !symbol_formats_ui(state, ui, i, d) {
        return false;
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_symbol_properties(d) {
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

/// The symbol's block property formats (EDT-049), each edited in the format editor; false
/// while the editor is open over the dialog.
fn symbol_formats_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SymbolPropertiesDialog,
) -> bool {
    use crate::format_editor::FormatEditor;
    use seized_core::block_format::{BlockFormat, SLOTS};
    use seized_core::symbol::SymbolFormat;
    let function = seized_core::function::CLASS;
    if let Some((index, mut ed)) = d.format_editing.take() {
        match crate::format_editor::editor_ui(state, ui.ctx(), &mut ed) {
            Some(true) => {
                d.block_formats.retain(|f| f.index != index);
                if ed.format != BlockFormat::default() {
                    d.block_formats.push(SymbolFormat {
                        index,
                        format: ed.format.clone(),
                    });
                    d.block_formats.sort_by_key(|f| f.index);
                }
            }
            Some(false) => {}
            None => d.format_editing = Some((index, ed)),
        }
        return false;
    }
    ui.separator();
    ui.strong(i.tr("Block property formats"));
    let mut edit = None;
    let mut remove = None;
    egui::Grid::new("symbol_block_formats")
        .num_columns(3)
        .show(ui, |ui| {
            for f in &d.block_formats {
                ui.label(format!("{} [{}]", i.tr("Block property format"), f.index));
                ui.label(crate::format_editor::summary(&f.format, function, i));
                ui.horizontal(|ui| {
                    if ui
                        .button("…")
                        .on_hover_text(i.tr("Edit the format"))
                        .clicked()
                    {
                        edit = Some(f.index);
                    }
                    if ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                        remove = Some(f.index);
                    }
                });
                ui.end_row();
            }
        });
    if let Some(index) = remove {
        d.block_formats.retain(|f| f.index != index);
    }
    let free = (1..=SLOTS).find(|n| d.block_formats.iter().all(|f| f.index != *n));
    if ui
        .add_enabled(free.is_some(), egui::Button::new(i.tr("New format…")))
        .clicked()
    {
        edit = free;
    }
    if let Some(index) = edit {
        let format = d
            .block_formats
            .iter()
            .find(|f| f.index == index)
            .map(|f| f.format.clone())
            .unwrap_or_default();
        d.format_editing = Some((
            index,
            Box::new(FormatEditor::new(function, format, None, false)),
        ));
    }
    true
}

/// The New symbol dialog (MD-018); true when it closes.
pub fn new_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut NewSymbolDialog,
) -> bool {
    if d.libraries.is_empty() {
        ui.weak(format!(
            "{} {}",
            i.tr("No symbol library to edit in"),
            state.symbols_dir.display()
        ));
    }
    egui::Grid::new("new_symbol").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Symbol library"));
        egui::ComboBox::from_id_salt("new_symbol_library")
            .selected_text(&d.library)
            .show_ui(ui, |ui| {
                for name in &d.libraries {
                    if ui.selectable_label(*name == d.library, name).clicked() {
                        d.library = name.clone();
                        d.number = state.next_symbol_number(name).to_string();
                    }
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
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
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let result = d
                .number
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("Symbol numbers go from 0 to {MAX_NUMBER}"))
                .and_then(|n| {
                    state.new_symbol(
                        &d.library.clone(),
                        n,
                        &d.name.clone(),
                        &d.description.clone(),
                    )
                });
            match result {
                Ok(()) => true,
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
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::symbol::{Direction, SymbolLibrary};
    use seized_geom::{Shape, pt};
    use seized_store::symbol_store;

    #[test]
    fn a_new_symbol_is_drawn_saved_and_the_project_returns() {
        // MD-018, ADR-0027: a new symbol 5 of library Mine opens on an editing page; a line
        // and two connection points drawn there are saved into the library's file 5.toml;
        // closing the symbol editor makes the project current again and removes the editing
        // project.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        assert_eq!(s.symbols_dir, symbols, "never the home folder");
        let real = s.project.as_ref().unwrap().path.clone();
        assert_eq!(
            s.next_symbol_number("Mine"),
            0,
            "an empty library starts at 0"
        );
        assert!(
            s.new_symbol("Mine", 32_001, "X", "").is_err(),
            "MD-018: at most 32000"
        );
        s.new_symbol("Mine", 5, "K", "a test").unwrap();
        assert!(s.editing_symbols());
        let page = s.selected_page.unwrap();
        // The insertion point lies mid-sheet; the symbol is drawn around it.
        let o = {
            let doc = &s.session().unwrap().doc;
            let origin = doc
                .children(page)
                .find(|o| o.class == seized_core::symbol_page::ORIGIN_CLASS)
                .unwrap();
            let Some(Shape::Point { at }) = seized_core::graphics::shape_of(origin) else {
                panic!("the insertion point")
            };
            *at
        };
        let at = |x: f64, y: f64| pt(o.x + x, o.y + y);
        s.draw(
            page,
            vec![Shape::Line {
                a: at(-2.0, 0.0),
                b: at(2.0, 0.0),
            }],
        )
        .unwrap();
        s.insert_symbol_point(page, at(0.0, 4.0), Direction::Up)
            .unwrap();
        s.insert_symbol_point(page, at(0.0, -4.0), Direction::Down)
            .unwrap();
        assert_eq!(s.save_symbols().unwrap(), 1);
        let lib = symbol_store::load(&symbol_store::library_dir(&s.symbols_dir, "Mine")).unwrap();
        let saved = &lib.symbols[&5];
        assert_eq!(
            (saved.name.as_str(), saved.description.as_str()),
            ("K", "a test")
        );
        let a = &saved.variants[&seized_core::symbol::VariantName::A];
        assert_eq!(a.shapes.len(), 1);
        assert_eq!(
            a.points
                .iter()
                .map(|p| (p.at, p.direction))
                .collect::<Vec<_>>(),
            [
                (pt(0.0, 4.0), Direction::Up),
                (pt(0.0, -4.0), Direction::Down)
            ]
        );
        s.close_symbol_editor().unwrap();
        assert_eq!(
            s.project.as_ref().unwrap().path,
            real,
            "the project is current again"
        );
        assert!(s.symbol_editor.is_none());
        assert!(
            !s.config.root.join("symbol-editing").exists(),
            "the editing project is gone"
        );
        // Opened again, the symbol comes back as saved.
        s.open_symbols("Mine", &[5]).unwrap();
        let doc = &s.session().unwrap().doc;
        let back = seized_core::symbol_page::symbol_of(doc, "Mine", 5).unwrap();
        assert_eq!(&back, saved);
        s.close_symbol_editor().unwrap();
        // The delivered library, which new projects hold already, opens too.
        let delivered = seized_core::symbol_starter::NAME;
        assert!(s.editable_libraries().iter().any(|n| n == delivered));
        s.open_symbols(delivered, &[1]).unwrap();
        assert!(s.editing_symbols());
        s.close_symbol_editor().unwrap();
        assert_eq!(s.project.as_ref().unwrap().path, real);
        // A symbol that does not exist: the editing project goes again.
        assert!(s.open_symbols("Missing", &[1]).is_err());
        assert_eq!(
            s.project.as_ref().unwrap().path,
            real,
            "nothing left behind"
        );
    }

    #[test]
    fn symbol_properties_and_the_check_reach_the_saved_symbol() {
        // MD-018: the properties dialog gives the symbol a function definition and its own
        // logic; MD-024: checking removes a connection point lying on another, saving checks
        // first, and a count differing from the definition's is reported.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.new_symbol("Mine", 7, "K", "").unwrap();
        let page = s.selected_page.unwrap();
        assert_eq!(s.current_symbol(), Some(7));
        s.insert_symbol_point(page, pt(100.0, 100.0), Direction::Up)
            .unwrap();
        s.insert_symbol_point(page, pt(100.0, 92.0), Direction::Down)
            .unwrap();
        // A third point on top of the second.
        s.insert_symbol_point(page, pt(100.0, 92.0), Direction::Down)
            .unwrap();
        let defs = seized_core::function_definitions::library();
        let with = |n: usize| {
            defs.definitions
                .iter()
                .find(|d| d.point_count() == Some(n))
                .unwrap()
                .key
                .clone()
        };
        let mut d = s.symbol_properties_dialog().unwrap();
        assert_eq!((d.number, d.name.as_str()), (7, "K"));
        d.function = Some(with(2));
        assert!(
            s.apply_symbol_properties(&d).is_err(),
            "FUN-010: three points do not fit a definition with two"
        );
        assert!(s.check_symbols().unwrap().is_empty());
        d.name = "  ".into();
        assert!(s.apply_symbol_properties(&d).is_err(), "a name is required");
        d.name = "Coil".into();
        d.description = "my coil".into();
        d.prevent_placement = true;
        let mut logic = defs.get(&with(2)).unwrap().logic(2);
        logic[0].transfer_to = "2".into();
        d.logic = logic[..1].to_vec();
        assert!(
            s.apply_symbol_properties(&d).is_err(),
            "the logic has the definition's points"
        );
        d.logic = logic.clone();
        s.apply_symbol_properties(&d).unwrap();
        // The repair is an undo step of its own.
        assert_eq!(
            s.session()
                .unwrap()
                .history
                .undo_labels()
                .take(2)
                .collect::<Vec<_>>(),
            ["Symbol properties", "Check symbols"]
        );
        s.save_symbols().unwrap();
        let lib = symbol_store::load(&symbol_store::library_dir(&s.symbols_dir, "Mine")).unwrap();
        let saved = &lib.symbols[&7];
        assert_eq!(
            (saved.name.as_str(), saved.description.as_str()),
            ("Coil", "my coil")
        );
        assert_eq!(saved.function, Some(with(2)));
        assert!(saved.prevent_placement);
        assert_eq!(saved.logic, logic);
        assert_eq!(
            saved.variants[&seized_core::symbol::VariantName::A]
                .points
                .len(),
            2,
            "the point on top of another is gone"
        );
        // A definition with more points is allowed but reported when saving.
        d.function = Some(with(3));
        d.logic.clear();
        s.apply_symbol_properties(&d).unwrap();
        s.save_symbols().unwrap();
        let messages = std::mem::take(&mut s.errors); // expected: the system messages
        assert_eq!(
            messages,
            ["Mine 7: The symbol has 2 connection point(s), its function definition 3"]
        );
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn variants_are_added_and_deleted_and_points_numbered() {
        // MD-019: a new variant opens on a page of its own and is saved with the symbol;
        // variant A cannot be deleted, another asks first. MD-020: numbering by position.
        use seized_core::symbol::VariantName as V;
        use seized_core::symbol_page::{Derivation, Numbering};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.new_symbol("Mine", 3, "K", "").unwrap();
        let a = s.selected_page.unwrap();
        // Lower point first, so numbering top to bottom swaps them.
        s.insert_symbol_point(a, pt(100.0, 92.0), Direction::Down)
            .unwrap();
        s.insert_symbol_point(a, pt(100.0, 100.0), Direction::Up)
            .unwrap();
        s.number_symbol_points(Numbering::Columns).unwrap();
        let number_at = |s: &crate::state::AppState, y: f64| {
            let doc = &s.session().unwrap().doc;
            doc.children(a)
                .find(|o| {
                    o.class == seized_core::symbol_page::POINT_CLASS
                        && seized_core::graphics::shape_of(o)
                            .is_some_and(|sh| matches!(sh, Shape::Point { at } if at.y == y))
                })
                .and_then(|o| o.get(seized_core::symbol_page::NUMBER_KEY).cloned())
        };
        assert_eq!(
            number_at(&s, 100.0),
            Some(seized_core::value::Value::Int(1))
        );
        assert_eq!(number_at(&s, 92.0), Some(seized_core::value::Value::Int(2)));
        let d = s.new_variant_dialog().unwrap();
        assert_eq!(
            (d.existing.as_slice(), d.source, d.target),
            ([V::A].as_slice(), V::A, V::B)
        );
        s.new_variant(
            3,
            Derivation {
                source: V::A,
                target: V::B,
                angle: 90.0,
                flip: true,
                turn_texts: (true, false),
            },
        )
        .unwrap();
        assert_eq!(s.current_variant(), Some((3, V::B)));
        let b = s.selected_page.unwrap();
        assert!(s.open_pages().contains(&b), "the new variant opens");
        s.save_symbols().unwrap();
        let lib = symbol_store::load(&symbol_store::library_dir(&s.symbols_dir, "Mine")).unwrap();
        let saved = &lib.symbols[&3];
        assert_eq!(saved.variants.len(), 2);
        assert_eq!(saved.variants[&V::B].points.len(), 2);
        s.selected_page = Some(a);
        assert!(s.delete_variant().is_err(), "variant A stays");
        s.selected_page = Some(b);
        s.delete_variant().unwrap();
        assert!(matches!(
            &s.dialog,
            Some(crate::state::Dialog::ConfirmDeletePages { ids }) if ids == &[b]
        ));
        s.dialog = None;
        s.delete_pages(&[b]).unwrap();
        s.save_symbols().unwrap();
        let lib = symbol_store::load(&symbol_store::library_dir(&s.symbols_dir, "Mine")).unwrap();
        assert_eq!(lib.symbols[&3].variants.len(), 1, "saved without B");
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn placed_properties_and_edited_points_are_saved() {
        // MD-021: a placed property (the DT, a connection point designation) is saved as a
        // placeholder of the variant; MD-020: a connection point's dialog changes its number
        // and direction.
        use seized_core::symbol::{POINT_DESIGNATION, VariantName as V};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.new_symbol("Mine", 4, "K", "").unwrap();
        let a = s.selected_page.unwrap();
        s.insert_symbol_point(a, pt(100.0, 100.0), Direction::Up)
            .unwrap();
        let dt = seized_core::symbol_starter::DT_KEY;
        s.insert_symbol_property(a, pt(90.0, 98.0), dt, 0).unwrap();
        s.insert_symbol_property(a, pt(102.0, 100.0), POINT_DESIGNATION, 1)
            .unwrap();
        assert!(
            s.insert_symbol_property(a, pt(0.0, 0.0), "no_such_property", 0)
                .is_err()
        );
        assert!(
            s.insert_symbol_property(a, pt(0.0, 0.0), dt, 3).is_err(),
            "the DT takes no index"
        );
        let point = {
            let doc = &s.session().unwrap().doc;
            doc.children(a)
                .find(|o| o.class == seized_core::symbol_page::POINT_CLASS)
                .unwrap()
                .id
        };
        let mut d = s.point_dialog(point).unwrap();
        assert_eq!((d.number, d.direction), (1, Direction::Up));
        assert!(s.point_dialog(a).is_none(), "not a connection point");
        d.direction = Direction::Left;
        d.number = 0;
        assert!(s.apply_point_dialog(&d).is_err(), "numbered from 1");
        d.number = 1;
        s.apply_point_dialog(&d).unwrap();
        s.save_symbols().unwrap();
        let lib = symbol_store::load(&symbol_store::library_dir(&s.symbols_dir, "Mine")).unwrap();
        let v = &lib.symbols[&4].variants[&V::A];
        assert_eq!(v.points[0].direction, Direction::Left);
        let placed: Vec<(&str, u16)> = v
            .texts
            .iter()
            .map(|p| (p.property.as_str(), p.slot))
            .collect();
        assert_eq!(placed, [(dt, 0), (POINT_DESIGNATION, 1)]);
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn arrangements_are_managed_and_saved_with_the_symbol() {
        // MD-021, ADR-0028: an arrangement added in the dialog is shown, can be the
        // variant's default, and is saved with the symbol; the base set stays as it was.
        use super::ArrangementOp as Op;
        use seized_core::symbol::VariantName as V;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.new_symbol("Mine", 6, "K", "").unwrap();
        let a = s.selected_page.unwrap();
        let dt = seized_core::symbol_starter::DT_KEY;
        s.insert_symbol_property(a, pt(90.0, 98.0), dt, 0).unwrap();
        let d = s.arrangements_dialog().unwrap();
        assert_eq!(
            (d.names.len(), d.shown.as_str(), d.default.as_deref()),
            (0, "", None)
        );
        s.arrangement_op(
            a,
            &Op::Add {
                name: "Empty".into(),
                copy_shown: false,
            },
        )
        .unwrap();
        let d = s.arrangements_dialog().unwrap();
        assert_eq!(
            (d.names.as_slice(), d.shown.as_str()),
            (["Empty".to_string()].as_slice(), "Empty")
        );
        assert!(
            s.arrangement_op(
                a,
                &Op::Add {
                    name: "Empty".into(),
                    copy_shown: false
                }
            )
            .is_err()
        );
        s.arrangement_op(a, &Op::Default(Some("Empty".into())))
            .unwrap();
        s.arrangement_op(a, &Op::Show(String::new())).unwrap();
        s.save_symbols().unwrap();
        let lib = symbol_store::load(&symbol_store::library_dir(&s.symbols_dir, "Mine")).unwrap();
        let saved = &lib.symbols[&6];
        assert_eq!(saved.arrangement_names(V::A), ["Empty"]);
        assert_eq!(saved.default_arrangements[&V::A], "Empty");
        assert!(
            saved.placeholders(V::A).is_empty(),
            "the default is the empty set"
        );
        assert_eq!(
            saved.variants[&V::A].texts.len(),
            1,
            "the base set keeps the DT"
        );
        // Each step undoes on its own.
        s.undo(1).unwrap();
        assert_eq!(s.arrangements_dialog().unwrap().shown, "Empty");
        s.arrangement_op(a, &Op::Delete("Empty".into())).unwrap();
        let d = s.arrangements_dialog().unwrap();
        assert!(d.names.is_empty() && d.default.is_none() && d.shown.is_empty());
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn symbols_are_copied_within_and_between_libraries() {
        // MD-022 acceptance: a symbol copied into its own library is proposed the "(copy)"
        // name and the next free number; a copy made while the editor is open opens too.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Other", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.new_symbol("Mine", 0, "K", "a coil").unwrap();
        let a = s.selected_page.unwrap();
        s.insert_symbol_point(a, pt(100.0, 100.0), Direction::Up)
            .unwrap();
        s.save_symbols().unwrap();
        let d = s.copy_symbols_dialog();
        assert!(d.libraries.contains(&"Mine".to_string()));
        assert_eq!(
            s.copy_proposal("Mine", 0, "Mine").unwrap(),
            (1, "K (copy)".to_string(), "a coil".to_string())
        );
        assert_eq!(
            s.copy_proposal("Mine", 0, "Other").unwrap(),
            (0, "K".to_string(), "a coil".to_string()),
            "the original name where it is free"
        );
        let first = s.copy_proposal("Mine", 0, "Mine").unwrap();
        assert_eq!(
            s.copy_symbols("Mine", &[0], "Mine", Some(first), true)
                .unwrap(),
            [1]
        );
        assert_eq!(
            s.copy_symbols("Mine", &[0, 1], "Other", None, false)
                .unwrap(),
            [0, 1]
        );
        assert!(s.copy_symbols("Mine", &[], "Other", None, true).is_err());
        let mine = symbol_store::load(&symbol_store::library_dir(&symbols, "Mine")).unwrap();
        assert_eq!(mine.symbols[&1].name, "K (copy)");
        assert_eq!(
            mine.symbols[&1].variants, mine.symbols[&0].variants,
            "an exact copy"
        );
        let other = symbol_store::load(&symbol_store::library_dir(&symbols, "Other")).unwrap();
        assert_eq!(
            other
                .symbols
                .values()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>(),
            ["K", "K (copy)"]
        );
        // The editor is still open on Mine: the copy opens and saves.
        s.open_symbols("Mine", &[1]).unwrap();
        assert_eq!(s.current_symbol(), Some(1));
        assert_eq!(s.save_symbols().unwrap(), 2);
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn a_selection_of_a_symbol_scales_by_a_factor() {
        // MD-023 acceptance: scaled by 2, a selection's dimensions double relative to the
        // selection base; the editor's Scale command does it on symbol pages too.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.new_symbol("Mine", 2, "R", "").unwrap();
        let page = s.selected_page.unwrap();
        let o = {
            let doc = &s.session().unwrap().doc;
            let origin = doc
                .children(page)
                .find(|o| o.class == seized_core::symbol_page::ORIGIN_CLASS)
                .unwrap();
            let Some(Shape::Point { at }) = seized_core::graphics::shape_of(origin) else {
                panic!("the insertion point")
            };
            *at
        };
        s.draw(
            page,
            vec![Shape::Line {
                a: pt(o.x, o.y),
                b: pt(o.x + 3.0, o.y + 4.0),
            }],
        )
        .unwrap();
        s.select_all_elements(page);
        s.transform_elements(page, &seized_geom::Transform::scale(2.0, o), false)
            .unwrap();
        s.save_symbols().unwrap();
        let lib = symbol_store::load(&symbol_store::library_dir(&symbols, "Mine")).unwrap();
        let v = &lib.symbols[&2].variants[&seized_core::symbol::VariantName::A];
        assert_eq!(
            v.shapes,
            [Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(6.0, 8.0)
            }]
        );
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn paging_through_symbols_keeps_the_variant() {
        // MD-019's example: symbol 1 has A, B, C, D; symbol 2 A, B, D; symbol 3 A, C, D.
        // With C shown, paging shows C, "not available", C; and back.
        use seized_core::symbol::VariantName as V;
        use seized_core::symbol_page::{Derivation, page_of};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let symbols = tmp.path().join("symbols");
        s.set_setting(
            "user.symbols_dir",
            seized_core::value::Value::Text(symbols.display().to_string()),
        )
        .unwrap();
        symbol_store::write(&symbols, &SymbolLibrary::new("Mine", "test")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        for (n, variants) in [
            (1, [V::B, V::C, V::D]),
            (2, [V::B, V::D, V::D]),
            (3, [V::C, V::D, V::D]),
        ] {
            s.new_symbol("Mine", n, &format!("S{n}"), "").unwrap();
            for v in variants {
                let doc = &s.session().unwrap().doc;
                if page_of(doc, n, v).is_some() {
                    continue;
                }
                let d = Derivation {
                    source: V::A,
                    target: v,
                    angle: 0.0,
                    flip: false,
                    turn_texts: (false, false),
                };
                s.new_variant(n, d).unwrap();
            }
        }
        let page = |s: &crate::state::AppState, n, v| page_of(&s.session().unwrap().doc, n, v);
        let c1 = page(&s, 1, V::C).unwrap();
        s.open_page(c1);
        s.step_symbol(1).unwrap();
        assert_eq!(s.current_variant(), Some((1, V::C)), "symbol 2 has no C");
        assert!(
            s.status.contains('2') && s.status.contains('C'),
            "{}",
            s.status
        );
        s.step_symbol(1).unwrap();
        assert_eq!(s.current_variant(), Some((3, V::C)));
        s.step_symbol(1).unwrap();
        assert_eq!(s.current_variant(), Some((3, V::C)), "the end");
        s.step_symbol(-1).unwrap();
        s.step_symbol(-1).unwrap();
        assert_eq!(s.current_variant(), Some((1, V::C)));
        // Choosing a page by hand ends the paging position.
        s.step_symbol(1).unwrap();
        let b2 = page(&s, 2, V::B).unwrap();
        s.open_page(b2);
        s.step_symbol(1).unwrap();
        assert_eq!(s.current_variant(), Some((2, V::B)), "symbol 3 has no B");
        s.close_symbol_editor().unwrap();
    }

    #[test]
    fn designations_turn_and_symbol_pages_show_numbers_or_rotated_placements() {
        // GED-048: with the project setting a coil's designations take their rotated
        // placement; MD-020: symbol pages show the rotated placements or numbers on request.
        use crate::state::AppState;
        use seized_core::PageType;
        use seized_core::symbol::VariantName;
        use seized_core::symbol_page;
        use seized_core::value::Value;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let designation_angles = |s: &AppState| -> Vec<f64> {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| {
                    it.id == coil
                        && it
                            .placed
                            .as_ref()
                            .is_some_and(|p| p.property == seized_core::symbol::POINT_DESIGNATION)
                })
                .filter_map(|it| it.text.as_ref().map(|t| t.angle))
                .collect()
        };
        assert_eq!(designation_angles(&s), [0.0, 0.0]);
        s.set_setting(
            seized_core::symbol::ROTATED_DESIGNATIONS_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        assert_eq!(designation_angles(&s), [90.0, 90.0]);
        // A symbol page of the coil: its placed properties by name, by number, rotated.
        let lib = seized_core::symbol_starter::library();
        let variant = lib.symbols[&1].variants[&VariantName::A].clone();
        let sheet = s.create_page("2", PageType::Graphics, "", "", "").unwrap();
        s.commit_on_page(
            sheet,
            "variant".into(),
            symbol_page::page_changes(sheet, &variant, pt(100.0, 100.0)),
        )
        .unwrap();
        let labels = |s: &AppState| -> Vec<String> {
            s.page_content(sheet)
                .unwrap()
                .items
                .iter()
                .filter(|it| {
                    s.session()
                        .and_then(|x| x.doc.get(it.id))
                        .is_some_and(|o| o.class == symbol_page::PLACEHOLDER_CLASS)
                })
                .filter_map(|it| it.text.as_ref())
                .flat_map(|t| t.lines.clone())
                .collect()
        };
        let named = labels(&s);
        assert_eq!(named.len(), variant.texts.len(), "the normal placements");
        assert!(named.iter().all(|l| l.starts_with('<')));
        s.set_setting(symbol_page::NUMBERS_SETTING, Value::Bool(true))
            .unwrap();
        let numbered: Vec<String> = (1..=variant.texts.len()).map(|n| n.to_string()).collect();
        assert_eq!(labels(&s), numbered);
        s.set_setting(symbol_page::SHOW_ROTATED_SETTING, Value::Bool(true))
            .unwrap();
        let rotated = variant.texts.iter().filter(|t| t.rotated.is_some()).count();
        assert_eq!(labels(&s).len(), rotated, "the rotated placements only");
    }
}
