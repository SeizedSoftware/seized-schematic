//! The change-of-standard wizard (T7.38, T7.39, T14.17, ADR-0115, ADR-0263; spec
//! TRN-031…038): steps Project, Rotation/flipping, Master data, Symbols, Structure and
//! Numbering; Finish writes the converted copy, opens it and remembers the assignments used
//! for later runs.

pub(crate) mod schemes;
mod steps;

use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::device_structure::DeviceCategory;
use seized_core::master_data::{Category, Data, Item};
use seized_core::numbering as n;
use seized_core::scheme::{SchemeOrigin, SchemeSet};
use seized_core::settings::{LayerValues, Settings};
use seized_core::standard_change::{
    self as sc, MasterKind, MasterRow, Options, Outcome, Rotation, Scheme, Status, StoredMaster,
};
use seized_core::symbol::SymbolLibrary;
use seized_core::value::Value;
use seized_store::basic_project::BasicSettings;
use seized_store::project_file::OpenMode;
use seized_store::symbol_store;
use seized_store::system_log::{Severity, modules};

use crate::i18n::I18n;
use crate::info_page::StructureEdit;
use crate::numbering_ui::FormatsDialog;
use crate::state::AppState;

pub use schemes::Editor;

/// The settings of the extended structure dialog (TRN-037): the preceding signs and
/// separators of the structure blocks and how names are classified.
const SIGN_SETTINGS: [&str; 6] = [
    "project.structure.sign_functional_assignment",
    "project.structure.sign_user_defined",
    "project.structure.separator_user_defined",
    "project.structure.auto_split",
    "project.structure.separator_product_aspect",
    "project.structure.auto_split_product_aspect",
];

/// The wizard's steps (TRN-031), in order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Project,
    Rotation,
    MasterData,
    Symbols,
    Structure,
    Numbering,
}

impl Step {
    const ALL: [Step; 6] = [
        Step::Project,
        Step::Rotation,
        Step::MasterData,
        Step::Symbols,
        Step::Structure,
        Step::Numbering,
    ];

    fn label(self) -> &'static str {
        match self {
            Step::Project => "Project",
            Step::Rotation => "Rotation/flipping",
            Step::MasterData => "Master data",
            Step::Symbols => "Symbols",
            Step::Structure => "Structure",
            Step::Numbering => "Numbering",
        }
    }
}

/// A row of the Symbols step (TRN-036): a library whose symbols are assigned one by one.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryRow {
    pub source: String,
    pub target: String,
    /// The schemes offered for the pair: stored and delivered ones, and those made in this
    /// run.
    pub offered: Vec<Scheme>,
    pub chosen: Option<usize>,
    /// Whether the chosen scheme converts what the project uses.
    pub status: Status,
}

impl LibraryRow {
    pub fn scheme(&self) -> Option<&Scheme> {
        self.chosen.and_then(|k| self.offered.get(k))
    }
}

/// What the target's structure and numbering are taken from (TRN-037, TRN-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Source,
    Basic,
}

/// The basic project as chosen, read once (TRN-033).
#[derive(Debug, Clone)]
pub struct Basic {
    pub path: PathBuf,
    /// The settings a project made from it has.
    pub settings: Settings,
}

/// The wizard's data.
#[derive(Debug, Clone)]
pub struct Wizard {
    pub step: Step,
    pub source: PathBuf,
    pub target_name: String,
    /// The storage location, path variables allowed.
    pub target_dir: String,
    pub source_properties: bool,
    pub hide_point_designations: bool,
    /// The basic project's file, path variables allowed.
    pub basic_project: String,
    pub basic: Option<Basic>,
    pub rotation: Rotation,
    /// What the project uses (TRN-034) and what replaces it.
    pub master: Vec<MasterRow>,
    /// The type of each form that can be chosen: a form is replaced by one of its own type.
    pub form_types: BTreeMap<String, String>,
    /// Plot frames, forms and libraries chosen from files anywhere.
    pub files: Vec<Item>,
    /// The library assignments the rotation preselected, to take back when it changes.
    pub preset: BTreeMap<String, String>,
    pub libraries: Vec<LibraryRow>,
    /// The schemes stored for this user (TRN-038) and those made in this run.
    pub schemes: Vec<Scheme>,
    pub editor: Option<Editor>,
    /// The target's structure (TRN-037) and the schemes it is chosen from.
    pub structure: StructureEdit,
    pub page_schemes: SchemeSet,
    pub device_schemes: SchemeSet,
    pub signs: LayerValues,
    /// The extended structure dialog's values while it is open.
    pub signs_dialog: Option<LayerValues>,
    /// Renumber the target's devices with its online numbering formats (TRN-038).
    pub renumber: bool,
    pub formats: FormatsDialog,
    /// The numbering formats being edited.
    pub formats_dialog: Option<Box<FormatsDialog>>,
    pub identifier_sets: n::Schemes<n::IdentifierSet>,
    pub identifier_set: String,
    pub error: Option<String>,
}

