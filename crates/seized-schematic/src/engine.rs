//! The engine for programs without a main frame (API-016, ADR-0101).
//!
//! ```no_run
//! let mut engine = seized_schematic::engine::Engine::init("")?;
//! engine.open_project(std::path::Path::new("plant.ssch"))?;
//! println!("{} pages", engine.pages()?.len());
//! engine.exit();
//! # Ok::<(), String>(())
//! ```
//!
//! Conventions (API-019): every object is an [`ObjectRef`] with its class and a textual
//! id; properties are read and written by registry key (or a user-defined property's
//! name) and index, as text the property grid would show and accept; lengths and
//! coordinates are millimetres.

use std::path::{Path, PathBuf};

pub use seized_core::action::ActionContext;
use seized_core::object::ObjectId;
use seized_geom::Point;
pub use seized_store::project_file::OpenMode;
use seized_store::project_file::SystemEnv;
use seized_store::settings_store::{self, ConfigDirs};

use crate::state::AppState;

pub use crate::cloud_ui::Connection;
pub use seized_core::PageType;

/// Where a window or symbol macro goes (API-022 move kind).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    /// Its handle at this point.
    To(Point),
    /// This far from where it lay on the page it was saved from; refused for macros saved
    /// before that place was recorded.
    By(Point),
}

/// An open project (API-020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectHandle {
    pub path: PathBuf,
}

/// A stored object (API-019): its class and its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectRef {
    id: ObjectId,
    pub class: String,
}

impl ObjectRef {
    /// The object's textual id, as selection identifiers carry it.
    pub fn id(&self) -> String {
        self.id.to_string()
    }
}

/// The engine: projects and their data without a window (API-016). It is used through
/// `&mut`, which gives the exclusive access API-016's locking step stands for, and ends
/// with [`Engine::exit`].
pub struct Engine {
    /// Boxed: the application state is tens of kilobytes, and every caller holding an engine
    /// by value would otherwise carry it in its stack frame.
    state: Box<AppState>,
}

impl Engine {
    /// Starts the engine with the user's settings, as the desktop application starts.
    /// `modifier` names a configuration below the configuration folder (API-016's
    /// application modifier); empty for the standard one. Settings that cannot be read are
    /// reported and left at their defaults.
    pub fn init(modifier: &str) -> Result<Self, String> {
        // ADR-0200: the configuration folder of the program's startup file, as the desktop's.
        let startup = crate::read_startup(&[]).unwrap_or_default();
        let system = crate::state::config_dirs(&startup);
        let config = if modifier.is_empty() {
            system
        } else if Path::new(modifier).components().count() == 1 {
            ConfigDirs::at(system.root.join(modifier))
        } else {
            return Err(format!("'{modifier}' is not a configuration name"));
        };
        Ok(Self::with_state(AppState::with_config(
            Box::new(SystemEnv),
            config,
        )))
    }

    /// [`Engine::init`] with the configuration (the company, station and user settings)
    /// kept in folder `root`: a program's own, apart from the user's.
    pub fn init_in(root: &Path) -> Self {
        Self::with_state(AppState::with_config(
            Box::new(SystemEnv),
            ConfigDirs::at(root),
        ))
    }

    fn with_state(mut state: AppState) -> Self {
        let warnings = settings_store::load_file_layers(
            &mut state.settings,
            &state.config,
            state.env.as_ref(),
        );
        for w in warnings {
            state.report_error(format!("Settings: {w}"));
        }
        state.apply_settings();
        state.begin_seats(&crate::seats::Start {
            silent: true,
            ..Default::default()
        });
        state.restore_scripts();
        state.restore_plugins();
        state.register_new_addons();
        Self {
            state: Box::new(state),
        }
    }

    /// The key store a job server of this configuration answers over HTTPS with (ECA-013), and
    /// its password.
    pub fn job_server_key_store(&self) -> Result<(PathBuf, String), String> {
        self.state.job_server_key_store()
    }

    /// Ends the engine. Open projects are closed; their data is already stored.
    pub fn exit(self) {}

    /// What went wrong without failing a call (settings that could not be read, …).
    pub fn messages(&self) -> &[String] {
        &self.state.errors
    }

    /// Creates the project `link` (its project file) from `template`, a basic project or a
    /// project backup, and opens it (API-020). Path variables are expanded.
    pub fn create_project(
        &mut self,
        link: &Path,
        template: &Path,
    ) -> Result<ProjectHandle, String> {
        let link = self.expanded(link)?;
        let template = self.expanded(template)?;
        let (dir, name) = split_link(&link)?;
        let options = seized_store::basic_project::CreateOptions::default();
        self.state
            .create_project_from_basic(&dir, &name, &template, &options)?;
        self.opened()
    }

    /// Opens the project `link` and makes it current (API-020). Path variables are expanded.
    pub fn open_project(&mut self, link: &Path) -> Result<ProjectHandle, String> {
        self.open_project_as(link, OpenMode::Default)
    }

