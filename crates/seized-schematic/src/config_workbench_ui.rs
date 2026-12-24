//! The configurator workbench (T11.1, T11.4; ADR-0172; spec ECM-001, ECM-002, ECM-003,
//! ECM-005, ECC-025, ECC-026, ECC-027, ECC-030, ECA-058, ECT-015): the model chosen by the
//! connection option or the history; its views as dock panels (library catalog, project
//! catalog, properties) kept in step because they all read the one model; component editors
//! whose edits wait in a draft until saved; perspectives as workspaces; the project wizard;
//! and instantiating a class by dropping it on a project's root.

use std::collections::BTreeMap;
use std::path::Path;

use eframe::egui;

use crate::config_assist_ui::Fields;
use seized_core::command::Change;
use seized_core::config_assist::Place;
use seized_core::config_component::{self as cc, Datum};
use seized_core::config_log::Severity;
use seized_core::config_model::{self as cm, AssemblyKind, Connection};
use seized_core::config_source as cs;
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;
use seized_store::config_model_store::ModelDb;

use crate::dock::{self, Tab};
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "Workbench";

/// The connection option (ECA-058), the model file chosen before, the files used before
/// (ECM-002) and the perspective the workbench was closed in (ECC-025): user settings.
pub const CONNECTION_SETTING: &str = "user.configurator.connection";
pub const MODEL_FILE_SETTING: &str = "user.configurator.model_file";
pub const HISTORY_SETTING: &str = "user.configurator.history";
pub const PERSPECTIVE_SETTING: &str = "user.configurator.perspective";
/// The message log's retention (ECM-022) and the file-system name check (ECA-051).
pub const LOG_ACTIVITIES_SETTING: &str = "user.configurator.log_activities";
pub const LOG_HOURS_SETTING: &str = "user.configurator.log_hours";
pub const NAME_CHECK_VAR: &str = "config_model.name_check";
/// How many files the history keeps.
const HISTORY: usize = 10;

/// The predefined perspectives (ECC-030): workspaces of these names redefine them.
pub const ENGINEERING: &str = "Configurator Engineering";
pub const PROJECT: &str = "Configurator Project";
pub const SYNCHRONIZATION: &str = "Configurator Synchronization";
pub const JOB_SERVER: &str = "Configurator Job Server";
/// The predefined perspectives (ECC-030).
pub const PERSPECTIVES: [&str; 4] = [ENGINEERING, PROJECT, SYNCHRONIZATION, JOB_SERVER];

/// A component editor's pending edits (ECC-027): nothing reaches the model until Save.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassDraft {
    pub name: String,
    pub comment: String,
    pub superclass: String,
    /// ECT-013: no instances of its own.
    pub is_abstract: bool,
    /// ECT-012: the image, set on architecture components only.
    pub image: String,
    /// The template, macro or text file of a discipline class (ADR-0175, ADR-0180).
    pub resource: String,
    /// A text class's output type (ECM-035), its key; empty: inherited.
    pub output: String,
    /// The class's own parameters.
    pub parameters: Vec<ParameterDraft>,
    /// The installed components (ECM-011): inherited, own and new.
    pub installed: Vec<InstalledDraft>,
    /// Own parameters, installed components and placeholders removed in the draft.
    pub removed: Vec<ObjectId>,
    /// The placeholders and extension points (ECC-007, ECM-024): inherited, own and new.
    pub placeholders: Vec<PlaceholderDraft>,
    /// The class's form UI document (ECC-024).
    pub form_ui: String,
    /// ECM-024: an interface, and the interfaces it implements or extends itself.
    pub is_interface: bool,
    pub interfaces: Vec<String>,
    /// ECC-008: a level component's rules; none for any other class.
    pub level: Option<LevelDraft>,
}

/// The rules of a level component (ECC-008, ECT-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelDraft {
    /// Its components may stand on the configuration root.
    pub top: bool,
    /// The levels, by name, whose components may go into its own.
    pub below: Vec<String>,
}

/// What an empty project's Add > Mechatronic offers (ECM-017).
#[derive(Debug, Clone)]
pub struct Adding {
    pub root: ObjectId,
    /// The level chosen.
    pub level: String,
    /// The components of the level, and whether they are inserted.
    pub classes: Vec<(String, bool)>,
    pub filter: String,
}

/// The finder's state (ECC-034).
#[derive(Debug, Clone, Default)]
pub struct Finder {
    pub query: seized_core::config_finder::Query,
    /// The kinds of object looked for; none: every kind (ECM-019).
    pub kinds: Vec<seized_core::config_finder::Kind>,
    /// Only the selected assembly's objects.
    pub in_selected: bool,
    pub results: Vec<seized_core::config_finder::Row>,
    pub marked: Vec<bool>,
    pub export_path: String,
    pub headings: bool,
    /// Open the export with the system's application once written.
    pub open_export: bool,
    /// The texts searched for, the latest first.
    pub history: Vec<String>,
    /// The column the results are sorted by, and whether downwards.
    pub sort: (usize, bool),
}

impl Finder {
    /// Sorts the results by column `k`, the other way round when they are already.
    pub fn sort_by(&mut self, k: usize) {
        let down = self.sort == (k, false);
        self.sort = (k, down);
        self.marked.resize(self.results.len(), false);
        let mut rows: Vec<_> = std::mem::take(&mut self.results)
            .into_iter()
            .zip(std::mem::take(&mut self.marked))
            .collect();
        let key = |r: &seized_core::config_finder::Row| {
            [&r.name, &r.unit, &r.comment, &r.ty, &r.meta][k].to_lowercase()
        };
        rows.sort_by(|(a, _), (b, _)| {
            let o = key(a).cmp(&key(b));
            if down { o.reverse() } else { o }
        });
        (self.results, self.marked) = rows.into_iter().unzip();
    }
}

/// A placeholder in a component editor (ECC-007, ECM-024).
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceholderDraft {
    pub id: Option<ObjectId>,
    pub name: String,
    pub ty: String,
    pub multiplicity: String,
    pub extension: bool,
    pub selection: String,
    pub inherited: bool,
}

/// A parameter definition's editable attributes (ECM-012).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DefinitionDraft {
    pub comment: String,
    pub validity: String,
    pub warning: String,
    /// The literals of the values.
    pub selection: Vec<String>,
    pub standardized: bool,
}

impl DefinitionDraft {
    fn of(o: &seized_core::object::Object) -> Self {
        use seized_core::config_param_def as pd;
        DefinitionDraft {
            comment: o.text(cm::COMMENT_KEY).to_string(),
            validity: o.text(pd::VALIDITY_KEY).to_string(),
            warning: o.text(pd::WARNING_KEY).to_string(),
            selection: o
                .text(pd::SELECTION_KEY)
                .lines()
                .map(String::from)
                .collect(),
            standardized: o.get(pd::STANDARDIZED_KEY).and_then(Value::as_bool) == Some(true),
        }
    }
}

/// A class's own parameter in a component editor (ECM-012).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParameterDraft {
    /// None for a new one.
    pub id: Option<ObjectId>,
    pub name: String,
    pub ty: String,
    pub comment: String,
    pub formula: String,
    /// What a function block declares it as (ECC-015).
    pub kind: Option<seized_core::config_plc::Kind>,
}

impl ParameterDraft {
    fn of(doc: &Document, p: &seized_core::object::Object) -> Self {
        ParameterDraft {
            id: Some(p.id),
            name: cm::name(p).to_string(),
            ty: cc::param_type(doc, p),
            comment: p.text(cm::COMMENT_KEY).to_string(),
            formula: p.text(cc::FORMULA_KEY).to_string(),
            kind: seized_core::config_plc::kind_of(p),
        }
    }

    /// A new parameter `name` of type `ty`.
    pub fn new(name: &str, ty: &str, formula: &str) -> Self {
        ParameterDraft {
            name: name.into(),
            ty: ty.into(),
            formula: formula.into(),
            ..Self::default()
        }
    }
}

/// An installed component in a component editor (ECM-011, ECT-014, ECT-017).
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledDraft {
    /// None for one added in the draft.
    pub id: Option<ObjectId>,
    pub name: String,
    /// The installed class, by absolute name.
    pub of: String,
    pub disabler: String,
    /// A value per parameter of the installed class; empty text sets none.
    pub values: Vec<(String, String)>,
    /// From a superclass: shown, edited in the class that installs it, or set anew here.
    pub inherited: bool,
    /// The values the superclass's one of this name sets, which hold where none is set here
    /// (ECM-008).
    pub base: Vec<(String, String)>,
}

/// The parameter names of class `of`.
fn parameter_names(doc: &Document, of: &str) -> Vec<String> {
    cc::class_named(doc, of)
        .map(|c| {
            cc::parameters(doc, c)
                .into_iter()
                .map(|p| cm::name(p).to_string())
                .collect()
        })
        .unwrap_or_default()
}

impl ClassDraft {
    /// `base`, or `base_1`, `base_2`, … when an installed component of the draft has that
    /// name (ECT-014).
    pub fn free_name(&self, base: &str) -> String {
        let taken = |n: &str| self.installed.iter().any(|i| i.name == n);
        if !taken(base) {
            return base.to_string();
        }
        (1..)
            .map(|n| format!("{base}_{n}"))
            .find(|n| !taken(n))
            .expect("a free name")
    }

    fn of(doc: &Document, id: ObjectId) -> Option<ClassDraft> {
        let c = doc.get(id).filter(|o| o.class == cc::CLASS_CLASS)?;
        Some(ClassDraft {
            name: cm::name(c).to_string(),
            comment: c.text(cm::COMMENT_KEY).to_string(),
            superclass: c.text(cc::SUPER_KEY).to_string(),
            is_abstract: c.get(cc::ABSTRACT_KEY).and_then(Value::as_bool) == Some(true),
            image: c.text(cc::IMAGE_KEY).to_string(),
            resource: c
                .text(seized_core::config_discipline::RESOURCE_KEY)
                .to_string(),
            output: c
                .text(seized_core::config_text_discipline::OUTPUT_KEY)
                .to_string(),
            parameters: doc
                .children(id)
                .filter(|o| o.class == cc::PARAMETER_CLASS)
                .map(|p| ParameterDraft::of(doc, p))
                .collect(),
            installed: cc::installed(doc, c)
                .into_iter()
                .map(|i| {
                    let (own, base): (Vec<_>, Vec<_>) = cc::effective_values(doc, c, i)
                        .into_iter()
                        .partition(|(_, own, _)| *own);
                    let plain = |v: Vec<(String, bool, String)>| -> Vec<(String, String)> {
                        v.into_iter().map(|(n, _, t)| (n, t)).collect()
                    };
                    let (set, base) = (plain(own), plain(base));
                    InstalledDraft {
                        id: Some(i.id),
                        name: cm::name(i).to_string(),
                        of: i.text(cc::OF_KEY).to_string(),
                        disabler: i.text(cc::DISABLER_KEY).to_string(),
                        values: parameter_names(doc, i.text(cc::OF_KEY))
                            .into_iter()
                            .map(|p| {
                                let t = set
                                    .iter()
                                    .find(|(n, _)| *n == p)
                                    .map(|(_, t)| t.clone())
                                    .unwrap_or_default();
                                (p, t)
                            })
                            .collect(),
                        inherited: i.parent != Some(id),
                        base,
                    }
                })
                .collect(),
            removed: Vec::new(),
            placeholders: cc::placeholders(doc, c)
                .into_iter()
                .map(|p| PlaceholderDraft {
                    id: Some(p.id),
                    name: cm::name(p).to_string(),
                    ty: p.text(cc::TYPE_KEY).to_string(),
                    multiplicity: p.text(cc::MULTIPLICITY_KEY).to_string(),
                    extension: p.get(cc::EXTENSION_KEY).and_then(Value::as_bool) == Some(true),
                    selection: p.text(cc::SELECTION_KEY).to_string(),
                    inherited: p.parent != Some(id),
                })
                .collect(),
            form_ui: seized_core::config_form::form_ui(doc, id).to_string(),
            is_interface: cc::is_interface(c),
            interfaces: cc::interfaces(c).into_iter().map(String::from).collect(),
            level: cc::level_of(doc, c)
                .filter(|l| l.id == id)
                .map(|l| LevelDraft {
                    top: l.get(cc::TOP_KEY).and_then(Value::as_bool) == Some(true),
                    below: l
                        .text(cc::PERMITTED_KEY)
                        .lines()
                        .map(|n| n.trim().to_string())
                        .filter(|n| !n.is_empty())
                        .collect(),
                }),
        })
    }
}

/// The new-project wizard (ECM-005, ECT-015): name, imported libraries, top-level
/// components to instantiate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectWizard {
    pub name: String,
    pub imports: Vec<String>,
    pub components: Vec<String>,
}

/// A new component being derived from another through the context menu (ECM-008): what it does
/// not inherit.
#[derive(Debug, Clone, PartialEq)]
pub struct Deriving {
    pub parent: ObjectId,
    pub superclass: String,
    pub name: String,
    pub is_abstract: bool,
    pub comment: String,
}

/// The open workbench: its model (none until one is chosen) and what its views hold.
pub struct Workbench {
    pub model: Option<ModelDb>,
    /// Where on the server the model lies, when it is a copy of one there (ADR-0289).
    pub server: Option<crate::config_server_ui::ServerModel>,
    pub server_view: crate::config_server_ui::ServerView,
    pub perspective: String,
    pub selected: Option<ObjectId>,
    pub editors: BTreeMap<ObjectId, ClassDraft>,
    /// The drafts of the action editors (ECC-023) and of the library and project editors.
    pub actions: BTreeMap<ObjectId, seized_core::config_action::Sequence>,
    pub assemblies: BTreeMap<ObjectId, crate::config_assembly_ui::AssemblyDraft>,
    /// The pages of the editors, and the order they were visited in (ECC-027).
    pub pages: BTreeMap<ObjectId, crate::config_editor_ui::Pages>,
    pub history: crate::config_editor_ui::History,
    /// Objects marked beside the selected one with Ctrl+click (ECC-023, ECM-017).
    pub marked: Vec<ObjectId>,
    /// The project catalog's filter (ECM-005).
    pub project_filter: String,
    /// The class being derived from the context menu (ECM-008).
    pub deriving: Option<Deriving>,
    pub wizard: Option<ProjectWizard>,
    pub name: String,
    pub comment: String,
    pub imports: Vec<String>,
    pub superclass: String,
    pub file: String,
    pub read_only: bool,
    pub perspective_name: String,
    /// Where Generate puts the new project (ADR-0175).
    pub gen_folder: String,
    pub gen_name: String,
    /// Text typed into form UI inputs not yet written: by component and parameter
    /// (ADR-0177); written on Enter or when the field loses focus.
    /// The form pages' state between frames (ECU-006 to ECU-010).
    pub forms: crate::config_form_ui::FormState,
    /// Form UI documents open in the XML editor, by class (ECC-029).
    pub form_sources: BTreeMap<ObjectId, crate::config_form_source_ui::FormSource>,
    /// Whether rendered form elements show the arrows to their source (ECU-004), and
    /// whether Ctrl+Alt was down in the frame before (the toggle is its press).
    pub form_arrows: bool,
    pub form_arrows_held: bool,
    /// The command browser (ECU-048), with its filter text, while open.
    pub command_browser: Option<String>,
    /// The method editor's pages, by class or command (ECT-002).
    pub methods: BTreeMap<ObjectId, crate::config_method_ui::MethodPage>,
    /// The imported-libraries graph shows only direct imports (ECM-004).
    pub imports_direct_only: bool,
    /// The message log (ECM-022): every action with the messages it produced.
    pub log: seized_core::config_log::Log,
    /// The searches, maintenance and analysis views (ECM-019 to ECM-022).
    pub tools: crate::config_tools_ui::Tools,
    /// Model exchange and team work (ECM-030, ECM-031).
    pub exchange: crate::config_exchange_ui::ExchangeState,
    /// The parameter definition being edited in the properties view.
    pub definition: Option<(ObjectId, DefinitionDraft)>,
    /// The type of a new parameter definition.
    pub param_type: String,
    /// The views' filter (ECC-033).
    pub filter: seized_core::config_finder::Filter,
    /// The project whose objects were selected last (ECA-029).
    pub project: Option<ObjectId>,
    /// The filter's type list as typed, comma-separated.
    pub filter_types: String,
    /// Link the views' selection with the active editor (ECC-031), and what it last followed.
    pub sync: bool,
    pub synced: Option<ObjectId>,
    /// The finder (ECC-034).
    pub finder: Finder,
    /// The notes section (ECC-028).
    pub notes: crate::config_notes_ui::NoteState,
    /// The objects asked to be deleted, each with whether it goes, waiting for confirmation
    /// (ECM-017).
    pub confirm_delete: Vec<(ObjectId, bool)>,
    /// The levels' components offered for an empty project (ECM-017).
    pub adding: Option<Adding>,
    /// The component selector's base class and column filters (ECM-017).
    pub selector_base: String,
    pub selector_filters: Vec<String>,
    pub message: Option<String>,
    /// The user logged in (ECM-034); none until a login where authorization is active.
    pub user: Option<String>,
    /// The data sources' connection pools (ADR-0183).
    pub sources: seized_store::data_source::Sources,
    /// The editors of data and media sources (ECM-025, ECM-027).
    pub source_editors: crate::config_source_ui::SourceEditors,
    /// The formula cache while it runs (ECU-083); shared so an evaluation holds it while a
    /// command it calls stops the cache.
    pub formula_cache: Option<std::rc::Rc<seized_core::config_formula::Cache>>,
    /// The text disciplines of the selected project (ADR-0180).
    pub text: crate::config_text_ui::TextState,
    /// The IMX import wizard (ECT-031).
    pub import: crate::config_import_ui::ImportWizard,
    /// Creating components from resources and synchronizing them (ECM-009, ECM-010).
    pub resources: crate::config_resource_ui::ResourceState,
    /// The schematic discipline structure as generated (ECU-053).
    pub structures: crate::config_structure_ui::StructureView,
    /// The parts database on a server the model variables name (ECA-043).
    pub parts: Option<(
        seized_store::sql_server::Server,
        seized_store::parts_store::PartsDb,
    )>,
    pub login_name: String,
    pub login_password: String,
}

impl Workbench {
    fn with_model(model: Option<ModelDb>, perspective: &str) -> Self {
        Self {
            model,
            server: None,
            server_view: Default::default(),
            perspective: perspective.to_string(),
            selected: None,
            editors: BTreeMap::new(),
            actions: BTreeMap::new(),
            assemblies: BTreeMap::new(),
            pages: BTreeMap::new(),
            history: crate::config_editor_ui::History::default(),
            marked: Vec::new(),
            project_filter: String::new(),
            deriving: None,
            wizard: None,
            name: String::new(),
            comment: String::new(),
            imports: Vec::new(),
            superclass: cc::MECHATRONIC.to_string(),
            file: String::new(),
            read_only: false,
            perspective_name: String::new(),
            gen_folder: String::new(),
            gen_name: String::new(),
            forms: crate::config_form_ui::FormState::default(),
            form_sources: BTreeMap::new(),
            form_arrows: false,
            form_arrows_held: false,
            command_browser: None,
            methods: BTreeMap::new(),
            imports_direct_only: false,
            log: seized_core::config_log::Log::default(),
            tools: crate::config_tools_ui::Tools::default(),
            exchange: crate::config_exchange_ui::ExchangeState::default(),
            definition: None,
            param_type: "Integer".into(),
            filter: seized_core::config_finder::Filter::default(),
            project: None,
            filter_types: String::new(),
            sync: false,
            synced: None,
            finder: Finder::default(),
            notes: crate::config_notes_ui::NoteState::default(),
            confirm_delete: Vec::new(),
            adding: None,
            selector_base: String::new(),
            selector_filters: Vec::new(),
            message: None,
            user: None,
            sources: seized_store::data_source::Sources::default(),
            source_editors: crate::config_source_ui::SourceEditors::default(),
            formula_cache: None,
            text: crate::config_text_ui::TextState::default(),
            import: crate::config_import_ui::ImportWizard::default(),
            resources: crate::config_resource_ui::ResourceState::default(),
            structures: Default::default(),
            parts: None,
            login_name: String::new(),
            login_password: String::new(),
        }
    }
}

impl AppState {
    /// Puts `model`, a path or a server address, first in the history and has it opened at the
    /// next start.
    pub(crate) fn remember_model(&mut self, model: &str) -> Result<(), String> {
        let h = cm::remember(&self.settings.text(HISTORY_SETTING), model, HISTORY);
        self.set_setting(HISTORY_SETTING, Value::Text(h))?;
        self.set_setting(MODEL_FILE_SETTING, Value::Text(model.into()))
    }

    /// Opens the workbench (ECC-025): the model the connection option names, else the one
    /// chosen before; without either, the views ask for a file. The perspective is the one
    /// it was closed in.
    pub fn open_configurator(&mut self) -> Result<(), String> {
        let text = self
            .project_path_vars()
            .expand(&self.settings.text(CONNECTION_SETTING))
            .map_err(|e| e.to_string())?;
        let mut from_server = None;
        let model = match cm::parse_connection(&text)? {
            Connection::Empty => Some(ModelDb::empty()),
            Connection::Any => None,
            Connection::File { path, read_write } => {
                Some(ModelDb::open(Path::new(&path), !read_write).map_err(|e| e.to_string())?)
            }
            Connection::Server {
                host,
                name,
                read_write,
            } => {
                let (m, at) = self.fetch_server_model(&host, &name, !read_write)?;
                from_server = Some(at);
                Some(m)
            }
            Connection::Remembered => match self.settings.text(MODEL_FILE_SETTING) {
                p if p.trim().is_empty() => None,
                p if p.starts_with(cm::SERVER_SCHEME) => {
                    // The server may be out of reach; the workbench opens all the same and
                    // says so.
                    let opened = match cm::parse_connection(&p)? {
                        Connection::Server { host, name, .. } => {
                            self.fetch_server_model(&host, &name, false)
                        }
                        _ => Err(format!("{p} is no model on a server")),
                    };
                    match opened {
                        Ok((m, at)) => {
                            from_server = Some(at);
                            Some(m)
                        }
                        Err(e) => {
                            self.report_action_error(e);
                            None
                        }
                    }
                }
                p => Some(ModelDb::open(Path::new(p.trim()), false).map_err(|e| e.to_string())?),
            },
        };
        let perspective = match self.settings.text(PERSPECTIVE_SETTING) {
            p if p.trim().is_empty() => ENGINEERING.to_string(),
            p => p,
        };
        let mut w = Workbench::with_model(model, &perspective);
        w.server = from_server;
        w.log = self.kept_config_log();
        self.config_workbench = Some(w);
        self.config_pools_from_settings();
        self.set_config_perspective(&perspective)
    }

    /// Opens model file `path` for writing without a window or a perspective (the command
    /// line, ADR-0176): neither the connection option nor the history changes.
    pub fn open_config_model(&mut self, path: &Path) -> Result<(), String> {
        let m = ModelDb::open(path, false).map_err(|e| e.to_string())?;
        self.config_workbench = Some(Workbench::with_model(Some(m), ENGINEERING));
        Ok(())
    }

    pub(crate) fn workbench(&mut self) -> Result<&mut Workbench, String> {
        self.config_workbench
            .as_mut()
            .ok_or_else(|| "The configurator is not open".to_string())
    }

    pub(crate) fn model_mut(&mut self) -> Result<&mut ModelDb, String> {
        self.workbench()?
            .model
            .as_mut()
            .ok_or_else(|| "Choose a model file".to_string())
    }

    /// The open model's document.
    pub fn config_doc(&self) -> Option<&Document> {
        Some(&self.config_workbench.as_ref()?.model.as_ref()?.session.doc)
    }

    /// Commits `cs` into the model's unit of work.
    /// Commits `cs` as the user action `what`, which the message log records (ECM-022); the
    /// messages logged after it go below it.
    pub(crate) fn config_commit(&mut self, what: &str, cs: Vec<Change>) -> Result<(), String> {
        self.check_config_rights(&cs)?;
        self.model_mut()?
            .session
            .commit(what, cs)
            .map_err(|e| e.to_string())?;
        self.log_config_action(what);
        Ok(())
    }

