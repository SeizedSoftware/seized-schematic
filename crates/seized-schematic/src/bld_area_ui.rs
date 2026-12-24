//! The project generator's areas (T12.10; spec BLD-001, BLD-002, BLD-023): the authoring
//! area for Designers (navigation by kind, the selection area with its actions, the working
//! section, help and an introductory tour) and the generation area for every role (library
//! and version, project, configurator, then the questionnaire and generation, with the
//! progress overview). Libraries are shared through the organization's data management as
//! library files. What the window does goes through `AppState` methods the tests drive.

use std::path::PathBuf;

use eframe::egui;
use seized_core::bld::{Content, Library, Pick, Role, Settings, Typical, TypicalKind};
use seized_core::bld_plan::{Configuration, FormInstance, Spot};
use seized_store::bld_store::{Export, LibraryStore};

use crate::bld_edit_ui::{Ask, Doomed, EditUi};
use crate::state::AppState;

/// The file ending of library files shared in data management (BLD-006).
pub const LIBRARY_FILE_EXT: &str = "sbldx";

/// The configuration file exported or imported last (BLD-026).
const LAST_ANSWERS: &str = "user.generator.configuration_file";

/// Which area is open (BLD-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Authoring,
    Generation,
}

/// The authoring area's navigation (BLD-001): libraries, then the objects of the chosen one
/// by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Libraries,
    Kind(TypicalKind),
}

impl Nav {
    pub const ALL: [Nav; 6] = [
        Nav::Libraries,
        Nav::Kind(TypicalKind::Macro),
        Nav::Kind(TypicalKind::LayoutSpace),
        Nav::Kind(TypicalKind::Script),
        Nav::Kind(TypicalKind::Group),
        Nav::Kind(TypicalKind::Configurator),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Nav::Libraries => "Libraries",
            Nav::Kind(TypicalKind::Macro) => "Macro Typicals",
            Nav::Kind(TypicalKind::LayoutSpace) => "Layout Space Typicals",
            Nav::Kind(TypicalKind::Script) => "Script Typicals",
            Nav::Kind(TypicalKind::Group) => "Typical Groups",
            Nav::Kind(TypicalKind::Configurator) => "Configurators",
        }
    }
}

/// The generation steps (BLD-023), in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Library,
    Project,
    Configurator,
    Configure,
}

impl Step {
    pub const ALL: [Step; 4] = [
        Step::Library,
        Step::Project,
        Step::Configurator,
        Step::Configure,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Step::Library => "Library",
            Step::Project => "Project",
            Step::Configurator => "Configurator",
            Step::Configure => "Configure and generate",
        }
    }
}

/// The introductory tour's steps (BLD-001).
pub const TOUR: [&str; 5] = [
    "The navigation switches between libraries and the Macro Typicals, Layout Space Typicals, Script Typicals, Typical Groups and configurators of the chosen library.",
    "The selection area lists the objects of what is chosen; create, duplicate, rename and delete work on the selected one.",
    "The working section shows the selected object: its variables, macros or elements, and the rules of the one chosen; changes are stored at once.",
    "Publishing makes the editing state a numbered version that Users generate from.",
    "Share puts the library into the organization's data management; Import shared takes one from there.",
];

/// The generator window's state.
#[derive(Debug, Clone)]
pub struct GeneratorUi {
    pub area: Area,
    /// The library store file.
    pub store: String,
    pub library: Option<String>,
    // Authoring.
    pub nav: Nav,
    pub selected: Option<String>,
    /// The name field of create and rename.
    pub name: String,
    pub tour: Option<usize>,
    pub help: bool,
    /// The data-management folder libraries are shared into.
    pub folder: String,
    // Generation.
    pub step: Step,
    pub pick: Option<Pick>,
    pub configurator: Option<String>,
    pub cfg: Option<Configuration>,
    pub mandatory_only: bool,
    /// What the last operation reported.
    pub messages: Vec<String>,
    /// The name and template of a project to create for the generation (BLD-023).
    pub project_name: String,
    pub template: String,
    /// The working section of the authoring area.
    pub(crate) edit: EditUi,
}

impl GeneratorUi {
    fn new(area: Area, store: String) -> GeneratorUi {
        GeneratorUi {
            area,
            store,
            library: None,
            nav: Nav::Libraries,
            selected: None,
            name: String::new(),
            tour: None,
            help: false,
            folder: String::new(),
            step: Step::Library,
            pick: None,
            configurator: None,
            cfg: None,
            mandatory_only: false,
            messages: Vec::new(),
            project_name: String::new(),
            template: String::new(),
            edit: EditUi::default(),
        }
    }
}

/// The library store a new window starts with: beside the user's settings.
fn default_store(s: &AppState) -> String {
    s.config.root.join("generator.sbld").display().to_string()
}

impl AppState {
    fn generator_ui(&mut self) -> Result<&mut GeneratorUi, String> {
        self.generator
            .as_mut()
            .ok_or_else(|| "Open the project generator".into())
    }

    fn generator_store(&self) -> Result<PathBuf, String> {
        let g = self
            .generator
            .as_ref()
            .ok_or("Open the project generator")?;
        Ok(PathBuf::from(g.store.trim()))
    }

    /// Opens the generator in `area` (BLD-001, BLD-002): authoring only for Designers,
    /// generation for every role.
    pub fn open_generator(&mut self, area: Area) -> Result<(), String> {
        let role = self
            .generator_role()
            .ok_or("You hold no role for the project generator")?;
        if area == Area::Authoring && role != Role::Designer {
            return Err("Authoring needs the Designer role".into());
        }
        match &mut self.generator {
            Some(g) => {
                if g.area != area {
                    g.area = area;
                    g.messages.clear();
                }
            }
            None => self.generator = Some(GeneratorUi::new(area, default_store(self))),
        }
        Ok(())
    }

    /// The libraries of the store.
    pub fn generator_libraries(&self) -> Result<Vec<String>, String> {
        let store = self.generator_store()?;
        LibraryStore::open(&store)
            .and_then(|s| s.names())
            .map_err(|e| e.to_string())
    }

    // Generation (BLD-023).

    /// The versions of `library` the user's role sees, newest first.
    pub fn generator_versions(&self, library: &str) -> Result<Vec<Pick>, String> {
        let role = self
            .generator_role()
            .ok_or("You hold no role for the project generator")?;
        let lib = self.stored_library(library)?;
        Ok(lib.visible(role))
    }

    /// Step 1: library `library` in version `pick`.
    pub fn generator_choose_library(&mut self, library: &str, pick: Pick) -> Result<(), String> {
        if !self.generator_versions(library)?.contains(&pick) {
            return Err(format!("{library}: that version is not available to you"));
        }
        let g = self.generator_ui()?;
        g.library = Some(library.to_string());
        g.pick = Some(pick);
        g.configurator = None;
        g.cfg = None;
        g.step = Step::Project;
        Ok(())
    }

    /// Step 2: generate into the open project.
    pub fn generator_use_open_project(&mut self) -> Result<(), String> {
        if self.project.is_none() {
            return Err("Open or create the project to generate into".into());
        }
        let g = self.generator_ui()?;
        if g.pick.is_none() {
            return Err("Choose the library first".into());
        }
        g.step = Step::Configurator;
        Ok(())
    }