    /// [`Engine::open_project`] in open mode `mode` (AUTO-018).
    pub fn open_project_as(
        &mut self,
        link: &Path,
        mode: OpenMode,
    ) -> Result<ProjectHandle, String> {
        let link = self.expanded(link)?;
        self.state.open_project(&link, mode)?;
        self.opened()
    }

    /// Draws the project in backup `backup` for the web viewer into `out` (ADR-0304).
    pub fn viewer_form(&mut self, backup: &Path, out: &Path) -> Result<(), String> {
        use seized_store::backup;
        let work = crate::cloud_ui::WorkDir::new()?;
        let info = backup::read_info(backup).map_err(|e| e.to_string())?;
        let env = self.state.env.as_ref();
        let project = backup::restore(backup, work.path(), &info.project, false, env)
            .map_err(|e| e.to_string())?;
        let path = project.path.clone();
        drop(project);
        self.open_project(&path)?;
        let written = self.state.write_viewer_form(out);
        self.state.close_path(&path);
        written
    }

    /// Draws macro files `files` for the parts catalog portal into `out` (CLD-042): the
    /// variants of window and symbol macros as pages, those of 3D macros as models.
    pub fn macro_form(&mut self, files: &[PathBuf], out: &Path) -> Result<(), String> {
        crate::viewer_publish::write_form(&self.state.macro_form(files)?, out)
    }

    /// Runs action `id` as the command line runs it (AUTO-008, ADR-0101): `project` and
    /// `mode` in `context` open a project first; no dialog is shown, and an action that
    /// needs one fails. Results come back in `context`.
    pub fn execute(&mut self, id: &str, context: &mut ActionContext) -> Result<(), String> {
        let result = self.state.run_command_line(id, context, true);
        if let Some(p) = self.state.project.as_mut() {
            p.session.history.limit = 1;
        }
        result
    }

    /// Generates configuration file `g.file` from a generator library into project
    /// `g.project` (BLD-025): an existing project is generated into, unless `g.overwrite`
    /// makes it afresh from `g.template`; a project that does not exist yet is created from
    /// it. The run is one step, taken back whole when it fails. The messages of the run.
    pub fn generate(&mut self, g: &Generation<'_>) -> Result<Vec<String>, String> {
        let link = self.expanded(g.project)?;
        let exists = link.exists();
        if exists && !g.overwrite {
            self.state.open_project(&link, OpenMode::Default)?;
        } else {
            let template = g
                .template
                .ok_or_else(|| format!("Give a template to create {}", link.display()))?;
            if exists {
                if self.state.project.as_ref().is_some_and(|p| p.path == link) {
                    self.state.close_project();
                }
                seized_store::project_file::delete(&link, self.state.env.as_ref())
                    .map_err(|e| e.to_string())?;
            }
            self.create_project(&link, template)?;
        }
        // The whole history of the run, so a failure takes all of it back.
        if let Some(p) = self.state.project.as_mut() {
            p.session.history.limit = usize::MAX;
        }
        let result = self
            .state
            .generate_from_file(g.store, g.library, g.version, g.file);
        self.opened()?;
        result
    }

    /// [`Engine::generate`] into project `name` of folder `folder` (names joined by `/`) of
    /// the organization's data management (BLD-025): the stored project is fetched, generated
    /// into and stored again; `g.project` is not read. A run that fails stores nothing.
    pub fn generate_in_storage(
        &mut self,
        g: &Generation<'_>,
        c: &Connection,
        folder: &str,
        name: &str,
    ) -> Result<Vec<String>, String> {
        use seized_store::backup;
        use seized_store::project_file::PROJECT_EXT;
        let client = self.state.cloud_client(c)?;
        let folders = client.folders()?;
        let mut at = None;
        for part in folder.split('/').map(str::trim).filter(|p| !p.is_empty()) {
            let below = |f: &&seized_core::cloud::Folder| f.parent == at && f.name == part;
            let found = folders.iter().find(below);
            at = Some(
                found
                    .map(|f| f.id.clone())
                    .ok_or_else(|| format!("There is no folder {folder}"))?,
            );
        }
        let folder = at.ok_or("Name the folder of the data management")?;
        let work = crate::cloud_ui::WorkDir::new()?;
        let project = work.path().join(format!("{name}.{PROJECT_EXT}"));
        // The name becomes a file's: nothing outside the working folder.
        if name.trim().is_empty() || project.parent() != Some(work.path()) {
            return Err(format!("'{name}' is no project name"));
        }
        let stored = format!("{name}.{}", backup::BACKUP_EXT);
        let item = client
            .items()?
            .into_iter()
            .find(|i| i.folder == folder && i.name == stored && i.format.is_none());
        if let Some(item) = item.filter(|_| !g.overwrite) {
            let copy = work.path().join("stored");
            client.download(&item.id, &copy)?;
            backup::restore(&copy, work.path(), name, false, self.state.env.as_ref())
                .map(drop)
                .map_err(|e| e.to_string())?;
        }
        let result = self
            .generate(&Generation {
                project: &project,
                ..*g
            })
            .and_then(|messages| {
                self.state.cloud_upload_project(c, &folder, false)?;
                Ok(messages)
            });
        // The working folder goes away with this call.
        self.state.close_project();
        result
    }