    /// Starts the formula cache (ECU-083); a running one keeps its results.
    pub fn start_config_cache(&mut self) -> Result<(), String> {
        let w = self.workbench()?;
        if w.formula_cache.is_none() {
            w.formula_cache = Some(std::rc::Rc::default());
        }
        Ok(())
    }

    /// Stops the formula cache (ECU-083): its results are dropped, so formulas are evaluated
    /// afresh on the data as it now is.
    pub fn stop_config_cache(&mut self) -> Result<(), String> {
        if let Some(c) = self.workbench()?.formula_cache.take() {
            c.clear();
        }
        Ok(())
    }

    /// The formula cache, when it runs (ECU-083).
    pub(crate) fn config_cache(&self) -> Option<std::rc::Rc<seized_core::config_formula::Cache>> {
        self.config_workbench.as_ref()?.formula_cache.clone()
    }

    /// Selects the object named `name` in the workbench (ECM-029): an absolute name, else one
    /// relative to the selection; a class also opens in the component editor.
    pub fn open_config_object(&mut self, name: &str) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let name = name.trim();
        let id = seized_core::config_action::named(doc, name)
            .map(|o| o.id)
            .or_else(|| {
                let base = self.config_workbench.as_ref()?.selected?;
                let full = format!("{}.{name}", cm::absolute_name(doc, base));
                seized_core::config_action::named(doc, &full).map(|o| o.id)
            })
            .ok_or_else(|| format!("There is nothing named {name}"))?;
        let class = doc.get(id).is_some_and(|o| o.class == cc::CLASS_CLASS);
        self.select_config(id)?;
        if class {
            self.open_config_editor(id)?;
        }
        Ok(id)
    }

    /// The folder a model's relative files lie in: the model file's (ADR-0183).
    pub(crate) fn config_base_dir(&self) -> std::path::PathBuf {
        self.config_workbench
            .as_ref()
            .and_then(|w| w.model.as_ref())
            .and_then(|m| m.path.as_ref())
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
    }

    /// The data sources' pools with the preferences' settings (ECA-025).
    pub(crate) fn config_pools_from_settings(&mut self) {
        let n = |k: &str| {
            u64::try_from(self.settings.int(&format!("user.configurator.{k}"))).unwrap_or(0)
        };
        let settings = seized_store::pool::Settings {
            initial: n("pool_initial") as usize,
            minimum: n("pool_minimum") as usize,
            maximum: n("pool_maximum").max(1) as usize,
            increment: n("pool_increment").max(1) as usize,
            max_idle: std::time::Duration::from_secs(n("pool_idle_seconds")),
            max_age: std::time::Duration::from_secs(n("pool_age_seconds")),
            attempts: n("pool_attempts") as u32,
            pause: std::time::Duration::from_millis(n("pool_pause_ms")),
        };
        let java = self
            .settings
            .text(seized_core::config_prefs::JAVA_SETTING)
            .to_string();
        if let Some(w) = self.config_workbench.as_mut()
            && (w.sources.settings != settings || w.sources.java != java)
        {
            w.sources = seized_store::data_source::Sources::new(settings, java);
        }
    }

    /// Starts action `what` in the message log, with the retention the settings ask for.
    pub(crate) fn log_config_action(&mut self, what: &str) {
        let retain = usize::try_from(self.settings.int(LOG_ACTIVITIES_SETTING)).unwrap_or(0);
        let hours = u64::try_from(self.settings.int(LOG_HOURS_SETTING)).unwrap_or(0);
        if let Some(w) = self.config_workbench.as_mut() {
            w.log.retain = retain;
            w.log.hours = hours;
            w.log.action(what, seized_core::config_log::now());
        }
    }

    /// A message of the latest action in the message log (ECM-022).
    /// `component` names the part of the configurator that logs it, as the log file's
    /// layout shows it (ECA-032).
    pub(crate) fn log_config(
        &mut self,
        component: &str,
        severity: seized_core::config_log::Severity,
        text: &str,
        object: Option<ObjectId>,
    ) {
        if let Some(w) = self.config_workbench.as_mut() {
            w.log
                .message(severity, text, object, seized_core::config_log::now());
        }
        self.log_to_sinks(component, text);
    }

    /// Switch back-end (ECM-002): model file `path`, made when missing, becomes the model at
    /// once and joins the history. Refused while the model or an editor has unsaved changes.
    pub fn switch_model(&mut self, path: &Path, read_only: bool) -> Result<(), String> {
        self.may_switch_model()?;
        let m = if path.exists() {
            ModelDb::open(path, read_only)
        } else {
            ModelDb::create(path)
        }
        .map_err(|e| e.to_string())?;
        self.take_model(m, None)?;
        self.remember_model(&path.display().to_string())
    }

    /// Switch back-end to an entry of the history: a file or a model on a server.
    pub fn switch_back_end(&mut self, entry: &str) -> Result<(), String> {
        if entry.starts_with(cm::SERVER_SCHEME)
            && let Connection::Server { host, name, .. } = cm::parse_connection(entry)?
        {
            return self.open_server_model(&host, &name, false);
        }
        self.switch_model(Path::new(entry), false)
    }

    pub(crate) fn may_switch_model(&mut self) -> Result<(), String> {
        if self.config_model_dirty() {
            return Err("Save or discard the model's changes first".into());
        }
        Ok(())
    }

    /// Makes `m` the open model: what the views held of the one before goes.
    pub(crate) fn take_model(
        &mut self,
        m: ModelDb,
        server: Option<crate::config_server_ui::ServerModel>,
    ) -> Result<(), String> {
        for id in dock::config_editor_tabs(&self.dock) {
            self.close_config_editor(id);
        }
        for t in dock::config_form_tabs(&self.dock) {
            if let Some(p) = self.dock.find_tab(&Tab::ConfigForm(t.0, t.1)) {
                self.dock.remove_tab(p);
            }
        }
        let w = self.workbench()?;
        w.model = Some(m);
        w.server = server;
        w.selected = None;
        w.marked.clear();
        w.project = None;
        // ECT-005: the plugins' native methods are checked against the model they now serve.
        self.check_native_registrations();
        Ok(())
    }

    /// Opens perspective `name` (ECC-030): the workspace of that name, else the predefined
    /// arrangement; kept for the next start.
    pub fn set_config_perspective(&mut self, name: &str) -> Result<(), String> {
        if self.workspaces.get(name).is_some() {
            self.apply_workspace(name)?;
        } else if PERSPECTIVES.contains(&name) {
            self.dock = dock::configurator_layout(name);
            self.flyouts.clear();
        } else {
            return Err(format!("There is no perspective {name}"));
        }
        self.workbench()?.perspective = name.to_string();
        self.set_setting(PERSPECTIVE_SETTING, Value::Text(name.into()))
    }

    /// Save Perspective As (ECC-030): the current arrangement as workspace `name`; a
    /// predefined perspective's name redefines it.
    pub fn save_config_perspective(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A perspective needs a name".into());
        }
        self.save_workspace(name)?;
        self.workbench()?.perspective = name.to_string();
        self.set_setting(PERSPECTIVE_SETTING, Value::Text(name.into()))
    }

    /// New library or project (ECM-001, ECM-005).
    pub fn new_config_assembly(
        &mut self,
        kind: AssemblyKind,
        name: &str,
        imports: &[String],
    ) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, cs) = cm::add_assembly(doc, kind, name, imports)?;
        let what = match kind {
            AssemblyKind::Library => "New library",
            AssemblyKind::Project => "New project",
        };
        self.config_commit(what, cs)?;
        Ok(id)
    }

    /// The project wizard's Finish (ECM-005, ECT-015): the project and an instance of each
    /// chosen top-level component, as one step.
    pub fn finish_project_wizard(&mut self, w: &ProjectWizard) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (p, cs) =
            seized_core::config_project::new_project(doc, &w.name, &w.imports, &w.components)?;
        self.config_commit("New project", cs)?;
        Ok(p)
    }

    /// A copy of class `class` beside it (ECM-020), selected.
    pub fn copy_config_class(&mut self, class: ObjectId) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, cs) = seized_core::config_project::copy_class(doc, class)?;
        self.config_commit("Duplicate", cs)?;
        self.select_config(id)?;
        Ok(id)
    }

    /// Opens what a formula's result names (ECM-019): each class in its editor, the project
    /// components marked in the project catalog.
    pub fn open_config_objects(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (classes, others): (Vec<ObjectId>, Vec<ObjectId>) = ids
            .iter()
            .filter(|id| doc.get(**id).is_some())
            .partition(|id| doc.get(**id).is_some_and(|o| o.class == cc::CLASS_CLASS));
        for c in classes {
            self.open_config_editor(c)?;
        }
        if let Some(first) = others.first() {
            self.select_config(*first)?;
            let w = self.workbench()?;
            w.marked = others;
        }
        Ok(())
    }

    /// Deletes `ids` in one step (ECM-005, ECM-017): a component with everything below it, a
    /// class with its project components in every project, an action with its calls, a project
    /// or a library nothing imports with all that is in it.
    pub fn delete_config_objects(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let mut planned = self.config_doc().ok_or("Choose a model file")?.clone();
        let mut cs = Vec::new();
        for id in ids {
            // One below another that went already is gone with it.
            let Some(o) = planned.get(*id) else { continue };
            let c = match o.class.as_str() {
                cc::INSTANCE_CLASS => cc::remove_instance(&planned, *id),
                cc::CLASS_CLASS => seized_core::config_project::delete_class(&planned, *id)?,
                seized_core::config_action::ACTION_CLASS => {
                    seized_core::config_action::remove_action(&planned, *id)
                }
                cm::ASSEMBLY_CLASS => cm::delete_assembly(&planned, *id)?,
                _ => {
                    return Err(format!(
                        "{} is not deleted here",
                        cm::absolute_name(&planned, *id)
                    ));
                }
            };
            seized_core::command::apply_raw(&mut planned, c.clone());
            cs.extend(c);
        }
        if cs.is_empty() {
            return Err("It is gone already".into());
        }
        self.config_commit("Delete", cs)?;
        let w = self.workbench()?;
        let gone = |id: &ObjectId| planned.get(*id).is_none();
        if w.selected.as_ref().is_some_and(gone) {
            w.selected = None;
        }
        if w.project.as_ref().is_some_and(gone) {
            w.project = None;
        }
        w.marked.retain(|id| !gone(id));
        for e in dock::config_editor_tabs(&self.dock) {
            if gone(&e) {
                self.close_config_editor(e);
            }
        }
        Ok(())
    }

    /// Clear values (ECU-063) below project component or mechatronic root `root`.
    pub fn clear_config_values(&mut self, root: ObjectId) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = seized_core::config_param_def::clear_values(doc, root);
        if cs.is_empty() {
            return Ok(());
        }
        self.config_commit("Clear values", cs)
    }

    /// Switches project `project` to or from the explicit variant update (ECM-023).
    pub fn set_config_static(&mut self, project: ObjectId, on: bool) -> Result<(), String> {
        let c = seized_core::config_project::set_static(project, on);
        self.config_commit("Explicit variant update", vec![c])
    }

    /// Update static disabler (ECU-084) of project `project`.
    pub fn update_config_variants(&mut self, project: ObjectId) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = seized_core::config_project::update_variants(doc, project)?;
        if cs.is_empty() {
            return Ok(());
        }
        self.config_commit("Update variants", cs)
    }

    /// New > Unit (ECM-003) under `parent`.
    pub fn new_config_unit(
        &mut self,
        parent: ObjectId,
        name: &str,
        comment: &str,
    ) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, cs) = cm::add_unit(doc, parent, name, comment)?;
        self.config_commit("New unit", cs)?;
        Ok(id)
    }

    /// New class `name` deriving from `superclass` in library or unit `parent` (ECC-002).
    pub fn new_config_class(
        &mut self,
        parent: ObjectId,
        name: &str,
        superclass: &str,
    ) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = cc::add_class(doc, parent, name, superclass, &[])?;
        self.config_commit("New class", vec![c])?;
        Ok(id)
    }

    /// The library or unit of a library the selection is or lies in: where new classes,
    /// parameters and units of the keyboard go (ECU-088).
    fn config_place(&self) -> Option<ObjectId> {
        let doc = self.config_doc()?;
        let selected = self.config_workbench.as_ref()?.selected?;
        cm::assembly_of(doc, selected).filter(|a| cm::kind(a) == Some(AssemblyKind::Library))?;
        std::iter::successors(doc.get(selected), |o| doc.get(o.parent?))
            .find(|o| [cm::ASSEMBLY_CLASS, cm::UNIT_CLASS].contains(&o.class.as_str()))
            .map(|o| o.id)
    }

    /// Creates a component, parameter or unit at the selection, numbered (`Component1`) and
    /// selected, so its name is changed next to it; a component's editor opens (ECU-088).
    fn new_config_object(&mut self, what: NewObject) -> Result<(), String> {
        let place = self
            .config_place()
            .ok_or("Select a library or something in it")?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let name = free_name(doc, place, what.base());
        let id = match what {
            NewObject::Component => {
                let id = self.new_config_class(place, &name, cc::MECHATRONIC)?;
                self.open_config_editor(id)?;
                id
            }
            NewObject::Parameter => self.new_config_parameter(place, &name, "String")?,
            NewObject::Unit => self.new_config_unit(place, &name, "")?,
        };
        self.select_config(id)
    }

    /// Renames any named model object (ECC-026: every view shows the new name at once).
    pub fn rename_config_object(&mut self, id: ObjectId, name: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = cc::rename(doc, id, name)?;
        self.config_commit("Rename", cs)
    }

    /// Adds `libraries` to the imports of the project `root` names (or the project of the
    /// component it names), keeping those it has, then saves the model (ECT-028).
    pub fn import_config_libraries(
        &mut self,
        root: &str,
        libraries: &[String],
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let o = seized_core::config_action::named(doc, root)
            .ok_or_else(|| format!("There is nothing named {root}"))?;
        let assembly =
            cm::assembly_of(doc, o.id).ok_or_else(|| format!("{root} is in no project"))?;
        let mut imports = cm::imports(assembly);
        for l in libraries {
            if !imports.contains(l) {
                imports.push(l.clone());
            }
        }
        let c = cm::set_imports(doc, assembly.id, &imports)?;
        self.config_commit("Import libraries", vec![c])?;
        self.save_model()
    }

    /// Drop on a project root or component (ECT-015): an instance of class `class` named
    /// after it, refused by the level rules (only top levels on the root).
    pub fn drop_config_class(&mut self, target: ObjectId, class: &str) -> Result<ObjectId, String> {
        self.insert_config_classes(target, &[class.to_string()])
            .map(|ids| ids[0])
    }

    /// Inserts a component of each of `classes` below `target` in one step (ECM-017).
    pub fn insert_config_classes(
        &mut self,
        target: ObjectId,
        classes: &[String],
    ) -> Result<Vec<ObjectId>, String> {
        let mut work = self.config_doc().ok_or("Choose a model file")?.clone();
        let (mut cs, mut ids, mut messages) = (Vec::new(), Vec::new(), Vec::new());
        for class in classes {
            let simple = class.rsplit('.').next().unwrap_or(class);
            let name = free_name(&work, target, simple);
            let (id, c) = cc::instantiate(&work, target, class, &name, None)?;
            seized_core::command::apply_raw(&mut work, c.clone());
            cs.extend(c);
            // ECM-017: a drop fills the extension points of the dropped component.
            let u = seized_core::config_extension::update(
                &work,
                id,
                None,
                seized_core::config_extension::Levels::All,
                false,
            )?;
            seized_core::command::apply_raw(&mut work, u.changes.clone());
            cs.extend(u.changes);
            messages.extend(u.messages.into_iter().map(|m| (id, m)));
            ids.push(id);
        }
        if ids.is_empty() {
            return Err("Mark a component".into());
        }
        self.config_commit("Instantiate", cs)?;
        for (id, m) in messages {
            self.log_config(LOG_COMPONENT, Severity::Warning, &m, Some(id));
        }
        self.after_instantiation(&ids);
        Ok(ids)
    }

    /// Sets instance `id`'s parameter `name` from `text` (a literal of its type).
    pub fn set_config_value(&mut self, id: ObjectId, name: &str, text: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        // ECM-016: a value written with `=` is the component's formula.
        let cs = seized_core::config_param_def::set_text(doc, id, name, text)?;
        self.config_commit("Value", cs)?;
        self.log_validity(id, name);
        Ok(())
    }

    /// Whether values are held against the conditions of their parameters (ECA-028).
    fn observes_conditions(&self) -> bool {
        self.settings
            .bool(seized_core::config_prefs::OBSERVE_CONDITIONS_SETTING)
    }

    /// ECM-012: a formula whose result is no value of the parameter's type is logged as an
    /// error; a value failing its validity check stands, and its warning is logged.
    fn log_validity(&mut self, id: ObjectId, name: &str) {
        let error = self
            .config_doc()
            .and_then(|doc| cc::value(doc, id, name).err());
        if let Some(e) = error {
            self.log_config(
                LOG_COMPONENT,
                Severity::Error,
                &format!("{name}: {e}"),
                Some(id),
            );
            return;
        }
        let warning = self
            .config_doc()
            .filter(|_| self.observes_conditions())
            .and_then(|doc| seized_core::config_param_def::validity_warning(doc, id, name));
        if let Some(w) = warning {
            self.log_config(LOG_COMPONENT, Severity::Warning, &w, Some(id));
        }
    }

    /// Updates the extension points in `scope` (ECU-076), `point` only when given; the
    /// messages go to the log. Returns (added, removed).
    pub fn update_config_extensions(
        &mut self,
        scope: ObjectId,
        point: Option<&str>,
        all_levels: bool,
    ) -> Result<(usize, usize), String> {
        use seized_core::config_extension as ce;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let levels = if all_levels {
            ce::Levels::All
        } else {
            ce::Levels::One
        };
        let u = ce::update(doc, scope, point, levels, true)?;
        if u.changes.is_empty() {
            self.log_config_action("Update extension points");
        } else {
            self.config_commit("Update extension points", u.changes)?;
        }
        for m in &u.messages {
            self.log_config(LOG_COMPONENT, Severity::Warning, m, Some(scope));
        }
        self.log_config(
            LOG_COMPONENT,
            Severity::Info,
            &format!(
                "Extension points updated: {} added, {} removed",
                u.added, u.removed
            ),
            Some(scope),
        );
        Ok((u.added, u.removed))
    }

    /// Removes the components the extension points in `scope` hold (ECU-076).
    pub fn remove_config_extensions(
        &mut self,
        scope: ObjectId,
        point: Option<&str>,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = seized_core::config_extension::remove(doc, scope, point);
        if cs.is_empty() {
            return Ok(());
        }
        self.config_commit("Remove extensions", cs)
    }

    /// Move formula to library component (ECM-016).
    pub fn move_config_formula(&mut self, id: ObjectId, name: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = seized_core::config_param_def::move_to_library(doc, id, name)?;
        self.config_commit("Move formula to library component", cs)
    }

    /// Move formula to the installed component of the class that brought `id` (ECM-016).
    pub fn move_config_formula_installed(
        &mut self,
        id: ObjectId,
        name: &str,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = seized_core::config_param_def::move_to_installed(doc, id, name)?;
        self.config_commit("Move formula to installed component", cs)
    }

    /// Move formula to the superordinate component (ECM-016): what installed component
    /// `installed` of class `class` sets for `name` becomes a parameter of the class, named
    /// after it or, where the class has one of that name, after the component too.
    pub fn move_config_formula_up(
        &mut self,
        class: ObjectId,
        installed: ObjectId,
        name: &str,
    ) -> Result<(), String> {
        if self.config_editor_dirty(class) {
            return Err("Save the component first".into());
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let c = doc.get(class).ok_or("The class is gone")?;
        let i = doc.get(installed).ok_or("No such installed component")?;
        let taken = cc::parameters(doc, c).iter().any(|p| cm::name(p) == name);
        let as_name = if taken {
            format!("{}_{name}", cm::name(i))
        } else {
            name.to_string()
        };
        let cs =
            seized_core::config_param_def::move_to_superordinate(doc, installed, name, &as_name)?;
        self.config_commit("Move formula to superordinate component", cs)?;
        // The open editor shows the class as it is now.
        let fresh = self.config_doc().and_then(|doc| ClassDraft::of(doc, class));
        if let Some(d) = fresh {
            self.workbench()?.editors.insert(class, d);
        }
        Ok(())
    }

    /// Asks for a picture and sets it as value `name` of component `id` (ECM-013), relative
    /// to the image folder where it lies in it.
    pub fn choose_config_image(&mut self, id: ObjectId, name: &str) -> Result<(), String> {
        let folder = self.config_image_folder()?;
        let start = folder.clone().unwrap_or_else(|| self.config_base_dir());
        let Some(file) = self
            .picker
            .open_file(&start, crate::picker::FileKind::Image)
        else {
            return Ok(());
        };
        let inside = folder.and_then(|f| file.strip_prefix(f).ok().map(Path::to_path_buf));
        let text = inside.unwrap_or(file).display().to_string();
        self.set_config_value(id, name, &text)
    }

    /// New parameter definition in library or unit `parent` (ECM-012).
    pub fn new_config_parameter(
        &mut self,
        parent: ObjectId,
        name: &str,
        ty: &str,
    ) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = seized_core::config_param_def::add_definition(doc, parent, name, ty, "")?;
        self.config_commit("New parameter", vec![c])?;
        Ok(id)
    }

    /// Saves definition `id`'s editable attributes (ECM-012).
    pub fn save_config_parameter(
        &mut self,
        id: ObjectId,
        d: &DefinitionDraft,
    ) -> Result<(), String> {
        use seized_core::config_param_def as pd;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let selection: Vec<String> = d
            .selection
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        let mut cs = pd::set_validity(doc, id, &d.validity, &d.warning)?;
        cs.push(pd::set_selection(doc, id, &selection)?);
        cs.push(pd::set_standardized(id, d.standardized));
        cs.push(Change::set(
            id,
            cm::COMMENT_KEY,
            Value::Text(d.comment.trim().into()),
        ));
        self.config_commit("Parameter", cs)
    }

    /// Attaches definition `def` to class `class` (ECM-012), into its open editor too.
    pub fn attach_config_parameter(&mut self, class: ObjectId, def: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (pid, c) = seized_core::config_param_def::attach(doc, class, def, "")?;
        self.config_commit("Attach parameter", vec![c])?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let p = doc.get(pid).ok_or("The parameter is gone")?;
        let row = ParameterDraft::of(doc, p);
        if let Some(d) = self.workbench()?.editors.get_mut(&class) {
            d.parameters.push(row);
        }
        Ok(())
    }

    /// Ctrl+click on `id` in a catalog: marks it beside the selection, or takes it out again.
    pub(crate) fn mark_config(&mut self, id: ObjectId) -> Result<(), String> {
        let w = self.workbench()?;
        if w.marked.is_empty() {
            w.marked.extend(w.selected);
        }
        if w.marked.contains(&id) {
            w.marked.retain(|x| *x != id);
        } else {
            w.marked.push(id);
        }
        Ok(())
    }

    /// The objects the menus and the toolbar act on: those marked, else the selected one.
    fn config_marked(&self) -> Vec<ObjectId> {
        self.config_workbench
            .as_ref()
            .map(marked)
            .unwrap_or_default()
    }

    /// Runs action `action` on `on`; its failed calls together are the error.
    pub(crate) fn run_config_action_reported(
        &mut self,
        action: ObjectId,
        on: &[ObjectId],
    ) -> Result<(), String> {
        let failures = self.run_config_action(action, on)?;
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("\n"))
        }
    }

    /// Finish of the context menu's New > Mechatronic > class (ECM-008).
    fn finish_deriving(&mut self) -> Result<(), String> {
        let Some(d) = self.workbench()?.deriving.clone() else {
            return Ok(());
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = cc::add_class(doc, d.parent, &d.name, &d.superclass, &[])?;
        let mut cs = vec![c];
        if d.is_abstract {
            cs.push(cc::set_abstract(id, true));
        }
        if !d.comment.trim().is_empty() {
            cs.push(Change::set(
                id,
                cm::COMMENT_KEY,
                Value::Text(d.comment.trim().into()),
            ));
        }
        self.config_commit("New class", cs)?;
        self.workbench()?.deriving = None;
        self.open_config_editor(id)
    }

    /// Opens project `id` in the project perspective (ECM-005, ECC-030): in this window, or
    /// beside what is open in a window of its own.
    pub fn open_config_project(&mut self, id: ObjectId, own_window: bool) -> Result<(), String> {
        if own_window {
            dock::open_window(
                &mut self.dock,
                Tab::ConfigProject(id),
                egui::vec2(420.0, 560.0),
            );
            return Ok(());
        }
        self.set_config_perspective(PROJECT)?;
        let w = self.workbench()?;
        w.project = Some(id);
        w.selected = Some(id);
        w.marked.clear();
        Ok(())
    }

    /// Selects object `id` in the workbench. As the preferences ask (ECA-029), the editors of
    /// the project left are closed, except those with changes, and an object the view filter
    /// hides is reported.
    pub(crate) fn select_config(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let project = |id| {
            cm::assembly_of(doc, id)
                .filter(|a| cm::kind(a) == Some(AssemblyKind::Project))
                .map(|a| a.id)
        };
        let to = project(id);
        let left = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.project)
            .filter(|p| to.is_some_and(|t| t != *p));
        if left.is_some()
            && self
                .settings
                .bool(seized_core::config_prefs::CLOSE_EDITORS_SETTING)
        {
            for e in dock::config_editor_tabs(&self.dock) {
                if !self.config_editor_dirty(e) {
                    self.close_config_editor(e);
                }
            }
            for t in dock::config_form_tabs(&self.dock) {
                if let Some(p) = self.dock.find_tab(&Tab::ConfigForm(t.0, t.1)) {
                    self.dock.remove_tab(p);
                }
            }
        }
        let w = self.workbench()?;
        w.selected = Some(id);
        w.marked.clear();
        w.project = to.or(w.project);
        self.report_filter_conflict(&[id]);
        Ok(())
    }

    /// Says which of `ids` the view filter keeps from being shown (ECA-029), if the
    /// preferences ask for it.
    pub(crate) fn report_filter_conflict(&mut self, ids: &[ObjectId]) {
        if !self
            .settings
            .bool(seized_core::config_prefs::FILTER_CONFLICT_SETTING)
        {
            return;
        }
        let (Some(doc), Some(w)) = (self.config_doc(), self.config_workbench.as_ref()) else {
            return;
        };
        let hidden: Vec<String> = ids
            .iter()
            .filter(|id| {
                std::iter::successors(Some(**id), |x| doc.get(*x).and_then(|o| o.parent))
                    .any(|x| w.filter.hides(doc, x))
            })
            .map(|id| cm::absolute_name(doc, *id))
            .collect();
        if !hidden.is_empty() {
            let text = format!(
                "{}: {}",
                self.i18n.tr("The view filter hides"),
                hidden.join(", ")
            );
            self.report_action_error(text);
        }
    }

    /// Opens component editor `id` (ECC-027): its draft is read from the model unless open.
    pub fn open_config_editor(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        // ECT-007: a command opens in the command editor, which edits its methods.
        if doc
            .get(id)
            .is_some_and(|o| o.class == seized_core::config_method::COMMAND_CLASS)
        {
            dock::open_editor_tab(&mut self.dock, Tab::ConfigEditor(id));
            return Ok(());
        }
        let action = seized_core::config_action::sequence(doc, id);
        let source = cs::draft(doc, id);
        let assembly = crate::config_assembly_ui::AssemblyDraft::of(doc, id);
        let class = ClassDraft::of(doc, id);
        let w = self.workbench()?;
        if let Some(d) = source {
            w.source_editors.drafts.entry(id).or_insert(d);
        } else {
            match (action, assembly, class) {
                (Some(d), ..) => drop(w.actions.entry(id).or_insert(d)),
                (_, Some(d), _) => drop(w.assemblies.entry(id).or_insert(d)),
                (.., Some(d)) => drop(w.editors.entry(id).or_insert(d)),
                _ => {
                    return Err(
                    "Only components, commands, actions, data and media sources, libraries and projects have an editor"
                        .into(),
                );
                }
            }
        }
        dock::open_editor_tab(&mut self.dock, Tab::ConfigEditor(id));
        let most = self
            .settings
            .int(seized_core::config_prefs::MAX_EDITORS_SETTING);
        let open = dock::config_editor_tabs(&self.dock);
        if most > 0 && open.len() > most as usize {
            let over = open.len() - most as usize;
            let old: Vec<ObjectId> = open
                .into_iter()
                .filter(|e| *e != id && !self.config_editor_dirty(*e))
                .take(over)
                .collect();
            for e in old {
                self.close_config_editor(e);
            }
        }
        Ok(())
    }

    /// Closes component editor `id`: what was not saved is dropped (ECC-027).
    pub fn close_config_editor(&mut self, id: ObjectId) {
        if let Some(w) = self.config_workbench.as_mut() {
            w.editors.remove(&id);
            w.actions.remove(&id);
            w.source_editors.close(id);
            w.assemblies.remove(&id);
            if let Some(p) = w.pages.get_mut(&id) {
                p.close();
            }
        }
        if let Some(p) = self.dock.find_tab(&Tab::ConfigEditor(id)) {
            self.dock.remove_tab(p);
        }
    }

    /// Whether editor `id` has edits not saved.
    pub fn config_editor_dirty(&self, id: ObjectId) -> bool {
        if self.config_action_dirty(id)
            || self.config_source_dirty(id)
            || self.config_assembly_dirty(id)
        {
            return true;
        }
        let (Some(doc), Some(d)) = (
            self.config_doc(),
            self.config_workbench
                .as_ref()
                .and_then(|w| w.editors.get(&id)),
        ) else {
            return false;
        };
        ClassDraft::of(doc, id).is_some_and(|saved| *d != saved)
    }

    /// The editor's draft, to change it (the editor itself borrows it beside the model).
    #[cfg(test)]
    pub fn config_draft(&mut self, id: ObjectId) -> Option<&mut ClassDraft> {
        self.config_workbench.as_mut()?.editors.get_mut(&id)
    }

    /// Save of component editor `id` (ECC-027): the draft's changes in one step, then the
    /// model written.
    pub fn save_config_editor(&mut self, id: ObjectId) -> Result<(), String> {
        let draft = self
            .config_workbench
            .as_ref()
            .and_then(|w| w.editors.get(&id))
            .cloned()
            .ok_or("The editor is not open")?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let saved = ClassDraft::of(doc, id).ok_or("The class is gone")?;
        let mut planned = doc.clone();
        let mut cs: Vec<Change> = Vec::new();
        let step = |planned: &mut Document, c: Vec<Change>, cs: &mut Vec<Change>| {
            seized_core::command::apply_raw(planned, c.clone());
            cs.extend(c);
        };
        if draft.name != saved.name {
            let c = cc::rename(&planned, id, &draft.name)?;
            step(&mut planned, c, &mut cs);
        }
        if draft.comment != saved.comment {
            step(
                &mut planned,
                vec![Change::set(
                    id,
                    cm::COMMENT_KEY,
                    Value::Text(draft.comment.clone()),
                )],
                &mut cs,
            );
        }
        if draft.superclass != saved.superclass {
            let c = cc::set_superclass(&planned, id, &draft.superclass)?;
            step(&mut planned, vec![c], &mut cs);
        }
        if draft.is_abstract != saved.is_abstract {
            step(
                &mut planned,
                vec![cc::set_abstract(id, draft.is_abstract)],
                &mut cs,
            );
        }
        if draft.is_interface != saved.is_interface {
            step(
                &mut planned,
                vec![cc::set_interface(id, draft.is_interface)],
                &mut cs,
            );
        }
        if draft.interfaces != saved.interfaces {
            let c = cc::set_interfaces(&planned, id, &draft.interfaces)?;
            step(&mut planned, vec![c], &mut cs);
        }
        if let Some(l) = draft.level.as_ref().filter(|_| draft.level != saved.level) {
            step(&mut planned, cc::set_levels(id, &l.below, l.top), &mut cs);
        }
        if draft.image != saved.image {
            let c = cc::set_image(&planned, id, &draft.image)?;
            step(&mut planned, vec![c], &mut cs);
        }
        let resource_changed = draft.resource.trim() != saved.resource;
        if resource_changed {
            let c = seized_core::config_discipline::set_resource(id, &draft.resource);
            step(&mut planned, vec![c], &mut cs);
        }
        if draft.output != saved.output {
            use seized_core::config_text_discipline as td;
            let c = match td::Output::of(&draft.output) {
                Some(o) => td::set_output(id, o),
                None if draft.output.is_empty() => {
                    Change::set(id, td::OUTPUT_KEY, Value::Text(String::new()))
                }
                None => return Err(format!("{} is no output type", draft.output)),
            };
            step(&mut planned, vec![c], &mut cs);
        }
        // First: what comes new may take a removed one's name.
        for r in &draft.removed {
            let c = seized_core::config_search::remove(&planned, *r)?;
            step(&mut planned, c, &mut cs);
        }
        for d in &draft.parameters {
            let old = match d.id {
                None => {
                    let (pid, c) =
                        cc::add_parameter(&planned, id, &d.name, &d.ty, &d.comment, &d.formula)?;
                    step(&mut planned, vec![c], &mut cs);
                    ParameterDraft {
                        id: Some(pid),
                        kind: None,
                        ..d.clone()
                    }
                }
                Some(_) => match saved.parameters.iter().find(|p| p.id == d.id) {
                    Some(old) => old.clone(),
                    None => continue,
                },
            };
            let pid = old.id.expect("saved or added above");
            if d.name != old.name {
                let c = cc::rename(&planned, pid, &d.name)?;
                step(&mut planned, c, &mut cs);
            }
            if d.comment != old.comment {
                let c = Change::set(pid, cm::COMMENT_KEY, Value::Text(d.comment.clone()));
                step(&mut planned, vec![c], &mut cs);
            }
            if d.formula != old.formula {
                if seized_core::config_formula::is_formula(&d.formula) {
                    seized_core::config_formula::parse(&d.formula)?;
                } else if !d.formula.trim().is_empty() {
                    cc::parse_literal(&planned, &d.ty, &d.formula)?;
                }
                let c = Change::set(pid, cc::FORMULA_KEY, Value::Text(d.formula.clone()));
                step(&mut planned, vec![c], &mut cs);
            }
            if let Some(k) = d.kind.filter(|k| old.kind != Some(*k)) {
                let c = seized_core::config_plc::set_kind(pid, k);
                step(&mut planned, vec![c], &mut cs);
            }
        }
        let mut order = Vec::new();
        for d in draft.installed.iter().filter(|d| !d.inherited) {
            let old =
                d.id.and_then(|x| saved.installed.iter().find(|s| s.id == Some(x)));
            let iid = match (d.id, old) {
                (Some(x), Some(old)) => {
                    if d.name != old.name {
                        let c = cc::rename(&planned, x, &d.name)?;
                        step(&mut planned, c, &mut cs);
                    }
                    // ECM-008: another class in its place.
                    if d.of != old.of {
                        let c = cc::replace_installed(&planned, x, &d.of)?;
                        step(&mut planned, c, &mut cs);
                    }
                    x
                }
                (Some(_), None) => continue,
                (None, _) => {
                    let name = if d.name.trim().is_empty() {
                        let base = d.of.rsplit('.').next().unwrap_or(&d.of);
                        cc::free_installed_name(&planned, id, base)
                    } else {
                        d.name.clone()
                    };
                    let (x, c) = cc::add_installed(&planned, id, &name, &d.of)?;
                    step(&mut planned, vec![c], &mut cs);
                    x
                }
            };
            order.push(iid);
            if old.map_or(!d.disabler.is_empty(), |o| o.disabler != d.disabler) {
                let c = cc::set_disabler(&planned, iid, &d.disabler)?;
                step(&mut planned, vec![c], &mut cs);
            }
            for (p, t) in &d.values {
                let before = old
                    .and_then(|o| o.values.iter().find(|(n, _)| n == p))
                    .map_or("", |(_, t)| t.as_str());
                if t != before {
                    let c = cc::set_installed_value(&planned, iid, p, t)?;
                    step(&mut planned, vec![c], &mut cs);
                }
            }
        }
        // ECT-014: the order of the list, stored only once it is not the one there already.
        let stands: Vec<ObjectId> = planned
            .get(id)
            .map(|c| cc::installed(&planned, c))
            .unwrap_or_default()
            .into_iter()
            .filter(|o| o.parent == Some(id))
            .map(|o| o.id)
            .collect();
        if order != stands {
            let c = cc::order_installed(&planned, &order);
            step(&mut planned, c, &mut cs);
        }
        for d in draft.placeholders.iter().filter(|d| !d.inherited) {
            let old =
                d.id.and_then(|x| saved.placeholders.iter().find(|s| s.id == Some(x)));
            let pid = match (d.id, old) {
                (None, _) => {
                    let (x, c) =
                        cc::add_placeholder(&planned, id, &d.name, &d.ty, &d.multiplicity)?;
                    step(&mut planned, vec![c], &mut cs);
                    x
                }
                (Some(x), Some(old)) => {
                    if d.name != old.name {
                        let c = cc::rename(&planned, x, &d.name)?;
                        step(&mut planned, c, &mut cs);
                    }
                    if d.multiplicity != old.multiplicity {
                        cc::bounds(&d.multiplicity).ok_or_else(|| {
                            format!("{} is no multiplicity (0..1, 1..n, *)", d.multiplicity)
                        })?;
                        let c = Change::set(
                            x,
                            cc::MULTIPLICITY_KEY,
                            Value::Text(d.multiplicity.trim().into()),
                        );
                        step(&mut planned, vec![c], &mut cs);
                    }
                    x
                }
                (Some(_), None) => continue,
            };
            if old.is_none_or(|o| o.extension != d.extension || o.selection != d.selection) {
                let c = cc::set_placeholder_options(&planned, pid, d.extension, &d.selection)?;
                step(&mut planned, c, &mut cs);
            }
        }
        if draft.form_ui != saved.form_ui {
            // ECU-001: a document that does not read is refused where it is written.
            if !draft.form_ui.trim().is_empty() {
                seized_io::config_form_ui::parse(&draft.form_ui)
                    .map_err(|e| format!("Form UI: {e}"))?;
            }
            let c = seized_core::config_form::set_form_ui(id, &draft.form_ui);
            step(&mut planned, vec![c], &mut cs);
        }
        if let Some(c) = planned.get(id) {
            seized_core::config_discipline::check_resource(&planned, c)?;
        }
        if !cs.is_empty() {
            self.config_commit("Edit component", cs)?;
        }
        // ECM-036: a text resource assigned or changed names the parameters it needs.
        if resource_changed && !draft.resource.trim().is_empty() {
            self.adopt_text_resource(id)?;
        }
        let fresh = ClassDraft::of(self.config_doc().ok_or("Choose a model file")?, id)
            .ok_or("The class is gone")?;
        if let Some(d) = self.workbench()?.editors.get_mut(&id) {
            *d = fresh;
        }
        self.write_config_model()
    }

    /// Writes the model after an editor's Save, unless it has no file or is read-only.
    pub(crate) fn write_config_model(&mut self) -> Result<(), String> {
        let m = self.model_mut()?;
        if m.path.is_some() && !m.session.read_only {
            self.save_model()
        } else {
            Ok(())
        }
    }

    /// Save: the model's file written, and the model on the server it is a copy of.
    pub fn save_model(&mut self) -> Result<(), String> {
        self.model_mut()?.save().map_err(|e| e.to_string())?;
        self.send_server_model()
    }

    /// Whether the open model has changes not saved.
    pub fn config_model_dirty(&mut self) -> bool {
        self.model_mut().is_ok_and(|m| m.is_dirty())
    }

    /// Adds the tutorial's feeder libraries to the model (T11.9).
    pub fn add_feeder_sample(&mut self) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = seized_core::config_examples::feeder(doc)?;
        self.config_commit("Add the feeder sample", cs)
    }

    /// Runs the finder over `scope` (an assembly) or the whole model (ECC-034).
    pub fn run_config_find(&mut self, scope: Option<ObjectId>) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let w = self
            .config_workbench
            .as_ref()
            .ok_or("The configurator is not open")?;
        let rows = seized_core::config_finder::find(doc, scope, &w.finder.kinds, &w.finder.query)?;
        let f = &mut self.workbench()?.finder;
        f.marked = vec![false; rows.len()];
        f.results = rows;
        f.sort = (0, false);
        let text = f.query.text.clone();
        if !text.trim().is_empty() {
            f.history.retain(|t| *t != text);
            f.history.insert(0, text);
            f.history.truncate(HISTORY);
        }
        Ok(())
    }

    /// Writes the finder's results to its export path as CSV (ECC-034).
    pub fn export_config_found(&mut self) -> Result<(), String> {
        let f = &self.workbench()?.finder;
        let path = f.export_path.trim().to_string();
        if path.is_empty() {
            return Err("Name the file to export to".into());
        }
        let open = f.open_export;
        let text = seized_core::config_finder::to_csv(&f.results, f.headings);
        std::fs::write(&path, text).map_err(|e| format!("{path}: {e}"))?;
        if open {
            crate::session::open_with_system(Path::new(&path))?;
        }
        Ok(())
    }

    /// Inserts the marked classes into the focused component editor as installed
    /// components (ECC-034: OK adds the marked results to the current editor), else below the
    /// selected project component or configuration root (ECM-017).
    pub fn insert_config_found(&mut self) -> Result<(), String> {
        let editor = match self.focused_tab {
            Some(Tab::ConfigEditor(e)) => Some(e),
            _ => None,
        };
        use seized_core::config_finder::Kind;
        let w = self.workbench()?;
        let classes: Vec<String> = w
            .finder
            .results
            .iter()
            .zip(&w.finder.marked)
            .filter(|(r, m)| **m && [Kind::Class, Kind::Discipline].contains(&r.kind))
            .map(|(r, _)| format!("{}.{}", r.unit, r.name))
            .collect();
        let selected = w.selected;
        let Some(editor) = editor else {
            let doc = self.config_doc().ok_or("Choose a model file")?;
            let target = selected
                .filter(|id| {
                    doc.get(*id).is_some_and(|o| {
                        [cc::INSTANCE_CLASS, cm::MECHATRONIC_CLASS].contains(&o.class.as_str())
                    })
                })
                .ok_or("Open the component editor to insert into, or select a project component")?;
            return self.insert_config_classes(target, &classes).map(drop);
        };
        let d = w.editors.get_mut(&editor).ok_or("The editor is not open")?;
        for of in classes {
            let base = of.rsplit('.').next().unwrap_or(&of).to_string();
            let name = d.free_name(&base);
            d.installed.push(InstalledDraft {
                id: None,
                name,
                of,
                disabler: String::new(),
                values: Vec::new(),
                inherited: false,
                base: Vec::new(),
            });
        }
        Ok(())
    }

    /// Adds a note to `owner` (ECC-028): text, or the document at `file`.
    pub fn add_config_note(
        &mut self,
        owner: ObjectId,
        name: &str,
        file: Option<&str>,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (_, c) = seized_core::config_finder::add_note(doc, owner, name, file)?;
        self.config_commit("Note", vec![c])
    }

    /// Adds document `path` as a note of `owner`, named after its file.
    pub fn add_config_document(&mut self, owner: ObjectId, path: &str) -> Result<(), String> {
        let stem = Path::new(path)
            .file_stem()
            .map(|x| {
                x.to_string_lossy()
                    .replace(|c: char| !c.is_alphanumeric(), "_")
            })
            .unwrap_or_default();
        self.add_config_note(owner, &stem, Some(path))
    }

    /// Asks for a document, starting in the notes folder (ECA-024), and adds it as a note of
    /// `owner`; nothing when none is chosen.
    pub fn choose_config_document(&mut self, owner: ObjectId) -> Result<(), String> {
        let start = self.notes_folder();
        match self
            .picker
            .open_file(&start, crate::picker::FileKind::Document)
        {
            Some(f) => self.add_config_document(owner, &f.display().to_string()),
            None => Ok(()),
        }
    }

    /// Opens document note `id` with the system's application, relative to the model file.
    pub fn open_config_note(&mut self, id: ObjectId) -> Result<(), String> {
        let w = self
            .config_workbench
            .as_ref()
            .ok_or("The configurator is not open")?;
        let m = w.model.as_ref().ok_or("Choose a model file")?;
        let file = m
            .session
            .doc
            .get(id)
            .map(|o| {
                o.text(seized_core::config_finder::NOTE_FILE_KEY)
                    .to_string()
            })
            .ok_or("The note is gone")?;
        let base = m
            .path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let path = match base {
            Some(b) if Path::new(&file).is_relative() => b.join(&file),
            _ => Path::new(&file).to_path_buf(),
        };
        crate::session::open_with_system(&path)
    }

    /// ECC-031: with Link with editor on, the views select the active editor's object.
    fn follow_editor(&mut self) {
        let target = match self.focused_tab {
            Some(Tab::ConfigEditor(id) | Tab::ConfigForm(id, _) | Tab::ConfigFormSource(id)) => {
                Some(id)
            }
            _ => None,
        };
        if let (Some(id), Some(w)) = (target, self.config_workbench.as_mut())
            && w.sync
            && w.synced != Some(id)
        {
            w.selected = Some(id);
            w.synced = Some(id);
        }
    }

    pub fn discard_model(&mut self) -> Result<(), String> {
        self.model_mut()?.discard().map_err(|e| e.to_string())
    }
}