    fn generator_content(&self) -> Result<Content, String> {
        let g = self
            .generator
            .as_ref()
            .ok_or("Open the project generator")?;
        let (library, pick) = g
            .library
            .clone()
            .zip(g.pick)
            .ok_or("Choose the library first")?;
        let role = self
            .generator_role()
            .ok_or("You hold no role for the project generator")?;
        let lib = self.stored_library(&library)?;
        Ok(lib.open(pick, role)?.1.clone())
    }

    /// The configurators of the chosen library version.
    pub fn generator_configurators(&self) -> Result<Vec<String>, String> {
        Ok(self
            .generator_content()?
            .typicals
            .iter()
            .filter(|t| t.kind == TypicalKind::Configurator)
            .map(|t| t.name.clone())
            .collect())
    }

    /// Step 3: configurator `name`; the questionnaire starts empty.
    pub fn generator_choose_configurator(&mut self, name: &str) -> Result<(), String> {
        if self
            .generator
            .as_ref()
            .is_some_and(|g| g.step < Step::Configurator)
        {
            return Err("Choose the project first".into());
        }
        let cfg = Configuration::new(&self.generator_content()?, name)?;
        let g = self.generator_ui()?;
        g.configurator = Some(name.to_string());
        g.cfg = Some(cfg);
        g.step = Step::Configure;
        Ok(())
    }

    /// The questionnaire as it stands (BLD-023, BLD-024).
    pub fn generator_form(&self) -> Result<Vec<seized_core::bld_plan::FormElement>, String> {
        let g = self
            .generator
            .as_ref()
            .ok_or("Open the project generator")?;
        let cfg = g.cfg.as_ref().ok_or("Choose the configurator first")?;
        let lang = self.generator_lang();
        seized_core::bld_plan::form(&self.generator_content()?, cfg, &lang, g.mandatory_only)
    }

    /// The language display names are shown in.
    pub(crate) fn generator_lang(&self) -> String {
        let lang = self.source_lang().to_string().to_lowercase();
        lang.split(['_', '-']).next().unwrap_or("en").to_string()
    }

    /// Creates project `name` for the generation in the projects folder, from basic project
    /// `template` unless that is empty, and goes on with it (BLD-023).
    pub fn generator_create_project(&mut self, name: &str, template: &str) -> Result<(), String> {
        if name.trim().is_empty() {
            return Err("Name the project".into());
        }
        let dir = self.projects_dir.clone();
        match template.trim() {
            "" => self.create_project(&dir, name.trim())?,
            t => self.create_project_from_basic(
                &dir,
                name.trim(),
                std::path::Path::new(t),
                &Default::default(),
            )?,
        }
        self.generator_use_open_project()
    }

    /// Writes the answers to configuration file `file`, XML or XLSX by its ending (BLD-026,
    /// BLD-027), and remembers it for the next time.
    pub fn generator_export_answers(&mut self, file: &std::path::Path) -> Result<(), String> {
        let content = self.generator_content()?;
        let lang = self.generator_lang();
        let g = self.generator_ui()?;
        let cfg = g.cfg.as_ref().ok_or("Choose the configurator first")?;
        let x = seized_core::bld_exchange::export(&content, cfg, &lang)?;
        let xml = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xml"));
        let bytes = if xml {
            seized_io::bld_files::write_xml(&x).into_bytes()
        } else {
            let rows = seized_io::bld_files::to_rows(&x);
            seized_io::list_file::write_xlsx(&[("Configuration", rows)])
        };
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        self.remember_answers(file)
    }

    /// Reads configuration file `file` into the answers (BLD-026, BLD-027): what does not
    /// match is reported, the rest imported, answers not in the file stay.
    pub fn generator_import_answers(&mut self, file: &std::path::Path) -> Result<(), String> {
        let content = self.generator_content()?;
        let g = self.generator_ui()?;
        let cfg = g.cfg.as_mut().ok_or("Choose the configurator first")?;
        let x = crate::bld_ui::read_configuration(&content, Some(&cfg.configurator), file)?;
        g.messages = seized_core::bld_exchange::import(&content, cfg, &x)?;
        self.remember_answers(file)
    }

    fn remember_answers(&mut self, file: &std::path::Path) -> Result<(), String> {
        let path = seized_core::value::Value::Text(file.display().to_string());
        self.set_setting(LAST_ANSWERS, path)
            .map_err(|e| e.to_string())
    }

    /// The folder and name of the configuration file used last, else `name` among the
    /// projects.
    fn answers_file(&self, name: &str) -> (PathBuf, String) {
        let last = PathBuf::from(self.settings.text(LAST_ANSWERS));
        match (last.parent(), last.file_name()) {
            (Some(d), Some(n)) if d.is_dir() => (d.to_path_buf(), n.to_string_lossy().into()),
            _ => (self.projects_dir.clone(), format!("{name}.xlsx")),
        }
    }

    /// The structure identifiers the chosen version offers per macro (BLD-004, BLD-023).
    fn generator_settings(&self) -> Result<Settings, String> {
        let g = self
            .generator
            .as_ref()
            .ok_or("Open the project generator")?;
        let (library, pick) = g
            .library
            .clone()
            .zip(g.pick)
            .ok_or("Choose the library first")?;
        let role = self
            .generator_role()
            .ok_or("You hold no role for the project generator")?;
        Ok(self.stored_library(&library)?.open(pick, role)?.0.clone())
    }