    /// Generates from a library somebody shared on the server (ADR-0309): what `g` names, into
    /// project archive `out`. The messages of the run. Scripts and layout spaces are the
    /// desktop program's: a script would run on the server.
    pub fn generate_shared(
        &mut self,
        g: &SharedGeneration<'_>,
        out: &Path,
    ) -> Result<Vec<String>, String> {
        use seized_core::{bld::Role, bld_share as share};
        use seized_store::{backup, bld_package, project_file};
        let failed = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        let work = crate::cloud_ui::WorkDir::new()?;
        let macros = work.path().join("macros");
        let package = std::fs::File::open(g.package).map_err(|e| failed(g.package, e))?;
        let (lib, _) = bld_package::unpack(package, &macros, true)?;
        let answers = std::fs::read(g.answers).map_err(|e| failed(g.answers, e))?;
        let answers = serde_json::from_slice(&answers)
            .map_err(|e| format!("{}: {e}", g.answers.display()))?;
        let (settings, content) = lib.open(share::pick(g.version), Role::Designer)?;
        share::check_answers(content, &answers)?;
        if share::desktop_only(content, &answers.configurator) {
            return Err("The configurator makes layout spaces or runs scripts".into());
        }
        let plan = seized_core::bld_plan::plan(content, &answers, settings.ladder_logic)?;
        let dir = work.path().join("projects");
        std::fs::create_dir_all(&dir).map_err(|e| failed(&dir, e))?;
        let link = dir.join(format!("{}.{}", g.name, project_file::PROJECT_EXT));
        // The name becomes a file's: nothing outside the working folder.
        if g.name.trim().is_empty() || link.parent() != Some(&*dir) {
            return Err(format!("'{}' is no project name", g.name));
        }
        let env = self.state.env.as_ref();
        match (g.project, g.template) {
            (Some(stored), _) => {
                drop(backup::restore(stored, &dir, g.name, false, env).map_err(|e| e.to_string())?)
            }
            (None, Some(template)) => drop(self.create_project(&link, template)?),
            (None, None) => {
                drop(project_file::create(&dir, g.name, env).map_err(|e| e.to_string())?)
            }
        }
        self.open_project(&link)?;
        let own = std::mem::replace(&mut self.state.macros_dir, macros);
        let done = self.state.apply_generation_plan(&plan);
        self.state.macros_dir = own;
        let packed = done.and_then(|messages| {
            self.state.back_up_open_project(out)?;
            Ok(messages)
        });
        self.state.close_path(&link);
        packed
    }

    /// Runs configurator command `command` on model file `model` with positional `args`
    /// (ADR-0176), as a sequence action calls it; the model is saved when the command
    /// succeeded and changed it, and left untouched when it failed.
    pub fn run_config(
        &mut self,
        model: &Path,
        command: &str,
        args: &[String],
    ) -> Result<(), String> {
        let model = self.expanded(model)?;
        self.state.open_config_model(&model)?;
        let args: Vec<seized_core::config_component::Datum> = args
            .iter()
            .map(|a| seized_core::config_component::Datum::Str(a.clone()))
            .collect();
        let result = self.state.run_config_command(command, &args);
        let dirty = self.state.config_model_dirty();
        let saved = match (&result, dirty) {
            (Ok(()), true) => self.state.save_model(),
            _ => Ok(()),
        };
        self.state.config_workbench = None;
        result.and(saved)
    }

    /// Runs job definition `definition` (ADR-0178), as started by incoming file `file`.
    pub fn run_job(
        &mut self,
        definition: &Path,
        file: Option<&Path>,
    ) -> Result<crate::config_jobs::JobReport, String> {
        let definition = self.expanded(definition)?;
        let file = file.map(|f| self.expanded(f)).transpose()?;
        self.state.run_job(
            &definition,
            file.as_deref(),
            None,
            crate::config_jobs::JobStart::default(),
        )
    }

    /// Runs job definition `definition` for a job server (ADR-0199) as `start` says, started
    /// by `file`; a definition without a trigger of its own is filed into `server`'s folders.
    pub fn run_server_job(
        &mut self,
        definition: &Path,
        file: Option<&Path>,
        server: &crate::config_jobs::ServerFolders,
        start: crate::config_jobs::JobStart,
    ) -> Result<crate::config_jobs::JobReport, String> {
        let definition = self.expanded(definition)?;
        let file = file.map(|f| self.expanded(f)).transpose()?;
        self.state
            .run_job(&definition, file.as_deref(), Some(server), start)
    }