/// What the keyboard creates in a library (ECU-088).
#[derive(Debug, Clone, Copy)]
enum NewObject {
    Component,
    Parameter,
    Unit,
}

impl NewObject {
    fn base(self) -> &'static str {
        match self {
            NewObject::Component => "Component",
            NewObject::Parameter => "Parameter",
            NewObject::Unit => "Unit",
        }
    }
}

/// `base` numbered after the instances under `parent` until free (`Feeder1`, `Feeder2`).
fn free_name(doc: &Document, parent: ObjectId, base: &str) -> String {
    (1..)
        .map(|n| format!("{base}{n}"))
        .find(|c| !doc.children(parent).any(|o| cm::name(o) == c))
        .expect("a free name")
}

pub(crate) type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// What a drag from the library catalog carries: a class's absolute name.
#[derive(Debug, Clone)]
pub(crate) struct DraggedClass(pub(crate) String);

pub(crate) fn report(state: &mut AppState, asks: Vec<Ask>) {
    for a in asks {
        let r = a(state);
        if let Some(w) = state.config_workbench.as_mut() {
            w.message = r.err();
        }
    }
}

/// The views' gate: true when a view has nothing to show but this. Without a model it says
/// so; with authorization active and nobody logged in it is the login panel (ECM-034).
pub(crate) fn no_model(state: &mut AppState, ui: &mut egui::Ui) -> bool {
    let i = state.i18n.clone();
    let Some(w) = state.config_workbench.as_mut() else {
        ui.label(i.tr("Open the configurator first"));
        return true;
    };
    let Some(m) = &w.model else {
        ui.label(i.tr("Choose a model file"));
        return true;
    };
    if w.user.is_some() || !seized_core::config_auth::active(&m.session.doc) {
        return false;
    }
    ui.heading(i.tr("Log in"));
    let mut go = false;
    egui::Grid::new("config_login").show(ui, |ui| {
        let nl = ui.label(i.tr("User"));
        ui.text_edit_singleline(&mut w.login_name)
            .labelled_by(nl.id);
        ui.end_row();
        let pl = ui.label(i.tr("Password"));
        let r = ui
            .add(egui::TextEdit::singleline(&mut w.login_password).password(true))
            .labelled_by(pl.id);
        go = r.lost_focus() && ui.input(|x| x.key_pressed(egui::Key::Enter));
        ui.end_row();
    });
    if ui.button(i.tr("Log in")).clicked() || go {
        let (n, p) = (w.login_name.clone(), std::mem::take(&mut w.login_password));
        let r = state.login_config(&n, &p);
        if let Some(w) = state.config_workbench.as_mut() {
            w.message = r.err();
        }
    }
    if let Some(m) = state
        .config_workbench
        .as_ref()
        .and_then(|w| w.message.as_ref())
    {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
    true
}

/// The choice of a perspective (ECC-030), in every view a perspective may show alone.
pub(crate) fn perspective_choice(state: &AppState, ui: &mut egui::Ui, asks: &mut Vec<Ask>) {
    let Some(w) = state.config_workbench.as_ref() else {
        return;
    };
    let own = state.workspaces.names();
    let names = PERSPECTIVES
        .into_iter()
        .filter(|n| *n != JOB_SERVER || state.feature_on(seized_core::features::JOB_SERVER))
        .chain(own.filter(|n| !PERSPECTIVES.contains(n)));
    let pl = ui.label(state.i18n.tr("Perspective"));
    egui::ComboBox::from_id_salt("config_perspective")
        .selected_text(&w.perspective)
        .show_ui(ui, |ui| {
            for n in names {
                if ui.selectable_label(w.perspective == n, n).clicked() {
                    let n = n.to_string();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_config_perspective(&n)
                    }));
                }
            }
        })
        .response
        .labelled_by(pl.id);
}