    /// Library `library` of the store.
    pub(crate) fn stored_library(&self, library: &str) -> Result<Library, String> {
        LibraryStore::open(&self.generator_store()?)
            .and_then(|s| s.load(library))
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("There is no library {library}"))
    }

    /// Shows `message` at the foot of the window.
    pub(crate) fn generator_message(&mut self, message: String) {
        if let Some(g) = self.generator.as_mut() {
            g.messages = vec![message];
        }
    }

    /// Edits the questionnaire's answers with `edit`.
    pub fn generator_answer(
        &mut self,
        edit: impl FnOnce(&Content, &mut Configuration) -> Result<(), String>,
    ) -> Result<(), String> {
        let content = self.generator_content()?;
        let g = self.generator_ui()?;
        let cfg = g.cfg.as_mut().ok_or("Choose the configurator first")?;
        edit(&content, cfg)
    }

    /// Step 4: generates the answers into the open project as one step; the messages.
    pub fn generator_generate(&mut self) -> Result<Vec<String>, String> {
        let g = self
            .generator
            .as_ref()
            .ok_or("Open the project generator")?;
        let (library, pick) = g
            .library
            .clone()
            .zip(g.pick)
            .ok_or("Choose the library first")?;
        let cfg = g.cfg.clone().ok_or("Choose the configurator first")?;
        let store = self.generator_store()?;
        let messages = self.generate_from_library(&store, &library, pick, &cfg)?;
        self.generator_ui()?.messages = messages.clone();
        self.status = "The project is generated".into();
        Ok(messages)
    }

    // Authoring (BLD-003…009, BLD-016…018), Designers only.

    fn require_authoring(&self) -> Result<(), String> {
        seized_core::bld::require_designer(self.generator_role())
    }

    fn chosen_library(&self) -> Result<String, String> {
        self.generator
            .as_ref()
            .and_then(|g| g.library.clone())
            .ok_or_else(|| "Choose a library".into())
    }

    /// The names the selection area lists for `nav`.
    pub fn authoring_items(&self, nav: Nav) -> Result<Vec<String>, String> {
        self.require_authoring()?;
        match nav {
            Nav::Libraries => self.generator_libraries(),
            Nav::Kind(kind) => {
                let library = self.chosen_library()?;
                let lib = self.stored_library(&library)?;
                Ok(lib
                    .editing
                    .typicals
                    .iter()
                    .filter(|t| t.kind == kind)
                    .map(|t| t.name.clone())
                    .collect())
            }
        }
    }

    /// Edits the chosen library.
    pub fn authoring_edit<T>(
        &self,
        edit: impl FnOnce(&mut Library) -> Result<T, String>,
    ) -> Result<T, String> {
        let library = self.chosen_library()?;
        let store = self.generator_store()?;
        self.edit_generator_library(&store, &library, edit)
    }

    /// Creates `name` in the selection area of `nav`: a library or a typical of its kind.
    pub fn authoring_create(&mut self, nav: Nav, name: &str) -> Result<(), String> {
        self.require_authoring()?;
        match nav {
            Nav::Libraries => {
                LibraryStore::open(&self.generator_store()?)
                    .and_then(|s| s.create(name))
                    .map_err(|e| e.to_string())?;
                self.generator_ui()?.library = Some(name.trim().to_string());
            }
            Nav::Kind(kind) => self.authoring_edit(|l| {
                seized_core::bld_typicals::create(&mut l.editing, kind, name)
            })?,
        }
        // What was created is what one goes on with.
        let g = self.generator_ui()?;
        g.selected = Some(name.trim().to_string());
        g.edit = EditUi::default();
        g.name.clear();
        Ok(())
    }

    /// Duplicates typical `name` of the chosen library (BLD-008).
    pub fn authoring_duplicate(&mut self, name: &str) -> Result<(), String> {
        self.require_authoring()?;
        self.authoring_edit(|l| {
            seized_core::bld_typicals::duplicate(&mut l.editing, name).map(drop)
        })
    }

    /// Renames `old` to `new` in the selection area of `nav` (BLD-003, BLD-008).
    pub fn authoring_rename(&mut self, nav: Nav, old: &str, new: &str) -> Result<(), String> {
        self.require_authoring()?;
        match nav {
            Nav::Libraries => {
                let mut st =
                    LibraryStore::open(&self.generator_store()?).map_err(|e| e.to_string())?;
                let mut lib = st
                    .load(old)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("There is no library {old}"))?;
                lib.rename(new)?;
                st.save(old, &lib).map_err(|e| e.to_string())?;
                self.generator_ui()?.library = Some(lib.name);
                Ok(())
            }
            Nav::Kind(_) => {
                self.authoring_edit(|l| seized_core::bld_typicals::rename(&mut l.editing, old, new))
            }
        }
    }

    /// Deletes `name` from the selection area of `nav`: a library once `confirm` is its exact
    /// name, a typical once `confirm` is non-empty (BLD-003, BLD-008).
    pub fn authoring_delete(&mut self, nav: Nav, name: &str, confirm: &str) -> Result<(), String> {
        self.require_authoring()?;
        match nav {
            Nav::Libraries => {
                LibraryStore::open(&self.generator_store()?)
                    .and_then(|s| s.delete(name, confirm))
                    .map_err(|e| e.to_string())?;
                let g = self.generator_ui()?;
                if g.library.as_deref() == Some(name) {
                    g.library = None;
                }
                Ok(())
            }
            Nav::Kind(_) => self.authoring_edit(|l| {
                let confirmed = !confirm.trim().is_empty();
                seized_core::bld_typicals::delete(&mut l.editing, name, confirmed)
            }),
        }
    }

    /// Publishes the chosen library's editing state as its next version (BLD-005).
    pub fn authoring_publish(&mut self) -> Result<u32, String> {
        self.require_authoring()?;
        self.authoring_edit(|l| Ok(l.publish()))
    }

    // The working section (BLD-004…022).

    /// Stores typical `name` of the chosen library as edited to `t`.
    pub(crate) fn authoring_store(&self, name: &str, t: Typical) -> Result<(), String> {
        self.authoring_edit(|l| {
            *typical_mut(l, name)? = t;
            Ok(())
        })
    }

    /// Renames variable `old` of typical `typical`, with everything that reads it.
    pub fn authoring_rename_variable(
        &mut self,
        typical: &str,
        old: &str,
        new: &str,
    ) -> Result<(), String> {
        self.authoring_edit(|l| {
            seized_core::bld_refs::rename_variable(&mut l.editing, typical, old, new)
        })
    }

    /// Fills the missing display names of typical `name` and its variables from the current
    /// dictionary (BLD-008).
    pub fn authoring_translate(&mut self, name: &str) -> Result<(), String> {
        let source = self.generator_lang();
        let dict = self.dictionary()?.dict.clone();
        let filled = self.authoring_edit(|l| {
            let languages = l.settings.languages.clone();
            seized_core::bld_typicals::translate_from(
                &mut l.editing,
                &languages,
                name,
                &dict,
                &source,
            )
        })?;
        let told = self.i18n.tr("display names filled").to_string();
        self.generator_message(format!("{filled} {told}"));
        Ok(())
    }

    fn selected_typical(&self) -> Result<(String, TypicalKind), String> {
        let g = self
            .generator
            .as_ref()
            .ok_or("Open the project generator")?;
        let name = g.selected.clone().ok_or("Select an object")?;
        let Nav::Kind(kind) = g.nav else {
            return Err("Select an object".into());
        };
        Ok((name, kind))
    }

    /// Opens the choice of a macro for the selected typical, for macro `replace` or as a new
    /// one: what the macro navigator has selected comes first (BLD-009).
    pub(crate) fn authoring_ask_macro(&mut self, replace: Option<usize>) -> Result<(), String> {
        use seized_core::macros::Kind;
        let (_, kind) = self.selected_typical()?;
        let kinds: &[Kind] = if kind == TypicalKind::LayoutSpace {
            &[Kind::Layout3d]
        } else {
            &[Kind::Window, Kind::Symbol, Kind::Page]
        };
        let mut choice = self.macro_choice(kinds);
        let picked = self.macro_nav.selected.clone();
        let entry = self
            .project_macros()
            .into_iter()
            .find(|e| e.source.iter().any(|s| picked.contains(s)));
        if let Some(e) = entry.filter(|e| kinds.contains(&e.kind)) {
            let path = self.macros_dir.join(&e.file);
            if path.is_file() {
                choice.choose(&path, false, &self.lang);
            }
        }
        self.generator_ui()?.edit.ask = Some(Ask::Macro {
            choice: Box::new(choice),
            replace,
        });
        Ok(())
    }

    /// Puts variant `letter` of macro file `path` into the selected typical: in place of
    /// macro `at`, else after the last; a Layout Space Typical holds one (BLD-009, BLD-014).
    pub fn authoring_put_macro(
        &mut self,
        path: &std::path::Path,
        letter: char,
        at: Option<usize>,
    ) -> Result<(), String> {
        let (name, kind) = self.selected_typical()?;
        if kind == TypicalKind::LayoutSpace {
            let (store, library) = (self.generator_store()?, self.chosen_library()?);
            return self.set_generator_layout_macro(&store, &library, &name, path, letter);
        }
        let source = self.generator_macro(path, letter)?;
        self.authoring_edit(|l| match at {
            Some(k) => seized_core::bld_typicals::replace_macro(&mut l.editing, &name, k, source),
            None => seized_core::bld_typicals::add_macro(&mut l.editing, &name, source).map(drop),
        })
    }

    /// Asks for the script of Script Typical `typical` (BLD-015).
    pub(crate) fn authoring_choose_script(&mut self, typical: &str) -> Result<(), String> {
        let kind = crate::picker::FileKind::Script;
        let Some(file) = self.picker.open_file(&self.macros_dir, kind) else {
            return Ok(());
        };
        let (store, library) = (self.generator_store()?, self.chosen_library()?);
        self.set_generator_script(&store, &library, typical, &file)
    }

    /// Asks where to write the configuration template of elements `picked` of configurator
    /// `name` (BLD-018).
    pub(crate) fn authoring_export_template(
        &mut self,
        name: &str,
        picked: &[String],
    ) -> Result<(), String> {
        let lib = self.stored_library(&self.chosen_library()?)?;
        let text = seized_core::bld_groups::template(&lib.editing, name, picked)?;
        let kind = crate::picker::FileKind::Xml;
        let file = self
            .picker
            .save_file(&self.projects_dir, &format!("{name}.xml"), kind);
        match file {
            Some(f) => std::fs::write(&f, text).map_err(|e| format!("{}: {e}", f.display())),
            None => Ok(()),
        }
    }

    /// Asks where to write the chosen library (BLD-006).
    pub(crate) fn authoring_export(&mut self, what: Export) -> Result<(), String> {
        let library = self.chosen_library()?;
        let name = format!("{library}.{LIBRARY_FILE_EXT}");
        let kind = crate::picker::FileKind::GeneratorLibrary;
        match self.picker.save_file(&self.projects_dir, &name, kind) {
            Some(f) => self.export_generator_library(&self.generator_store()?, &library, &f, what),
            None => Ok(()),
        }
    }

    /// Asks for a library file and creates the library in it (BLD-006).
    pub(crate) fn authoring_import(&mut self) -> Result<(), String> {
        let kind = crate::picker::FileKind::GeneratorLibrary;
        let Some(f) = self.picker.open_file(&self.projects_dir, kind) else {
            return Ok(());
        };
        let name = self.import_generator_library(&self.generator_store()?, &f)?;
        let g = self.generator_ui()?;
        g.library = Some(name.clone());
        g.selected = Some(name);
        Ok(())
    }

    /// Asks where to write the diagnostic report of library `library` (BLD-007).
    pub(crate) fn authoring_report(&mut self, library: &str) -> Result<(), String> {
        let report = LibraryStore::open(&self.generator_store()?)
            .and_then(|s| s.report(library))
            .map_err(|e| e.to_string())?;
        let kind = crate::picker::FileKind::Log;
        let file = self
            .picker
            .save_file(&self.projects_dir, &format!("{library}.txt"), kind);
        match file {
            Some(f) => std::fs::write(&f, report).map_err(|e| format!("{}: {e}", f.display())),
            None => Ok(()),
        }
    }

    /// Synchronizes the chosen library's macros and shows what it reports (BLD-007).
    pub(crate) fn authoring_sync(&mut self) -> Result<(), String> {
        let (store, library) = (self.generator_store()?, self.chosen_library()?);
        let mut messages = self.sync_generator_macros(&store, &library)?;
        if messages.is_empty() {
            messages.push(self.i18n.tr("The macros are up to date").to_string());
        }
        self.generator_ui()?.messages = messages;
        Ok(())
    }

    /// The typicals the selected group or configurator can take (BLD-016, BLD-018).
    pub(crate) fn authoring_addable(&self) -> Result<Vec<(String, TypicalKind)>, String> {
        let (name, _) = self.selected_typical()?;
        let mut lib = self.stored_library(&self.chosen_library()?)?;
        let all: Vec<(String, TypicalKind)> = lib
            .editing
            .typicals
            .iter()
            .map(|t| (t.name.clone(), t.kind))
            .collect();
        Ok(all
            .into_iter()
            .filter(|(n, _)| {
                seized_core::bld_groups::add_element(&mut lib.editing, &name, n).is_ok()
            })
            .collect())
    }

    /// Asks before `name` is deleted: with the groups and configurators that hold it
    /// (BLD-008), a library by its name (BLD-003).
    pub(crate) fn authoring_ask_delete(&mut self, nav: Nav, name: String) -> Result<(), String> {
        let mut lines = vec![name.clone()];
        if nav != Nav::Libraries {
            let lib = self.stored_library(&self.chosen_library()?)?;
            let used = seized_core::bld_typicals::references(&lib.editing, &name);
            let by = self.i18n.tr("used by").to_string();
            lines.extend(used.iter().map(|u| format!("  {by} {u}")));
        }
        self.generator_ui()?.edit.ask = Some(Ask::delete(Doomed::Selected(nav, name), lines));
        Ok(())
    }

    /// Does what question `ask` was answered with.
    pub(crate) fn authoring_answer(&mut self, ask: Ask) -> Result<(), String> {
        use seized_core::bld::delete_rows;
        let done = match ask {
            Ask::Show { .. } => Ok(()),
            Ask::Macro { choice, replace } => {
                let path = choice.chosen.first().ok_or("Choose a macro")?;
                let shown = choice.shown.as_ref().filter(|(p, _)| p == path);
                let letter = shown.and_then(|(_, d)| d.as_ref().ok()?.letter);
                self.authoring_put_macro(path, letter.unwrap_or('A'), replace)
            }
            Ask::Elements { picked, .. } => {
                let (name, _) = self.selected_typical()?;
                self.authoring_edit(|l| {
                    for p in &picked {
                        seized_core::bld_groups::add_element(&mut l.editing, &name, p)?;
                    }
                    Ok(())
                })
            }
            Ask::Rail { rail, picked, .. } => {
                let (name, _) = self.selected_typical()?;
                self.authoring_edit(|l| {
                    seized_core::bld_layout::assign_rail(&mut l.editing, &name, &rail, picked)
                })
            }
            Ask::Delete { what, typed, .. } => match what {
                Doomed::Selected(nav, name) => {
                    let confirm = if nav == Nav::Libraries { &typed } else { &name };
                    self.authoring_delete(nav, &name, confirm)?;
                    self.generator_ui()?.selected = None;
                    Ok(())
                }
                Doomed::Version(n) => self.authoring_edit(|l| l.delete_version(n)),
                rows => {
                    let (name, _) = self.selected_typical()?;
                    self.authoring_edit(|l| {
                        let t = typical_mut(l, &name)?;
                        match rows {
                            Doomed::Variables(k) => delete_rows(&mut t.variables, &k),
                            Doomed::Macros(k) => {
                                delete_rows(&mut t.macros, &k);
                                seized_core::bld_rules::first_stands_alone(t);
                            }
                            Doomed::Elements(k) => delete_rows(&mut t.elements, &k),
                            Doomed::LayoutMacro => t.layout = None,
                            Doomed::Parameter(p) => {
                                return seized_core::bld_layout::delete_parameter(
                                    &mut l.editing,
                                    &name,
                                    &p,
                                );
                            }
                            Doomed::Selected(..) | Doomed::Version(_) => {}
                        }
                        Ok(())
                    })
                }
            },
        };
        self.generator_ui()?.edit.forget_rows();
        done
    }

    // Sharing through the organization's data management (BLD-001).

    /// Puts the chosen library with all its versions into data-management folder `folder` as
    /// a library file (BLD-001, BLD-006).
    pub fn share_generator_library(
        &self,
        c: &crate::cloud_ui::Connection,
        folder: &str,
    ) -> Result<(), String> {
        self.require_authoring()?;
        let library = self.chosen_library()?;
        let st = LibraryStore::open(&self.generator_store()?).map_err(|e| e.to_string())?;
        let text = st
            .export(&library, Export::AllVersions)
            .map_err(|e| e.to_string())?;
        let name = format!("{library}.{LIBRARY_FILE_EXT}");
        let work = crate::cloud_ui::WorkDir::new()?;
        let file = work.path().join(&name);
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
        self.cloud_client(c)?
            .upload(folder, seized_core::cloud::ItemKind::File, &name, &file)
            .map(drop)
    }

    /// The library files in the organization's data management: id and name.
    pub fn shared_generator_libraries(
        &self,
        c: &crate::cloud_ui::Connection,
    ) -> Result<Vec<(String, String)>, String> {
        let suffix = format!(".{LIBRARY_FILE_EXT}");
        Ok(self
            .cloud_client(c)?
            .items()?
            .into_iter()
            .filter(|i| i.name.ends_with(&suffix))
            .map(|i| (i.id, i.name))
            .collect())
    }

    /// Imports shared library file `id` into the store (BLD-006); its name.
    pub fn import_shared_generator_library(
        &mut self,
        c: &crate::cloud_ui::Connection,
        id: &str,
    ) -> Result<String, String> {
        self.require_authoring()?;
        let work = crate::cloud_ui::WorkDir::new()?;
        let file = work.path().join(format!("shared.{LIBRARY_FILE_EXT}"));
        self.cloud_client(c)?.download(id, &file)?;
        let store = self.generator_store()?;
        self.import_generator_library(&store, &file)
    }
}