impl Wizard {
    /// The steps of this run: Symbols only with a library assigned individually (TRN-031).
    pub fn steps(&self) -> Vec<Step> {
        let individual = self.master.iter().any(individual);
        Step::ALL
            .into_iter()
            .filter(|s| *s != Step::Symbols || individual)
            .collect()
    }

    /// The step `by` places from the current one, if there is one.
    pub fn beside(&self, by: isize) -> Option<Step> {
        let steps = self.steps();
        let at = steps.iter().position(|s| *s == self.step)?;
        steps.get(at.checked_add_signed(by)?).copied()
    }

    /// Chooses the rotation (TRN-033). Towards another standard, each delivered library is
    /// assigned individually to its twin there; what an earlier choice preselected goes
    /// again unless it was changed since.
    pub fn set_rotation(&mut self, rotation: Rotation) {
        self.rotation = rotation;
        for (library, target) in std::mem::take(&mut self.preset) {
            for r in self.master.iter_mut().filter(|r| {
                r.kind == MasterKind::SymbolLibrary && r.name == library && r.new_name == target
            }) {
                r.new_name.clear();
                r.individual = false;
            }
        }
        let Some(to) = rotation.towards() else {
            return;
        };
        for r in self
            .master
            .iter_mut()
            .filter(|r| r.kind == MasterKind::SymbolLibrary && r.new_name.is_empty())
        {
            if let Some((_, twin)) = seized_core::symbol_starter::catalogue::twin(&r.name, to) {
                self.preset.insert(r.name.clone(), twin.clone());
                r.new_name = twin;
                r.individual = true;
            }
        }
    }

    /// Takes the item of a file chosen in the master data step (TRN-034): row `row` is
    /// replaced by it.
    pub fn take_file(&mut self, row: usize, item: Item) {
        let (c, name) = (item.data.category(), item.data.name().to_string());
        self.files
            .retain(|i| !(i.data.category() == c && i.data.name() == name));
        if let Data::Form(f) = &item.data {
            self.form_types.insert(name.clone(), f.form_type.clone());
        }
        self.files.push(item);
        if let Some(r) = self.master.get_mut(row) {
            r.new_name = name;
        }
    }

    /// Keeps scheme `s` for this run and chooses it on the row of its libraries (TRN-036).
    pub fn take_scheme(&mut self, s: &Scheme) {
        sc::remember_schemes(&mut self.schemes, std::slice::from_ref(s));
        // The editor may have changed the pair: the master data follow the scheme.
        for r in self
            .master
            .iter_mut()
            .filter(|r| r.kind == MasterKind::SymbolLibrary && r.name == s.source_library)
        {
            r.new_name.clone_from(&s.target_library);
            r.individual = true;
        }
        self.list_libraries();
        if let Some(r) = self
            .libraries
            .iter_mut()
            .find(|r| r.source == s.source_library)
        {
            r.chosen = r.offered.iter().position(|x| x.is(s));
        }
    }

    /// The Symbols step's rows from the master data, keeping the choices already made.
    fn list_libraries(&mut self) {
        let old = std::mem::take(&mut self.libraries);
        for r in self.master.iter().filter(|r| individual(r)) {
            let target = r.new_name.trim().to_string();
            let before = old
                .iter()
                .find(|x| x.source == r.name && x.target == target);
            let offered = sc::offered(&self.schemes, &r.name, &target);
            let chosen = match before.map(LibraryRow::scheme) {
                Some(Some(s)) => offered.iter().position(|x| x.is(s)),
                Some(None) => None,
                None => (!offered.is_empty()).then_some(0),
            };
            self.libraries.push(LibraryRow {
                source: r.name.clone(),
                target,
                offered,
                chosen,
                status: Status::NoTarget,
            });
        }
    }
}

/// Whether `r`'s symbols are assigned one by one.
fn individual(r: &MasterRow) -> bool {
    r.kind == MasterKind::SymbolLibrary && r.individual && r.replacement().is_some()
}

/// Gives `to` the schemes `from` has of `origin`, and no others of it.
fn take_origin(to: &mut SchemeSet, from: &SchemeSet, origin: SchemeOrigin) {
    for s in to.of_origin(origin) {
        to.delete(&s.name)
            .expect("user and project schemes can be deleted");
    }
    to.merge(from.of_origin(origin));
}

/// Adds the basic project's `new` schemes to `map`; one whose name is taken by another
/// scheme says where it comes from.
fn add_named<T: PartialEq>(map: &mut BTreeMap<String, T>, new: BTreeMap<String, T>, from: &str) {
    for (name, v) in new {
        match map.get(&name) {
            Some(old) if *old == v => {}
            Some(_) => {
                map.insert(format!("{name} ({from})"), v);
            }
            None => {
                map.insert(name, v);
            }
        }
    }
}

/// The stored assignments dialog (TRN-038).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredDialog {
    pub master: Vec<StoredMaster>,
    pub schemes: Vec<Scheme>,
    /// The status of each scheme.
    pub statuses: Vec<Status>,
}

impl AppState {
    fn stored_master(&self) -> Vec<StoredMaster> {
        sc::stored_master(&self.settings.text(sc::STORED_MASTER_SETTING))
    }