/// The global toolbar (ECC-026): perspectives, Save, Discard, Switch back-end.
fn toolbar(state: &mut AppState, ui: &mut egui::Ui, asks: &mut Vec<Ask>) {
    let i = state.i18n.clone();
    let history: Vec<String> = state
        .settings
        .text(HISTORY_SETTING)
        .lines()
        .map(String::from)
        .collect();
    ui.horizontal_wrapped(|ui| {
        crate::config_editor_ui::history_buttons(state, ui, asks);
        show_view(state, ui, asks);
    });
    ui.horizontal_wrapped(|ui| perspective_choice(state, ui, asks));
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    // A row of its own: wrapped, the name would come apart from its field.
    ui.horizontal(|ui| {
        let nl = ui.label(i.tr("Name"));
        ui.add(egui::TextEdit::singleline(&mut w.perspective_name).desired_width(100.0))
            .labelled_by(nl.id);
        if ui.button(i.tr("Save perspective as")).clicked() {
            let n = w.perspective_name.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.save_config_perspective(&n)
            }));
        }
    });
    ui.horizontal_wrapped(|ui| {
        let dirty = w.model.as_mut().is_some_and(ModelDb::is_dirty);
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| s.save_model()));
        }
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Discard")))
            .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| s.discard_model()));
        }
        ui.checkbox(&mut w.sync, i.tr("Link with editor"));
        ui.checkbox(&mut w.filter.on, i.tr("Filter"));
        if ui.button(i.tr("Command browser")).clicked() {
            w.command_browser.get_or_insert_default();
        }
        if ui.button(i.tr("Problem report…")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                let r = crate::support_ui::ProblemReport::new(s.config_base_dir());
                s.problem_report.get_or_insert(r);
                Ok(())
            }));
        }
    });
    egui::CollapsingHeader::new(i.tr("Filter settings"))
        .id_salt("config_filter")
        .show(ui, |ui| {
            use seized_core::config_finder::Kind;
            ui.horizontal_wrapped(|ui| {
                for k in Kind::ALL {
                    let mut on = w.filter.kinds.contains(&k);
                    if ui.checkbox(&mut on, i.tr(k.label())).changed() {
                        w.filter.kinds.retain(|x| *x != k);
                        if on {
                            w.filter.kinds.push(k);
                        }
                    }
                }
                ui.checkbox(&mut w.filter.disabled, i.tr("Disabled components"));
            });
            let tl = ui.label(i.tr("Hide types (comma-separated)"));
            if ui
                .text_edit_singleline(&mut w.filter_types)
                .labelled_by(tl.id)
                .changed()
            {
                w.filter.types = w
                    .filter_types
                    .split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(String::from)
                    .collect();
            }
        });
    egui::CollapsingHeader::new(i.tr("Switch back-end"))
        .id_salt("config_backend")
        .default_open(w.model.is_none())
        .show(ui, |ui| {
            for h in &history {
                if ui.selectable_label(false, h).clicked() {
                    let p = h.clone();
                    asks.push(Box::new(move |s: &mut AppState| s.switch_back_end(&p)));
                }
            }
            crate::config_server_ui::section(ui, &i, &mut w.server_view, asks);
            // The panel is narrow: the path has a row of its own.
            let fl = ui.label(i.tr("Model file"));
            ui.add(egui::TextEdit::singleline(&mut w.file).desired_width(f32::INFINITY))
                .labelled_by(fl.id);
            ui.horizontal(|ui| {
                ui.checkbox(&mut w.read_only, i.tr("Read-only"));
                if ui.button(i.tr("Select")).clicked() {
                    let (p, ro) = (w.file.trim().to_string(), w.read_only);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.switch_model(Path::new(&p), ro)
                    }));
                }
            });
        });
    if let Some(m) = &w.message {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
}

/// Show view (ECC-026): the configurator's views, those open ticked; choosing one shows or
/// hides it.
fn show_view(state: &AppState, ui: &mut egui::Ui, asks: &mut Vec<Ask>) {
    let i = &state.i18n;
    ui.menu_button(i.tr("Show view"), |ui| {
        for tab in [
            Tab::ConfigLibraries,
            Tab::ConfigProjects,
            Tab::ConfigProperties,
            Tab::ConfigLog,
            Tab::ConfigSearch,
            Tab::ConfigAnalysis,
            Tab::ConfigExchange,
            Tab::ConfigJobServer,
        ] {
            if tab == Tab::ConfigJobServer && !state.feature_on(seized_core::features::JOB_SERVER) {
                continue;
            }
            let open = dock::contains(&state.dock, tab);
            if ui.selectable_label(open, i.tr(tab.title())).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, tab);
                    Ok(())
                }));
                ui.close();
            }
        }
    });
}

/// How the catalogues show objects, from the preferences.
struct Look {
    order: cm::CatalogueOrder,
    images: crate::prefs_ui::ImageFolders,
    /// Whether signs mark system libraries and abstract classes (ECA-020).
    signs: bool,
    /// Components that are switched off (ECA-022).
    inactive: egui::Color32,
    /// Macros are edited only in the external program (ECM-046).
    macros_outside: bool,
    /// The components that contribute to a generated structure shown (ECM-018).
    in_structure: std::collections::HashSet<ObjectId>,
}

impl Look {
    fn of(state: &AppState) -> Look {
        use seized_core::config_prefs as cp;
        Look {
            order: state.catalogue_order(),
            images: state.image_folders(),
            signs: state.settings.bool(cp::DECORATORS_SETTING),
            inactive: state.config_inactive_colour(),
            macros_outside: state.model_flag("config_model.edit_macros_externally"),
            in_structure: state
                .config_workbench
                .as_ref()
                .and_then(|w| Some((w, w.model.as_ref()?)))
                .map(|(w, m)| w.structures.contributors(&m.session.doc))
                .unwrap_or_default(),
        }
    }

    /// The sign object `o` carries, with what it means.
    fn sign(&self, o: &seized_core::object::Object) -> Option<(&'static str, &'static str)> {
        if !self.signs {
            return None;
        }
        match o.class.as_str() {
            cc::CLASS_CLASS if !cc::instantiable(o) => {
                Some(("○", "Abstract: other components derive from it"))
            }
            _ => None,
        }
    }
}

/// A tree node of a catalog: a library, project, unit, class, mechatronic root or instance.
#[allow(clippy::too_many_arguments)]
fn node(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    look: &Look,
    filter: &seized_core::config_finder::Filter,
    doc: &Document,
    id: ObjectId,
    marked: &[ObjectId],
    asks: &mut Vec<Ask>,
) {
    let Some(o) = doc.get(id) else { return };
    // ECC-033: the view filter removes objects with what is below them.
    if filter.hides(doc, id) {
        return;
    }
    let label = match o.class.as_str() {
        cm::MECHATRONIC_CLASS => i.tr("Mechatronic root").to_string(),
        cc::INSTANCE_CLASS => format!("{} : {}", cm::name(o), o.text(cc::OF_KEY)),
        seized_core::config_param_def::DEF_CLASS => {
            format!("{} : {}", cm::name(o), o.text(cc::TYPE_KEY))
        }
        seized_core::config_action::ACTION_CLASS => {
            format!("{} {}", i.tr("Action"), cm::name(o))
        }
        cs::SOURCE_CLASS => format!("{} {}", i.tr("Data source"), cm::name(o)),
        cs::IMAGE_CLASS => format!("{} {}", i.tr("Image"), cm::name(o)),
        cs::REGISTER_CLASS => format!("{} {}", i.tr("Image register"), cm::name(o)),
        cs::EXTENSION_CLASS => format!("{} {}", i.tr("Register extension"), cm::name(o)),
        _ => cm::name(o).to_string(),
    };
    let sign = look.sign(o);
    let label = match sign {
        Some((s, _)) => format!("{s} {label}"),
        None => label,
    };
    let shown = if o.class == cc::INSTANCE_CLASS && !cc::is_enabled(doc, id).0 {
        egui::RichText::new(&label).color(look.inactive)
    } else {
        egui::RichText::new(&label)
    };
    let kids: Vec<ObjectId> = {
        let v: Vec<&seized_core::object::Object> = doc
            .children(id)
            .filter(|c| {
                matches!(
                    c.class.as_str(),
                    cm::UNIT_CLASS
                        | cc::CLASS_CLASS
                        | seized_core::config_method::COMMAND_CLASS
                        | cm::MECHATRONIC_CLASS
                        | cc::INSTANCE_CLASS
                        | seized_core::config_param_def::DEF_CLASS
                        | seized_core::config_action::ACTION_CLASS
                        | seized_core::config_text_discipline::DISCIPLINE_CLASS
                        | seized_core::config_text_discipline::PARSER_CLASS
                ) || cs::is_source(&c.class)
            })
            .collect();
        // ECA-029: the explorer order of the preferences.
        look.order.sort(v).into_iter().map(|c| c.id).collect()
    };
    let is_class = o.class == cc::CLASS_CLASS;
    let drop_target = o.class == cm::MECHATRONIC_CLASS || o.class == cc::INSTANCE_CLASS;
    let row = |ui: &mut egui::Ui, asks: &mut Vec<Ask>| {
        // One widget for click and drag: egui's `dnd_drag_source` lies over what it holds and
        // takes the clicks from it.
        let sense = if is_class {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        };
        let r = ui.add(egui::Button::selectable(marked.contains(&id), shown.clone()).sense(sense));
        if is_class {
            // ECT-015: a class is dragged from the library catalog.
            r.dnd_set_drag_payload(DraggedClass(cm::absolute_name(doc, id)));
        }
        let r = match sign {
            Some((_, meaning)) => r.on_hover_text(i.tr(meaning)),
            None => r,
        };
        if r.clicked() {
            let (mark, follow) = ui.input(|x| (x.modifiers.command, x.modifiers.alt));
            // ECM-019: Alt+click follows a component to its class.
            let class = Some(o)
                .filter(|o| {
                    follow && [cc::INSTANCE_CLASS, cc::INSTALLED_CLASS].contains(&o.class.as_str())
                })
                .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
                .map(|c| c.id);
            asks.push(Box::new(move |s: &mut AppState| {
                if let Some(class) = class {
                    s.open_config_editor(class)
                } else if mark {
                    s.mark_config(id)
                } else {
                    s.select_config(id)
                }
            }));
        }
        if has_editor(o) && r.double_clicked() {
            asks.push(Box::new(move |s: &mut AppState| s.open_config_editor(id)));
        }
        context_menu(&r, i, look, doc, id, marked, asks);
        if drop_target && let Some(p) = crate::widgets::dropped::<DraggedClass>(&r) {
            let class = p.0.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.drop_config_class(id, &class).map(drop)
            }));
        }
    };
    if kids.is_empty() {
        row(ui, asks);
        return;
    }
    // The object's own row is the header: it is selected, opened and dropped on there.
    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id(("config_node", id)),
        true,
    )
    .show_header(ui, |ui| row(ui, asks))
    .body(|ui| {
        for k in kids {
            node(ui, i, look, filter, doc, k, marked, asks);
        }
    });
}

/// Whether `o` opens in an editor of its own.
fn has_editor(o: &seized_core::object::Object) -> bool {
    [
        cc::CLASS_CLASS,
        cm::ASSEMBLY_CLASS,
        seized_core::config_method::COMMAND_CLASS,
        seized_core::config_action::ACTION_CLASS,
    ]
    .contains(&o.class.as_str())
        || cs::is_source(&o.class)
}

/// The objects marked in `w`, else the selected one.
fn marked(w: &Workbench) -> Vec<ObjectId> {
    if w.marked.is_empty() {
        w.selected.into_iter().collect()
    } else {
        w.marked.clone()
    }
}

/// The texture of the image `name` names, from the folders of the preferences.
pub(crate) fn library_folder_image(
    ui: &egui::Ui,
    images: &crate::prefs_ui::ImageFolders,
    name: &str,
) -> Option<egui::TextureId> {
    (!name.trim().is_empty())
        .then(|| crate::config_form_ui::page_image(ui, &images.file(name.trim())))
        .flatten()
}

/// A name's field, red with what is wrong as its tooltip while it cannot stand (ECM-008).
pub(crate) fn name_field(
    ui: &mut egui::Ui,
    name: &mut String,
    problem: Option<String>,
) -> egui::Response {
    let mut edit = egui::TextEdit::singleline(name);
    if problem.is_some() {
        edit = edit.text_color(ui.visuals().error_fg_color);
    }
    let r = ui.add(edit);
    match problem {
        Some(p) => r.on_hover_text(p),
        None => r,
    }
}

/// The classes a new mechatronic component in `parent` can derive from (ECM-008): the model's
/// visible ones, but not those of a discipline.
fn derivable(doc: &Document, parent: ObjectId) -> Vec<String> {
    let mut v: Vec<String> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|c| cc::is_a(doc, c, cc::MECHATRONIC) && cm::visible(doc, parent, c.id))
        .map(|c| cm::absolute_name(doc, c.id))
        .collect();
    v.sort();
    v
}

/// The context menu of `id`: a project component's form pages (ECU-002) and the sequence
/// actions offered on it (ECC-023) under their popup paths; failed calls are reported
/// together once the action ran.
fn context_menu(
    r: &egui::Response,
    i: &crate::i18n::I18n,
    look: &Look,
    doc: &Document,
    id: ObjectId,
    marked: &[ObjectId],
    asks: &mut Vec<Ask>,
) {
    // On one of several marked objects the menu acts on them all.
    let on: Vec<ObjectId> = if marked.contains(&id) {
        marked.to_vec()
    } else {
        vec![id]
    };
    let instance = doc.get(id).is_some_and(|o| o.class == cc::INSTANCE_CLASS);
    let actions: Vec<(String, String, ObjectId)> =
        seized_core::config_action::actions_for(doc, &on)
            .into_iter()
            .map(|a| {
                let label = match a.text(seized_core::config_action::LABEL_KEY) {
                    "" => cm::name(a).to_string(),
                    l => l.to_string(),
                };
                (
                    a.text(seized_core::config_action::PATH_KEY).to_string(),
                    label,
                    a.id,
                )
            })
            .collect();
    let class = doc.get(id).is_some_and(|o| o.class == cc::CLASS_CLASS);
    let root = doc
        .get(id)
        .is_some_and(|o| o.class == cm::MECHATRONIC_CLASS);
    let kind = doc.get(id).and_then(cm::kind);
    let library = cm::assembly_of(doc, id).and_then(cm::kind) == Some(AssemblyKind::Library);
    let folder = library
        && doc
            .get(id)
            .is_some_and(|o| [cm::ASSEMBLY_CLASS, cm::UNIT_CLASS].contains(&o.class.as_str()));
    let action = doc
        .get(id)
        .is_some_and(|o| o.class == seized_core::config_action::ACTION_CLASS);
    let editor = doc.get(id).is_some_and(has_editor);
    // Whether its resource is a macro, when it has one.
    let resource = (instance || class)
        .then(|| crate::config_resource_ui::holder(doc, id))
        .flatten()
        .map(|c| {
            let path = seized_core::config_resource::path(doc, c);
            crate::config_resource_ui::is_macro(Path::new(&path))
        });
    if actions.is_empty() && !instance && !root && !editor && !folder {
        return;
    }
    r.context_menu(|ui| {
        if editor && ui.button(i.tr("Open")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| s.open_config_editor(id)));
            ui.close();
        }
        // ECM-010, ECM-046: greyed out, not hidden, when macros are edited only externally.
        if let Some(macro_file) = resource {
            let label = if macro_file {
                "Edit macro"
            } else {
                "Edit resource"
            };
            let b = egui::Button::new(i.tr(label));
            if ui
                .add_enabled(!(macro_file && look.macros_outside), b)
                .clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.edit_resource(id).map(drop)
                }));
                ui.close();
            }
        }
        // ECM-008: a component derived from one there is, which it inherits all from.
        if folder {
            ui.menu_button(i.tr("New mechatronic component"), |ui| {
                let own = std::iter::once(cc::MECHATRONIC.to_string());
                egui::ScrollArea::vertical()
                    .max_height(400.0)
                    .show(ui, |ui| {
                        for superclass in own.chain(derivable(doc, id)) {
                            if ui.button(&superclass).clicked() {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.workbench()?.deriving = Some(Deriving {
                                        parent: id,
                                        superclass,
                                        name: String::new(),
                                        is_abstract: false,
                                        comment: String::new(),
                                    });
                                    Ok(())
                                }));
                                ui.close();
                            }
                        }
                    });
            });
        }
        // ECC-030, ECM-005: the project in the perspective that shows it alone.
        if kind == Some(AssemblyKind::Project) {
            ui.menu_button(i.tr("Open project perspective"), |ui| {
                for (label, own_window) in [("In this window", false), ("In a new window", true)] {
                    if ui.button(i.tr(label)).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.open_config_project(id, own_window)
                        }));
                        ui.close();
                    }
                }
            });
        }
        // ECM-017: Add on the mechatronic root offers the permissible top levels.
        if root {
            let tops: Vec<String> = doc
                .of_class(cc::CLASS_CLASS)
                .filter(|c| {
                    cc::instantiable(c)
                        && cm::visible(doc, id, c.id)
                        && cc::permits(doc, None, c).is_ok()
                })
                .map(|c| cm::absolute_name(doc, c.id))
                .collect();
            let empty = doc.children(id).next().is_none();
            ui.menu_button(i.tr("Add"), |ui| {
                if tops.is_empty() {
                    ui.weak(i.tr("No top-level components"));
                    return;
                }
                // An empty project is begun with a level, whose components are then chosen.
                if empty {
                    ui.menu_button(i.tr("Mechatronic"), |ui| {
                        let mut levels: Vec<String> = tops
                            .iter()
                            .filter_map(|c| cc::class_named(doc, c))
                            .map(|c| level_name(doc, c))
                            .collect();
                        levels.sort();
                        levels.dedup();
                        for level in levels {
                            if ui.button(&level).clicked() {
                                let classes: Vec<(String, bool)> = tops
                                    .iter()
                                    .filter(|c| {
                                        cc::class_named(doc, c)
                                            .is_some_and(|c| level_name(doc, c) == level)
                                    })
                                    .map(|c| (c.clone(), false))
                                    .collect();
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.workbench()?.adding = Some(Adding {
                                        root: id,
                                        level,
                                        filter: String::new(),
                                        classes,
                                    });
                                    Ok(())
                                }));
                                ui.close();
                            }
                        }
                    });
                    return;
                }
                for c in tops {
                    if ui.button(&c).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.drop_config_class(id, &c).map(drop)
                        }));
                        ui.close();
                    }
                }
            });
        }
        if class && ui.button(i.tr("Duplicate")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.copy_config_class(id).map(drop)
            }));
            ui.close();
        }
        if look.in_structure.contains(&id)
            && ui.button(i.tr("Go to discipline structure")).clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| s.reveal_in_structure(id)));
            ui.close();
        }
        if (instance || class) && ui.button(i.tr("Show in analysis")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.select_config(id)?;
                crate::dock::show_panel(&mut s.dock, &mut s.flyouts, Tab::ConfigAnalysis);
                Ok(())
            }));
            ui.close();
        }
        if instance || class || action || kind.is_some() {
            if ui.button(i.tr("Delete…")).clicked() {
                let on = on.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.workbench()?.confirm_delete = on.into_iter().map(|id| (id, true)).collect();
                    Ok(())
                }));
                ui.close();
            }
            if instance || !actions.is_empty() {
                ui.separator();
            }
        }
        if instance {
            // Read only while the menu is open: the form UI is parsed on demand.
            match crate::config_form_ui::listed(doc, id) {
                Ok(pages) if pages.is_empty() => {
                    ui.weak(i.tr("No form pages"));
                }
                Ok(pages) => {
                    ui.menu_button(i.tr("Form pages"), |ui| {
                        let vars = std::collections::BTreeMap::new();
                        let scope = seized_core::config_form::Scope {
                            doc,
                            this: id,
                            vars: &vars,
                        };
                        for f in pages {
                            let title = seized_core::config_form::text_attr(&scope, &f.title)
                                .unwrap_or_else(|_| f.title.clone());
                            // ECU-006: a page's own image beside its title.
                            let image = f.img.as_deref().and_then(|img| {
                                crate::config_form_ui::page_image(ui, &look.images.file(img))
                            });
                            let button = match image {
                                Some(t) => egui::Button::image_and_text(
                                    egui::Image::new((t, egui::vec2(16.0, 16.0))),
                                    title,
                                ),
                                None => egui::Button::new(title),
                            };
                            if ui.add(button).clicked() {
                                let page = f.id.clone();
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.open_config_form(id, &page)
                                }));
                                ui.close();
                            }
                        }
                    });
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            }
            if !actions.is_empty() {
                ui.separator();
            }
        }
        let hint = i.tr("Ctrl+click: open the action's definition");
        let mut chosen = None;
        let mut i = 0;
        while i < actions.len() {
            let path = &actions[i].0;
            let n = actions[i..].iter().take_while(|a| &a.0 == path).count();
            let group = &actions[i..i + n];
            let mut items = |ui: &mut egui::Ui| {
                for (_, label, a) in group {
                    let r = ui.button(label).on_hover_text(hint);
                    if r.clicked() {
                        chosen = Some((*a, ui.input(|x| x.modifiers.command)));
                        ui.close();
                    }
                }
            };
            if path.is_empty() {
                items(ui);
            } else {
                ui.menu_button(path, items);
            }
            i += n;
        }
        if let Some((a, definition)) = chosen {
            let on = on.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                if definition {
                    s.open_config_editor(a)
                } else {
                    s.run_config_action_reported(a, &on)
                }
            }));
        }
    });
}

