//! The project generator's areas (T12.10; spec BLD-001, BLD-002, BLD-023): the authoring
//! area for Designers (navigation by kind, the selection area with its actions, the working
//! section, help and an introductory tour) and the generation area for every role (library
//! and version, project, configurator, then the questionnaire and generation, with the
//! progress overview). Libraries are shared through the organization's data management as
//! library files. What the window does goes through `AppState` methods the tests drive.

use std::path::PathBuf;

use eframe::egui;
use seized_core::bld::{Content, Pick, Role, TypicalKind};
use seized_core::bld_plan::Configuration;
use seized_store::bld_store::{Export, LibraryStore};

use crate::state::AppState;

/// The file ending of library files shared in data management (BLD-006).
pub const LIBRARY_FILE_EXT: &str = "sbldx";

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
    "The working section shows the selected object: its variables, macros or elements.",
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
        let st = LibraryStore::open(&self.generator_store()?).map_err(|e| e.to_string())?;
        let lib = st
            .load(library)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("There is no library {library}"))?;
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
        let st = LibraryStore::open(&self.generator_store()?).map_err(|e| e.to_string())?;
        let lib = st
            .load(&library)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("There is no library {library}"))?;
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
        let lang = self.source_lang().to_string().to_lowercase();
        let lang = lang.split(['_', '-']).next().unwrap_or("en").to_string();
        seized_core::bld_plan::form(&self.generator_content()?, cfg, &lang, g.mandatory_only)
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
                let st = LibraryStore::open(&self.generator_store()?).map_err(|e| e.to_string())?;
                let lib = st
                    .load(&library)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("There is no library {library}"))?;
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

    /// Edits the chosen library's editing state.
    fn author(&self, edit: impl FnOnce(&mut Content) -> Result<(), String>) -> Result<(), String> {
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
                Ok(())
            }
            Nav::Kind(kind) => self.author(|c| seized_core::bld_typicals::create(c, kind, name)),
        }
    }

    /// Duplicates typical `name` of the chosen library (BLD-008).
    pub fn authoring_duplicate(&mut self, name: &str) -> Result<(), String> {
        self.require_authoring()?;
        self.author(|c| seized_core::bld_typicals::duplicate(c, name).map(drop))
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
            Nav::Kind(_) => self.author(|c| seized_core::bld_typicals::rename(c, old, new)),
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
            Nav::Kind(_) => self
                .author(|c| seized_core::bld_typicals::delete(c, name, !confirm.trim().is_empty())),
        }
    }

    /// Publishes the chosen library's editing state as its next version (BLD-005).
    pub fn authoring_publish(&mut self) -> Result<u32, String> {
        self.require_authoring()?;
        let library = self.chosen_library()?;
        let mut st = LibraryStore::open(&self.generator_store()?).map_err(|e| e.to_string())?;
        let mut lib = st
            .load(&library)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("There is no library {library}"))?;
        let n = lib.publish();
        st.save(&library, &lib).map_err(|e| e.to_string())?;
        Ok(n)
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
        .default_size([760.0, 520.0])
        .show(ctx, |ui| {
            header(state, ui, area);
            ui.separator();
            let result = match area {
                Area::Authoring => authoring(state, ui),
                Area::Generation => generation(state, ui),
            };
            if let Err(e) = result
                && let Some(g) = state.generator.as_mut()
            {
                g.messages = vec![e];
            }
            if let Some(g) = state.generator.as_ref() {
                for m in &g.messages {
                    ui.label(m);
                }
            }
        });
    if !open {
        state.generator = None;
    }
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
    let (nav, selected) = {
        let g = state
            .generator
            .as_ref()
            .ok_or("Open the project generator")?;
        (g.nav, g.selected.clone())
    };
    ui.horizontal(|ui| {
        for n in Nav::ALL {
            if ui.selectable_label(nav == n, i.tr(n.label())).clicked()
                && let Some(g) = state.generator.as_mut()
            {
                g.nav = n;
                g.selected = None;
            }
        }
    });
    let items = state.authoring_items(nav).unwrap_or_default();
    let mut request: Request = None;
    ui.columns(2, |cols| {
        let left = &mut cols[0];
        egui::ScrollArea::vertical()
            .id_salt("bld_selection")
            .max_height(320.0)
            .show(left, |ui| {
                for name in &items {
                    let on = selected.as_deref() == Some(name);
                    if ui.selectable_label(on, name).clicked()
                        && let Some(g) = state.generator.as_mut()
                    {
                        g.selected = Some(name.clone());
                        if nav == Nav::Libraries {
                            g.library = Some(name.clone());
                        }
                    }
                }
            });
        if let Some(g) = state.generator.as_mut() {
            let l = left.label(i.tr("Name"));
            left.text_edit_singleline(&mut g.name).labelled_by(l.id);
            let name = g.name.clone();
            left.horizontal(|ui| {
                if ui.button(i.tr("Create")).clicked() {
                    request = Some(Box::new(move |s| s.authoring_create(nav, &name)));
                } else if let Some(sel) = selected.clone() {
                    let n2 = name.clone();
                    if ui.button(i.tr("Rename")).clicked() {
                        let sel = sel.clone();
                        request = Some(Box::new(move |s| s.authoring_rename(nav, &sel, &n2)));
                    }
                    if nav != Nav::Libraries && ui.button(i.tr("Duplicate")).clicked() {
                        let sel = sel.clone();
                        request = Some(Box::new(move |s| s.authoring_duplicate(&sel)));
                    }
                    // Deleting a library asks for its name to be typed in the name field.
                    if ui.button(i.tr("Delete")).clicked() {
                        request = Some(Box::new(move |s| {
                            let confirm = if nav == Nav::Libraries {
                                name
                            } else {
                                sel.clone()
                            };
                            s.authoring_delete(nav, &sel, &confirm)
                        }));
                    }
                    if nav == Nav::Libraries && ui.button(i.tr("Publish")).clicked() {
                        request = Some(Box::new(|s| s.authoring_publish().map(drop)));
                    }
                }
            });
        }
        if nav == Nav::Libraries {
            sharing(state, left, &mut request);
        }
        let right = &mut cols[1];
        working_section(state, right, nav, selected.as_deref());
    });
    if let Some(r) = request {
        if let Some(g) = state.generator.as_mut() {
            g.messages.clear();
        }
        r(state)?;
    }
    Ok(())
}