fn typical_mut<'a>(l: &'a mut Library, name: &str) -> Result<&'a mut Typical, String> {
    l.editing
        .typicals
        .iter_mut()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))
}

/// Opens the generator window in `area`, reporting what refuses it.
pub fn open(state: &mut AppState, area: Area) {
    if let Err(e) = state.open_generator(area) {
        state.report_error(e);
    }
}

/// Shows the generator window, if it is open.
pub fn show(state: &mut AppState, ctx: &egui::Context) {
    let Some(area) = state.generator.as_ref().map(|g| g.area) else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Project generator"))
        .open(&mut open)
        .default_size([960.0, 620.0])
        .min_size([640.0, 360.0])
        // Held at its top edge: the steps are of different heights, and their buttons stay put.
        .default_pos(ctx.content_rect().lerp_inside([0.5, 0.12]))
        .pivot(egui::Align2::CENTER_TOP)
        .show(ctx, |ui| {
            header(state, ui, area);
            ui.separator();
            messages(state, ui);
            let result = match area {
                Area::Authoring => authoring(state, ui),
                Area::Generation => generation(state, ui),
            };
            if let Err(e) = result
                && let Some(g) = state.generator.as_mut()
            {
                g.messages = vec![e];
            }
        });
    crate::bld_edit_ui::ask_window(state, ctx);
    if !open {
        state.generator = None;
    }
}