/// The delete confirmation (ECM-017): one per object, naming what goes with it.
fn confirm_delete(state: &mut AppState, ui: &mut egui::Ui, asks: &mut Vec<Ask>) {
    let i = state.i18n.clone();
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    let doc = &w.model.as_ref().expect("checked").session.doc;
    w.confirm_delete.retain(|(id, _)| doc.get(*id).is_some());
    if w.confirm_delete.is_empty() {
        return;
    }
    let mut close = false;
    ui.group(|ui| {
        for (id, goes) in &mut w.confirm_delete {
            let Some(o) = doc.get(*id) else { continue };
            let what = cm::absolute_name(doc, *id);
            // How many project components lie below `root`.
            let below = |root: ObjectId| {
                doc.of_class(cc::INSTANCE_CLASS)
                    .filter(|x| cm::assembly_of(doc, x.id).is_some_and(|a| a.id == root))
                    .count()
            };
            let note = match o.class.as_str() {
                cc::CLASS_CLASS => {
                    let n = doc
                        .of_class(cc::INSTANCE_CLASS)
                        .filter(|x| x.text(cc::OF_KEY) == what)
                        .count();
                    format!("{n} {}", i.tr("project component(s) of it go too"))
                }
                cm::ASSEMBLY_CLASS if cm::kind(o) == Some(AssemblyKind::Project) => {
                    format!(
                        "{} {}",
                        below(*id),
                        i.tr("project component(s) in it go too")
                    )
                }
                seized_core::config_action::ACTION_CLASS => {
                    i.tr("It is offered nowhere any more").to_string()
                }
                _ => i.tr("Everything below it goes too").to_string(),
            };
            let asked = egui::RichText::new(format!("{} {what}?", i.tr("Delete"))).strong();
            ui.checkbox(goes, asked);
            ui.label(note);
        }
        ui.horizontal(|ui| {
            let ids: Vec<ObjectId> = w
                .confirm_delete
                .iter()
                .filter(|(_, goes)| *goes)
                .map(|(id, _)| *id)
                .collect();
            if ui
                .add_enabled(!ids.is_empty(), egui::Button::new(i.tr("Delete")))
                .clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.delete_config_objects(&ids)
                }));
                close = true;
            }
            if ui.button(i.tr("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if close {
        w.confirm_delete.clear();
    }
}

/// The name of the level the components of class `c` belong to.
fn level_name(doc: &Document, c: &seized_core::object::Object) -> String {
    cm::name(cc::level_of(doc, c).unwrap_or(c)).to_string()
}

/// The components of a level to begin an empty project with (ECM-017), several at once.
fn adding(state: &mut AppState, ui: &mut egui::Ui, asks: &mut Vec<Ask>) {
    let i = state.i18n.clone();
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    let Some(a) = w.adding.as_mut() else { return };
    let mut close = false;
    ui.group(|ui| {
        ui.strong(format!("{}: {}", i.tr("Insert components"), a.level));
        let l = ui.label(i.tr("Filter"));
        ui.text_edit_singleline(&mut a.filter).labelled_by(l.id);
        let wanted = a.filter.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("config_adding")
            .max_height(200.0)
            .show(ui, |ui| {
                for (class, on) in &mut a.classes {
                    if class.to_lowercase().contains(&wanted) {
                        ui.checkbox(on, class.as_str());
                    }
                }
            });
        let chosen: Vec<String> = a
            .classes
            .iter()
            .filter(|(_, on)| *on)
            .map(|(c, _)| c.clone())
            .collect();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!chosen.is_empty(), egui::Button::new(i.tr("Insert marked")))
                .clicked()
            {
                let root = a.root;
                asks.push(Box::new(move |s: &mut AppState| {
                    s.insert_config_classes(root, &chosen).map(drop)
                }));
                close = true;
            }
            if ui.button(i.tr("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if close {
        w.adding = None;
    }
}

/// The new component of the context menu (ECM-008): what it does not inherit.
fn deriving(state: &mut AppState, ui: &mut egui::Ui, asks: &mut Vec<Ask>) {
    let i = state.i18n.clone();
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    let doc = &w.model.as_ref().expect("checked").session.doc;
    let Some(d) = w.deriving.as_mut() else { return };
    let mut close = false;
    ui.group(|ui| {
        ui.strong(format!("{} {}", i.tr("New component from"), d.superclass));
        egui::Grid::new("config_deriving").show(ui, |ui| {
            let l = ui.label(i.tr("Name"));
            let problem = cc::name_problem(doc, d.parent, cc::CLASS_CLASS, &d.name, None);
            name_field(ui, &mut d.name, problem).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Comment"));
            ui.text_edit_singleline(&mut d.comment).labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut d.is_abstract, i.tr("Abstract"));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button(i.tr("Create")).clicked() {
                asks.push(Box::new(|s: &mut AppState| s.finish_deriving()));
            }
            if ui.button(i.tr("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if close {
        w.deriving = None;
    }
}

/// The library catalog view (ECM-001, ECC-026)./// The library catalog view (ECM-001, ECC-026).
pub fn libraries(state: &mut AppState, ui: &mut egui::Ui) {
    let mut asks: Vec<Ask> = Vec::new();
    toolbar(state, ui, &mut asks);
    if no_model(state, ui) {
        report(state, asks);
        return;
    }
    confirm_delete(state, ui, &mut asks);
    deriving(state, ui, &mut asks);
    state.follow_editor();
    let on = state.config_marked();
    let i = state.i18n.clone();
    let look = Look::of(state);
    let text_generation = state.feature_on(seized_core::features::TEXT_GENERATION);
    let w = state.config_workbench.as_mut().expect("checked");
    let doc = &w.model.as_ref().expect("checked").session.doc;
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("config_libraries")
        .max_height(300.0)
        // The scroll bar at the panel's edge, not behind the longest name.
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for a in cm::assemblies(doc, AssemblyKind::Library) {
                // ECC-030: the project perspective shows what the project can use.
                let hidden = w.perspective == PROJECT
                    && w.project.is_some_and(|p| !cm::visible(doc, p, a.id));
                if !hidden {
                    node(ui, &i, &look, &w.filter, doc, a.id, &on, &mut asks);
                }
            }
        });
    if let Some(a) = w.selected.and_then(|s| cm::assembly_of(doc, s)) {
        let types: Vec<String> = cm::derivable_types(doc, a.id)
            .into_iter()
            .map(|(l, t)| format!("System.{l}.{t}"))
            .collect();
        ui.weak(format!("{}: {}", i.tr("Derivable types"), types.join(", ")));
    }
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut w.name).labelled_by(l.id);
    });
    // An object of the same name elsewhere may be the one looked for.
    same_named(ui, &i, doc, &w.name);
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Imports"));
        // ECA-029: the favourite system libraries of the preferences in one click.
        if ui.button(i.tr("Favourites")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.tick_favourite_libraries()));
        }
    });
    crate::config_assembly_ui::library_ticks(ui, &i, doc, "", look.signs, &mut w.imports);
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("New library")).clicked() {
            let (n, im) = (w.name.clone(), cm::with_dependencies(doc, &w.imports));
            asks.push(Box::new(move |s: &mut AppState| {
                s.new_config_assembly(AssemblyKind::Library, &n, &im)
                    .map(drop)
            }));
        }
        if ui.button(i.tr("Add the feeder sample")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.add_feeder_sample()));
        }
        if ui
            .button(i.tr("Write the tutorial files…"))
            .on_hover_text(i.tr("Models, import files, job definitions and finished libraries, in a new or empty folder (ECT-009)"))
            .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| {
                let Some(d) = s.picker.pick_folder(&s.config_base_dir()) else {
                    return Ok(());
                };
                s.run_config_command(
                    "config.write_tutorial",
                    &[seized_core::config_component::Datum::Str(d.display().to_string())],
                )
            }));
        }
        // ECA-033: the model's variables, among them the selection class limit (ECA-049)
        // and the 3D layout's angle unit (ECA-047), in their editor.
        if ui.button(i.tr("Model variables…")).clicked() {
            asks.push(Box::new(|s: &mut AppState| {
                s.open_model_variables();
                Ok(())
            }));
        }
    });
    if let Some(parent) = w.selected {
        // Each field in a row with its label: wrapped together they would come apart.
        ui.horizontal(|ui| {
            let cl = ui.label(i.tr("Comment"));
            ui.add(egui::TextEdit::singleline(&mut w.comment).desired_width(80.0))
                .labelled_by(cl.id);
            if ui.button(i.tr("New unit")).clicked() {
                let (n, c) = (w.name.clone(), w.comment.clone());
                asks.push(Box::new(move |s: &mut AppState| {
                    s.new_config_unit(parent, &n, &c).map(drop)
                }));
            }
        });
        ui.horizontal(|ui| {
            let sl = ui.label(i.tr("Superclass"));
            ui.add(egui::TextEdit::singleline(&mut w.superclass).desired_width(160.0))
                .labelled_by(sl.id);
            if ui.button(i.tr("New class")).clicked() {
                let (n, sup) = (w.name.clone(), w.superclass.clone());
                asks.push(Box::new(move |s: &mut AppState| {
                    s.new_config_class(parent, &n, &sup).map(drop)
                }));
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(i.tr("New action")).clicked() {
                let n = w.name.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.new_config_action(parent, &n).map(drop)
                }));
            }
            // ECT-007: a command, run from sequence actions, forms and formulas.
            if ui.button(i.tr("New command")).clicked() {
                let n = w.name.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.new_config_command(parent, &n).map(drop)
                }));
            }
            crate::config_source_ui::new_buttons(ui, &i, doc, parent, &w.name, &mut asks);
            // ADR-0200: with the text generation module.
            if text_generation {
                // ECM-037: a text discipline with its configuration objects, named after it.
                if ui.button(i.tr("New text discipline")).clicked() {
                    let n = w.name.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.new_text_discipline(parent, &n, false)
                    }));
                }
                // ADR-0193: a PLC discipline, its components function blocks.
                if ui.button(i.tr("New PLC discipline")).clicked() {
                    let n = w.name.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.new_text_discipline(parent, &n, true)
                    }));
                }
            }
        });
        ui.horizontal(|ui| {
            let tl = ui.label(i.tr("Type"));
            type_picker(ui, &i, doc, "config_new_type", parent, &mut w.param_type)
                .labelled_by(tl.id);
            if ui.button(i.tr("New parameter")).clicked() {
                let (n, ty) = (w.name.clone(), w.param_type.clone());
                asks.push(Box::new(move |s: &mut AppState| {
                    s.new_config_parameter(parent, &n, &ty).map(drop)
                }));
            }
        });
    }
    ui.separator();
    let scope = w
        .selected
        .and_then(|s| cm::assembly_of(doc, s))
        .map(|a| a.id);
    finder_section(ui, &i, &mut w.finder, scope, &mut asks);
    report(state, asks);
}

/// The choice of a parameter type (ECM-012): the general, PLC and 3D layout types and the
/// components `from` sees, narrowed by a filter.
fn type_picker(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    from: ObjectId,
    ty: &mut String,
) -> egui::Response {
    let filter_id = ui.make_persistent_id(("type_filter", salt));
    egui::ComboBox::from_id_salt(salt)
        .selected_text(ty.as_str())
        .height(320.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut filter: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
            let l = ui.label(i.tr("Filter"));
            ui.text_edit_singleline(&mut filter).labelled_by(l.id);
            let mut classes: Vec<String> = doc
                .of_class(cc::CLASS_CLASS)
                .filter(|c| cm::visible(doc, from, c.id))
                .map(|c| cm::absolute_name(doc, c.id))
                .collect();
            classes.sort();
            let wanted = filter.trim().to_lowercase();
            for (group, names) in [
                ("General types", cc::BASIC_TYPES.map(String::from).to_vec()),
                (
                    "PLC types",
                    seized_core::config_plc_types::names()
                        .map(String::from)
                        .collect(),
                ),
                (
                    "3D layout types",
                    seized_core::config_layout3d::TYPES
                        .iter()
                        .map(|(n, _)| n.to_string())
                        .collect(),
                ),
                ("Components", classes),
            ] {
                let mut names = names
                    .into_iter()
                    .filter(|n| n.to_lowercase().contains(&wanted))
                    .peekable();
                if names.peek().is_some() {
                    ui.strong(i.tr(group));
                }
                for n in names {
                    if ui.selectable_label(*ty == n, &n).clicked() {
                        *ty = n;
                        filter.clear();
                        ui.close();
                    }
                }
            }
            ui.data_mut(|d| d.insert_temp(filter_id, filter));
        })
        .response
}

/// The library objects named like the one being made (ECM-004).
fn same_named(ui: &mut egui::Ui, i: &crate::i18n::I18n, doc: &Document, name: &str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let mut like: Vec<String> = [
        cm::ASSEMBLY_CLASS,
        cm::UNIT_CLASS,
        cc::CLASS_CLASS,
        seized_core::config_param_def::DEF_CLASS,
        seized_core::config_action::ACTION_CLASS,
        seized_core::config_method::COMMAND_CLASS,
    ]
    .into_iter()
    .flat_map(|c| doc.of_class(c))
    .filter(|o| cm::name(o).eq_ignore_ascii_case(name))
    .map(|o| cm::absolute_name(doc, o.id))
    .collect();
    like.sort();
    let more = like.len().saturating_sub(5);
    like.truncate(5);
    if !like.is_empty() {
        let mut text = format!("{}: {}", i.tr("Of this name already"), like.join(", "));
        if more > 0 {
            text.push_str(&format!(" +{more}"));
        }
        ui.weak(text);
    }
}

/// The finder (ECC-034): name (or unit and comment) as text or a regular expression, the
/// kind, the result list with its five columns, marks, Insert into the open component
/// editor and the CSV export.
fn finder_section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    f: &mut Finder,
    scope: Option<ObjectId>,
    asks: &mut Vec<Ask>,
) {
    use seized_core::config_finder::Kind;
    // Its title says what is looked for.
    let kinds = if f.kinds.is_empty() {
        i.tr("All").to_string()
    } else {
        let names: Vec<&str> = f.kinds.iter().map(|k| i.tr(k.label())).collect();
        names.join(", ")
    };
    let title = if f.kinds.is_empty() {
        i.tr("Find").to_string()
    } else {
        format!("{}: {kinds}", i.tr("Find"))
    };
    egui::CollapsingHeader::new(title)
        .id_salt("config_finder")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let nl = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut f.query.text)
                    .labelled_by(nl.id);
                ui.add_enabled_ui(!f.history.is_empty(), |ui| {
                    ui.menu_button(i.tr("Searched before"), |ui| {
                        for t in &f.history {
                            if ui.button(t).clicked() {
                                f.query.text.clone_from(t);
                                ui.close();
                            }
                        }
                    });
                });
                ui.checkbox(&mut f.query.case_sensitive, i.tr("Case sensitive"));
                ui.checkbox(&mut f.query.regex, i.tr("Regular expression"));
                ui.checkbox(&mut f.query.in_unit, i.tr("Unit"));
                ui.checkbox(&mut f.query.in_comment, i.tr("Comment"));
                ui.checkbox(&mut f.in_selected, i.tr("Selected library only"));
                let kl = ui.label(i.tr("Kind"));
                egui::ComboBox::from_id_salt("config_finder_kind")
                    .selected_text(kinds)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(f.kinds.is_empty(), i.tr("All"))
                            .clicked()
                        {
                            f.kinds.clear();
                        }
                        for k in Kind::ALL {
                            let mut on = f.kinds.contains(&k);
                            if ui.checkbox(&mut on, i.tr(k.label())).changed() {
                                f.kinds.retain(|x| *x != k);
                                if on {
                                    f.kinds.push(k);
                                }
                            }
                        }
                    })
                    .response
                    .labelled_by(kl.id);
                if ui.button(i.tr("Find")).clicked() {
                    let scope = if f.in_selected { scope } else { None };
                    asks.push(Box::new(move |s: &mut AppState| s.run_config_find(scope)));
                }
            });
            egui::Grid::new("config_finder_rows")
                .striped(true)
                .show(ui, |ui| {
                    let mut heads = Vec::new();
                    for (k, h) in ["Name", "Unit", "Comment", "Type", "Meta type"]
                        .into_iter()
                        .enumerate()
                    {
                        let mark = match f.sort {
                            (c, false) if c == k => " ⏶",
                            (c, true) if c == k => " ⏷",
                            _ => "",
                        };
                        let text = egui::RichText::new(format!("{}{mark}", i.tr(h))).strong();
                        let r = ui
                            .add(egui::Label::new(text).sense(egui::Sense::click()))
                            .on_hover_text(i.tr("Click to sort by this column"));
                        if r.clicked() {
                            f.sort_by(k);
                        }
                        heads.push(r.id);
                    }
                    ui.end_row();
                    f.marked.resize(f.results.len(), false);
                    for (r, m) in f.results.iter().zip(f.marked.iter_mut()) {
                        ui.checkbox(m, r.name.as_str()).labelled_by(heads[0]);
                        for t in [&r.unit, &r.comment, &r.ty, &r.meta] {
                            ui.label(t.as_str());
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("Insert marked")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.insert_config_found()));
                }
                let pl = ui.label(i.tr("Export to"));
                ui.text_edit_singleline(&mut f.export_path)
                    .labelled_by(pl.id);
                ui.checkbox(&mut f.headings, i.tr("Column headings"));
                ui.checkbox(&mut f.open_export, i.tr("Open afterwards"));
                if ui.button(i.tr("Export CSV")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.export_config_found()));
                }
            });
        });
}

/// The notes of object `id` (ECC-028), folded away.
pub(crate) fn notes_section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    id: ObjectId,
    look: &crate::config_notes_ui::NoteLook,
    notes: &mut crate::config_notes_ui::NoteState,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Notes"))
        .id_salt(("config_notes", id))
        .show(ui, |ui| {
            crate::config_notes_ui::section(ui, i, doc, id, look, notes, asks);
        });
}

/// The project catalog view (ECM-005, ECT-015): projects with their structure, the drop
/// target for classes, and the new-project wizard.
pub fn projects(state: &mut AppState, ui: &mut egui::Ui) {
    let mut asks: Vec<Ask> = Vec::new();
    if no_model(state, ui) {
        report(state, asks);
        return;
    }
    confirm_delete(state, ui, &mut asks);
    adding(state, ui, &mut asks);
    state.follow_editor();
    let on = state.config_marked();
    let i = state.i18n.clone();
    let look = Look::of(state);
    let w = state.config_workbench.as_mut().expect("checked");
    let doc = &w.model.as_ref().expect("checked").session.doc;
    // The view's own toolbar (ECC-026): a new project, the filter and the model's actions.
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("New project")).clicked() && w.wizard.is_none() {
            w.wizard = Some(ProjectWizard::default());
        }
        let l = ui.label(i.tr("Filter projects"));
        ui.add(egui::TextEdit::singleline(&mut w.project_filter).desired_width(100.0))
            .labelled_by(l.id);
        crate::config_action_ui::toolbar(ui, &look.images, doc, &on, &mut asks);
    });
    // ECC-030: the project perspective shows one project, chosen here.
    let alone = w.perspective == PROJECT;
    let all = cm::assemblies(doc, AssemblyKind::Project);
    if alone {
        if !all.iter().any(|a| Some(a.id) == w.project) {
            w.project = all.first().map(|a| a.id);
        }
        let l = ui.label(i.tr("Project"));
        egui::ComboBox::from_id_salt("config_project")
            .selected_text(w.project.and_then(|p| doc.get(p)).map_or("", cm::name))
            .show_ui(ui, |ui| {
                for a in &all {
                    let id = a.id;
                    if ui
                        .selectable_label(w.project == Some(id), cm::name(a))
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| s.select_config(id)));
                    }
                }
            })
            .response
            .labelled_by(l.id);
    }
    let wanted = w.project_filter.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt("config_projects")
        .max_height(300.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for a in all {
                if (alone && w.project != Some(a.id))
                    || !cm::name(a).to_lowercase().contains(&wanted)
                {
                    continue;
                }
                node(ui, &i, &look, &w.filter, doc, a.id, &on, &mut asks);
            }
        });
    // ADR-0175: the selected project's schematic as a new project.
    let project = w
        .selected
        .and_then(|s| cm::assembly_of(doc, s))
        .filter(|a| cm::kind(a) == Some(AssemblyKind::Project))
        .map(|a| a.id);
    if let Some(project) = project {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let fl = ui.label(i.tr("Folder"));
            ui.add(egui::TextEdit::singleline(&mut w.gen_folder).desired_width(140.0))
                .labelled_by(fl.id);
            let nl = ui.label(i.tr("Name"));
            ui.add(egui::TextEdit::singleline(&mut w.gen_name).desired_width(80.0))
                .labelled_by(nl.id);
            if ui.button(i.tr("Generate schematic")).clicked() {
                let (dir, name) = (
                    w.gen_folder.trim().to_string(),
                    w.gen_name.trim().to_string(),
                );
                asks.push(Box::new(move |s: &mut AppState| {
                    let g = s.generate_schematic(project, Path::new(&dir), &name)?;
                    s.status = format!("Generated {}", g.path.display());
                    if g.messages.is_empty() {
                        Ok(())
                    } else {
                        Err(g.messages.join("\n"))
                    }
                }));
            }
        });
        ui.horizontal_wrapped(|ui| {
            type Run = fn(&mut AppState, ObjectId) -> Result<(), String>;
            let buttons: [(&str, Run); 3] = [
                ("Generate structure", AppState::generate_schematic_structure),
                ("Generate electrical project", |s, p| {
                    s.generate_schematic_project(
                        p,
                        None,
                        crate::config_generate_ui::Reuse::Preference,
                    )
                    .map(drop)
                }),
                ("Open electrical project", AppState::open_schematic),
            ];
            for (label, run) in buttons {
                if ui.button(i.tr(label)).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| run(s, project)));
                }
            }
        });
        // ECC-018: the IO generator's actions.
        ui.horizontal_wrapped(|ui| {
            use seized_core::config_io::Action;
            for (label, action) in [
                ("Update IO", Action::Update),
                ("Overwrite IO", Action::Overwrite),
                ("Reset IO", Action::Reset),
                ("Regenerate IO", Action::Regenerate),
            ] {
                if ui.button(i.tr(label)).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.run_io_generator(project, action).map(drop)
                    }));
                }
            }
        });
        // ADR-0180: the project's text disciplines.
        let pname = doc
            .get(project)
            .map(cm::name)
            .unwrap_or_default()
            .to_string();
        crate::config_text_ui::project_section(ui, &i, doc, &pname, &mut w.text, &mut asks);
    }
    ui.separator();
    // ECT-031: the import wizard, into a new project or the selected one.
    crate::config_import_ui::wizard(ui, &i, &mut w.import, project, &mut asks);
    ui.separator();
    let mut cancel = false;
    match &mut w.wizard {
        None => {}
        Some(wz) => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                let problem = doc
                    .of_class(cm::MODEL_CLASS)
                    .next()
                    .and_then(|m| cc::name_problem(doc, m.id, cm::ASSEMBLY_CLASS, &wz.name, None));
                name_field(ui, &mut wz.name, problem).labelled_by(l.id);
            });
            ui.label(i.tr("Libraries to import"));
            crate::config_assembly_ui::library_ticks(ui, &i, doc, "", look.signs, &mut wz.imports);
            ui.label(i.tr("Top-level components"));
            // ECC-009: only components of the libraries the project will import.
            let scope = cm::with_dependencies(doc, &wz.imports);
            ui.horizontal_wrapped(|ui| {
                for c in doc.of_class(cc::CLASS_CLASS) {
                    let top = cc::level_of(doc, c)
                        .is_some_and(|l| l.get(cc::TOP_KEY).and_then(Value::as_bool) == Some(true));
                    let in_scope = cm::assembly_of(doc, c.id)
                        .is_some_and(|a| scope.iter().any(|n| n == cm::name(a)));
                    if !top || !in_scope || !cc::instantiable(c) {
                        continue;
                    }
                    let n = cm::absolute_name(doc, c.id);
                    let mut on = wz.components.contains(&n);
                    let mut r = ui.checkbox(&mut on, &n);
                    // One of the same name from another library is easily taken for it.
                    if let Some(other) = doc.of_class(cc::CLASS_CLASS).find(|x| {
                        x.id != c.id
                            && cm::name(x) == cm::name(c)
                            && cm::assembly_of(doc, x.id)
                                .is_some_and(|a| scope.iter().any(|n| n == cm::name(a)))
                    }) {
                        r = r.on_hover_text(format!(
                            "{} {}",
                            i.tr("Another of this name:"),
                            cm::absolute_name(doc, other.id)
                        ));
                    }
                    if r.changed() {
                        wz.components.retain(|x| *x != n);
                        if on {
                            wz.components.push(n);
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Finish")).clicked() {
                    let mut wz = wz.clone();
                    wz.imports = cm::with_dependencies(doc, &wz.imports);
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.finish_project_wizard(&wz)?;
                        s.workbench()?.wizard = None;
                        Ok(())
                    }));
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    cancel = true;
                }
            });
        }
    }
    if cancel {
        w.wizard = None;
    }
    ui.separator();
    component_selector(ui, &i, doc, &mut w.selector_base, &mut w.selector_filters);
    crate::config_structure_ui::section(ui, &i, doc, &mut w.structures, w.selected, &mut asks);
    report(state, asks);
}