    fn stored_schemes(&self) -> Vec<Scheme> {
        sc::stored_schemes(&self.settings.text(sc::STORED_SCHEMES_SETTING))
    }

    /// Where the delivered assignment schemes lie as files to import (TRN-036).
    pub fn assignment_schemes_dir(&self) -> PathBuf {
        self.symbols_dir.join("Assignment schemes")
    }

    /// Writes the delivered schemes that have no file yet.
    fn install_assignment_schemes(&self) -> Result<(), String> {
        let dir = self.assignment_schemes_dir();
        if dir.exists() {
            return Ok(());
        }
        let io = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::create_dir_all(&dir).map_err(io)?;
        for s in sc::delivered_schemes() {
            let file = format!("{} to {}.toml", s.source_library, s.target_library);
            std::fs::write(dir.join(file), s.to_toml()).map_err(io)?;
        }
        Ok(())
    }

    /// Opens the wizard on the open project (TRN-031: a project must be open), starting
    /// from the stored assignments (TRN-038).
    pub fn open_standard_change(&mut self) -> Result<(), String> {
        if !self.has_project() {
            return Err("no project is open".into());
        }
        // TRN-036: the delivered libraries and schemes are there to choose.
        symbol_store::install_delivered(&self.symbols_dir)?;
        if let Err(e) = self.install_assignment_schemes() {
            // A symbols folder nobody may write to: the schemes are still offered.
            self.log_message(modules::MASTER_DATA, 4, Severity::Warning, &e, None);
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let source = p.path.clone();
        let name = seized_store::project_file::project_name(p);
        let mut master = sc::master_data(&p.session.doc, self.master_data_from_settings());
        sc::prefill(&mut master, &self.stored_master());
        let mut form_types = BTreeMap::new();
        if master.iter().any(|r| r.kind == MasterKind::Form) {
            for item in seized_core::master_data::project_items(&p.session.doc) {
                if let Data::Form(f) = &item.data {
                    form_types.insert(f.name.clone(), f.form_type.clone());
                }
            }
            for name in self.form_names() {
                if let Ok(f) = seized_store::forms_store::load(&self.forms_dir, &name) {
                    form_types.entry(name).or_insert(f.form_type);
                }
            }
        }
        let signs = SIGN_SETTINGS
            .iter()
            .filter_map(|k| Some((k.to_string(), self.settings.get(k).ok()?.clone())))
            .collect();
        self.standard_change = Some(Wizard {
            step: Step::Project,
            source,
            target_name: format!("{name}_converted"),
            target_dir: self.projects_dir.display().to_string(),
            source_properties: true,
            hide_point_designations: false,
            basic_project: String::new(),
            basic: None,
            rotation: Rotation::None,
            master,
            form_types,
            files: Vec::new(),
            preset: BTreeMap::new(),
            libraries: Vec::new(),
            schemes: self.stored_schemes(),
            editor: None,
            structure: StructureEdit::of(&self.settings),
            page_schemes: self.page_schemes.clone(),
            device_schemes: self.device_schemes.clone(),
            signs,
            signs_dialog: None,
            renumber: false,
            formats: FormatsDialog::of(&self.settings),
            formats_dialog: None,
            identifier_sets: n::identifier_sets(&self.settings),
            identifier_set: n::active_identifier_set(&self.settings).0,
            error: None,
        });
        Ok(())
    }

    /// The libraries in the symbol libraries folder and the delivered ones.
    pub fn available_symbol_libraries(&self) -> Vec<String> {
        symbol_store::available(&self.symbols_dir)
    }

    /// A path typed in the wizard with its variables replaced (TRN-032, TRN-033), the open
    /// project's among them: the target may lie beside its source.
    fn wizard_path(&self, text: &str) -> Result<PathBuf, String> {
        self.project_path_vars()
            .expand(text.trim())
            .map(PathBuf::from)
            .map_err(|e| e.to_string())
    }

    /// Reads the basic project when another one is chosen (TRN-033); its structure schemes,
    /// numbering formats and identifier sets are offered from then on.
    fn read_basic(&self, w: &mut Wizard) -> Result<(), String> {
        if w.basic_project.trim().is_empty() {
            w.basic = None;
            return Ok(());
        }
        let path = self.wizard_path(&w.basic_project)?;
        if w.basic.as_ref().is_some_and(|b| b.path == path) {
            return Ok(());
        }
        let read = BasicSettings::read(&path).map_err(|e| e.to_string())?;
        // As a project made from it on this computer: the user's layers stay.
        let mut settings = self.settings.clone();
        settings.load_layer(seized_core::settings::Layer::Project, read.settings.clone());
        let from = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        for set in [&mut w.page_schemes, &mut w.device_schemes] {
            let mut all: BTreeMap<String, BTreeMap<String, Value>> = set
                .iter()
                .map(|s| (s.name.clone(), s.values.clone()))
                .collect();
            let schemes = read.schemes(&set.group)?;
            let known: Vec<String> = all.keys().cloned().collect();
            add_named(
                &mut all,
                schemes.into_iter().map(|s| (s.name, s.values)).collect(),
                &from,
            );
            for (name, values) in all {
                if !known.contains(&name) {
                    set.create(&name, "", SchemeOrigin::Project, values)
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        add_named(
            &mut w.formats.schemes,
            n::read_schemes(&settings.text(n::ONLINE_SCHEMES_SETTING)),
            &from,
        );
        add_named(&mut w.identifier_sets, n::identifier_sets(&settings), &from);
        w.basic = Some(Basic { path, settings });
        Ok(())
    }

    /// The settings `from` stands for.
    fn settings_from<'a>(&'a self, w: &'a Wizard, from: From) -> Result<&'a Settings, String> {
        match from {
            From::Source => Ok(&self.settings),
            From::Basic => w
                .basic
                .as_ref()
                .map(|b| &b.settings)
                .ok_or_else(|| "Choose a basic project in the step Rotation/flipping".into()),
        }
    }

    /// Gives the target the whole structure of the source or the basic project (TRN-037).
    pub fn take_structure(&self, w: &mut Wizard, from: From) -> Result<(), String> {
        let s = self.settings_from(w, from)?;
        let signs = SIGN_SETTINGS
            .iter()
            .filter_map(|k| Some((k.to_string(), s.get(k).ok()?.clone())))
            .collect();
        w.structure = StructureEdit::of(s);
        w.signs = signs;
        Ok(())
    }

    /// Gives the target the online numbering of the source or the basic project (TRN-038).
    pub fn take_numbering(&self, w: &mut Wizard, from: From) -> Result<(), String> {
        let s = self.settings_from(w, from)?;
        let (formats, set) = (FormatsDialog::of(s), n::active_identifier_set(s).0);
        let schemes = std::mem::take(&mut w.formats.schemes);
        w.formats = FormatsDialog { schemes, ..formats };
        w.identifier_set = set;
        Ok(())
    }

    /// Brings the wizard's later steps up to date with what earlier ones chose: on every
    /// change of step, and before finishing.
    pub fn prepare_standard_change(&self, w: &mut Wizard) -> Result<(), String> {
        self.read_basic(w)?;
        w.list_libraries();
        self.check_libraries(w);
        if !w.steps().contains(&w.step) {
            w.step = Step::Structure;
        }
        Ok(())
    }

    /// The status of each row of the Symbols step (TRN-036).
    fn check_libraries(&self, w: &mut Wizard) {
        let statuses: Vec<Status> = w
            .libraries
            .iter()
            .map(|r| self.library_status(w, r))
            .collect();
        for (r, s) in w.libraries.iter_mut().zip(statuses) {
            r.status = s;
        }
    }

    /// Whether the row's scheme converts every symbol the project uses (TRN-035).
    fn library_status(&self, w: &Wizard, r: &LibraryRow) -> Status {
        let Some(s) = r.scheme() else {
            return Status::NoTarget;
        };
        let (Ok(a), Ok(b), Some(session)) = (
            self.source_library(&r.source),
            self.target_library(w, &r.target),
            self.session(),
        ) else {
            return Status::MissingSymbol;
        };
        let used = seized_core::project_symbols::usage(&session.doc, &r.source).0;
        let of = |(number, variant): &(u32, seized_core::symbol::VariantName)| {
            s.rows
                .iter()
                .find(|x| x.source == *number && x.source_variant == variant.label())
        };
        used.iter()
            .map(|u| of(u).map_or(Status::NoTarget, |x| sc::check(x, &a, &b, Some(w.rotation))))
            .find(|x| *x != Status::Ok)
            // A project using nothing of the library: the scheme as a whole.
            .unwrap_or_else(|| {
                if used.is_empty() {
                    sc::check_scheme(s, &a, &b, Some(w.rotation))
                } else {
                    Status::Ok
                }
            })
    }

    /// Library `name` as the project holds it: what the conversion works on.
    fn source_library(&self, name: &str) -> Result<SymbolLibrary, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let own = seized_core::project_symbols::libraries(doc)
            .into_iter()
            .find(|l| l.name == name);
        let Some(own) = own else {
            return symbol_store::load_named(&self.symbols_dir, name);
        };
        Ok(SymbolLibrary {
            name: name.to_string(),
            symbols: seized_core::project_symbols::symbols(doc, own.id)?
                .into_iter()
                .map(|s| (s.number, s))
                .collect(),
            ..SymbolLibrary::default()
        })
    }

    /// Library `name` to convert to: a file chosen, else the libraries folder's.
    fn target_library(&self, w: &Wizard, name: &str) -> Result<SymbolLibrary, String> {
        let chosen = w.files.iter().find_map(|i| match &i.data {
            Data::Library(l) if l.name == name => Some(l.clone()),
            _ => None,
        });
        match chosen {
            Some(l) => Ok(l),
            None => symbol_store::load_named(&self.symbols_dir, name),
        }
    }

    /// The definition of the plot frame, form or library that replaces row `r` (TRN-034);
    /// none for a frame every project knows or an item the project holds.
    fn replacement_item(&self, w: &Wizard, r: &MasterRow) -> Result<Option<Item>, String> {
        let (Some(c), Some(name)) = (r.kind.category(), r.replacement()) else {
            return Ok(None);
        };
        if c == Category::SymbolLibrary {
            return self.target_library(w, name).map(|l| {
                Some(Item {
                    data: Data::Library(l),
                    modified: None,
                })
            });
        }
        let named = |i: &&Item| {
            i.data.category() == c && seized_core::master_data::same(i.data.name(), name)
        };
        if let Some(i) = w.files.iter().find(named) {
            return Ok(Some(i.clone()));
        }
        if let Some(i) = self.master_data_folders().load(c, name)? {
            return Ok(Some(i));
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let held = seized_core::master_data::project_items(doc)
            .iter()
            .any(|i| named(&i));
        let built_in = c == Category::PlotFrame
            && seized_core::plot_frame::built_in()
                .iter()
                .any(|f| f.name == name);
        if held || built_in {
            Ok(None)
        } else {
            Err(format!("{name}: no such {}", r.kind.label().to_lowercase()))
        }
    }

    /// The project settings the target gets instead of the source's (TRN-037, TRN-038).
    fn target_values(&self, w: &Wizard) -> Result<LayerValues, String> {
        let mut v = w.signs.clone();
        let mut set = |k: &str, x: Value| v.insert(k.to_string(), x);
        let s = &w.structure;
        set(
            "project.structure.page_scheme",
            Value::Text(s.scheme_name.clone()),
        );
        set(
            "project.structure.page_blocks",
            Value::Text(s.scheme.to_text()),
        );
        set(
            seized_core::boxes::EXTENDED_REFERENCE,
            Value::Bool(s.extended),
        );
        for c in DeviceCategory::ALL {
            set(c.setting(), Value::Text(s.devices.of(c).to_text()));
            if let Some(k) = c.superior_setting() {
                set(k, Value::Bool(s.devices.superior(c)));
            }
        }
        for (k, x) in w.formats.values()? {
            set(k, x);
        }
        set(
            n::IDENTIFIER_SET_SETTING,
            Value::Text(w.identifier_set.clone()),
        );
        // A set of the basic project's comes along when it is the one chosen.
        let mut own =
            n::read_schemes::<n::IdentifierSet>(&self.settings.text(n::IDENTIFIER_SCHEMES_SETTING));
        if !own.contains_key(&w.identifier_set)
            && !n::shipped_identifier_sets().contains_key(&w.identifier_set)
            && let Some(x) = w.identifier_sets.get(&w.identifier_set)
        {
            own.insert(w.identifier_set.clone(), x.clone());
            set(
                n::IDENTIFIER_SCHEMES_SETTING,
                Value::Text(n::write_schemes(&own)),
            );
        }
        v.retain(|k, x| self.settings.get(k).ok() != Some(x));
        Ok(v)
    }

    /// What the wizard's choices ask of the conversion.
    fn conversion(&self, w: &Wizard) -> Result<Options, String> {
        let mut items = Vec::new();
        let mut schemes = Vec::new();
        for r in &w.master {
            let Some(name) = r.replacement() else {
                continue;
            };
            if r.kind == MasterKind::Form
                && let (Some(a), Some(b)) = (w.form_types.get(&r.name), w.form_types.get(name))
                && a != b
            {
                return Err(format!("{name}: a form of another type than {}", r.name));
            }
            items.extend(self.replacement_item(w, r)?);
            if r.kind != MasterKind::SymbolLibrary {
                continue;
            }
            schemes.push(if r.individual {
                w.libraries
                    .iter()
                    .find(|l| l.source == r.name)
                    .and_then(LibraryRow::scheme)
                    .cloned()
                    .ok_or_else(|| format!("Choose an assignment scheme for {}", r.name))?
            } else {
                Scheme {
                    name: String::new(),
                    source_library: r.name.clone(),
                    target_library: name.to_string(),
                    individual: false,
                    rows: Vec::new(),
                }
            });
        }
        Ok(Options {
            source_properties: w.source_properties,
            rotation: w.rotation,
            hide_point_designations: w.hide_point_designations,
            replacements: w
                .master
                .iter()
                .filter(|r| r.kind != MasterKind::SymbolLibrary)
                .cloned()
                .collect(),
            items,
            schemes,
            settings: self.target_values(w)?,
        })
    }

    /// Finish (TRN-031): the converted copy written and opened; the source is only read.
    /// The assignments used are remembered (TRN-038) and, when asked, the target's devices
    /// renumbered.
    pub fn finish_standard_change(&mut self, w: &mut Wizard) -> Result<PathBuf, String> {
        let name = w.target_name.trim().to_string();
        if name.is_empty() {
            return Err("Enter the target project's name".into());
        }
        if !w.source_properties && w.basic_project.trim().is_empty() {
            return Err("Choose the basic project the project properties come from".into());
        }
        self.prepare_standard_change(w)?;
        let options = self.conversion(w)?;
        let (target, outcome) = seized_store::basic_project::change_standard(
            &w.source,
            &self.wizard_path(&w.target_dir)?,
            &name,
            w.basic.as_ref().map(|b| b.path.as_path()),
            &options,
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let path = target.path.clone();
        drop(target);
        // TRN-038: what this run used is offered in every later one.
        let mut master = self.stored_master();
        let today = seized_core::datetime::iso_date(self.env.now());
        sc::remember_master(&mut master, &w.master, &today);
        let mut stored = self.stored_schemes();
        let used: Vec<Scheme> = options
            .schemes
            .iter()
            .filter(|s| s.individual)
            .cloned()
            .collect();
        sc::remember_schemes(&mut stored, &used);
        self.set_user_assignments(&master, &stored)?;
        self.open_project_confirmed(&path, OpenMode::Default)?;
        self.status = format!("Converted to {}", path.display());
        self.complete_target(w, &outcome);
        Ok(path)
    }

    /// What the opened target still needs. The project is there already, so a failure is
    /// reported and the rest goes on.
    fn complete_target(&mut self, w: &Wizard, outcome: &Outcome) {
        let mut faults = Vec::new();
        take_origin(
            &mut self.page_schemes,
            &w.page_schemes,
            SchemeOrigin::Project,
        );
        take_origin(
            &mut self.device_schemes,
            &w.device_schemes,
            SchemeOrigin::Project,
        );
        for set in [self.page_schemes.clone(), self.device_schemes.clone()] {
            faults.extend(self.save_scheme_set(&set).err());
        }
        faults.extend(self.update_connections(true).err());
        if w.renumber {
            faults.extend(
                self.renumber_as_online()
                    .err()
                    .map(|e| format!("{}: {e}", self.i18n.tr("Renumber devices"))),
            );
        }
        let reports = self
            .session()
            .is_some_and(|s| !seized_core::report::report_blocks(&s.doc).is_empty());
        if reports {
            faults.extend(self.generate_project_reports().err());
        }
        for ((library, number), count) in &outcome.kept {
            faults.push(format!(
                "{library} {number}: {} ({count})",
                self.i18n.tr("symbol not exchanged")
            ));
        }
        if outcome.left_out > 0 {
            faults.push(format!(
                "{}: {}",
                self.i18n
                    .tr("Objects outside the plot frame's reporting range left out"),
                outcome.left_out
            ));
        }
        if faults.is_empty() {
            return;
        }
        let head = format!(
            "{}; {}: {}",
            self.status,
            self.i18n.tr("Notes in the system messages"),
            faults.len()
        );
        let parent = self.log_message(modules::PROJECT, 4, Severity::Warning, &head, None);
        for f in &faults {
            self.log_message(modules::PROJECT, 4, Severity::Warning, f, parent);
        }
        self.status = head;
    }

    fn set_user_assignments(
        &mut self,
        master: &[StoredMaster],
        schemes: &[Scheme],
    ) -> Result<(), String> {
        for (key, text) in [
            (sc::STORED_MASTER_SETTING, sc::write_stored(master)),
            (sc::STORED_SCHEMES_SETTING, sc::write_stored(schemes)),
        ] {
            if text != self.settings.text(key) {
                self.set_setting(key, Value::Text(text))?;
            }
        }
        Ok(())
    }

    /// The stored assignments dialog (TRN-038).
    pub fn open_stored_assignments(&mut self) {
        let schemes = self.stored_schemes();
        let load = |name: &str| symbol_store::load_named(&self.symbols_dir, name);
        let statuses = schemes
            .iter()
            .map(
                |s| match (load(&s.source_library), load(&s.target_library)) {
                    (Ok(a), Ok(b)) => sc::check_scheme(s, &a, &b, None),
                    _ => Status::MissingSymbol,
                },
            )
            .collect();
        self.stored_assignments = Some(StoredDialog {
            master: self.stored_master(),
            schemes,
            statuses,
        });
    }

    /// Deletes stored rows (TRN-038): gone for every later run, in every project.
    pub fn apply_stored_assignments(&mut self, d: &StoredDialog) -> Result<(), String> {
        self.set_user_assignments(&d.master, &d.schemes)
    }
}

/// The display order of a table's rows by its remembered sort, over the cells' texts.
fn sorted(
    ui: &egui::Ui,
    id: &'static str,
    rows: usize,
    text: impl Fn(usize, usize) -> String,
) -> (crate::table::Sort, Vec<usize>) {
    let sort: crate::table::Sort = ui
        .data(|d| d.get_temp(egui::Id::unique((id, "sort"))))
        .flatten();
    let mut order: Vec<usize> = (0..rows).collect();
    if let Some((c, descending)) = sort {
        order.sort_by_cached_key(|r| text(*r, c).to_lowercase());
        if descending {
            order.reverse();
        }
    }
    (sort, order)
}

/// A table of the wizard: `cell` draws cell (row, column) of the rows in `order`.
#[allow(clippy::too_many_arguments)]
fn table(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: &'static str,
    titles: &[&str],
    (sort, order): &(crate::table::Sort, Vec<usize>),
    selected: Option<usize>,
    mut cell: impl FnMut(&mut egui::Ui, usize, usize),
) {
    let titles: Vec<String> = titles.iter().map(|t| i.tr(t).to_string()).collect();
    let mut memory = state.table_memory(id);
    let shown = selected.and_then(|s| order.iter().position(|r| *r == s));
    let out = crate::table::show(
        ui,
        i,
        id,
        &titles,
        *sort,
        &mut memory,
        order.len(),
        shown,
        crate::table::Features::default(),
        |ui, r, c| cell(ui, order[r], c),
    );
    if let Some(sort) = out.sort_changed {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique((id, "sort")), sort));
    }
    if out.memory_changed {
        state.set_table_memory(id, memory);
    }
}

/// The wizard's windows.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    stored_window(state, ctx);
    let Some(mut w) = state.standard_change.take() else {
        return;
    };
    let i = state.i18n.clone();
    if w.editor.is_some() {
        schemes::window(state, ctx, &i, &mut w);
        state.standard_change = Some(w);
        return;
    }
    let (mut finish, mut cancel) = (false, false);
    let mut go = None;
    egui::Window::new(i.tr("Change of standard"))
        .collapsible(false)
        .default_size([860.0, 560.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("std_buttons")
                .resizable(false)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    if let Some(e) = &w.error {
                        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
                    }
                    ui.horizontal(|ui| {
                        for (label, by) in [("Back", -1), ("Next", 1)] {
                            let to = w.beside(by);
                            if ui
                                .add_enabled(to.is_some(), egui::Button::new(i.tr(label)))
                                .clicked()
                            {
                                go = to;
                            }
                        }
                        finish = ui.button(i.tr("Finish")).clicked();
                        cancel = ui.button(i.tr("Cancel")).clicked();
                    });
                });
            egui::CentralPanel::no_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    for s in w.steps() {
                        if ui.selectable_label(w.step == s, i.tr(s.label())).clicked() {
                            go = Some(s);
                        }
                    }
                });
                ui.separator();
                steps::show(state, ui, &i, &mut w);
            });
        });
    if let Some(step) = go {
        w.error = state.prepare_standard_change(&mut w).err();
        // A basic project that cannot be read is chosen again before going on.
        if w.error.is_none() || step == Step::Rotation {
            w.step = step;
        }
    }
    if finish {
        match state.finish_standard_change(&mut w) {
            Ok(_) => return,
            Err(e) => w.error = Some(e),
        }
    }
    if !cancel {
        state.standard_change = Some(w);
    }
}