/// What the last operation reported, below the area.
fn messages(state: &AppState, ui: &mut egui::Ui) {
    let lines = state.generator.iter().flat_map(|g| &g.messages);
    let lines: Vec<&String> = lines.collect();
    if lines.is_empty() {
        return;
    }
    egui::Panel::bottom("generator_messages").show(ui, |ui| {
        egui::ScrollArea::vertical()
            .max_height(90.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for m in lines {
                    ui.label(state.i18n.tr(m));
                }
            });
    });
}

/// The header (BLD-001): the user's role, the areas, help and the tour.
fn header(state: &mut AppState, ui: &mut egui::Ui, area: Area) {
    let i = state.i18n.clone();
    let role = match state.generator_role() {
        Some(Role::Designer) => i.tr("Designer"),
        Some(Role::User) => i.tr("User"),
        None => i.tr("No role"),
    };
    ui.horizontal(|ui| {
        ui.label(format!("{}: {role}", i.tr("Role")));
        let designer = state.generator_role() == Some(Role::Designer);
        if ui
            .add_enabled(
                designer,
                egui::Button::selectable(area == Area::Authoring, i.tr("Authoring")),
            )
            .clicked()
        {
            open(state, Area::Authoring);
        }
        if ui
            .selectable_label(area == Area::Generation, i.tr("Generation"))
            .clicked()
        {
            open(state, Area::Generation);
        }
        if let Some(g) = state.generator.as_mut() {
            let l = ui.label(i.tr("Library store"));
            ui.text_edit_singleline(&mut g.store).labelled_by(l.id);
            ui.toggle_value(&mut g.help, i.tr("Help"));
            if area == Area::Authoring && ui.button(i.tr("Tour")).clicked() {
                g.tour = Some(0);
            }
        }
        // BLD-001: the account and what is new.
        if ui.button(i.tr("Account…")).clicked()
            && let Err(e) = state.run_action(None, "data.cloud", &mut Default::default())
        {
            state.generator_message(e.to_string());
        }
        if ui.link(i.tr("Release notes")).clicked() {
            let url = format!("{}/releases", crate::backstage::REPOSITORY_URL);
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    });
    let Some(g) = state.generator.as_mut() else {
        return;
    };
    if g.help {
        ui.label(i.tr(match area {
            Area::Authoring => "Designers build libraries of typicals, groups and configurators and publish versions; formulas start with = and read variables by name.",
            Area::Generation => "Choose a library version, the project, a configurator, answer the questionnaire and generate: one step you can undo.",
        }));
    }
    if let Some(k) = g.tour {
        ui.group(|ui| {
            ui.label(format!("{} / {}", k + 1, TOUR.len()));
            ui.label(i.tr(TOUR[k]));
            ui.horizontal(|ui| {
                if k + 1 < TOUR.len() && ui.button(i.tr("Next tip")).clicked() {
                    g.tour = Some(k + 1);
                }
                if ui.button(i.tr("Close")).clicked() {
                    g.tour = None;
                }
            });
        });
    }
}

/// The authoring area: navigation, selection area, working section.
fn authoring(state: &mut AppState, ui: &mut egui::Ui) -> Result<(), String> {
    let i = state.i18n.clone();
    let nav = state
        .generator
        .as_ref()
        .ok_or("Open the project generator")?
        .nav;
    ui.horizontal(|ui| {
        for n in Nav::ALL {
            if ui.selectable_label(nav == n, i.tr(n.label())).clicked()
                && let Some(g) = state.generator.as_mut()
            {
                g.nav = n;
                g.selected = None;
                g.edit = EditUi::default();
            }
        }
    });
    let mut request: Request = None;
    egui::Panel::left("generator_selection")
        .default_size(250.0)
        .show(ui, |ui| {
            ui.spacing_mut().text_edit_width = 230.0;
            selection(state, ui, nav, &mut request);
        });
    let done = egui::CentralPanel::default()
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .id_salt("generator_working")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().text_edit_width = 220.0;
                    working(state, ui, nav, &mut request)
                })
                .inner
        })
        .inner;
    done?;
    if let Some(r) = request {
        if let Some(g) = state.generator.as_mut() {
            g.messages.clear();
        }
        r(state)?;
    }
    Ok(())
}