/// Project `id` in a window of its own (ECM-005): its structure, the libraries it can use and
/// its form pages, whatever the other views show.
pub fn project_window(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    let mut asks: Vec<Ask> = Vec::new();
    if no_model(state, ui) {
        report(state, asks);
        return;
    }
    let on = state.config_marked();
    let i = state.i18n.clone();
    let look = Look::of(state);
    let w = state.config_workbench.as_mut().expect("checked");
    let doc = &w.model.as_ref().expect("checked").session.doc;
    if doc.get(id).is_none() {
        ui.label(i.tr("The project is gone"));
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt(("config_project_window", id))
        .show(ui, |ui| {
            node(ui, &i, &look, &w.filter, doc, id, &on, &mut asks);
            ui.separator();
            ui.strong(i.tr("Library catalog"));
            for l in cm::assemblies(doc, AssemblyKind::Library) {
                if cm::visible(doc, id, l.id) {
                    node(ui, &i, &look, &w.filter, doc, l.id, &on, &mut asks);
                }
            }
        });
    report(state, asks);
}

/// The component selector (ECM-017): the instantiable components derived from a chosen
/// class with its parameters' default values as columns, a filter row (one text per
/// column), each row dragged onto a project like a class from the library catalog.
fn component_selector(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    base: &mut String,
    filters: &mut Vec<String>,
) {
    ui.strong(i.tr("Component selector"));
    let bl = ui.label(i.tr("Derived from"));
    ui.text_edit_singleline(base).labelled_by(bl.id);
    let Some(b) = cc::class_named(doc, base.trim()) else {
        return;
    };
    let columns: Vec<String> = cc::parameters(doc, b)
        .into_iter()
        .map(|p| cm::name(p).to_string())
        .collect();
    filters.resize(columns.len(), String::new());
    let rows: Vec<(String, Vec<String>)> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|c| cc::instantiable(c) && cc::is_a(doc, c, base.trim()))
        .map(|c| {
            let defaults: Vec<String> = columns
                .iter()
                .map(|n| {
                    cc::parameters(doc, c)
                        .into_iter()
                        .find(|p| cm::name(p) == n)
                        .map_or(String::new(), |p| p.text(cc::FORMULA_KEY).to_string())
                })
                .collect();
            (cm::absolute_name(doc, c.id), defaults)
        })
        .filter(|(_, vals)| {
            vals.iter().zip(filters.iter()).all(|(v, f)| {
                f.trim().is_empty() || v.to_lowercase().contains(&f.trim().to_lowercase())
            })
        })
        .collect();
    egui::Grid::new("config_selector")
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Component"));
            let heads: Vec<egui::Id> = columns.iter().map(|c| ui.strong(c.as_str()).id).collect();
            ui.end_row();
            ui.label("");
            for (f, h) in filters.iter_mut().zip(&heads) {
                ui.add(egui::TextEdit::singleline(f).desired_width(60.0))
                    .labelled_by(*h);
            }
            ui.end_row();
            for (name, vals) in rows {
                ui.add(
                    egui::Label::new(&name)
                        .selectable(false)
                        .sense(egui::Sense::drag()),
                )
                .on_hover_cursor(egui::CursorIcon::Grab)
                .dnd_set_drag_payload(DraggedClass(name));
                for v in vals {
                    ui.label(v);
                }
                ui.end_row();
            }
        });
}

/// The properties view (ECC-026): the selection's name, comment, and for a project component
/// its parameters with their values or error texts (ADR-0174).
pub fn properties(state: &mut AppState, ui: &mut egui::Ui) {
    let mut asks: Vec<Ask> = Vec::new();
    if no_model(state, ui) {
        report(state, asks);
        return;
    }
    let i = state.i18n.clone();
    let cache = state.config_cache();
    let pause_button = state.startup.pause_calculation;
    // ECA-022: the validation colours of the preferences.
    let (error_bg, warning_bg) = (state.config_error_colour(), state.config_warning_colour());
    let observe = state.observes_conditions();
    let notes = state.config_note_look();
    let colours = state.code_colours();
    let w = state.config_workbench.as_mut().expect("checked");
    let doc = &w.model.as_ref().expect("checked").session.doc;
    let fields = Fields {
        i: &i,
        doc,
        colours,
    };
    let Some(id) = w.selected else {
        ui.label(i.tr("Nothing selected"));
        return;
    };
    let Some(o) = doc.get(id) else { return };
    ui.label(cm::absolute_name(doc, id));
    if o.class == seized_core::config_param_def::DEF_CLASS {
        definition_page(ui, fields, o, &mut w.definition, &mut asks);
    }
    crate::config_text_ui::discipline_page(ui, &i, o, &mut asks);
    notes_section(ui, &i, doc, id, &notes, &mut w.notes, &mut asks);
    // ECM-009, ECM-010: resources of a library, a unit or a class.
    if ([cm::ASSEMBLY_CLASS, cm::UNIT_CLASS, cc::CLASS_CLASS].contains(&o.class.as_str())
        || seized_core::config_resource::path_key(o).is_some())
        && cm::assembly_of(doc, id).and_then(cm::kind) == Some(AssemblyKind::Library)
    {
        crate::config_resource_ui::section(ui, &i, doc, id, &mut w.resources, &mut asks);
    }
    if o.class == cc::INSTANCE_CLASS || o.class == cm::MECHATRONIC_CLASS {
        extension_buttons(ui, &i, doc, id, &mut asks);
        variant_buttons(ui, &i, doc, id, &mut asks);
    }
    let mut name = cm::name(o).to_string();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        if crate::widgets::kept_line(ui, id, &l, &mut name) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.rename_config_object(id, &name)
            }));
        }
    });
    if o.class == cc::INSTANCE_CLASS {
        // ECA-061: with the startup option, recalculation pauses (edits then see the results
        // computed before) and resumes: the formula cache started and stopped (ECU-083).
        if pause_button {
            let paused = cache.is_some();
            let label = if paused {
                "Resume calculation"
            } else {
                "Pause calculation"
            };
            if ui.button(i.tr(label)).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    if paused {
                        s.stop_config_cache()
                    } else {
                        s.start_config_cache()
                    }
                }));
            }
        }
        let (on, err) = cc::is_enabled(doc, id);
        if !on {
            ui.weak(i.tr("Disabled"));
        }
        if let Some(e) = err {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        }
        if let Some(c) = cc::class_named(doc, o.text(cc::OF_KEY)) {
            let brought = seized_core::config_param_def::installed_source(doc, id).is_some();
            egui::Grid::new("config_values")
                .striped(true)
                .show(ui, |ui| {
                    for p in cc::parameters(doc, c) {
                        let n = cm::name(p).to_string();
                        // ECC-032: a value defined in a library is a link; Alt+click opens
                        // the defining component's editor.
                        let pl = match seized_core::config_finder::defining_class(doc, id, &n) {
                            Some(class) => {
                                let r = ui
                                    .link(&n)
                                    .on_hover_text(i.tr("Alt+click: open the defining component"));
                                // ECM-021: the inspector on a formula's result.
                                r.context_menu(|ui| {
                                    if ui.button(i.tr("Inspect formula")).clicked() {
                                        let n = n.clone();
                                        asks.push(Box::new(move |s: &mut AppState| {
                                            s.inspect_config(id, &n)?;
                                            s.workbench()?.tools.inspect_parameter = n;
                                            crate::dock::show_panel(
                                                &mut s.dock,
                                                &mut s.flyouts,
                                                Tab::ConfigAnalysis,
                                            );
                                            Ok(())
                                        }));
                                        ui.close();
                                    }
                                });
                                if r.clicked() && ui.input(|x| x.modifiers.alt) {
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.open_config_editor(class)
                                    }));
                                }
                                r
                            }
                            None => ui.label(&n),
                        };
                        ui.weak(cc::param_type(doc, p));
                        let value = seized_core::config_formula::Context::new(doc)
                            .cached(cache.as_deref())
                            .parameter(id, &n);
                        let warning = observe
                            .then(|| seized_core::config_param_def::validity_warning(doc, id, &n))
                            .flatten();
                        match value {
                            Ok(d) => {
                                let mut text = shown(doc, &d);
                                let w = ui.spacing().text_edit_width;
                                let salt = ("config_value", id, n.as_str());
                                // ECM-012, ECA-022: a value failing its validity check is
                                // invalid: its field takes the error colour.
                                let left = crate::widgets::kept(ui, salt, &mut text, |ui, t| {
                                    ui.scope(|ui| {
                                        if warning.is_some() {
                                            let v = ui.visuals_mut();
                                            v.text_edit_bg_color = Some(error_bg);
                                            v.extreme_bg_color = error_bg;
                                            v.override_text_color = Some(egui::Color32::BLACK);
                                        }
                                        fields.formula(ui, salt, t, w, true, &Place::of(id))
                                    })
                                    .inner
                                    .labelled_by(pl.id)
                                });
                                // ECM-019: a result naming objects opens them.
                                let named = crate::config_tools_ui::objects_in(&d);
                                if !named.is_empty() && ui.small_button(i.tr("Open")).clicked() {
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.open_config_objects(&named)
                                    }));
                                }
                                // ECM-013: an Image is chosen as a file.
                                if cc::param_type(doc, p) == "Image"
                                    && ui.small_button(i.tr("Browse…")).clicked()
                                {
                                    let n = n.clone();
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.choose_config_image(id, &n)
                                    }));
                                }
                                if left {
                                    let n = n.clone();
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.set_config_value(id, &n, &text)
                                    }));
                                }
                            }
                            // ADR-0174: the error text stands in the value's place, on the
                            // error colour (ECA-022).
                            Err(e) => {
                                egui::Frame::new().fill(error_bg).show(ui, |ui| {
                                    ui.colored_label(egui::Color32::BLACK, e);
                                });
                            }
                        }
                        // ECM-012: a failing validity check shows its warning, on the warning
                        // colour (ECA-022).
                        match warning {
                            Some(w) => {
                                egui::Frame::new().fill(warning_bg).show(ui, |ui| {
                                    ui.colored_label(egui::Color32::BLACK, w);
                                });
                            }
                            None => {
                                ui.label("");
                            }
                        }
                        // ECM-016: a project value or formula moves to the library.
                        let own = seized_core::config_param_def::has_project_value(doc, id, &n);
                        ui.horizontal(|ui| {
                            if own && ui.small_button(i.tr("Move to library")).clicked() {
                                let n = n.clone();
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.move_config_formula(id, &n)
                                }));
                            }
                            // The component a class brought: that class may set it instead.
                            if own
                                && brought
                                && ui
                                    .small_button(i.tr("Move to installed component"))
                                    .on_hover_text(
                                        i.tr(
                                            "Every component this class brings from now on has it",
                                        ),
                                    )
                                    .clicked()
                            {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.move_config_formula_installed(id, &n)
                                }));
                            }
                        });
                        ui.end_row();
                    }
                });
        }
    }
    report(state, asks);
}

/// Clear values below a component or root (ECU-063); a project's explicit variant update
/// with its Update variants (ECM-023, ECU-084).
fn variant_buttons(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    id: ObjectId,
    asks: &mut Vec<Ask>,
) {
    use seized_core::config_project as cp;
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Clear values")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| s.clear_config_values(id)));
        }
        let Some(project) = cm::assembly_of(doc, id)
            .filter(|a| cm::kind(a) == Some(AssemblyKind::Project))
            .map(|a| a.id)
        else {
            return;
        };
        let mut on = cp::is_static(doc, id);
        if ui
            .checkbox(&mut on, i.tr("Explicit variant update"))
            .changed()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_config_static(project, on)
            }));
        }
        if on {
            let outdated = cp::outdated(doc, project);
            if ui
                .add_enabled(outdated, egui::Button::new(i.tr("Update variants")))
                .clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.update_config_variants(project)
                }));
            }
            if outdated {
                ui.colored_label(ui.visuals().warn_fg_color, i.tr("Outdated"));
            }
        }
    });
}

/// Update and remove for the extension points in a structure, below a component or of one
/// extension point (ECU-076).
fn extension_buttons(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    id: ObjectId,
    asks: &mut Vec<Ask>,
) {
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Update extension points")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.update_config_extensions(id, None, false).map(drop)
            }));
        }
        if ui.button(i.tr("Update all levels")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.update_config_extensions(id, None, true).map(drop)
            }));
        }
        if ui.button(i.tr("Remove extensions")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.remove_config_extensions(id, None)
            }));
        }
    });
    let points: Vec<String> = doc
        .get(id)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
        .map(|c| {
            cc::placeholders(doc, c)
                .into_iter()
                .filter(|p| p.get(cc::EXTENSION_KEY).and_then(Value::as_bool) == Some(true))
                .map(|p| cm::name(p).to_string())
                .collect()
        })
        .unwrap_or_default();
    for p in points {
        ui.horizontal(|ui| {
            ui.label(&p);
            if ui.small_button(i.tr("Update")).clicked() {
                let p = p.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.update_config_extensions(id, Some(&p), false).map(drop)
                }));
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                let p = p.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.remove_config_extensions(id, Some(&p))
                }));
            }
        });
    }
}

/// A parameter definition's attributes (ECM-012): comment, validity formula and warning,
/// selection values, standardized; saved together.
fn definition_page(
    ui: &mut egui::Ui,
    fields: Fields<'_>,
    o: &seized_core::object::Object,
    draft: &mut Option<(ObjectId, DefinitionDraft)>,
    asks: &mut Vec<Ask>,
) {
    let i = fields.i;
    let saved = DefinitionDraft::of(o);
    if draft.as_ref().is_none_or(|(id, _)| *id != o.id) {
        *draft = Some((o.id, saved.clone()));
    }
    let Some((id, d)) = draft.as_mut() else {
        return;
    };
    let id = *id;
    ui.label(format!("{}: {}", i.tr("Type"), o.text(cc::TYPE_KEY)));
    egui::Grid::new("config_definition").show(ui, |ui| {
        let l = ui.label(i.tr("Comment"));
        ui.text_edit_singleline(&mut d.comment).labelled_by(l.id);
        ui.end_row();
        // The validity check and its warning are formulas.
        let width = ui.spacing().text_edit_width;
        for (label, value) in [("Validity", &mut d.validity), ("Warning", &mut d.warning)] {
            let l = ui.label(i.tr(label));
            fields
                .formula(
                    ui,
                    ("config_definition", label),
                    value,
                    width,
                    true,
                    &Place::default(),
                )
                .labelled_by(l.id);
            ui.end_row();
        }
        let l = ui.label(i.tr("Selection values"));
        selection_table(ui, i, l.id, &mut d.selection);
        ui.end_row();
    });
    ui.checkbox(&mut d.standardized, i.tr("Standardized"));
    if ui
        .add_enabled(*d != saved, egui::Button::new(i.tr("Save")))
        .clicked()
    {
        let d = d.clone();
        asks.push(Box::new(move |s: &mut AppState| {
            s.save_config_parameter(id, &d)
        }));
    }
}

/// The table of selection values (ECM-012), one row per value.
/// The popup menu of a row copies the values, adds and removes.
fn selection_table(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    label: egui::Id,
    rows: &mut Vec<String>,
) {
    let (mut insert, mut remove, mut copy) = (None, None, false);
    ui.vertical(|ui| {
        for (k, row) in rows.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let r = ui
                    .add(egui::TextEdit::singleline(row).id_salt(("selection_value", k)))
                    .labelled_by(label);
                if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                r.context_menu(|ui| {
                    if ui.button(i.tr("Insert row above")).clicked() {
                        insert = Some(k);
                        ui.close();
                    }
                    if ui.button(i.tr("Copy all values")).clicked() {
                        copy = true;
                        ui.close();
                    }
                });
            });
        }
        if ui.button(i.tr("Add value")).clicked() {
            insert = Some(rows.len());
        }
    });
    if copy {
        ui.ctx().copy_text(rows.join("\n"));
    }
    if let Some(k) = remove {
        rows.remove(k);
    }
    if let Some(k) = insert {
        rows.insert(k, String::new());
    }
}

/// A value as the views show it (ECF-006); null as an empty field.
fn shown(doc: &Document, d: &Datum) -> String {
    match d {
        Datum::Null => String::new(),
        other => seized_core::config_formula::render(doc, other),
    }
}

/// A component editor (ECC-027): the General, Parameters and Installed components pages over
/// the draft, Save and Close.
pub fn editor(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    let mut asks: Vec<Ask> = Vec::new();
    let i = state.i18n.clone();
    // ADR-0200: the pages of feature modules switched off are not offered.
    let form_editor = state.feature_on(seized_core::features::FORM_EDITOR);
    let scripting = state.feature_on(seized_core::features::SCRIPTING);
    // ECT-007: a command's editor is its methods.
    if let Some(name) = state
        .config_doc()
        .and_then(|doc| doc.get(id))
        .filter(|o| o.class == seized_core::config_method::COMMAND_CLASS)
        .map(|o| cm::name(o).to_string())
    {
        ui.horizontal(|ui| {
            ui.strong(format!("{} {name}", i.tr("Command")));
            if ui.button(i.tr("Close")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.close_config_editor(id);
                    Ok(())
                }));
            }
        });
        ui.separator();
        crate::config_method_ui::methods_page(state, ui, id);
        report(state, asks);
        return;
    }
    let class = state
        .config_doc()
        .and_then(|doc| doc.get(id))
        .map(|o| o.class.clone());
    match class.as_deref() {
        Some(seized_core::config_action::ACTION_CLASS) => {
            return crate::config_action_ui::editor(state, ui, id);
        }
        Some(c) if cs::is_source(c) => return crate::config_source_ui::editor(state, ui, id),
        Some(cm::ASSEMBLY_CLASS) => return crate::config_assembly_ui::editor(state, ui, id),
        _ => {}
    }
    let dirty = state.config_editor_dirty(id);
    let default_comment = state.model_var("config_model.default_comment").to_string();
    // ECM-046: the preferences may keep macro editing to the external program.
    let edit_externally = state.model_flag("config_model.edit_macros_externally");
    // ECA-045: where a relative image lies.
    let colours = state.code_colours();
    let image_folder = state.config_image_folder().ok().flatten();
    // ECT-013: a class without an image of its own shows its architecture component's.
    let inherited_image: Option<String> = state.config_doc().and_then(|doc| {
        let c = doc.get(id)?;
        cc::image_of(doc, c).map(str::to_string)
    });
    // ECM-011: what can be installed (visible, instantiable classes) with their parameters.
    let offer: Vec<(String, Vec<String>)> = state
        .config_doc()
        .map(|doc| {
            doc.of_class(cc::CLASS_CLASS)
                .filter(|c| cc::instantiable(c) && cm::visible(doc, id, c.id))
                .map(|c| {
                    let n = cm::absolute_name(doc, c.id);
                    let ps = parameter_names(doc, &n);
                    (n, ps)
                })
                .collect()
        })
        .unwrap_or_default();
    let defs: Vec<String> = state
        .config_doc()
        .map(|doc| {
            doc.of_class(seized_core::config_param_def::DEF_CLASS)
                .filter(|d| cm::visible(doc, id, d.id))
                .map(|d| cm::absolute_name(doc, d.id))
                .collect()
        })
        .unwrap_or_default();
    // The model and the draft are separate fields: formula fields read the one, edit the
    // other.
    let Some((doc, d, pages)) = state.config_workbench.as_mut().and_then(|w| {
        let doc = &w.model.as_ref()?.session.doc;
        Some((doc, w.editors.get_mut(&id)?, w.pages.entry(id).or_default()))
    }) else {
        ui.label(i.tr("The editor's component is not open"));
        return;
    };
    let names = [
        Some("General"),
        Some("Parameters"),
        Some("Installed components"),
        form_editor.then_some("Form UI"),
        scripting.then_some("Methods"),
        Some("Interfaces"),
    ];
    ui.horizontal(|ui| {
        pages.bar(ui, &i, &names);
        ui.separator();
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| s.save_config_editor(id)));
        }
        if ui.button(i.tr("Close")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.close_config_editor(id);
                Ok(())
            }));
        }
    });
    ui.separator();
    let mut methods = false;
    let several = pages.several();
    let shown_pages = pages.shown(ui, &i);
    for page in shown_pages {
        if several {
            ui.strong(i.tr(names[page].unwrap_or_default()));
        }
        match page {
            0 => {
                egui::Grid::new(("config_general", id))
                    .num_columns(2)
                    .show(ui, |ui| {
                        for (label, value) in [
                            ("Name", &mut d.name),
                            ("Comment", &mut d.comment),
                            ("Superclass", &mut d.superclass),
                        ] {
                            let l = ui.label(i.tr(label));
                            let invalid = label == "Name"
                                && doc.get(id).and_then(|c| c.parent).is_some_and(|p| {
                                    cc::name_problem(doc, p, cc::CLASS_CLASS, value, Some(id))
                                        .is_some()
                                });
                            let mut edit = egui::TextEdit::singleline(value);
                            // ECM-008: red until the name can be saved.
                            if invalid {
                                edit = edit.text_color(ui.visuals().error_fg_color);
                            }
                            // ECA-037: an empty comment shows the default, which is never stored.
                            if label == "Comment" {
                                edit = edit.hint_text(default_comment.as_str());
                            }
                            ui.add(edit).labelled_by(l.id);
                            ui.end_row();
                        }
                        let l = ui.label(i.tr("Image"));
                        ui.text_edit_singleline(&mut d.image).labelled_by(l.id);
                        ui.end_row();
                        if let Some(folder) = &image_folder
                            && !d.image.trim().is_empty()
                            && Path::new(d.image.trim()).is_relative()
                        {
                            ui.label("");
                            ui.weak(folder.join(d.image.trim()).display().to_string());
                            ui.end_row();
                        }
                        if d.image.is_empty()
                            && let Some(inherited) = &inherited_image
                        {
                            ui.label("");
                            ui.weak(format!("{} {inherited}", i.tr("Inherited:")));
                            ui.end_row();
                        }
                        ui.label("");
                        ui.checkbox(&mut d.is_abstract, i.tr("Abstract"));
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut d.is_interface, i.tr("Interface"))
                            .on_hover_text(i.tr(
                                "It names the parameters a component has to have, and has no \
                                 components of its own",
                            ));
                        ui.end_row();
                        if let Some(l) = d.level.as_mut() {
                            level_rows(ui, &i, doc, id, l);
                        }
                        let l = ui.label(i.tr("Resource"));
                        ui.text_edit_singleline(&mut d.resource).labelled_by(l.id);
                        ui.end_row();
                        if !d.resource.trim().is_empty() {
                            let own =
                                crate::config_resource_ui::is_macro(Path::new(d.resource.trim()));
                            ui.label("");
                            // Greyed out, not hidden, when macros are edited only externally.
                            if ui
                                .add_enabled(
                                    !(own && edit_externally),
                                    egui::Button::new(i.tr(if own {
                                        "Edit macro"
                                    } else {
                                        "Edit resource"
                                    })),
                                )
                                .clicked()
                            {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.edit_resource(id).map(drop)
                                }));
                            }
                            ui.end_row();
                        }
                        // ECM-035: a text component's output type.
                        let text_class = doc.get(id).is_some_and(|c| {
                            seized_core::config_text_discipline::is_text_class(doc, c)
                        });
                        if text_class {
                            use seized_core::config_text_discipline::Output;
                            let shown = |k: &str| match Output::of(k) {
                                Some(Output::Folder) => i.tr("Folder"),
                                Some(Output::File) => i.tr("File"),
                                Some(Output::Template) => i.tr("Template file"),
                                Some(Output::Fragment) => i.tr("Fragment"),
                                None => i.tr("Inherited"),
                            };
                            let l = ui.label(i.tr("Output"));
                            egui::ComboBox::from_id_salt(("config_output", id))
                                .selected_text(shown(&d.output))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut d.output, String::new(), shown(""));
                                    for o in Output::ALL {
                                        ui.selectable_value(
                                            &mut d.output,
                                            o.key().to_string(),
                                            shown(o.key()),
                                        );
                                    }
                                })
                                .response
                                .labelled_by(l.id);
                            ui.end_row();
                        }
                    });
            }
            1 => {
                let fields = Fields {
                    i: &i,
                    doc,
                    colours,
                };
                egui::Grid::new(("config_params", id))
                    .striped(true)
                    .show(ui, |ui| {
                        // ECC-015: a function block declares its parameters by their kind.
                        let block = doc.get(id).is_some_and(|c| {
                            cc::is_a(doc, c, seized_core::config_plc::FUNCTION_BLOCK)
                        });
                        let heads: Vec<egui::Id> =
                            ["Name", "Type", "Comment", "Formula", "Variable kind"]
                                [..4 + usize::from(block)]
                                .iter()
                                .map(|h| ui.strong(i.tr(h)).id)
                                .collect();
                        ui.end_row();
                        let width = ui.spacing().text_edit_width;
                        let mut remove = None;
                        for (k, p) in d.parameters.iter_mut().enumerate() {
                            // Fixed widths: in a grid, fields shrink to the first frame's.
                            ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(140.0))
                                .labelled_by(heads[0]);
                            // A parameter keeps the type it was made with.
                            if p.id.is_some() {
                                ui.label(p.ty.as_str());
                            } else {
                                let salt = ("config_param_type", id, k);
                                type_picker(ui, &i, doc, salt, id, &mut p.ty).labelled_by(heads[1]);
                            }
                            ui.add(egui::TextEdit::singleline(&mut p.comment).desired_width(200.0))
                                .labelled_by(heads[2]);
                            let salt = ("config_formula", id, k);
                            fields
                                .formula(ui, salt, &mut p.formula, width, true, &Place::of(id))
                                .labelled_by(heads[3]);
                            if block {
                                egui::ComboBox::from_id_salt(("config_param_kind", id, k))
                                    .selected_text(p.kind.map_or("", |x| x.name()))
                                    .show_ui(ui, |ui| {
                                        for x in seized_core::config_plc::Kind::ALL {
                                            ui.selectable_value(&mut p.kind, Some(x), x.name());
                                        }
                                    })
                                    .response
                                    .labelled_by(heads[4]);
                            }
                            if ui
                                .small_button(i.tr("Remove"))
                                .on_hover_text(i.tr("With the values components have for it"))
                                .clicked()
                            {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                        if let Some(k) = remove {
                            d.removed.extend(d.parameters.remove(k).id);
                        }
                    });
                if ui.button(i.tr("Add parameter")).clicked() {
                    // Of the type of the one before: parameters often come in groups.
                    let ty = d.parameters.last().map_or("String", |p| p.ty.as_str());
                    let name = format!("P{}", d.parameters.len() + 1);
                    let new = ParameterDraft::new(&name, ty, "");
                    d.parameters.push(new);
                }
                // ECM-012: a parameter defined once in a library, attached by reference.
                let al = ui.label(i.tr("Attach parameter"));
                egui::ComboBox::from_id_salt(("config_attach", id))
                    .selected_text("…")
                    .show_ui(ui, |ui| {
                        for n in &defs {
                            if ui.selectable_label(false, n).clicked() {
                                let n = n.clone();
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.attach_config_parameter(id, &n)
                                }));
                            }
                        }
                    })
                    .response
                    .labelled_by(al.id);
            }
            3 => {
                // ECC-029: the XML editor, with colouring, content assist and the design view.
                if ui.button(i.tr("Open in the XML editor")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.open_form_source(id, None)
                    }));
                }
                let l = ui.label(i.tr("Form UI document (XML)"));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(
                        crate::widgets::multiline(&mut d.form_ui)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(20),
                    )
                    .labelled_by(l.id);
                });
            }
            4 => methods = true,
            5 => interfaces_page(ui, &i, doc, id, d),
            _ => {
                let fields = Fields {
                    i: &i,
                    doc,
                    colours,
                };
                installed_page(ui, fields, id, d, &offer, &mut asks);
                ui.separator();
                placeholders_page(ui, fields, id, d);
            }
        }
    }
    // ECT-002: the methods are objects of their own, edited apart from the class's draft.
    if methods {
        crate::config_method_ui::methods_page(state, ui, id);
    }
    report(state, asks);
}