/// The stored assignments window (TRN-038): rows deleted here are gone for every project.
fn stored_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.stored_assignments.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Stored assignments"))
        .collapsible(false)
        .default_size([760.0, 480.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("std_stored_buttons")
                .resizable(false)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    answer = crate::app::ok_cancel(ui, &i, "OK");
                });
            egui::Panel::bottom("std_stored_schemes_panel")
                .resizable(true)
                .default_size(200.0)
                .show(ui, |ui| {
                    ui.strong(i.tr("Symbol assignment schemes"));
                    let status = |k: usize| d.statuses.get(k).copied().unwrap_or(Status::NoTarget);
                    let text = |k: usize, c: usize| {
                        let s = &d.schemes[k];
                        match c {
                            0 => s.source_library.clone(),
                            1 => s.target_library.clone(),
                            2 => s.name.clone(),
                            _ => i.tr(status(k).label()).to_string(),
                        }
                    };
                    let order = sorted(ui, "std_stored_schemes", d.schemes.len(), text);
                    let mut delete = None;
                    table(
                        state,
                        ui,
                        &i,
                        "std_stored_schemes",
                        &["Source library", "Target library", "Scheme", "Status"],
                        &order,
                        None,
                        |ui, k, c| deletable(ui, &i, text(k, c), k, &mut delete),
                    );
                    if let Some(k) = delete {
                        d.schemes.remove(k);
                        d.statuses.remove(k);
                    }
                });
            egui::CentralPanel::no_frame().show(ui, |ui| {
                ui.strong(i.tr("Master data"));
                let text = |k: usize, c: usize| {
                    let s = &d.master[k];
                    match c {
                        0 => s.name.clone(),
                        1 => i.tr(s.kind.label()).to_string(),
                        2 => s.date.clone(),
                        3 => s.new_name.clone(),
                        _ if s.individual => i.tr("Yes").to_string(),
                        _ => String::new(),
                    }
                };
                let order = sorted(ui, "std_stored_master", d.master.len(), text);
                let mut delete = None;
                table(
                    state,
                    ui,
                    &i,
                    "std_stored_master",
                    &["Name", "Type", "Date", "New name", "Individual"],
                    &order,
                    None,
                    |ui, k, c| deletable(ui, &i, text(k, c), k, &mut delete),
                );
                if let Some(k) = delete {
                    d.master.remove(k);
                }
            });
        });
    match answer {
        Some(true) => {
            if let Err(e) = state.apply_stored_assignments(&d) {
                state.report_error(e);
            }
        }
        Some(false) => {}
        None => state.stored_assignments = Some(d),
    }
}