fn working(
    state: &mut AppState,
    ui: &mut egui::Ui,
    nav: Nav,
    request: &mut Request,
) -> Result<(), String> {
    let g = state.generator.as_ref();
    let chosen = g.and_then(|g| g.library.clone());
    let selected = g.and_then(|g| g.selected.clone());
    let (Some(library), Some(selected)) = (chosen, selected) else {
        ui.weak(state.i18n.tr("Select an object"));
        return Ok(());
    };
    let lib = state.stored_library(&library)?;
    let typical = (nav != Nav::Libraries).then_some(selected.as_str());
    crate::bld_edit_ui::working_section(state, ui, &lib, typical, request)
}

/// The selection area: the objects of the navigation's kind and what can be done with them.
fn selection(state: &mut AppState, ui: &mut egui::Ui, nav: Nav, request: &mut Request) {
    let i = state.i18n.clone();
    let items = state.authoring_items(nav);
    let Some(g) = state.generator.as_mut() else {
        return;
    };
    match &items {
        Err(e) => drop(ui.weak(i.tr(e))),
        Ok(items) => {
            if items.is_empty() {
                ui.weak(i.tr("Nothing here"));
            }
            egui::ScrollArea::vertical()
                .id_salt("bld_selection")
                .max_height(260.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for name in items {
                        let on = g.selected.as_deref() == Some(name);
                        if ui.selectable_label(on, name).clicked() && !on {
                            g.selected = Some(name.clone());
                            g.edit = EditUi::default();
                            g.messages.clear();
                            if nav == Nav::Libraries {
                                g.library = Some(name.clone());
                            }
                        }
                    }
                });
        }
    }
    ui.separator();
    let l = ui.label(i.tr("Name"));
    ui.text_edit_singleline(&mut g.name).labelled_by(l.id);
    let name = g.name.trim().to_string();
    let selected = g.selected.clone();
    let mut ask = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Create")).clicked() {
            let name = name.clone();
            *request = Some(Box::new(move |s| s.authoring_create(nav, &name)));
        }
        let Some(sel) = selected else {
            return;
        };
        if ui.button(i.tr("Rename")).clicked() {
            let sel = sel.clone();
            *request = Some(Box::new(move |s| s.authoring_rename(nav, &sel, &name)));
        }
        // Configurators are created or deleted, not duplicated (BLD-008).
        let kinds = [Nav::Libraries, Nav::Kind(TypicalKind::Configurator)];
        if !kinds.contains(&nav) && ui.button(i.tr("Duplicate")).clicked() {
            let sel = sel.clone();
            *request = Some(Box::new(move |s| s.authoring_duplicate(&sel)));
        }
        if ui.button(i.tr("Delete")).clicked() {
            ask = Some(sel.clone());
        }
        if nav == Nav::Libraries {
            if ui.button(i.tr("Publish")).clicked() {
                *request = Some(Box::new(|s| s.authoring_publish().map(drop)));
            }
            if ui
                .button(i.tr("Diagnostic report…"))
                .on_hover_text(i.tr("For a library that does not open: what of it is damaged"))
                .clicked()
            {
                *request = Some(Box::new(move |s| s.authoring_report(&sel)));
            }
        }
    });
    if let Some(name) = ask {
        *request = Some(Box::new(move |s| s.authoring_ask_delete(nav, name)));
    }
    if nav == Nav::Libraries {
        if ui.button(i.tr("Import library…")).clicked() {
            *request = Some(Box::new(|s| s.authoring_import()));
        }
        ui.separator();
        sharing(state, ui, request);
    }
}

/// What a click asks for, run after drawing.
pub(crate) type Request = Option<Box<dyn FnOnce(&mut AppState) -> Result<(), String>>>;

/// Sharing through the organization's data management (BLD-001), with the kept connection.
fn sharing(state: &mut AppState, ui: &mut egui::Ui, request: &mut Request) {
    let i = state.i18n.clone();
    let Some(c) = crate::cloud_ui::load_connection(&state.config.root) else {
        ui.label(i.tr("Connect to the server to share libraries"));
        return;
    };
    let Some(g) = state.generator.as_mut() else {
        return;
    };
    let l = ui.label(i.tr("Folder"));
    ui.text_edit_singleline(&mut g.folder).labelled_by(l.id);
    if ui.button(i.tr("Share")).clicked() {
        let (folder, c) = (g.folder.clone(), c.clone());
        *request = Some(Box::new(move |s| s.share_generator_library(&c, &folder)));
    }
    if ui.button(i.tr("Import shared")).clicked() {
        *request = Some(Box::new(move |s| {
            // Libraries the store has already stay as they are.
            let have = s.generator_libraries()?;
            let mut names = Vec::new();
            for (id, file) in s.shared_generator_libraries(&c)? {
                let name = file.trim_end_matches(&format!(".{LIBRARY_FILE_EXT}"));
                if !have.iter().any(|h| h == name) {
                    names.push(s.import_shared_generator_library(&c, &id)?);
                }
            }
            if let Some(g) = s.generator.as_mut() {
                g.messages = names;
            }
            Ok(())
        }));
    }
}

/// The generation area: the progress overview, then the current step.
fn generation(state: &mut AppState, ui: &mut egui::Ui) -> Result<(), String> {
    let i = state.i18n.clone();
    let g = state
        .generator
        .clone()
        .ok_or("Open the project generator")?;
    // The progress overview (BLD-023).
    ui.horizontal(|ui| {
        for s in Step::ALL {
            let label = format!("{}. {}", s as usize + 1, i.tr(s.label()));
            if ui
                .add_enabled(s <= g.step, egui::Button::selectable(s == g.step, label))
                .clicked()
                && let Some(gm) = state.generator.as_mut()
            {
                gm.step = s;
            }
        }
    });
    ui.label(format!(
        "{}: {}  {}: {}  {}: {}",
        i.tr("Library"),
        g.library.clone().unwrap_or_default(),
        i.tr("Project"),
        state.project.as_ref().map(|p| p.name()).unwrap_or_default(),
        i.tr("Configurator"),
        g.configurator.clone().unwrap_or_default()
    ));
    ui.separator();
    match g.step {
        Step::Library => {
            let mut any = false;
            for lib in state.generator_libraries().unwrap_or_default() {
                let versions = state.generator_versions(&lib).unwrap_or_default();
                if versions.is_empty() {
                    continue;
                }
                any = true;
                ui.strong(&lib);
                if let Ok(l) = state.stored_library(&lib)
                    && !l.description.trim().is_empty()
                {
                    ui.label(l.description);
                }
                ui.horizontal_wrapped(|ui| {
                    for p in versions {
                        let label = match p {
                            Pick::Editing => i.tr("Editing").to_string(),
                            Pick::Numbered(n) => format!("{} {n}", i.tr("Version")),
                        };
                        if ui.button(label).clicked() {
                            state.generator_choose_library(&lib, p)?;
                        }
                    }
                    Ok::<(), String>(())
                })
                .inner?;
            }
            if !any {
                ui.weak(i.tr(
                    "There is no published library yet: write one under Authoring and publish it.",
                ));
            }
        }
        Step::Project => project_step(state, ui)?,
        Step::Configurator => {
            for c in state.generator_configurators()? {
                if ui.button(&c).clicked() {
                    state.generator_choose_configurator(&c)?;
                }
            }
        }
        Step::Configure => questionnaire(state, ui)?,
    }
    Ok(())
}