    /// One scan of job definitions folder `dir` (ECC-039, ECA-010).
    pub fn scan_jobs(
        &mut self,
        dir: &Path,
        server: &crate::config_jobs::ServerFolders,
    ) -> Vec<Result<crate::config_jobs::JobReport, String>> {
        self.state.scan_jobs(dir, server)
    }

    fn opened(&mut self) -> Result<ProjectHandle, String> {
        let p = self.state.project.as_mut().ok_or("no project is open")?;
        // No undo offline: one step is kept, so long loops hold no history (API-019).
        p.session.history.limit = 1;
        Ok(ProjectHandle {
            path: p.path.clone(),
        })
    }

    fn expanded(&self, path: &Path) -> Result<PathBuf, String> {
        settings_store::program_path_vars(
            &self.state.config,
            &self.state.settings,
            self.state.env.as_ref(),
        )
        .expand(&path.to_string_lossy())
        .map(PathBuf::from)
        .map_err(|e| e.to_string())
    }

    fn object(&self, id: ObjectId) -> Result<ObjectRef, String> {
        let doc = &self.state.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the object no longer exists")?;
        Ok(ObjectRef {
            id,
            class: o.class.clone(),
        })
    }

    /// The pages of the current project, in page order.
    pub fn pages(&self) -> Result<Vec<ObjectRef>, String> {
        let order = self
            .state
            .page_index()
            .ok_or("no project is open")?
            .order()
            .to_vec();
        order.into_iter().map(|id| self.object(id)).collect()
    }

    /// Creates a page of `page_type` (API-021). `identifying` gives the parts of its name
    /// only: the structure identifiers of the page structure by property key
    /// (`function_designation`, `location_designation`, …) and the page counter
    /// (`page_name`; the next free one when left out). Describing properties are set
    /// afterwards through [`Engine::set_property`].
    pub fn create_page(
        &mut self,
        page_type: PageType,
        identifying: &[(&str, &str)],
    ) -> Result<ObjectRef, String> {
        let mut structure = self.state.structure_of(None);
        let mut name = None;
        for (key, value) in identifying {
            if *key == "page_name" {
                name = Some(value.to_string());
                continue;
            }
            let slot = structure
                .iter_mut()
                .find(|(b, _)| b.key() == *key)
                .ok_or_else(|| format!("'{key}' does not identify a page"))?;
            slot.1 = value.to_string();
        }
        let name = name.unwrap_or_else(|| self.state.suggest_page_name(&structure));
        let id = self
            .state
            .create_page_in(&name, page_type, "", &structure)?;
        self.object(id)
    }

    /// Value `index` of property `key` (a registry key, or a user-defined property's name)
    /// of `object`, as the property grid shows it (API-019).
    pub fn property(&self, object: &ObjectRef, key: &str, index: u16) -> Result<String, String> {
        let def = self.state.property_def(&[object.id], key)?;
        Ok(self.state.property_text(&[object.id], &def, index))
    }

    /// Sets value `index` of property `key` of `object` to `value`, parsed as the property
    /// grid parses it (API-019, API-030).
    pub fn set_property(
        &mut self,
        object: &ObjectRef,
        key: &str,
        index: u16,
        value: &str,
    ) -> Result<(), String> {
        let def = self.state.property_def(&[object.id], key)?;
        self.state
            .set_property_text(&[object.id], &def, index, value)
    }

    /// Places variant `variant` (0 for A) of window macro `file` on `page`, its handle at
    /// `point` (API-022); returns the objects placed. Path variables in `file` are
    /// expanded. Macro files keep their elements relative to the handle and not where it
    /// was saved, so there is no placement relative to the original position.
    pub fn place_window_macro(
        &mut self,
        file: &Path,
        variant: u8,
        page: &ObjectRef,
        at: Move,
    ) -> Result<Vec<ObjectRef>, String> {
        self.place(file, seized_core::macros::Kind::Window, variant, page, at)
    }

    /// Places a symbol macro as [`Engine::place_window_macro`] places a window macro.
    pub fn place_symbol_macro(
        &mut self,
        file: &Path,
        variant: u8,
        page: &ObjectRef,
        at: Move,
    ) -> Result<Vec<ObjectRef>, String> {
        self.place(file, seized_core::macros::Kind::Symbol, variant, page, at)
    }