/// A cell of row `k` with the row's menu.
fn deletable(ui: &mut egui::Ui, i: &I18n, text: String, k: usize, delete: &mut Option<usize>) {
    ui.add(egui::Label::new(&text).sense(egui::Sense::click()))
        .context_menu(|ui| {
            if ui.button(i.tr("Copy")).clicked() {
                ui.ctx().copy_text(text.clone());
                ui.close();
            }
            if ui.button(i.tr("Delete")).clicked() {
                *delete = Some(k);
                ui.close();
            }
        });
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "project.change_standard",
            "Change of standard…",
            "Make a converted copy of the project for another standard: properties, rotation, plot frames, forms, symbols, structure and numbering",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.open_standard_change().map_err(crate::actions::fail),
    );
    r.enabled_when("project.change_standard", AppState::has_project);
    r.register(
        seized_core::action::ActionDef::new(
            "settings.change_standard_assignments",
            "Stored change-of-standard assignments…",
            "The master data assignments and symbol schemes the change of standard reuses; deleted rows are gone for every project",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.open_stored_assignments();
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn the_wizard_converts_a_copy_and_opens_it() {
        // TRN-031 through the app: Finish opens a new project, the source still there.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let source = s.project.as_ref().unwrap().path.clone();
        s.open_standard_change().unwrap();
        let mut w = s.standard_change.clone().unwrap();
        w.target_dir = tmp.path().display().to_string();
        w.target_name = "P_NFPA".into();
        w.rotation = Rotation::Ccw90;
        let path = s.finish_standard_change(&mut w).unwrap();
        assert!(path.is_file());
        assert!(source.is_file());
        assert_eq!(s.project.as_ref().unwrap().path, path);
        // Without the source's properties, a basic project is needed.
        let mut w2 = w.clone();
        w2.source_properties = false;
        w2.target_name = "P2".into();
        assert!(s.finish_standard_change(&mut w2).is_err());
    }

    #[test]
    fn a_deleted_stored_assignment_no_longer_appears() {
        // TRN-038: a run's replacement is offered in the next run until deleted.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let source = s.project.as_ref().unwrap().path.clone();
        s.open_standard_change().unwrap();
        let mut w = s.standard_change.clone().unwrap();
        assert!(!w.master.is_empty(), "the project's plot frame is listed");
        let frame = seized_core::plot_frame::built_in()[1].name.clone();
        w.master[0].new_name.clone_from(&frame);
        w.target_dir = tmp.path().display().to_string();
        w.target_name = "P_1".into();
        s.finish_standard_change(&mut w).unwrap();
        s.open_project_confirmed(&source, OpenMode::Default)
            .unwrap();
        s.open_standard_change().unwrap();
        let again = s.standard_change.clone().unwrap();
        assert_eq!(again.master[0].new_name, frame, "stored and prefilled");
        s.open_stored_assignments();
        let mut d = s.stored_assignments.clone().unwrap();
        assert_eq!(d.master.len(), 1);
        d.master.clear();
        s.apply_stored_assignments(&d).unwrap();
        s.open_standard_change().unwrap();
        let after = s.standard_change.clone().unwrap();
        assert!(
            after.master[0].new_name.is_empty(),
            "the deleted assignment is gone"
        );
    }

    #[test]
    fn an_iec_project_converts_to_nfpa_symbols() {
        // TRN-036 through the app: the delivered IEC-to-NFPA scheme is offered for the
        // starter library and converts its components.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        symbol_store::install_delivered(&s.symbols_dir).unwrap();
        let lib = seized_core::symbol_starter::library();
        let p = s.project.as_mut().unwrap();
        if !seized_core::project_symbols::libraries(&p.session.doc)
            .iter()
            .any(|l| l.name == lib.name)
        {
            let (_, changes) =
                seized_core::project_symbols::add(&p.session.doc, p.root, &lib).unwrap();
            p.session
                .commit_edit(
                    "Add library",
                    seized_core::command::Edit {
                        user: changes,
                        system: Vec::new(),
                    },
                )
                .unwrap();
        }
        s.open_standard_change().unwrap();
        let mut w = s.standard_change.clone().unwrap();
        w.set_rotation(Rotation::Ccw90);
        s.prepare_standard_change(&mut w).unwrap();
        let row = w
            .libraries
            .iter()
            .find(|r| r.source == seized_core::symbol_starter::NAME)
            .expect("turned towards NFPA, the library is assigned individually");
        assert_eq!(row.target, seized_core::symbol_starter::NFPA_NAME);
        assert_eq!(row.status, Status::Ok, "by the delivered scheme");
        w.target_dir = tmp.path().display().to_string();
        w.target_name = "P_NFPA".into();
        s.finish_standard_change(&mut w).unwrap();
        let doc = &s.project.as_ref().unwrap().session.doc;
        assert!(
            seized_core::project_symbols::libraries(doc)
                .iter()
                .any(|l| l.name == seized_core::symbol_starter::NFPA_NAME)
        );
        // The used scheme is stored for later runs (TRN-038).
        assert!(
            s.stored_schemes()
                .iter()
                .any(|x| x.target_library == seized_core::symbol_starter::NFPA_NAME)
        );
    }
}