type Request = Option<Box<dyn FnOnce(&mut AppState) -> Result<(), String>>>;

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
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Folder"));
        ui.text_edit_singleline(&mut g.folder).labelled_by(l.id);
        if ui.button(i.tr("Share")).clicked() {
            let (folder, c) = (g.folder.clone(), c.clone());
            *request = Some(Box::new(move |s| s.share_generator_library(&c, &folder)));
        }
    });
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

/// The working section: what the selected object holds.
fn working_section(state: &AppState, ui: &mut egui::Ui, nav: Nav, selected: Option<&str>) {
    let i = state.i18n.clone();
    let Some(name) = selected else {
        ui.label(i.tr("Select an object"));
        return;
    };
    let Ok(store) = state.generator_store() else {
        return;
    };
    let Ok(Some(lib)) = LibraryStore::open(&store).and_then(|s| {
        s.load(
            &state
                .generator
                .as_ref()
                .and_then(|g| g.library.clone())
                .unwrap_or_default(),
        )
    }) else {
        return;
    };
    match nav {
        Nav::Libraries => {
            ui.label(format!("{}: {}", i.tr("Library"), lib.name));
            ui.label(&lib.description);
            for v in &lib.versions {
                ui.label(format!(
                    "{} {} ({})",
                    i.tr("Version"),
                    v.number,
                    i.tr(if v.published {
                        "published"
                    } else {
                        "unpublished"
                    })
                ));
            }
        }
        Nav::Kind(_) => {
            let Some(t) = lib.editing.typicals.iter().find(|t| t.name == name) else {
                return;
            };
            ui.strong(&t.name);
            ui.label(i.tr("Variables"));
            for v in &t.variables {
                ui.label(format!(
                    "{} ({}){}",
                    v.name,
                    v.ty.label(),
                    if v.mandatory { " *" } else { "" }
                ));
            }
            if !t.macros.is_empty() {
                ui.label(i.tr("Macros"));
                for m in &t.macros {
                    ui.label(format!("{} : {}", m.source.file, m.source.variant));
                }
            }
            if !t.elements.is_empty() {
                ui.label(i.tr("Elements"));
                for e in &t.elements {
                    ui.label(&e.typical);
                }
            }
            if let Some(l) = &t.layout {
                ui.label(format!("{}: {}", i.tr("Layout macro"), l.source.file));
            }
            if let Some(s) = &t.script {
                ui.label(format!("{}: {}", i.tr("Script"), s.file));
            }
        }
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
            for lib in state.generator_libraries().unwrap_or_default() {
                let versions = state.generator_versions(&lib).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(&lib);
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
        }
        Step::Project => {
            ui.label(i.tr("Generate into the open project, or create or open one first."));
            if ui.button(i.tr("Use the open project")).clicked() {
                state.generator_use_open_project()?;
            }
        }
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

/// An edit of the questionnaire's answers, run after the form is drawn.
type Answer = Option<Box<dyn FnOnce(&Content, &mut Configuration) -> Result<(), String>>>;

/// The questionnaire (BLD-023, BLD-024): per element its tick-box, instances and fields.
fn questionnaire(state: &mut AppState, ui: &mut egui::Ui) -> Result<(), String> {
    let i = state.i18n.clone();
    if let Some(g) = state.generator.as_mut() {
        ui.checkbox(&mut g.mandatory_only, i.tr("Mandatory only"));
    }
    let form = state.generator_form()?;
    let mut edit: Answer = None;
    egui::ScrollArea::vertical()
        .id_salt("bld_questionnaire")
        .max_height(320.0)
        .show(ui, |ui| {
            for e in &form {
                ui.horizontal(|ui| {
                    let mut on = e.included;
                    if e.toggle && ui.checkbox(&mut on, &e.element).changed() {
                        let k = e.index;
                        edit = Some(Box::new(move |_, cfg| {
                            cfg.elements[k].include = Some(on);
                            Ok(())
                        }));
                    } else if !e.toggle {
                        ui.strong(&e.element);
                    }
                    if e.instantiable {
                        let n = e.instances.len();
                        let k = e.index;
                        if ui
                            .button("+")
                            .on_hover_text(i.tr("Add an instance"))
                            .clicked()
                        {
                            edit = Some(Box::new(move |c, cfg| cfg.set_instances(c, k, n + 1)));
                        }
                        if n > 1
                            && ui
                                .button("-")
                                .on_hover_text(i.tr("Remove the last instance"))
                                .clicked()
                        {
                            edit = Some(Box::new(move |c, cfg| cfg.set_instances(c, k, n - 1)));
                        }
                    }
                });
                for (n, fields) in e.instances.iter().enumerate() {
                    let title = if e.instantiable {
                        format!("{} {}", e.element, n + 1)
                    } else {
                        e.element.clone()
                    };
                    egui::CollapsingHeader::new(title)
                        .id_salt(("bld_instance", e.index, n))
                        .default_open(true)
                        .show(ui, |ui| {
                            for f in fields {
                                let mut text =
                                    f.value.as_ref().map(|v| v.to_string()).unwrap_or_default();
                                ui.horizontal(|ui| {
                                    let label = if f.mandatory {
                                        format!("{} *", f.label)
                                    } else {
                                        f.label.clone()
                                    };
                                    let l = ui.label(label);
                                    let changed = if f.selection.is_empty() {
                                        ui.text_edit_singleline(&mut text)
                                            .labelled_by(l.id)
                                            .lost_focus()
                                    } else {
                                        let mut changed = false;
                                        egui::ComboBox::from_id_salt((
                                            "bld_field",
                                            e.index,
                                            n,
                                            &f.name,
                                        ))
                                        .selected_text(text.clone())
                                        .show_ui(
                                            ui,
                                            |ui| {
                                                for s in &f.selection {
                                                    changed |= ui
                                                        .selectable_value(&mut text, s.clone(), s)
                                                        .clicked();
                                                }
                                            },
                                        );
                                        changed
                                    };
                                    if changed {
                                        let (k, name) = (e.index, f.name.clone());
                                        let t = text.clone();
                                        edit = Some(Box::new(move |c, cfg| {
                                            cfg.set_value(c, k, n, &name, &t)
                                        }));
                                    }
                                });
                            }
                        });
                }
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
            s.generator_answer(|c, cfg| cfg.set_value(c, 0, k, "Motor", m))
                .unwrap();
        }
        s.generator_generate().unwrap();
        assert_eq!(s.page_order().len(), 2);
    }
}