    fn place(
        &mut self,
        file: &Path,
        kind: seized_core::macros::Kind,
        variant: u8,
        page: &ObjectRef,
        at: Move,
    ) -> Result<Vec<ObjectRef>, String> {
        let file = self.expanded(file)?;
        let letter = variant_letter(variant)?;
        let doc = seized_store::macro_file::read(&file)?;
        match seized_core::macros::header(&doc) {
            Some((_, k)) if k == kind => {}
            Some((_, k)) => {
                return Err(format!("{} is a {k:?} macro", file.display()));
            }
            None => return Err(format!("{} is no macro file", file.display())),
        }
        // The macro is stored relative to its handle at the origin (ADR-0086): moving it by
        // the point puts the handle there.
        let point = match at {
            Move::To(p) => p,
            Move::By(d) => {
                let origin = seized_store::macro_file::variants(&file)?
                    .into_iter()
                    .find(|v| v.letter == letter)
                    .and_then(|v| v.origin)
                    .ok_or_else(|| {
                        format!(
                            "{}: saved without its original position; place it at a point",
                            file.display()
                        )
                    })?;
                Point::new(origin.x + d.x, origin.y + d.y)
            }
        };
        let placed = self
            .state
            .unattended(|s| s.place_macro(&file, letter, page.id, point))?;
        placed.into_iter().map(|id| self.object(id)).collect()
    }

    /// Inserts the pages of page macro `file` (API-022) with the names and structure they
    /// were saved with; returns the pages created. Pages of the same name are replaced with
    /// `overwrite` and refused without it.
    pub fn place_page_macro(
        &mut self,
        file: &Path,
        overwrite: bool,
    ) -> Result<Vec<ObjectRef>, String> {
        let file = self.expanded(file)?;
        let before: std::collections::HashSet<ObjectId> =
            self.pages()?.into_iter().map(|p| p.id).collect();
        let mut d = self.state.page_macro_paste(&file, None)?;
        d.overwrite = overwrite;
        self.state.unattended(|s| s.paste_pages(&d))?;
        Ok(self
            .pages()?
            .into_iter()
            .filter(|p| !before.contains(&p.id))
            .collect())
    }

    /// The placeholder object named `name` among `objects` (a macro's placed objects).
    pub fn find_placeholder<'a>(
        &self,
        objects: &'a [ObjectRef],
        name: &str,
    ) -> Option<&'a ObjectRef> {
        let doc = &self.state.session()?.doc;
        objects.iter().find(|o| {
            doc.get(o.id).is_some_and(|x| {
                seized_core::placeholder::is(x)
                    && x.text(seized_core::placeholder::NAME_KEY) == name
            })
        })
    }

    /// Assigns value set `set` of `placeholder` (API-022, MAC-021).
    pub fn apply_value_set(&mut self, placeholder: &ObjectRef, set: &str) -> Result<(), String> {
        let n = self
            .state
            .assign_value_set(&[placeholder.id], set, None, &[])?;
        if n == 0 {
            return Err(format!("the placeholder has no value set '{set}'"));
        }
        Ok(())
    }
}

/// What [`Engine::generate_shared`] works with.
pub struct SharedGeneration<'a> {
    pub package: &'a Path,
    /// The version to generate from, none for the one being edited.
    pub version: Option<u32>,
    /// The answers (`bld_plan::Configuration`) in JSON.
    pub answers: &'a Path,
    /// The project archive to generate into; else a new project from `template`, or empty.
    pub project: Option<&'a Path>,
    pub template: Option<&'a Path>,
    pub name: &'a str,
}

/// What headless generation needs (BLD-025): the library store, library and version (empty:
/// the newest available), the target project file, the template a new project is made from,
/// whether an existing project is made afresh, and the configuration file (XML or XLSX).
#[derive(Clone, Copy)]
pub struct Generation<'a> {
    pub store: &'a Path,
    pub library: &'a str,
    pub version: &'a str,
    pub project: &'a Path,
    pub template: Option<&'a Path>,
    pub overwrite: bool,
    pub file: &'a Path,
}

/// The folder and name of project file `link`.
fn split_link(link: &Path) -> Result<(PathBuf, String), String> {
    let dir = link
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .ok_or_else(|| format!("{} names no folder", link.display()))?;
    let name = link
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .ok_or_else(|| format!("{} names no project", link.display()))?;
    Ok((dir.to_path_buf(), name))
}