/// Step 2 (BLD-023): the open project, another one, or a new one from a template.
fn project_step(state: &mut AppState, ui: &mut egui::Ui) -> Result<(), String> {
    let i = state.i18n.clone();
    let open = state.project.as_ref().map(|p| p.name());
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                open.is_some(),
                egui::Button::new(i.tr("Use the open project")),
            )
            .clicked()
        {
            return state.generator_use_open_project();
        }
        if ui.button(i.tr("Open another project…")).clicked()
            && let Some(p) = state.picker.pick_project(&state.projects_dir)
        {
            state.open_project(&p, seized_store::project_file::OpenMode::Default)?;
            return state.generator_use_open_project();
        }
        Ok(())
    })
    .inner?;
    ui.separator();
    ui.strong(i.tr("New project"));
    let recent = state.recent_basic_projects();
    let Some(g) = state.generator.as_mut() else {
        return Ok(());
    };
    egui::Grid::new("generator_new_project")
        .num_columns(3)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut g.project_name)
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Template"));
            let shown = std::path::Path::new(&g.template)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| i.tr("Empty project").to_string());
            egui::ComboBox::from_id_salt("generator_template")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut g.template, String::new(), i.tr("Empty project"));
                    for r in &recent {
                        let name = r.file_name().map(|n| n.to_string_lossy().to_string());
                        ui.selectable_value(
                            &mut g.template,
                            r.display().to_string(),
                            name.unwrap_or_default(),
                        );
                    }
                })
                .response
                .labelled_by(l.id);
            if ui.button(i.tr("Browse…")).clicked()
                && let Some(p) = state
                    .picker
                    .open_file(&state.projects_dir, crate::picker::FileKind::BasicProject)
            {
                g.template = p.display().to_string();
            }
            ui.end_row();
        });
    let (name, template) = (g.project_name.clone(), g.template.clone());
    if ui.button(i.tr("Create and continue")).clicked() {
        state.generator_create_project(&name, &template)?;
    }
    Ok(())
}

/// An edit of the questionnaire's answers, run after the form is drawn.
type Answer = Option<Box<dyn FnOnce(&Content, &mut Configuration) -> Result<(), String>>>;

/// The questionnaire (BLD-023, BLD-024): per element its tick-box, and per instance its
/// fields, macros and the elements inside it.
fn questionnaire(state: &mut AppState, ui: &mut egui::Ui) -> Result<(), String> {
    let i = state.i18n.clone();
    let name = state
        .generator
        .as_ref()
        .and_then(|g| g.configurator.clone())
        .unwrap_or_default();
    ui.horizontal(|ui| {
        if let Some(g) = state.generator.as_mut() {
            ui.checkbox(&mut g.mandatory_only, i.tr("Mandatory only"));
        }
        let kind = crate::picker::FileKind::GeneratorConfiguration;
        if ui.button(i.tr("Import answers…")).clicked() {
            let (folder, _) = state.answers_file(&name);
            if let Some(f) = state.picker.open_file(&folder, kind) {
                state.generator_import_answers(&f)?;
            }
        }
        if ui.button(i.tr("Export answers…")).clicked() {
            let (folder, file) = state.answers_file(&name);
            if let Some(f) = state.picker.save_file(&folder, &file, kind) {
                state.generator_export_answers(&f)?;
            }
        }
        Ok::<(), String>(())
    })
    .inner?;
    let form = state.generator_form()?;
    let settings = state.generator_settings()?;
    let blocks = crate::bld_edit_ui::offered_blocks(&settings);
    let mut edit: Answer = None;
    egui::ScrollArea::vertical()
        .id_salt("bld_questionnaire")
        .max_height(ui.available_height() - 40.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let mut q = Questions {
                i: &i,
                blocks: &blocks,
                edit: &mut edit,
            };
            for e in &form {
                let k = e.index;
                ui.horizontal(|ui| {
                    let mut on = e.included;
                    if !e.toggle {
                        ui.strong(&e.element);
                    } else if ui.checkbox(&mut on, &e.element).changed() {
                        q.answer(move |_, cfg| {
                            cfg.elements[k].include = Some(on);
                            Ok(())
                        });
                    }
                    if e.instantiable
                        && let Some(n) = q.count(ui, ("top", k), &e.element, e.instances.len())
                    {
                        q.answer(move |c, cfg| cfg.set_instances(c, k, n));
                    }
                });
                q.instances(ui, &e.element, e.instantiable, &e.instances);
            }
        });
    if let Some(e) = edit {
        state.generator_answer(e)?;
    }
    if ui.button(i.tr("Generate")).clicked() {
        state.generator_generate()?;
    }
    Ok(())
}

/// What the parts of the questionnaire draw with.
struct Questions<'a> {
    i: &'a crate::i18n::I18n,
    blocks: &'a [seized_core::identifier::Block],
    edit: &'a mut Answer,
}