/// The Installed components page (ECM-011, ECT-014, ECT-017): every installed component with
/// its name, class, disabler and the values set on it; inherited ones read-only; Move up,
/// Move down, Remove and Duplicate; classes added from the list or dropped from the library catalog, a repeated
/// one numbered.
fn installed_page(
    ui: &mut egui::Ui,
    fields: Fields<'_>,
    class: ObjectId,
    d: &mut ClassDraft,
    offer: &[(String, Vec<String>)],
    asks: &mut Vec<Ask>,
) {
    let Fields { i, doc, .. } = fields;
    let add = |d: &mut ClassDraft, of: &str| {
        let base = of.rsplit('.').next().unwrap_or(of);
        let name = d.free_name(base);
        let values = offer
            .iter()
            .find(|(n, _)| n == of)
            .map(|(_, ps)| ps.iter().map(|p| (p.clone(), String::new())).collect())
            .unwrap_or_default();
        d.installed.push(InstalledDraft {
            id: None,
            name,
            of: of.to_string(),
            disabler: String::new(),
            values,
            inherited: false,
            base: Vec::new(),
        });
    };
    let (_, dropped) = ui.dnd_drop_zone::<DraggedClass, ()>(egui::Frame::default(), |ui| {
        let mut remove = None;
        let mut duplicate = None;
        let mut swap = None;
        let mut anew = None;
        let names: Vec<String> = d.installed.iter().map(|x| x.name.clone()).collect();
        let own: Vec<usize> = (0..d.installed.len())
            .filter(|k| !d.installed[*k].inherited)
            .collect();
        for (k, inst) in d.installed.iter_mut().enumerate() {
            let at = inside(doc, class, &inst.of);
            ui.horizontal(|ui| {
                let nl = ui.label(i.tr("Name"));
                let twice = names
                    .iter()
                    .enumerate()
                    .any(|(o, n)| o != k && *n == inst.name.trim());
                let problem = cm::check_name(inst.name.trim()).err().or_else(|| {
                    twice.then(|| i.tr("The class has a component of this name already").into())
                });
                ui.add_enabled_ui(!inst.inherited, |ui| {
                    name_field(ui, &mut inst.name, problem)
                })
                .inner
                .labelled_by(nl.id);
                if inst.inherited {
                    ui.weak(&inst.of);
                } else {
                    // ECM-008: another class in its place; what both have stays set.
                    let r = egui::ComboBox::from_id_salt(("config_installed_of", k))
                        .selected_text(&inst.of)
                        .show_ui(ui, |ui| {
                            for (n, ps) in offer {
                                if ui.selectable_label(inst.of == *n, n).clicked() {
                                    inst.of.clone_from(n);
                                    let was = std::mem::take(&mut inst.values);
                                    inst.values = ps
                                        .iter()
                                        .map(|p| {
                                            let t = was
                                                .iter()
                                                .find(|(x, _)| x == p)
                                                .map(|(_, t)| t.clone());
                                            (p.clone(), t.unwrap_or_default())
                                        })
                                        .collect();
                                }
                            }
                        })
                        .response
                        .on_hover_text(i.tr("Replace it with a component of another class"));
                    r.labelled_by(nl.id);
                }
                let dl = ui.label(i.tr("Disabled"));
                let on = !inst.inherited;
                let salt = ("config_disabler", k);
                fields
                    .formula(ui, salt, &mut inst.disabler, 120.0, on, &at)
                    .labelled_by(dl.id);
                if inst.inherited {
                    ui.weak(i.tr("Inherited"));
                    if ui
                        .small_button(i.tr("Set values here"))
                        .on_hover_text(i.tr("Values for this class and those derived from it; the others stay the superclass's"))
                        .clicked()
                    {
                        anew = Some(k);
                    }
                } else {
                    // Past inherited ones: those stand where their own class puts them.
                    let at = own.iter().position(|o| *o == k).unwrap_or_default();
                    let up = at.checked_sub(1).map(|a| own[a]);
                    let down = own.get(at + 1).copied();
                    for (label, to) in [("Move up", up), ("Move down", down)] {
                        if ui
                            .add_enabled(to.is_some(), egui::Button::new(i.tr(label)).small())
                            .clicked()
                        {
                            swap = to.map(|to| (k, to));
                        }
                    }
                    if ui.small_button(i.tr("Duplicate")).clicked() {
                        duplicate = Some(k);
                    }
                    if ui.small_button(i.tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                    // ECT-027: the class as a capsule of a saved installed component.
                    if let Some(installed) = inst.id
                        && ui.small_button(i.tr("Add interface parameters")).clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.add_capsule_interface(class, installed)
                        }));
                    }
                }
            });
            if !inst.values.is_empty() {
                egui::CollapsingHeader::new(format!("{} – {}", inst.name, i.tr("Values")))
                    .id_salt(("config_installed_values", k))
                    .show(ui, |ui| {
                        for (p, t) in &mut inst.values {
                            let base = inst.base.iter().find(|(n, _)| n == p);
                            ui.horizontal(|ui| {
                                let pl = ui.label(p.as_str());
                                let w = ui.spacing().text_edit_width;
                                let salt = ("config_installed_value", k, p.as_str());
                                fields
                                    .formula(ui, salt, t, w, !inst.inherited, &at)
                                    .labelled_by(pl.id);
                                // ECM-016: the formula to this class, an interface formula
                                // staying here.
                                if let Some(installed) = inst.id.filter(|_| !t.is_empty())
                                    && !inst.inherited
                                    && ui
                                        .small_button(i.tr("Move to this component"))
                                        .on_hover_text(i.tr(
                                            "It becomes a parameter of this component, which \
                                             the installed one then reads",
                                        ))
                                        .clicked()
                                {
                                    let p = p.clone();
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.move_config_formula_up(class, installed, &p)
                                    }));
                                }
                                // ECM-008: what holds where nothing is set here.
                                if let Some((_, b)) = base.filter(|_| t.is_empty()) {
                                    ui.weak(format!("{} {b}", i.tr("Inherited:")));
                                }
                            });
                        }
                    });
            }
        }
        if let Some(k) = anew {
            let x = &mut d.installed[k];
            x.id = None;
            x.inherited = false;
            // What the superclass's one sets shows as inherited from now on.
            for (p, t) in &mut x.values {
                if !t.is_empty() && !x.base.iter().any(|(n, _)| n == p) {
                    x.base.push((p.clone(), std::mem::take(t)));
                }
                t.clear();
            }
        }
        if let Some((a, b)) = swap {
            d.installed.swap(a, b);
        }
        if let Some(k) = duplicate {
            let mut copy = d.installed[k].clone();
            copy.id = None;
            copy.name = d.free_name(&copy.name);
            d.installed.insert(k + 1, copy);
        }
        if let Some(k) = remove {
            let gone = d.installed.remove(k);
            if let Some(x) = gone.id {
                d.removed.push(x);
            }
        }
    });
    if let Some(p) = dropped {
        add(d, &p.0);
    }
    let al = ui.label(i.tr("Add installed component"));
    egui::ComboBox::from_id_salt("config_add_installed")
        .selected_text("…")
        .show_ui(ui, |ui| {
            for (n, _) in offer {
                if ui.selectable_label(false, n).clicked() {
                    add(d, n);
                }
            }
        })
        .response
        .labelled_by(al.id);
}

/// The rules of a level component (ECC-008): whether it may stand on the configuration root
/// and which levels may go into it.
fn level_rows(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    id: ObjectId,
    level: &mut LevelDraft,
) {
    ui.label("");
    ui.checkbox(&mut level.top, i.tr("Top level"))
        .on_hover_text(i.tr("Its components may stand on the configuration root"));
    ui.end_row();
    // The levels of the model; one named in the rules stays when its class is gone.
    let mut names: Vec<String> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|c| cc::level_of(doc, c).is_some_and(|l| l.id == c.id) && !cc::is_interface(c))
        .filter(|c| cm::visible(doc, id, c.id) || cm::visible(doc, c.id, id))
        .map(|c| cm::name(c).to_string())
        .chain(level.below.iter().cloned())
        .collect();
    names.sort();
    names.dedup();
    let l = ui.label(i.tr("Permitted sublevels"));
    let shown = if level.below.is_empty() {
        i.tr("None").to_string()
    } else {
        level.below.join(", ")
    };
    egui::ComboBox::from_id_salt(("config_levels", id))
        .selected_text(shown)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            for n in names {
                let mut on = level.below.contains(&n);
                if ui.checkbox(&mut on, &n).changed() {
                    level.below.retain(|x| *x != n);
                    if on {
                        level.below.push(n);
                        level.below.sort();
                    }
                }
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
}

/// The Interfaces page (ECM-024): the interfaces the class implements, or as an interface
/// extends, with where each is declared; its own before the inherited ones.
fn interfaces_page(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    id: ObjectId,
    d: &mut ClassDraft,
) {
    let inherited: Vec<(String, ObjectId)> = doc
        .get(id)
        .map(|c| cc::declared_interfaces(doc, c))
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, from)| *from != id && !d.interfaces.contains(n))
        .collect();
    let mut remove = None;
    egui::Grid::new(("config_interfaces", id))
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Interface"));
            ui.strong(i.tr("Declared in"));
            ui.end_row();
            for (k, n) in d.interfaces.iter().enumerate() {
                ui.label(n);
                ui.label(cm::absolute_name(doc, id));
                if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
            for (n, from) in &inherited {
                ui.weak(n);
                ui.weak(cm::absolute_name(doc, *from));
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        d.interfaces.remove(k);
    }
    let own = cm::absolute_name(doc, id);
    let mut offered: Vec<String> = doc
        .of_class(cc::CLASS_CLASS)
        .filter(|c| cc::is_interface(c) && cm::visible(doc, id, c.id) && !cc::is_a(doc, c, &own))
        .map(|c| cm::absolute_name(doc, c.id))
        .filter(|n| !d.interfaces.contains(n))
        .collect();
    offered.sort();
    let l = ui.label(i.tr("Add interface"));
    egui::ComboBox::from_id_salt(("config_add_interface", id))
        .selected_text("…")
        .show_ui(ui, |ui| {
            for n in offered {
                if ui.selectable_label(false, &n).clicked() {
                    d.interfaces.push(n);
                }
            }
        })
        .response
        .labelled_by(l.id);
}

/// Where a formula of a component of class `of` standing in class `owner` is evaluated
/// (ECC-035).
fn inside(doc: &Document, owner: ObjectId, of: &str) -> Place {
    Place {
        classes: cc::class_named(doc, of).map(|c| c.id).into_iter().collect(),
        owner: Some(owner),
        ..Place::default()
    }
}

/// The placeholders of a component (ECC-007, ECM-024): name, type (a class or interface),
/// multiplicity, the extension-point flag and the selection formula; inherited ones
/// read-only.
fn placeholders_page(ui: &mut egui::Ui, fields: Fields<'_>, class: ObjectId, d: &mut ClassDraft) {
    let Fields { i, doc, .. } = fields;
    ui.strong(i.tr("Placeholders"));
    let mut remove = None;
    for (k, p) in d.placeholders.iter_mut().enumerate() {
        ui.push_id(("config_placeholder", k), |ui| {
            ui.horizontal_wrapped(|ui| {
                let on = !p.inherited;
                for (label, value, width) in [
                    ("Name", &mut p.name, 100.0),
                    ("Type", &mut p.ty, 140.0),
                    ("Number", &mut p.multiplicity, 50.0),
                ] {
                    let l = ui.label(i.tr(label));
                    ui.add_enabled(on, egui::TextEdit::singleline(value).desired_width(width))
                        .labelled_by(l.id);
                }
                let l = ui.label(i.tr("Selection formula"));
                let salt = ("config_selection", k);
                let at = inside(doc, class, &p.ty);
                fields
                    .formula(ui, salt, &mut p.selection, 160.0, on, &at)
                    .labelled_by(l.id);
                ui.add_enabled(
                    on,
                    egui::Checkbox::new(&mut p.extension, i.tr("Extension point")),
                );
                if p.inherited {
                    ui.weak(i.tr("Inherited"));
                } else if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
            });
        });
    }
    if let Some(k) = remove {
        d.removed.extend(d.placeholders.remove(k).id);
    }
    if ui.button(i.tr("Add placeholder")).clicked() {
        let n = (1..)
            .map(|k| format!("Placeholder{k}"))
            .find(|n| !d.placeholders.iter().any(|p| p.name == *n))
            .expect("a free name");
        d.placeholders.push(PlaceholderDraft {
            id: None,
            name: n,
            ty: cc::MECHATRONIC.to_string(),
            multiplicity: "0..1".into(),
            extension: false,
            selection: String::new(),
            inherited: false,
        });
    }
}

/// The editor tab's title: the component's name, `*` while it has unsaved edits.
pub fn editor_title(state: &AppState, id: ObjectId) -> Option<String> {
    let w = state.config_workbench.as_ref()?;
    if let Some(c) = state
        .config_doc()?
        .get(id)
        .filter(|o| o.class == seized_core::config_method::COMMAND_CLASS)
    {
        let unsaved = w.methods.get(&id).is_some_and(|p| !p.drafts.is_empty());
        return Some(format!(
            "{}{}",
            cm::name(c),
            if unsaved { " *" } else { "" }
        ));
    }
    let name = w
        .editors
        .get(&id)
        .map(|d| &d.name)
        .or_else(|| w.actions.get(&id).map(|d| &d.name))
        .or_else(|| w.source_editors.drafts.get(&id).map(|d| &d.name))
        .or_else(|| w.assemblies.get(&id).map(|d| &d.name))?;
    Some(format!(
        "{name}{}",
        if state.config_editor_dirty(id) {
            " *"
        } else {
            ""
        }
    ))
}

/// Drafts of editors whose tab was closed are dropped (ECC-027).
pub fn prune_editors(state: &mut AppState) {
    let open = dock::config_editor_tabs(&state.dock);
    if let Some(w) = state.config_workbench.as_mut() {
        w.editors.retain(|id, _| open.contains(id));
        w.actions.retain(|id, _| open.contains(id));
        w.source_editors.drafts.retain(|id, _| open.contains(id));
        w.assemblies.retain(|id, _| open.contains(id));
        for (id, p) in &mut w.pages {
            if !open.contains(id) {
                p.close();
            }
        }
    }
}