fn variant_letter(variant: u8) -> Result<char, String> {
    (variant < 26)
        .then(|| char::from(b'A' + variant))
        .ok_or_else(|| format!("there is no variant {variant} (0 to 25)"))
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_shared_library_is_generated_from_into_project_archives() {
        // BLD-001: what the server has done for the browser (ADR-0309).
        use seized_core::bld_plan::{Configuration, Spot};
        let tmp = tempfile::tempdir().unwrap();
        let mut e = Engine::init_in(&tmp.path().join("config"));
        let store = crate::bld_ui::tests::feeder_library(&mut e.state, tmp.path());
        e.state.close_project();
        let own = e.state.macros_dir.clone();
        let mut lib = seized_store::bld_store::LibraryStore::open(&store)
            .and_then(|st| st.load("Machines"))
            .unwrap()
            .unwrap();
        lib.publish();
        let package = tmp.path().join("library.zip");
        seized_store::bld_package::pack(&lib, tmp.path(), &package).unwrap();
        let answers = tmp.path().join("answers.json");
        let c = &lib.editing;
        let mut given = Configuration::new(c, "Line").unwrap();
        given.set_instances(c, 0, 2).unwrap();
        for k in 0..2 {
            let motor = format!("M{}", k + 1);
            given
                .set_value(c, &Spot::of(0, k), "Motor", &motor)
                .unwrap();
        }
        std::fs::write(&answers, serde_json::to_vec(&given).unwrap()).unwrap();
        let (one, two) = (
            tmp.path().join("one.sschbak"),
            tmp.path().join("two.sschbak"),
        );
        let mut g = SharedGeneration {
            package: &package,
            version: Some(1),
            answers: &answers,
            project: None,
            template: None,
            name: "Plant",
        };
        e.generate_shared(&g, &one).unwrap();
        // Into what came out: the pages of three motors are added.
        given.set_instances(c, 0, 3).unwrap();
        given.set_value(c, &Spot::of(0, 2), "Motor", "M3").unwrap();
        std::fs::write(&answers, serde_json::to_vec(&given).unwrap()).unwrap();
        g.project = Some(&one);
        e.generate_shared(&g, &two).unwrap();
        assert!(!e.state.has_project());
        assert_eq!(e.state.macros_dir, own);
        for (archive, pages) in [(&one, 2), (&two, 5)] {
            let dir = tmp.path().join(format!("restored {pages}"));
            std::fs::create_dir_all(&dir).unwrap();
            let env = e.state.env.as_ref();
            drop(seized_store::backup::restore(archive, &dir, "Plant", false, env).unwrap());
            e.open_project(&dir.join("Plant.ssch")).unwrap();
            assert_eq!(e.pages().unwrap().len(), pages, "{}", archive.display());
            e.state.close_project();
        }
        // The name stays inside the working folder, and only versions there are are used.
        for (name, version) in [("../Plant", Some(1)), ("Plant", Some(7))] {
            (g.name, g.version) = (name, version);
            assert!(e.generate_shared(&g, &two).is_err());
        }
    }

    #[test]
    fn one_call_generates_a_new_project_from_a_template_and_a_configuration_file() {
        // BLD-025 AC: a new project from a template with the given XML configuration;
        // BLD-026: the same from a workbook into the existing project.
        let tmp = tempfile::tempdir().unwrap();
        let mut e = Engine::init_in(&tmp.path().join("config"));
        let store = crate::bld_ui::tests::feeder_library(&mut e.state, tmp.path());
        e.state
            .set_setting(
                crate::macro_ui::DIR_SETTING,
                seized_core::value::Value::Text(tmp.path().display().to_string()),
            )
            .unwrap();
        let template = tmp.path().join("Empty.sschb");
        let empty = tmp.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        e.state.create_project(&empty, "Empty").unwrap();
        seized_store::basic_project::save(
            e.state.project.as_ref().unwrap(),
            &template,
            &Default::default(),
        )
        .unwrap();
        e.state.close_project();
        let xml = tmp.path().join("line.xml");
        std::fs::write(
            &xml,
            "<Configuration typical=\"Line\"><ConfigurationVariables/>\
             <TypicalInstance name=\"Feeder\">\
             <Instance><ConfigurationVariables><ConfigurationVariable name=\"Motor\">M1</ConfigurationVariable></ConfigurationVariables></Instance>\
             <Instance><ConfigurationVariables><ConfigurationVariable name=\"Motor\">M2</ConfigurationVariable></ConfigurationVariables></Instance>\
             </TypicalInstance></Configuration>",
        )
        .unwrap();
        let project = tmp.path().join("out").join("Plant.ssch");
        std::fs::create_dir_all(project.parent().unwrap()).unwrap();
        let mut g = Generation {
            store: &store,
            library: "Machines",
            version: "",
            project: &project,
            template: Some(&template),
            overwrite: false,
            file: &xml,
        };
        e.generate(&g).unwrap();
        assert!(project.is_file());
        assert_eq!(e.pages().unwrap().len(), 2);
        // Into the existing project, from a workbook with a value per instance.
        let rows = vec![
            vec!["Line".to_string()],
            vec!["Feeder".into(), "Motor".into()],
            vec!["Feeder".into(), "M3".into()],
        ];
        let xlsx = tmp.path().join("line.xlsx");
        std::fs::write(
            &xlsx,
            seized_io::list_file::write_xlsx(&[("Configuration", rows)]),
        )
        .unwrap();
        g.file = &xlsx;
        e.generate(&g).unwrap();
        assert_eq!(e.pages().unwrap().len(), 3);
        // Made afresh with overwrite; a mismatching file generates nothing.
        g.overwrite = true;
        e.generate(&g).unwrap();
        assert_eq!(e.pages().unwrap().len(), 1);
        g.overwrite = false;
        std::fs::write(
            &xlsx,
            seized_io::list_file::write_xlsx(&[(
                "Configuration",
                vec![
                    vec!["Line".to_string()],
                    vec!["Colour".into(), "red".into()],
                ],
            )]),
        )
        .unwrap();
        let err = e.generate(&g).unwrap_err();
        assert!(err.contains("Colour"), "{err}");
        assert_eq!(e.pages().unwrap().len(), 1);
        // Into the organization's data management: made from the template, then added to.
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server = std::sync::Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &token);
        client
            .add_folder(&seized_core::cloud::NewFolder {
                parent: None,
                name: "Plants".into(),
            })
            .unwrap();
        e.state.cloud_transport = Some(server);
        let c = crate::cloud_ui::Connection {
            url: "http://127.0.0.1".into(),
            token,
        };
        g.file = &xml;
        for pages in [2, 4] {
            e.generate_in_storage(&g, &c, "Plants", "Plant 7").unwrap();
            let items = client.items().unwrap();
            assert_eq!(items.len(), 1);
            let copy = tmp.path().join("copy.bak");
            client.download(&items[0].id, &copy).unwrap();
            let dir = tmp.path().join(format!("copy{pages}"));
            std::fs::create_dir_all(&dir).unwrap();
            let env = e.state.env.as_ref();
            let path = seized_store::backup::restore(&copy, &dir, "Copy", false, env)
                .map(|p| p.path.clone())
                .unwrap();
            e.open_project(&path).unwrap();
            assert_eq!(e.pages().unwrap().len(), pages);
        }
        for (folder, name) in [("Gone", "Plant 7"), ("", "Plant 7"), ("Plants", "../x")] {
            assert!(e.generate_in_storage(&g, &c, folder, name).is_err());
        }
        // A project to create needs a template.
        g.template = None;
        let other = tmp.path().join("out").join("Other.ssch");
        g.project = &other;
        assert!(e.generate(&g).is_err());
    }
    use super::*;
    use seized_core::action::ActionContext;
    use seized_store::project_file::FixedEnv;

    use crate::state::Dialog;

    fn engine(dir: &Path) -> Engine {
        Engine::with_state(AppState::with_env(
            Box::new(FixedEnv {
                user: "tester".into(),
                host: "box".into(),
            }),
            dir.to_path_buf(),
        ))
    }

    fn project(dir: &Path) -> (Engine, PathBuf) {
        let mut e = engine(dir);
        e.state.create_project(dir, "P").unwrap();
        let path = e.opened().unwrap().path;
        (e, path)
    }

    #[test]
    fn a_program_opens_a_project_and_counts_its_pages() {
        // API-016 acceptance: initialise, open a project, count the pages, exit.
        let tmp = tempfile::tempdir().unwrap();
        let (mut e, path) = project(tmp.path());
        for _ in 0..3 {
            e.create_page(PageType::SchematicMultiLine, &[]).unwrap();
        }
        e.exit();
        let mut e = engine(tmp.path());
        assert_eq!(e.open_project(&path).unwrap().path, path);
        let pages = e.pages().unwrap();
        assert_eq!(pages.len(), 3);
        assert!(
            pages
                .iter()
                .all(|p| p.class == seized_core::props::class::PAGE)
        );
        assert!(e.messages().is_empty(), "{:?}", e.messages());
        e.exit();
    }

    #[test]
    fn a_page_is_created_by_its_identifying_properties() {
        // API-021 acceptance: a multi-line page with plant and location values is named by
        // them; a description set afterwards persists. Describing properties are refused at
        // creation.
        let tmp = tempfile::tempdir().unwrap();
        let (mut e, path) = project(tmp.path());
        let page = e
            .create_page(
                PageType::SchematicMultiLine,
                &[
                    ("function_designation", "PLANT"),
                    ("location_designation", "ROOM"),
                    ("page_name", "7"),
                ],
            )
            .unwrap();
        let full = {
            let doc = &e.state.session().unwrap().doc;
            seized_core::page::PageRef(doc.get(page.id).unwrap()).full_name(&e.state.page_structure)
        };
        assert!(
            full.contains("PLANT") && full.contains("ROOM") && full.ends_with("/7"),
            "{full}"
        );
        e.set_property(&page, "page_description", 0, "Motors")
            .unwrap();
        assert!(matches!(
            e.create_page(PageType::SchematicMultiLine, &[("page_description", "x")]),
            Err(m) if m.contains("does not identify")
        ));
        assert!(e.set_property(&page, "no_such_property", 0, "x").is_err());
        e.exit();
        let mut e = engine(tmp.path());
        e.open_project(&path).unwrap();
        let page = e.pages().unwrap().remove(0);
        assert_eq!(e.property(&page, "page_description", 0).unwrap(), "Motors");
    }

    #[test]
    fn a_long_property_loop_keeps_one_undo_step() {
        // API-019: setting many properties holds no growing history.
        let tmp = tempfile::tempdir().unwrap();
        let (mut e, _) = project(tmp.path());
        let page = e.create_page(PageType::SchematicMultiLine, &[]).unwrap();
        for i in 0..10_000 {
            e.set_property(&page, "page_description", 0, &i.to_string())
                .unwrap();
        }
        assert_eq!(e.property(&page, "page_description", 0).unwrap(), "9999");
        let history = &e.state.session().unwrap().history;
        assert_eq!(history.undo_labels().count(), 1);
    }

    #[test]
    fn a_page_macro_inserts_its_pages() {
        // API-022: page macros are inserted as complete pages.
        let tmp = tempfile::tempdir().unwrap();
        let (mut e, _) = project(tmp.path());
        let pages: Vec<ObjectRef> = (0..2)
            .map(|_| e.create_page(PageType::SchematicMultiLine, &[]).unwrap())
            .collect();
        let file = tmp.path().join("Two.sschpm");
        e.state
            .write_page_macro(
                &pages.iter().map(|p| p.id).collect::<Vec<_>>(),
                &file,
                "Two",
                seized_core::macros::Variant::new('A'),
                false,
            )
            .unwrap();
        // Same names: refused, unless overwriting.
        assert!(e.place_page_macro(&file, false).is_err());
        let replaced = e.place_page_macro(&file, true).unwrap();
        assert_eq!(replaced.len(), 2);
        assert_eq!(e.pages().unwrap().len(), 2);
        for (p, name) in e.pages().unwrap().iter().zip(["10", "11"]) {
            e.set_property(p, "page_name", 0, name).unwrap();
        }
        let added = e.place_page_macro(&file, false).unwrap();
        assert_eq!(added.len(), 2);
        assert_eq!(e.pages().unwrap().len(), 4);
        assert!(e.state.dialog.is_none());
    }

    #[test]
    fn a_placed_macros_placeholder_takes_a_value_set() {
        // API-022 acceptance: place a macro with placeholder "X", apply record "Y"; the
        // placed objects show Y's values.
        let tmp = tempfile::tempdir().unwrap();
        let (mut e, _) = project(tmp.path());
        let reg = crate::actions::build_registry();
        let page = e.create_page(PageType::SchematicMultiLine, &[]).unwrap();
        // The macro: a coil whose function text a placeholder X drives, sets Y and Z.
        let s = &mut e.state;
        s.open_page(page.id);
        let k = s
            .place_symbol(
                page.id,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(page.id);
        s.element_selection.ids = [k].into_iter().collect();
        reg.execute(s, "insert.placeholder", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::Placeholder(mut d)) = s.dialog.take() else {
            panic!("the Placeholder object tab opens")
        };
        d.name = "X".into();
        d.data
            .bind(k, seized_core::function::FUNCTION_TEXT_KEY, 0, "<Power> kW")
            .unwrap();
        for (name, v) in [("Z", "5.5"), ("Y", "11")] {
            d.data.sets.push(seized_core::placeholder::ValueSet {
                name: name.into(),
                values: [("Power".to_string(), v.to_string())].into(),
            });
        }
        s.apply_placeholder_object(&d).unwrap();
        s.element_selection.ids = [k, d.id].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!()
        };
        m.name = "Motor".into();
        m.dir = tmp.path().join("macros").display().to_string();
        s.save_macro(&m, false).unwrap();

        let target = e.create_page(PageType::SchematicMultiLine, &[]).unwrap();
        let file = tmp.path().join("macros").join("Motor.sschwm");
        let placed = e
            .place_window_macro(&file, 0, &target, Move::To(Point::new(100.0, 100.0)))
            .unwrap();
        assert!(e.state.dialog.is_none(), "no dialog is opened");
        let x = e.find_placeholder(&placed, "X").unwrap().clone();
        assert!(e.find_placeholder(&placed, "nothing").is_none());
        e.apply_value_set(&x, "Y").unwrap();
        let coil = placed
            .iter()
            .find(|o| o.class == seized_core::function::CLASS)
            .unwrap();
        assert_eq!(
            e.property(coil, seized_core::function::FUNCTION_TEXT_KEY, 0)
                .unwrap(),
            "11 kW"
        );
        assert!(e.apply_value_set(&x, "W").is_err());
        // Relative to where it was saved: the coil lies there, moved by the offset.
        let moved = e
            .place_window_macro(&file, 0, &target, Move::By(Point::new(8.0, -4.0)))
            .unwrap();
        let at = |e: &Engine, id: ObjectId| {
            let doc = &e.state.session().unwrap().doc;
            doc.get(id)
                .and_then(seized_core::graphics::shape_of)
                .and_then(|s| match s {
                    seized_geom::Shape::Point { at } => Some(*at),
                    _ => None,
                })
                .unwrap()
        };
        let again = moved.iter().find(|o| o.class == coil.class).unwrap();
        let (from, to) = (at(&e, k), at(&e, again.id));
        assert_eq!((to.x - from.x, to.y - from.y), (8.0, -4.0));
        // The wrong kind of macro is refused.
        assert!(
            e.place_symbol_macro(&file, 0, &target, Move::To(Point::new(0.0, 0.0)))
                .is_err()
        );
    }
}