impl Questions<'_> {
    fn answer(
        &mut self,
        f: impl FnOnce(&Content, &mut Configuration) -> Result<(), String> + 'static,
    ) {
        *self.edit = Some(Box::new(f));
    }

    /// The field for the number of instances of `element` (BLD-024); the new number.
    fn count(
        &mut self,
        ui: &mut egui::Ui,
        key: impl std::hash::Hash + std::fmt::Debug,
        element: &str,
        have: usize,
    ) -> Option<usize> {
        let l = ui.label(self.i.tr("Instances"));
        let mut text = have.to_string();
        let name = format!("{} {element}", self.i.tr("Instances"));
        let mut asked = None;
        if crate::widgets::kept(ui, ("instances", key), &mut text, |ui, t| {
            let r = ui.add(egui::TextEdit::singleline(t).desired_width(36.0));
            crate::widgets::name_control(r.labelled_by(l.id), &name)
        }) {
            asked = text.trim().parse().ok();
        }
        if ui
            .button("+")
            .on_hover_text(self.i.tr("Add an instance"))
            .clicked()
        {
            asked = Some(have + 1);
        }
        if have > 1
            && ui
                .button("-")
                .on_hover_text(self.i.tr("Remove the last instance"))
                .clicked()
        {
            asked = Some(have - 1);
        }
        asked.filter(|n| *n != have)
    }

    fn instances(
        &mut self,
        ui: &mut egui::Ui,
        element: &str,
        instantiable: bool,
        all: &[FormInstance],
    ) {
        for (n, f) in all.iter().enumerate() {
            let title = if instantiable {
                format!("{element} {}", n + 1)
            } else {
                element.to_string()
            };
            egui::CollapsingHeader::new(title)
                .id_salt(("bld_instance", &f.spot))
                .default_open(true)
                .show(ui, |ui| self.instance(ui, f));
        }
    }

    fn instance(&mut self, ui: &mut egui::Ui, f: &FormInstance) {
        for field in &f.fields {
            self.field(ui, &f.spot, field);
        }
        if !f.macros.is_empty() {
            egui::CollapsingHeader::new(self.i.tr("Macros"))
                .id_salt(("bld_macros", &f.spot))
                .show(ui, |ui| self.macros(ui, f));
        }
        for n in &f.nested {
            ui.horizontal(|ui| {
                ui.strong(&n.element);
                let key = (&f.spot, &n.path);
                if let Some(count) = self.count(ui, key, &n.element, n.instances.len()) {
                    let (spot, path) = (f.spot.clone(), n.path.clone());
                    self.answer(move |c, cfg| cfg.set_nested(c, &spot, &path, count));
                }
            });
            ui.indent(("bld_nested", &f.spot, &n.path), |ui| {
                self.instances(ui, &n.element, true, &n.instances);
            });
        }
    }

    fn field(&mut self, ui: &mut egui::Ui, spot: &Spot, f: &seized_core::bld_plan::Field) {
        let mut text = f.value.as_ref().map(|v| v.to_string()).unwrap_or_default();
        ui.horizontal(|ui| {
            let label = if f.mandatory {
                format!("{} *", f.label)
            } else {
                f.label.clone()
            };
            let l = ui.label(label);
            let changed = if f.selection.is_empty() {
                crate::widgets::kept_line(ui, (spot, &f.name), &l, &mut text)
            } else {
                let mut changed = false;
                egui::ComboBox::from_id_salt(("bld_field", spot, &f.name))
                    .selected_text(text.clone())
                    .show_ui(ui, |ui| {
                        for s in &f.selection {
                            changed |= ui.selectable_value(&mut text, s.clone(), s).clicked();
                        }
                    })
                    .response
                    .labelled_by(l.id);
                changed
            };
            if changed {
                let (spot, name) = (spot.clone(), f.name.clone());
                self.answer(move |c, cfg| cfg.set_value(c, &spot, &name, &text));
            }
        });
    }

    /// The instance's macros: their ticks and structure identifiers (BLD-012, BLD-023).
    fn macros(&mut self, ui: &mut egui::Ui, f: &FormInstance) {
        egui::Grid::new(("bld_macro_grid", &f.spot))
            .striped(true)
            .show(ui, |ui| {
                ui.label("");
                for b in self.blocks {
                    ui.weak(self.i.tr(b.label()));
                }
                ui.end_row();
                for m in &f.macros {
                    let mut on = m.included.unwrap_or(false);
                    let tick = ui.add_enabled(m.toggle, egui::Checkbox::new(&mut on, &m.file));
                    if tick.changed() {
                        let (spot, key) = (f.spot.clone(), m.key.clone());
                        self.answer(move |c, cfg| cfg.include_macro(c, &spot, &key, on));
                    }
                    for b in self.blocks {
                        let key = b.key();
                        if m.fixed.iter().any(|x| x == key) {
                            ui.weak(self.i.tr("fixed"));
                            continue;
                        }
                        let mut text = m.structure.get(key).cloned().unwrap_or_default();
                        let name = format!("{}: {}", m.file, self.i.tr(b.label()));
                        let id = (&f.spot, &m.key, key);
                        if crate::widgets::kept(ui, id, &mut text, |ui, t| {
                            let r = ui.add(egui::TextEdit::singleline(t).desired_width(70.0));
                            crate::widgets::name_control(r, &name)
                        }) {
                            let (spot, at) = (f.spot.clone(), m.key.clone());
                            self.answer(move |c, cfg| {
                                cfg.set_macro_structure(c, &spot, &at, key, &text)
                            });
                        }
                    }
                    ui.end_row();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_user_cannot_reach_authoring_and_generates_from_a_published_library() {
        // BLD-001 AC; BLD-002: the User role sees published versions only.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let store = crate::bld_ui::tests::feeder_library(&mut s, tmp.path());
        // The Designer authors and publishes through the authoring area.
        s.open_generator(Area::Authoring).unwrap();
        s.generator.as_mut().unwrap().store = store.display().to_string();
        assert_eq!(s.authoring_items(Nav::Libraries).unwrap(), ["Machines"]);
        s.generator.as_mut().unwrap().library = Some("Machines".into());
        assert_eq!(
            s.authoring_items(Nav::Kind(TypicalKind::Configurator))
                .unwrap(),
            ["Line"]
        );
        s.authoring_create(Nav::Kind(TypicalKind::Group), "Spare")
            .unwrap();
        s.authoring_duplicate("Spare").unwrap();
        s.authoring_rename(Nav::Kind(TypicalKind::Group), "Spare_1", "Reserve")
            .unwrap();
        s.authoring_delete(Nav::Kind(TypicalKind::Group), "Reserve", "yes")
            .unwrap();
        assert_eq!(
            s.authoring_items(Nav::Kind(TypicalKind::Group)).unwrap(),
            ["Spare"]
        );
        assert_eq!(s.authoring_publish().unwrap(), 1);
        // A User: every right but designing.
        let mut rights: std::collections::BTreeSet<String> = seized_core::rights::NAMED
            .iter()
            .map(|(r, _, _)| r.to_string())
            .collect();
        rights.remove(seized_core::bld::DESIGN_RIGHT);
        s.rights = seized_core::rights::Effective::Some(rights);
        let err = s.open_generator(Area::Authoring).unwrap_err();
        assert!(err.contains("Designer"), "{err}");
        assert!(s.authoring_items(Nav::Libraries).is_err());
        assert!(s.authoring_publish().is_err());
        s.open_generator(Area::Generation).unwrap();
        assert_eq!(
            s.generator_versions("Machines").unwrap(),
            [Pick::Numbered(1)],
            "no editing version"
        );
        assert!(
            s.generator_choose_library("Machines", Pick::Editing)
                .is_err()
        );
        s.generator_choose_library("Machines", Pick::Numbered(1))
            .unwrap();
        // The steps in order: a configurator needs the project first.
        assert!(s.generator_choose_configurator("Line").is_err());
        let target = tmp.path().join("target");
        std::fs::create_dir_all(&target).unwrap();
        s.create_project(&target, "Plant").unwrap();
        s.macros_dir = tmp.path().to_path_buf();
        s.generator_use_open_project().unwrap();
        assert_eq!(s.generator_configurators().unwrap(), ["Line"]);
        s.generator_choose_configurator("Line").unwrap();
        assert_eq!(s.generator.as_ref().unwrap().step, Step::Configure);
        // Two instances answered through the questionnaire.
        s.generator_answer(|c, cfg| cfg.set_instances(c, 0, 2))
            .unwrap();
        let form = s.generator_form().unwrap();
        assert_eq!(form[0].instances.len(), 2);
        assert!(s.generator_generate().is_err(), "Motor is mandatory");
        for (k, m) in ["M1", "M2"].iter().enumerate() {
            s.generator_answer(|c, cfg| cfg.set_value(c, &Spot::of(0, k), "Motor", m))
                .unwrap();
        }
        s.generator_generate().unwrap();
        assert_eq!(s.page_order().len(), 2);
    }
}