/// Registers the command opening the workbench.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "configurator.workbench",
            "Configurator",
            "Open the configurator workbench with its model",
        ),
        |s: &mut AppState, _| {
            if s.config_workbench.is_some() {
                let p = s.config_workbench.as_ref().map(|w| w.perspective.clone());
                return s
                    .set_config_perspective(&p.unwrap_or_else(|| ENGINEERING.into()))
                    .map_err(ActionError::Failed);
            }
            s.open_configurator().map_err(ActionError::Failed)
        },
    );
    // ECU-088: the engineering keys, Alt+E then a letter.
    for (id, label, description, keys, what) in [
        (
            "configurator.new_component",
            "New component",
            "Create a mechatronic component in the selected library or unit and open its editor",
            "Alt+E Alt+M",
            NewObject::Component,
        ),
        (
            "configurator.new_parameter",
            "New parameter",
            "Create a parameter in the selected library or unit",
            "Alt+E Alt+P",
            NewObject::Parameter,
        ),
        (
            "configurator.new_unit",
            "New unit",
            "Create a unit in the selected library or unit",
            "Alt+E Alt+U",
            NewObject::Unit,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .shortcut(Some(keys))
                .ui_only(),
            move |s: &mut AppState, _| s.new_config_object(what).map_err(ActionError::Failed),
        );
        r.enabled_when(id, |s| s.config_place().is_some());
    }
    // ECU-088: the view keys, Alt+Shift+Q then a letter.
    for (id, label, description, keys, tab) in [
        (
            "configurator.show_libraries",
            "Library catalog",
            "Show the configurator's library catalog",
            "Alt+Shift+Q B",
            Tab::ConfigLibraries,
        ),
        (
            "configurator.show_projects",
            "Project catalog",
            "Show the configurator's project catalog",
            "Alt+Shift+Q P",
            Tab::ConfigProjects,
        ),
        (
            "configurator.show_properties",
            "Configurator properties",
            "Show the values and variables of what is selected in the configurator",
            "Alt+Shift+Q V",
            Tab::ConfigProperties,
        ),
        (
            "configurator.show_log",
            "Message log",
            "Show the configurator's messages and errors",
            "Alt+Shift+Q L",
            Tab::ConfigLog,
        ),
        (
            "configurator.show_search",
            "Configurator search",
            "Show the configurator's search",
            "Alt+Shift+Q S",
            Tab::ConfigSearch,
        ),
        (
            "configurator.show_analysis",
            "Analysis",
            "Show the configurator's analysis",
            "Alt+Shift+Q A",
            Tab::ConfigAnalysis,
        ),
        (
            "configurator.show_team_work",
            "Team work",
            "Show the configurator's import, export and comparison",
            "Alt+Shift+Q T",
            Tab::ConfigExchange,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .shortcut(Some(keys))
                .ui_only(),
            move |s: &mut AppState, _| {
                crate::dock::show_panel(&mut s.dock, &mut s.flyouts, tab);
                Ok(())
            },
        );
        r.enabled_when(id, |s| s.config_workbench.is_some());
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    fn libs(s: &AppState) -> Vec<String> {
        cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Library)
            .iter()
            .map(|o| cm::name(o).to_string())
            .collect()
    }

    #[test]
    fn the_workbench_switches_models_keeps_history_and_reopens_its_perspective() {
        // ECM-002, ECC-025, ECA-058, ECM-003.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        // ECA-058: `empty` starts with only the system libraries.
        s.settings
            .set(CONNECTION_SETTING, Value::Text("empty".into()))
            .unwrap();
        s.open_configurator().unwrap();
        assert!(
            s.config_workbench
                .as_ref()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .path
                .is_none()
        );
        assert!(libs(&s).is_empty());
        assert!(dock::contains(&s.dock, Tab::ConfigLibraries));
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        let (a, b) = (tmp.path().join("a.sscm"), tmp.path().join("b.sscm"));
        s.switch_model(&a, false).unwrap();
        s.new_config_assembly(AssemblyKind::Library, "OnlyInA", &["Schematic".into()])
            .unwrap();
        // Unsaved changes hold the switch back.
        assert!(s.switch_model(&b, false).is_err());
        s.save_model().unwrap();
        s.switch_model(&b, false).unwrap();
        // ECM-002 AC: B's content, and the history holds both.
        assert!(libs(&s).is_empty());
        let h = s.settings.text(HISTORY_SETTING);
        assert!(h.contains("a.sscm") && h.contains("b.sscm"), "{h}");
        s.switch_model(&a, false).unwrap();
        assert_eq!(libs(&s), ["OnlyInA"]);
        // ECM-003 AC through the workbench.
        let p = s
            .new_config_assembly(AssemblyKind::Project, "Plant", &["OnlyInA".into()])
            .unwrap();
        let u = s.new_config_unit(p, "Hall2", "").unwrap();
        assert!(cm::mechatronic_root_of(s.config_doc().unwrap(), u).is_some());
        s.save_model().unwrap();
        // ECC-025 AC: closed in the Project perspective, the next start reopens it, with the
        // model chosen before.
        s.set_config_perspective(PROJECT).unwrap();
        assert!(dock::contains(&s.dock, Tab::ConfigLibraries));
        s.config_workbench = None;
        s.open_configurator().unwrap();
        let w = s.config_workbench.as_ref().unwrap();
        assert_eq!(w.perspective, PROJECT);
        assert_eq!(w.model.as_ref().unwrap().path.as_deref(), Some(a.as_path()));
        assert!(dock::contains(&s.dock, Tab::ConfigProjects));
        // ECC-030 AC: a custom perspective saved, then restored at the next start.
        crate::dock::toggle(&mut s.dock, Tab::ConfigProperties);
        s.save_config_perspective("Mine").unwrap();
        // Rearranged after saving: the restart brings the saved arrangement back.
        crate::dock::toggle(&mut s.dock, Tab::ConfigProperties);
        assert!(dock::contains(&s.dock, Tab::ConfigProperties));
        s.config_workbench = None;
        s.open_configurator().unwrap();
        assert_eq!(s.config_workbench.as_ref().unwrap().perspective, "Mine");
        assert!(!dock::contains(&s.dock, Tab::ConfigProperties));
        // A read-only connection.
        s.settings
            .set(
                CONNECTION_SETTING,
                Value::Text(format!("{};mode=read-only", b.display())),
            )
            .unwrap();
        s.config_workbench = None;
        s.open_configurator().unwrap();
        assert!(s.save_model().is_err());
    }

    /// A model with library L: Machine (top level, holds FunctionGroup), FunctionGroup and
    /// Feeder (a Machine with parameter Speed).
    pub(crate) fn feeder_model(s: &mut AppState, dir: &Path) {
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let machine = s.new_config_class(l, "Machine", cc::MECHATRONIC).unwrap();
        let group = s
            .new_config_class(l, "FunctionGroup", cc::MECHATRONIC)
            .unwrap();
        s.config_commit(
            "levels",
            cc::set_levels(machine, &["FunctionGroup".into()], true),
        )
        .unwrap();
        s.config_commit("levels", cc::set_levels(group, &[], false))
            .unwrap();
        let feeder = s.new_config_class(l, "Feeder", "L.Machine").unwrap();
        s.open_config_editor(feeder).unwrap();
        s.config_draft(feeder)
            .unwrap()
            .parameters
            .push(ParameterDraft::new("Speed", "Integer", "10"));
        s.save_config_editor(feeder).unwrap();
        s.close_config_editor(feeder);
    }

    #[test]
    fn the_installed_components_page_edits_installs() {
        // ECM-011, ECT-014, ECT-017 through the component editor.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let l = cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Library)[0].id;
        let pump = s.new_config_class(l, "Pump", "L.FunctionGroup").unwrap();
        s.open_config_editor(pump).unwrap();
        s.config_draft(pump)
            .unwrap()
            .parameters
            .push(ParameterDraft::new("Power", "Integer", "1"));
        s.save_config_editor(pump).unwrap();
        s.close_config_editor(pump);
        let feeder = cc::class_named(s.config_doc().unwrap(), "L.Feeder")
            .unwrap()
            .id;
        s.open_config_editor(feeder).unwrap();
        {
            let d = s.config_draft(feeder).unwrap();
            for _ in 0..2 {
                let name = d.free_name("Pump");
                d.installed.push(InstalledDraft {
                    id: None,
                    name,
                    of: "L.Pump".into(),
                    disabler: String::new(),
                    values: Vec::new(),
                    inherited: false,
                    base: Vec::new(),
                });
            }
            d.installed[1].disabler = "=true".into();
            assert_eq!(
                d.installed[1].name, "Pump_1",
                "a repeated install is numbered"
            );
        }
        s.save_config_editor(feeder).unwrap();
        let doc = s.config_doc().unwrap();
        let c = doc.get(feeder).unwrap();
        let names: Vec<&str> = cc::installed(doc, c).into_iter().map(cm::name).collect();
        assert_eq!(names, ["Pump", "Pump_1"]);
        // ECT-014: moved up, it stands and is instantiated first.
        use egui_kittest::kittest::Queryable as _;
        s.workbench()
            .unwrap()
            .pages
            .entry(feeder)
            .or_default()
            .current = 2;
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 500.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| editor(s, ui, feeder),
                s,
            );
        h.get_all_by_label("Move up").last().unwrap().click();
        h.run();
        let mut s = h.into_state();
        s.save_config_editor(feeder).unwrap();
        assert!(!s.config_editor_dirty(feeder));
        let doc = s.config_doc().unwrap();
        let c = doc.get(feeder).unwrap();
        let names: Vec<&str> = cc::installed(doc, c).into_iter().map(cm::name).collect();
        assert_eq!(names, ["Pump_1", "Pump"]);
        s.config_draft(feeder).unwrap().installed.swap(0, 1);
        s.save_config_editor(feeder).unwrap();
        let doc = s.config_doc().unwrap();
        let c = doc.get(feeder).unwrap();
        let names: Vec<&str> = cc::installed(doc, c).into_iter().map(cm::name).collect();
        assert_eq!(names, ["Pump", "Pump_1"]);
        // The saved draft shows them with ids; one removed, the other's name changed.
        {
            let d = s.config_draft(feeder).unwrap();
            assert_eq!(d.installed[1].disabler, "=true");
            let gone = d.installed.remove(1);
            d.removed.push(gone.id.unwrap());
            d.installed[0].name = "MainPump".into();
        }
        s.save_config_editor(feeder).unwrap();
        let doc = s.config_doc().unwrap();
        let c = doc.get(feeder).unwrap();
        let names: Vec<&str> = cc::installed(doc, c).into_iter().map(cm::name).collect();
        assert_eq!(names, ["MainPump"]);
        assert!(!s.config_editor_dirty(feeder));
        // The page renders with every field labelled.
        s.workbench()
            .unwrap()
            .pages
            .entry(feeder)
            .or_default()
            .current = 2;
        let mut h = egui_kittest::Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 500.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| editor(s, ui, feeder),
                s,
            );
        h.run();
    }

    #[test]
    fn parameter_definitions_validity_and_moving_formulas() {
        // ECM-012 AC (yellow and logged), ECM-016 AC (moved to the library) in the workbench.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let l = cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Library)[0].id;
        let def = s.new_config_parameter(l, "Torque", "Integer").unwrap();
        s.save_config_parameter(
            def,
            &DefinitionDraft {
                comment: "Rated torque".into(),
                validity: "value > 50 and value < 100".into(),
                warning: "between 50 and 100".into(),
                selection: Vec::new(),
                standardized: true,
            },
        )
        .unwrap();
        let feeder = cc::class_named(s.config_doc().unwrap(), "L.Feeder")
            .unwrap()
            .id;
        s.open_config_editor(feeder).unwrap();
        s.attach_config_parameter(feeder, "L.Torque").unwrap();
        assert!(
            !s.config_editor_dirty(feeder),
            "the open editor shows it as saved"
        );
        s.close_config_editor(feeder);
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let f1 = s.drop_config_class(root, "L.Feeder").unwrap();
        s.set_config_value(f1, "Torque", "120").unwrap();
        // ECM-022: the warning is logged below the action that set the value.
        let messages = |s: &AppState| -> Vec<String> {
            s.config_workbench
                .as_ref()
                .unwrap()
                .log
                .actions
                .iter()
                .flat_map(|a| a.children.iter().map(|c| c.text.clone()))
                .collect()
        };
        assert_eq!(messages(&s), ["Torque: between 50 and 100"]);
        let last = s
            .config_workbench
            .as_ref()
            .unwrap()
            .log
            .actions
            .last()
            .unwrap();
        assert_eq!(last.text, "Value");
        assert_eq!(last.children[0].object, Some(f1));
        s.set_config_value(f1, "Torque", "=40 + 30").unwrap();
        assert_eq!(
            cc::value(s.config_doc().unwrap(), f1, "Torque"),
            Ok(Datum::Int(70))
        );
        assert_eq!(messages(&s).len(), 1, "70 is valid");
        s.move_config_formula(f1, "Torque").unwrap();
        let doc = s.config_doc().unwrap();
        assert!(cc::stored_value(doc, f1, "Torque").is_none());
        assert!(seized_core::config_param_def::project_formula(doc, f1, "Torque").is_none());
        assert_eq!(cc::value(doc, f1, "Torque"), Ok(Datum::Int(70)));
        // The properties view renders the instance and the definition (labels, glyphs).
        s.set_config_value(f1, "Torque", "120").unwrap();
        s.config_workbench.as_mut().unwrap().selected = Some(f1);
        let mut h = egui_kittest::Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| properties(s, ui),
                s,
            );
        h.run();
        h.state_mut().config_workbench.as_mut().unwrap().selected = Some(def);
        h.run();
        h.run();
    }

    #[test]
    fn the_startup_option_shows_the_pause_calculation_button() {
        // ECA-061 AC: the option shows the button; it pauses and resumes recalculation.
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let f1 = s.drop_config_class(root, "L.Feeder").unwrap();
        s.config_workbench.as_mut().unwrap().selected = Some(f1);
        let mut h = egui_kittest::Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 600.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| properties(s, ui),
                s,
            );
        h.run();
        assert!(
            h.query_by_label("Pause calculation").is_none(),
            "off by default"
        );
        h.state_mut().startup.pause_calculation = true;
        h.run();
        h.get_by_label("Pause calculation").click();
        h.run();
        h.run();
        assert!(h.state().config_cache().is_some(), "paused");
        h.get_by_label("Resume calculation").click();
        h.run();
        h.run();
        assert!(h.state().config_cache().is_none(), "resumed");
    }

    #[test]
    fn preferences_of_the_explorer_and_the_editors() {
        // ECA-020, 022, 023, 028, 029.
        use seized_core::config_prefs as cp;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let mut ids = Vec::new();
        for name in ["P", "Q"] {
            let p = s
                .new_config_assembly(AssemblyKind::Project, name, &["L".into()])
                .unwrap();
            let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
            ids.push(s.drop_config_class(root, "L.Feeder").unwrap());
        }
        let class = |s: &AppState, n: &str| cc::class_named(s.config_doc().unwrap(), n).unwrap().id;
        let (feeder, group) = (class(&s, "L.Feeder"), class(&s, "L.FunctionGroup"));
        // At most one editor: opening the second closes the first.
        s.settings
            .set(cp::MAX_EDITORS_SETTING, seized_core::value::Value::Int(1))
            .unwrap();
        s.open_config_editor(feeder).unwrap();
        s.open_config_editor(group).unwrap();
        assert_eq!(dock::config_editor_tabs(&s.dock), [group]);
        // Another project selected: the editors stay, unless asked for otherwise.
        s.select_config(ids[0]).unwrap();
        s.select_config(ids[1]).unwrap();
        assert_eq!(dock::config_editor_tabs(&s.dock), [group]);
        s.settings
            .set(
                cp::CLOSE_EDITORS_SETTING,
                seized_core::value::Value::Bool(true),
            )
            .unwrap();
        s.select_config(ids[0]).unwrap();
        assert_eq!(dock::config_editor_tabs(&s.dock), []);
        // Going to what the filter hides says so.
        s.status.clear();
        s.config_workbench.as_mut().unwrap().filter = seized_core::config_finder::Filter {
            on: true,
            types: vec!["L.Feeder".into()],
            ..Default::default()
        };
        s.select_config(ids[1]).unwrap();
        assert!(s.status.contains("The view filter hides"), "{}", s.status);
        s.settings
            .set(
                cp::FILTER_CONFLICT_SETTING,
                seized_core::value::Value::Bool(false),
            )
            .unwrap();
        s.status.clear();
        s.select_config(ids[1]).unwrap();
        assert!(s.status.is_empty(), "{}", s.status);
    }

    #[test]
    fn extension_points_are_defined_in_the_editor_and_updated() {
        // ECM-024, ECU-076, ECA-049 through the workbench.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let l = cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Library)[0].id;
        let sensor = s.new_config_class(l, "Sensor", "L.FunctionGroup").unwrap();
        s.new_config_class(l, "Optical", "L.Sensor").unwrap();
        s.new_config_class(l, "Inductive", "L.Sensor").unwrap();
        s.config_commit("abstract", vec![cc::set_abstract(sensor, true)])
            .unwrap();
        let feeder = cc::class_named(s.config_doc().unwrap(), "L.Feeder")
            .unwrap()
            .id;
        s.open_config_editor(feeder).unwrap();
        s.config_draft(feeder)
            .unwrap()
            .placeholders
            .push(PlaceholderDraft {
                id: None,
                name: "Sensors".into(),
                ty: "L.Sensor".into(),
                multiplicity: "*".into(),
                extension: true,
                selection: "=1".into(),
                inherited: false,
            });
        s.save_config_editor(feeder).unwrap();
        assert!(!s.config_editor_dirty(feeder));
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let f1 = s.drop_config_class(root, "L.Feeder").unwrap();
        // ECM-017: the drop filled the extension point already; an update keeps it.
        assert_eq!(s.config_doc().unwrap().children(f1).count(), 2);
        assert_eq!(s.update_config_extensions(root, None, true), Ok((0, 0)));
        assert_eq!(
            s.update_config_extensions(f1, Some("Sensors"), false),
            Ok((0, 0))
        );
        s.remove_config_extensions(f1, Some("Sensors")).unwrap();
        let doc = s.config_doc().unwrap();
        assert_eq!(doc.children(f1).count(), 0);
        s.set_model_variables(&std::collections::BTreeMap::from([(
            seized_core::config_extension::CLASS_LIMIT_KEY.into(),
            "1".into(),
        )]))
        .unwrap();
        assert_eq!(
            seized_core::config_extension::class_limit(s.config_doc().unwrap()),
            Some(1)
        );
        // The editor's page and the properties view render with every field labelled.
        s.workbench()
            .unwrap()
            .pages
            .entry(feeder)
            .or_default()
            .current = 2;
        s.config_workbench.as_mut().unwrap().selected = Some(f1);
        let mut h = egui_kittest::Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    editor(s, ui, feeder);
                    properties(s, ui);
                    libraries(s, ui);
                },
                s,
            );
        h.run();
    }

    #[test]
    fn commands_insert_clear_update_and_delete() {
        // ECU-077, ECU-065, ECU-063, ECU-084, ECM-017 through commands and the workbench.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let str = |x: &str| Datum::Str(x.into());
        for name in ["A", "B"] {
            s.run_config_command(
                "config.new_project",
                &[str(name), str("L"), str("L.Feeder, L.Feeder")],
            )
            .unwrap();
        }
        let doc = s.config_doc().unwrap();
        let a = cm::assemblies(doc, AssemblyKind::Project)[0].id;
        let root = cm::mechatronic_root_of(doc, a).unwrap();
        let names: Vec<&str> = doc.children(root).map(cm::name).collect();
        assert_eq!(names, ["Feeder", "Feeder_1"]);
        s.run_config_command(
            "config.create_instance",
            &[str("L.Feeder"), str("A"), str("Feeder"), str("true")],
        )
        .unwrap();
        assert!(
            s.config_doc()
                .unwrap()
                .children(root)
                .any(|o| cm::name(o) == "Feeder_2")
        );
        s.run_config_command(
            "config.set_value",
            &[str("A.Feeder"), str("Speed"), str("25")],
        )
        .unwrap();
        s.run_config_command("config.clear_values", &[str("A")])
            .unwrap();
        let f = seized_core::config_action::named(s.config_doc().unwrap(), "A.Feeder")
            .unwrap()
            .id;
        assert_eq!(
            cc::value(s.config_doc().unwrap(), f, "Speed"),
            Ok(Datum::Int(10))
        );
        // The explicit variant update.
        s.set_config_static(a, true).unwrap();
        let c = cc::set_disabler(s.config_doc().unwrap(), f, "=true").unwrap();
        s.config_commit("disabler", vec![c]).unwrap();
        assert!(seized_core::config_project::outdated(
            s.config_doc().unwrap(),
            a
        ));
        s.run_config_command("config.update_variants", &[str("A")])
            .unwrap();
        assert!(!cc::is_enabled(s.config_doc().unwrap(), f).0);
        // Deleting the class removes its components in both projects.
        let class = cc::class_named(s.config_doc().unwrap(), "L.Feeder")
            .unwrap()
            .id;
        s.delete_config_objects(&[class]).unwrap();
        let doc = s.config_doc().unwrap();
        assert_eq!(doc.of_class(cc::INSTANCE_CLASS).count(), 0);
        // The views render: the confirmation, the selector, the project buttons.
        let machine = cc::class_named(doc, "L.Machine").unwrap().id;
        // ECM-017: the marked results of the finder go into an empty project in one step.
        let top = level_name(doc, cc::class_named(doc, "L.Machine").unwrap());
        assert_eq!(top, "Machine");
        s.select_config(root).unwrap();
        s.focused_tab = None;
        s.config_workbench.as_mut().unwrap().finder.query.text = "Machine".into();
        s.run_config_find(None).unwrap();
        let f = &mut s.config_workbench.as_mut().unwrap().finder;
        f.marked.fill(true);
        s.insert_config_found().unwrap();
        assert!(s.config_doc().unwrap().children(root).count() >= 1);
        let w = s.config_workbench.as_mut().unwrap();
        w.confirm_delete = vec![(machine, true)];
        w.selector_base = "L.Machine".into();
        w.selected = Some(root);
        let mut h = egui_kittest::Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(1000.0, 900.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    projects(s, ui);
                    properties(s, ui);
                },
                s,
            );
        h.run();
    }

    #[test]
    fn finder_filter_notes_sync_and_navigation() {
        // ECC-034, ECC-033, ECC-028, ECC-031, ECC-032 in the workbench.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        // The finder: a regex over classes, exported with its five columns.
        {
            let f = &mut s.config_workbench.as_mut().unwrap().finder;
            f.query.text = "^(Feeder|Machine)$".into();
            f.query.regex = true;
            f.kinds = vec![seized_core::config_finder::Kind::Class];
            f.export_path = tmp.path().join("found.csv").display().to_string();
            f.headings = true;
        }
        s.run_config_find(None).unwrap();
        let names: Vec<String> = s
            .config_workbench
            .as_ref()
            .unwrap()
            .finder
            .results
            .iter()
            .map(|r| r.name.clone())
            .collect();
        assert_eq!(names, ["Feeder", "Machine"]);
        s.export_config_found().unwrap();
        let csv = std::fs::read_to_string(tmp.path().join("found.csv")).unwrap();
        assert_eq!(csv.lines().count(), 3);
        // Insert marked into the focused component editor.
        let feeder = cc::class_named(s.config_doc().unwrap(), "L.Feeder")
            .unwrap()
            .id;
        let group = cc::class_named(s.config_doc().unwrap(), "L.FunctionGroup")
            .unwrap()
            .id;
        s.open_config_editor(feeder).unwrap();
        s.focused_tab = Some(Tab::ConfigEditor(feeder));
        {
            let f = &mut s.config_workbench.as_mut().unwrap().finder;
            f.query.text = "FunctionGroup".into();
        }
        s.run_config_find(None).unwrap();
        s.config_workbench.as_mut().unwrap().finder.marked = vec![true];
        s.insert_config_found().unwrap();
        assert_eq!(
            s.config_draft(feeder)
                .unwrap()
                .installed
                .last()
                .map(|i| i.of.clone()),
            Some("L.FunctionGroup".to_string())
        );
        s.close_config_editor(feeder);
        // Notes.
        s.add_config_note(group, "Hint", None).unwrap();
        let note = seized_core::config_finder::notes(s.config_doc().unwrap(), group)[0].id;
        s.config_commit(
            "t",
            vec![seized_core::config_finder::set_note_text(note, "edited")],
        )
        .unwrap();
        assert_eq!(
            s.config_doc()
                .unwrap()
                .get(note)
                .unwrap()
                .text(seized_core::config_finder::NOTE_TEXT_KEY),
            "edited"
        );
        // The filter hides the class's subtree in the view; Link with editor follows tabs.
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let f1 = s.drop_config_class(root, "L.Feeder").unwrap();
        assert_eq!(
            seized_core::config_finder::defining_class(s.config_doc().unwrap(), f1, "Speed"),
            Some(feeder)
        );
        {
            let w = s.config_workbench.as_mut().unwrap();
            w.sync = true;
            w.filter.on = true;
            w.filter.types = vec!["L.Feeder".into()];
        }
        s.focused_tab = Some(Tab::ConfigEditor(group));
        s.config_workbench.as_mut().unwrap().selected = Some(f1);
        let mut h = egui_kittest::Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(1000.0, 900.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    libraries(s, ui);
                    properties(s, ui);
                },
                s,
            );
        h.run();
        assert_eq!(
            h.state().config_workbench.as_ref().unwrap().selected,
            Some(group),
            "followed the editor"
        );
        use egui_kittest::kittest::Queryable;
        assert!(h.query_by_label("Feeder").is_none(), "filtered out");
        h.state_mut().config_workbench.as_mut().unwrap().filter.on = false;
        h.run();
        assert!(
            h.query_by_label("Feeder").is_some(),
            "switched off, restored"
        );
    }

    #[test]
    fn imported_libraries_are_edited_without_cycles() {
        // ECM-004: the imported-libraries page's add and remove; a cycle is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let m = s
            .new_config_assembly(AssemblyKind::Library, "M", &["Base".into()])
            .unwrap();
        let set = |s: &mut AppState, id, imports: &[&str]| {
            s.open_config_editor(id).unwrap();
            let d = s.workbench().unwrap().assemblies.get_mut(&id).unwrap();
            d.imports = imports.iter().map(|x| (*x).to_string()).collect();
            let r = s.save_config_assembly(id);
            s.close_config_editor(id);
            r
        };
        set(&mut s, m, &["Base", "L"]).unwrap();
        let doc = s.config_doc().unwrap();
        assert_eq!(cm::imports(doc.get(m).unwrap()), ["Base", "L"]);
        let l = cm::assemblies(doc, AssemblyKind::Library)
            .into_iter()
            .find(|a| cm::name(a) == "L")
            .unwrap()
            .id;
        let e = set(&mut s, l, &["Base", "M"]).unwrap_err();
        assert!(e.contains("cycle"), "{e}");
        set(&mut s, m, &["Base"]).unwrap();
        assert_eq!(
            cm::imports(s.config_doc().unwrap().get(m).unwrap()),
            ["Base"]
        );
    }

    #[test]
    fn views_editors_the_wizard_and_drop_instantiation() {
        // ECC-026, ECC-027, ECM-005, ECT-015.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        feeder_model(&mut s, tmp.path());
        let doc = s.config_doc().unwrap();
        let feeder = cc::class_named(doc, "L.Feeder").unwrap().id;
        // ECC-027 AC: edit, close without saving, reopen: the old value remains.
        s.open_config_editor(feeder).unwrap();
        assert!(dock::contains(&s.dock, Tab::ConfigEditor(feeder)));
        s.config_draft(feeder).unwrap().comment = "changed".into();
        assert!(s.config_editor_dirty(feeder));
        assert!(editor_title(&s, feeder).unwrap().ends_with('*'));
        s.close_config_editor(feeder);
        s.open_config_editor(feeder).unwrap();
        assert_eq!(s.config_draft(feeder).unwrap().comment, "");
        // Saved, it reaches the model and the file.
        s.config_draft(feeder).unwrap().comment = "kept".into();
        s.save_config_editor(feeder).unwrap();
        assert!(!s.config_editor_dirty(feeder));
        let doc = s.config_doc().unwrap();
        assert_eq!(doc.get(feeder).unwrap().text(cm::COMMENT_KEY), "kept");
        assert!(
            !s.config_workbench
                .as_mut()
                .unwrap()
                .model
                .as_mut()
                .unwrap()
                .is_dirty()
        );
        // ECC-026 AC: a rename in the properties view shows in the editor's catalog and
        // every other view, which all read the model.
        s.rename_config_object(feeder, "Feeder2000").unwrap();
        assert!(cc::class_named(s.config_doc().unwrap(), "L.Feeder2000").is_some());
        s.rename_config_object(feeder, "Feeder").unwrap();
        // ECM-005 AC: the wizard refuses a second project of an existing name.
        let w = ProjectWizard {
            name: "Line1".into(),
            imports: vec!["L".into()],
            components: vec!["L.Feeder".into()],
        };
        let p = s.finish_project_wizard(&w).unwrap();
        assert!(s.finish_project_wizard(&w).is_err());
        let doc = s.config_doc().unwrap();
        let root = cm::mechatronic_root_of(doc, p).unwrap();
        assert_eq!(cc::structure(doc, root).len(), 1);
        // ECT-015 AC: a function group onto the root is refused; the Feeder drops twice.
        assert!(s.drop_config_class(root, "L.FunctionGroup").is_err());
        let f2 = s.drop_config_class(root, "L.Feeder").unwrap();
        let f3 = s.drop_config_class(root, "L.Feeder").unwrap();
        let doc = s.config_doc().unwrap();
        assert_ne!(
            cm::name(doc.get(f2).unwrap()),
            cm::name(doc.get(f3).unwrap())
        );
        assert_eq!(cc::structure(doc, root).len(), 3);
        // A value typed in the properties view.
        s.set_config_value(f2, "Speed", "25").unwrap();
        assert_eq!(
            cc::value(s.config_doc().unwrap(), f2, "Speed").unwrap(),
            Datum::Int(25)
        );
        assert!(s.set_config_value(f2, "Speed", "fast").is_err());
    }
}
