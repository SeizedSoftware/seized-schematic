//! Project management (T1.24; spec PRJ-016, PRJ-017, PRJ-018, PRJ-021): the directories
//! loaded into the project management database and the projects found below them, with
//! open, close, rename, move, delete, remove from management and the Extras commands.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use seized_core::value::Value;
use seized_store::basic_project::{self, CopyScope};
use seized_store::management::ManagedProject;
use seized_store::project_file::{self, OpenMode, ProjectError};

use crate::i18n::I18n;
use crate::state::AppState;

/// The project management window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ManagementUi {
    /// Selected project files; a directory node selects every project below it (PRJ-017).
    pub selected: BTreeSet<PathBuf>,
    /// Text of the Rename field and the Move target field.
    pub rename: String,
    pub move_target: String,
    /// An operation waiting for confirmation, and why it asks (PRJ-018, PRJ-079).
    pub confirm: Option<(Operation, String)>,
    pub message: Option<String>,
    /// Edit mode (PRJ-024): the selected project's text properties being edited.
    pub editing: Option<BTreeMap<String, String>>,
    /// The tab shown for the selected project (PRJ-024).
    pub tab: Tab,
    /// Edit mode of the Structure tab: the selected project's structure being edited
    /// (PRJ-026).
    pub structure: Option<StructureDraft>,
    /// The selected project's data, read for the Statistics and Status tabs.
    pub loaded: Option<Loaded>,
}

/// A project's structure as edited in project management.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureDraft {
    pub path: PathBuf,
    pub edit: Box<crate::info_page::StructureEdit>,
}

/// What project management does to project files (PRJ-018).
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    /// The project and its new name; `overwrite` replaces the project having it.
    Rename {
        path: PathBuf,
        name: String,
        overwrite: bool,
    },
    Move {
        paths: Vec<PathBuf>,
        target: PathBuf,
    },
    Delete(Vec<PathBuf>),
}

impl Operation {
    fn paths(&self) -> &[PathBuf] {
        match self {
            Operation::Rename { path, .. } => std::slice::from_ref(path),
            Operation::Move { paths, .. } | Operation::Delete(paths) => paths,
        }
    }

    /// The button going on with it.
    fn go_on(&self) -> &'static str {
        match self {
            Operation::Rename {
                overwrite: true, ..
            } => "Replace",
            Operation::Rename { .. } => "Rename",
            Operation::Move { .. } => "Move",
            Operation::Delete(_) => "Delete",
        }
    }
}

/// Whether the project at `path` is a subproject, or has subprojects filed off: renamed,
/// moved or deleted, the two would no longer find each other (PRJ-079).
fn has_subproject_link(path: &Path) -> bool {
    use seized_core::working_section as ws;
    let Ok(db) = seized_store::ProjectDb::open(
        &project_file::data_dir_of(path).join(project_file::DB_FILE),
        true,
    ) else {
        return false;
    };
    let layer = seized_store::settings_store::read_project_layer(&db);
    let sections = layer
        .get(ws::SETTING)
        .and_then(seized_core::value::Value::as_text)
        .map(ws::Sections::from_text)
        .unwrap_or_default();
    sections.sections.iter().any(|s| s.subproject > 0)
        || db.load().is_ok_and(|doc| {
            doc.of_class(seized_core::props::class::PROJECT)
                .any(|p| !p.text(crate::subprojects_ui::SUBPROJECT_OF_KEY).is_empty())
        })
}

/// The tabs of a selected project (PRJ-024, PRJ-025, PRJ-036, PRJ-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Properties,
    /// The project's structure schemes (PRJ-026).
    Structure,
    Statistics,
    Status,
    Users,
}

/// A selected project's objects, read from its database without opening it.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub path: PathBuf,
    pub doc: std::rc::Rc<seized_core::object::Document>,
    /// Its project settings (PRJ-026: the Structure tab).
    pub settings: std::rc::Rc<seized_core::settings::LayerValues>,
}

impl PartialEq for Loaded {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

/// The objects and project settings of the project at `path`, read-only (an archived
/// project has none).
fn read_doc(path: &Path) -> Result<Loaded, String> {
    let db = project_file::db_path_of(path).map_err(|e| e.to_string())?;
    let db = seized_store::ProjectDb::open(&db, true).map_err(|e| e.to_string())?;
    let doc = db.load().map_err(|e| e.to_string())?;
    let settings = seized_store::settings_store::read_project_layer(&db);
    Ok(Loaded {
        path: path.to_path_buf(),
        doc: std::rc::Rc::new(doc),
        settings: std::rc::Rc::new(settings),
    })
}

/// The Structure tab of a project in project management (PRJ-026): its page scheme with each
/// block's state and the device scheme of each category, as its settings give them; Edit
/// makes them changeable, Save gives them to the project.
fn structure_tab(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, m: &mut ManagementUi) {
    let Some(loaded) = m.loaded.clone() else {
        ui.weak(i.tr("The project's data cannot be read."));
        return;
    };
    let mut settings = state.settings.clone();
    settings.load_layer(
        seized_core::settings::Layer::Project,
        loaded.settings.as_ref().clone(),
    );
    let edited = m.structure.take().filter(|d| d.path == loaded.path);
    let Some(mut draft) = edited else {
        structure_view(ui, i, &settings);
        if ui.button(i.tr("Edit")).clicked() {
            m.structure = Some(StructureDraft {
                path: loaded.path,
                edit: Box::new(crate::info_page::StructureEdit::of(&settings)),
            });
        }
        return;
    };
    let syntax = seized_core::page::PageStructure::from_settings(&settings)
        .map_or_else(|_| state.page_structure.syntax.clone(), |s| s.syntax);
    let edit = &mut *draft.edit;
    egui::ScrollArea::vertical()
        .id_salt("management_structure")
        .max_height(300.0)
        .show(ui, |ui| {
            crate::info_page::page_structure_ui(
                state,
                ui,
                i,
                edit,
                seized_core::scheme::SchemeOrigin::User,
                &syntax,
                &mut m.message,
            );
            ui.separator();
            ui.strong(i.tr("Devices"));
            crate::info_page::extended_reference_ui(ui, i, &mut edit.extended, true);
            crate::info_page::device_structures_ui(state, ui, i, edit, &settings, &syntax);
        });
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Save")).clicked() {
            // Opened for it unless it is open: every device tag follows (ADR-0023).
            match state.with_project(&draft.path, |s| s.apply_structure(&draft.edit)) {
                Ok(()) => {
                    m.loaded = None;
                    m.message = None;
                    done = true;
                }
                Err(e) => m.message = Some(e),
            }
        }
        done |= ui.button(i.tr("Cancel")).clicked();
    });
    if !done {
        m.structure = Some(draft);
    }
}

fn structure_view(ui: &mut egui::Ui, i: &I18n, settings: &seized_core::settings::Settings) {
    use seized_core::device_structure::{DeviceCategory, DeviceStructures, STRUCTURE_BLOCKS};
    ui.strong(i.tr("Pages"));
    let name = settings.text("project.structure.page_scheme");
    let scheme =
        seized_core::page::PageScheme::parse(&settings.text("project.structure.page_blocks"))
            .unwrap_or_else(|_| seized_core::page::PageScheme::all_identifying());
    egui::Grid::new("management_page_structure")
        .striped(true)
        .show(ui, |ui| {
            ui.label(i.tr("Scheme"));
            ui.label(if name.is_empty() {
                i.tr("(none)").to_string()
            } else {
                name
            });
            ui.end_row();
            for (b, st) in &scheme.blocks {
                ui.label(i.tr(b.label()));
                ui.label(i.tr(st.label()));
                ui.end_row();
            }
        });
    ui.separator();
    ui.strong(i.tr("Devices"));
    let devices = DeviceStructures::from_settings(settings);
    egui::Grid::new("management_device_structure")
        .striped(true)
        .show(ui, |ui| {
            for c in DeviceCategory::ALL {
                ui.label(i.tr(c.label()));
                let scheme = devices.of(c);
                let used: Vec<String> = STRUCTURE_BLOCKS
                    .iter()
                    .filter(|b| scheme.uses(**b))
                    .map(|b| {
                        let label = i.tr(b.label()).to_string();
                        if scheme.identifies(*b) {
                            label
                        } else {
                            format!("({label})")
                        }
                    })
                    .collect();
                ui.label(used.join(", "));
                ui.end_row();
            }
        });
}

/// The Copy project dialog (PRJ-019).
#[derive(Debug, Clone, PartialEq)]
pub struct CopyDialog {
    pub source: PathBuf,
    pub target_dir: String,
    pub target_name: String,
    pub scope: CopyScope,
    pub stamp: crate::backstage::StampOptions,
    pub error: Option<String>,
}

/// Where a loaded directory lives (PRJ-017): on this computer or on a server share.
fn root_kind(dir: &Path) -> &'static str {
    let s = dir.to_string_lossy();
    if s.starts_with("\\\\") || s.starts_with("//") {
        "Server"
    } else {
        "My workstation"
    }
}

impl AppState {
    /// A Copy project dialog for `source`, proposing "<name>_copy" next to it.
    pub fn copy_project_dialog(&self, source: &Path) -> crate::state::Dialog {
        let name = source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        crate::state::Dialog::CopyProject(CopyDialog {
            source: source.to_path_buf(),
            target_dir: source
                .parent()
                .unwrap_or(Path::new("."))
                .display()
                .to_string(),
            target_name: format!("{name}_copy"),
            scope: CopyScope::Entire,
            stamp: crate::backstage::StampOptions::new(self),
            error: None,
        })
    }

    /// Copies a project (PRJ-019), adds the copy to project management when a loaded
    /// directory holds it, and opens the copy.
    pub fn copy_project(&mut self, d: &CopyDialog) -> Result<(), String> {
        let options = d.stamp.options(&self.i18n.clone())?;
        let copy = basic_project::copy_project(
            &d.source,
            Path::new(d.target_dir.trim()),
            d.target_name.trim(),
            d.scope,
            &options,
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let path = copy.path.clone();
        drop(copy);
        if let Ok(mut db) = self.management_db() {
            db.add_project(&path).map_err(|e| e.to_string())?;
        }
        self.open_project_confirmed(&path, OpenMode::Default)?;
        self.status = format!("Copied to {}", path.display());
        Ok(())
    }

    /// Writes edited text properties into a managed project (PRJ-024 Save) and refreshes
    /// its entry. The open project is changed as an undoable edit; another one is opened
    /// exclusively for the moment it takes.
    pub fn management_save_properties(
        &mut self,
        path: &Path,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let lang = self.lang.clone();
        let registry = seized_core::props::PropertyRegistry::shared();
        // The registry decides the type: a property the project does not have yet may be
        // multilingual.
        let multilingual = |k: &str| {
            registry
                .get(seized_core::props::class::PROJECT, k)
                .is_some_and(|d| d.value_type == seized_core::value::ValueType::MlText)
        };
        let value_for = |k: &str, old: Option<&Value>, text: &str| match old {
            Some(Value::MlText(m)) => {
                let mut m = m.clone();
                m.set(lang.clone(), text.trim());
                Value::MlText(m)
            }
            None if multilingual(k) => Value::MlText(seized_core::value::MlText::single(
                lang.clone(),
                text.trim(),
            )),
            _ => Value::Text(text.trim().to_string()),
        };
        if self.project.as_ref().is_some_and(|p| p.path == path) {
            let root = self.project.as_ref().expect("open").root;
            for (k, text) in values {
                let old = self
                    .session()
                    .and_then(|s| s.doc.get(root))
                    .and_then(|o| o.get(k))
                    .cloned();
                let new = value_for(k, old.as_ref(), text);
                if old.as_ref() != Some(&new) {
                    self.set_property(&[root], k, 0, Some(new))?;
                }
            }
        } else {
            // Open beside the current project: changed in its session. Otherwise opened
            // exclusively for the moment it takes.
            let mut closed = None;
            let p = match self.others.iter_mut().find(|o| o.project.path == path) {
                Some(o) => &mut o.project,
                None => closed.insert(
                    project_file::open(path, OpenMode::Exclusive, self.env.as_ref())
                        .map_err(|e| e.to_string())?,
                ),
            };
            let root = p.root;
            let changes: Vec<seized_core::command::Change> = values
                .iter()
                .filter_map(|(k, text)| {
                    let old = p.session.doc.get(root).and_then(|o| o.get(k)).cloned();
                    let new = value_for(k, old.as_ref(), text);
                    (old.as_ref() != Some(&new))
                        .then(|| seized_core::command::Change::set(root, k, new))
                })
                .collect();
            p.session
                .commit("Project properties", changes)
                .map_err(|e| e.to_string())?;
        }
        self.management_db()?
            .add_project(path)
            .map_err(|e| e.to_string())
    }

    /// Loads a directory into project management (PRJ-017), with `below` its subdirectories
    /// too.
    pub fn management_load(&mut self, dir: &Path, below: bool) -> Result<usize, String> {
        self.management_db()?
            .load_directory(dir, below)
            .map_err(|e| e.to_string())
    }

    /// Renames a managed project (PRJ-018). Onto an existing project only with `overwrite`,
    /// which moves that project to the trash first.
    pub fn management_rename(
        &mut self,
        path: &Path,
        new_name: &str,
        overwrite: bool,
    ) -> Result<PathBuf, ProjectError> {
        // PRJ-018: filed-off and archived projects keep their names.
        let state = project_file::read_project_file(path)?.state;
        if matches!(
            state,
            project_file::ProjectState::FiledOff | project_file::ProjectState::Archived
        ) {
            return Err(ProjectError::Protected(state));
        }
        let target = path.parent().unwrap_or(Path::new(".")).join(format!(
            "{}.{}",
            new_name.trim(),
            project_file::PROJECT_EXT
        ));
        if overwrite && target.exists() && target != path {
            project_file::delete(&target, self.env.as_ref())?;
        }
        let new = project_file::rename(path, new_name.trim())?;
        self.management_replace(&[path.to_path_buf(), target], std::slice::from_ref(&new));
        Ok(new)
    }

    /// Moves managed projects into another directory (PRJ-018).
    pub fn management_move(&mut self, paths: &[PathBuf], target: &Path) -> Result<(), String> {
        let mut moved = Vec::new();
        let mut done = Vec::new();
        for p in paths {
            let new = project_file::move_to(p, target).map_err(|e| e.to_string())?;
            done.push(p.clone());
            moved.push(new);
        }
        self.management_replace(&done, &moved);
        Ok(())
    }

    /// Refuses moving the project at `path` to the trash when its state protects it: filed
    /// off, or completed. A reference project is completed by nature; the right to delete
    /// reference projects decides on it, a temporary one needs none (PDAT-041).
    fn check_deletable(&self, path: &Path) -> Result<(), String> {
        let named = |e: String| format!("{}: {e}", path.display());
        let state = project_file::read_project_file(path)
            .map(|f| f.state)
            .map_err(|e| named(e.to_string()))?;
        match state {
            project_file::ProjectState::Completed => {
                let doc = project_file::db_path_of(path)
                    .and_then(|db| Ok(seized_store::ProjectDb::open(&db, true)?.load()?))
                    .map_err(|e| named(e.to_string()))?;
                if !seized_core::revision::is_reference_project(&doc) {
                    return Err(named(ProjectError::Protected(state).to_string()));
                }
                self.check_reference_delete(&doc).map_err(named)
            }
            project_file::ProjectState::FiledOff => {
                Err(named(ProjectError::Protected(state).to_string()))
            }
            _ => Ok(()),
        }
    }

    /// Moves managed projects to the trash (PRJ-018).
    pub fn management_delete(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        // PRJ-002: filed-off and completed projects cannot be deleted here.
        for p in paths {
            self.check_deletable(p)?;
        }
        for p in paths {
            project_file::delete(p, self.env.as_ref()).map_err(|e| e.to_string())?;
        }
        self.management_replace(paths, &[]);
        Ok(())
    }

    /// Updates the database after projects were moved, renamed or deleted.
    fn management_replace(&mut self, old: &[PathBuf], new: &[PathBuf]) {
        let result = self.management_db().and_then(|mut db| {
            db.remove_projects(old).map_err(|e| e.to_string())?;
            for p in new {
                db.add_project(p).map_err(|e| e.to_string())?;
            }
            Ok(())
        });
        if let Err(e) = result {
            self.report_error(format!("Project management database: {e}"));
        }
    }
}

/// Folder nodes of the tree: loaded directory → sub-folders → projects.
#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    projects: Vec<ManagedProject>,
}

fn tree(projects: Vec<ManagedProject>) -> BTreeMap<PathBuf, Folder> {
    let mut roots: BTreeMap<PathBuf, Folder> = BTreeMap::new();
    for p in projects {
        let root = roots.entry(p.directory.clone()).or_default();
        let rel = p
            .path
            .parent()
            .and_then(|d| d.strip_prefix(&p.directory).ok())
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let mut node = root;
        for part in rel.components() {
            node = node
                .folders
                .entry(part.as_os_str().to_string_lossy().into_owned())
                .or_default();
        }
        node.projects.push(p);
    }
    roots
}

fn all_projects(f: &Folder, out: &mut Vec<PathBuf>) {
    out.extend(f.projects.iter().map(|p| p.path.clone()));
    for sub in f.folders.values() {
        all_projects(sub, out);
    }
}

pub fn show(state: &mut AppState, ctx: &egui::Context) {
    if !state.management_open {
        return;
    }
    let i = state.i18n.clone();
    let mut open = true;
    let mut ui_state = std::mem::take(&mut state.management_ui);
    egui::Window::new(i.tr("Project management"))
        .open(&mut open)
        .default_size([820.0, 480.0])
        .show(ctx, |ui| {
            let projects = match state.managed_projects() {
                Ok(projects) => projects,
                Err(e) => {
                    // PRJ-016: without a database, say so and offer to set one up.
                    ui.label(i.tr(&e));
                    ui.horizontal(|ui| {
                        database_button(state, ui, &i);
                        if ui.button(i.tr("Try again")).clicked() {
                            state.management_shown.take();
                        }
                    });
                    return;
                }
            };
            ui.horizontal(|ui| {
                ui.weak(format!("{}: {}", i.tr("Database"), state.management_name()));
                database_button(state, ui, &i);
            });
            ui.separator();
            commands(state, ui, &i, &mut ui_state);
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(320.0);
                    egui::ScrollArea::vertical()
                        .id_salt("management_tree")
                        .max_height(340.0)
                        .show(ui, |ui| {
                            project_tree(state, ui, &i, &mut ui_state, projects.clone())
                        });
                });
                ui.separator();
                ui.vertical(|ui| details(state, ui, &i, &mut ui_state, &projects));
            });
            if let Some(m) = &ui_state.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    state.management_ui = ui_state;
    state.management_open = open;
}

fn database_button(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    if ui.button(i.tr("Project management database…")).clicked() {
        state.dialog = Some(crate::state::Dialog::ManagementDatabase(
            state.management_database_dialog(),
        ));
    }
}

fn commands(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, m: &mut ManagementUi) {
    let selected: Vec<PathBuf> = m.selected.iter().cloned().collect();
    let one = (selected.len() == 1).then(|| selected[0].clone());
    let mut result: Result<(), String> = Ok(());
    ui.horizontal_wrapped(|ui| {
        // Organize (PRJ-018).
        for (label, mode) in [
            ("Open", OpenMode::Default),
            ("Open (exclusive)", OpenMode::Exclusive),
            ("Open (write-protected)", OpenMode::ReadOnly),
        ] {
            if ui
                .add_enabled(one.is_some(), egui::Button::new(i.tr(label)))
                .clicked()
                && let Some(p) = &one
            {
                result = state.open_project(p, mode);
            }
        }
        let is_open = |p: &PathBuf| state.open_projects().any(|o| &o.path == p);
        if ui
            .add_enabled(
                selected.iter().any(is_open),
                egui::Button::new(i.tr("Close")),
            )
            .clicked()
        {
            for p in &selected {
                state.close_path(p);
            }
        }
        if ui
            .add_enabled(one.is_some(), egui::Button::new(i.tr("Copy…")))
            .clicked()
            && let Some(p) = &one
        {
            state.dialog = Some(state.copy_project_dialog(p));
        }
        // Backup (PRJ-049: several projects at once) and restore (PRJ-050).
        if ui
            .add_enabled(!selected.is_empty(), egui::Button::new(i.tr("Back up…")))
            .clicked()
        {
            state.dialog = Some(crate::state::Dialog::Backup(
                state.backup_dialog(selected.clone()),
            ));
        }
        if ui.button(i.tr("Restore…")).clicked() {
            state.dialog = Some(state.restore_dialog());
        }
        // PRJ-017, PRJ-018, PRJ-021: compression, clean-up and master data synchronisation
        // of every selected project.
        if ui
            .add_enabled(!selected.is_empty(), egui::Button::new(i.tr("Compress…")))
            .clicked()
        {
            state.ask_rules_for(crate::compress_ui::Run::Compress, selected.clone());
        }
        if ui
            .add_enabled(!selected.is_empty(), egui::Button::new(i.tr("Clean up…")))
            .clicked()
        {
            state.ask_rules_for(crate::compress_ui::Run::CleanUp, selected.clone());
        }
        // PRJ-010, PRJ-011, PRJ-018: export and import of project exchange files.
        if ui
            .add_enabled(
                selected.len() == 1,
                egui::Button::new(i.tr("Export project…")),
            )
            .clicked()
            && let Some(dir) = state.picker.pick_folder(&state.projects_dir)
        {
            result = state
                .export_project_xml(Some(&selected[0]), &dir)
                .map(|f| state.status = format!("{} {}", i.tr("Exported to"), f.display()));
        }
        if ui.button(i.tr("Import project…")).clicked() {
            state.dialog = Some(crate::state::Dialog::ImportProjectXml(Default::default()));
        }
        // PRJ-023, PRJ-037: customer data and project information of the selected project.
        for (label, complete) in [
            ("Project information (condensed)", false),
            ("Project information (complete)", true),
        ] {
            if ui
                .add_enabled(selected.len() == 1, egui::Button::new(i.tr(label)))
                .clicked()
            {
                result = state
                    .resolve_project(
                        Some(&selected[0].display().to_string()),
                        seized_store::project_file::OpenMode::Default,
                    )
                    .and_then(|_| state.output_project_info(complete))
                    .map(drop);
            }
        }
        if ui
            .add_enabled(
                selected.len() == 1,
                egui::Button::new(i.tr("Read customer data…")),
            )
            .clicked()
        {
            result = state
                .resolve_project(
                    Some(&selected[0].display().to_string()),
                    seized_store::project_file::OpenMode::Default,
                )
                .map(|_| {
                    state.dialog = Some(crate::state::Dialog::CustomerData(
                        crate::project_info_ui::CustomerDialog {
                            target: crate::project_info_ui::CustomerTarget::Customer,
                            address: None,
                            error: None,
                        },
                    ));
                });
        }
        // PRJ-067: the selected project, the incoming one, verified against a comparison
        // project.
        if ui
            .add_enabled(
                selected.len() == 1,
                egui::Button::new(i.tr("Verify project…")),
            )
            .clicked()
        {
            result = state
                .resolve_project(
                    Some(&selected[0].display().to_string()),
                    seized_store::project_file::OpenMode::Default,
                )
                .map(|_| {
                    state.dialog = Some(crate::state::Dialog::Verify(Box::new(
                        state.verify_dialog(),
                    )));
                });
        }
        // AUTO-006, PRJ-021: a scheme run on every selected project in turn.
        if ui
            .add_enabled(
                !selected.is_empty(),
                egui::Button::new(i.tr("Automated processing…")),
            )
            .clicked()
        {
            state.ask_automation(selected.clone());
        }
        if ui
            .add_enabled(
                !selected.is_empty(),
                egui::Button::new(i.tr("Synchronize project master data")),
            )
            .on_hover_text(i.tr("Replace the projects' master data where the system's is newer"))
            .clicked()
        {
            result = state.update_projects(&selected).map(|n| {
                state.status = format!("{n} {}", i.tr("master data item(s) updated"));
            });
        }
        if ui
            .add_enabled(!selected.is_empty(), egui::Button::new(i.tr("Reorganize…")))
            .on_hover_text(i.tr("Shrink the databases of the selected projects"))
            .clicked()
        {
            state.dialog = Some(crate::project_data_ui::reorganize_dialog(selected.clone()));
        }
        if ui
            .add_enabled(!selected.is_empty(), egui::Button::new(i.tr("Delete")))
            .on_hover_text(i.tr("Move the selected projects to the trash"))
            .clicked()
        {
            result = start(state, i, m, Operation::Delete(selected.clone()));
        }
        if ui
            .add_enabled(
                !selected.is_empty(),
                egui::Button::new(i.tr("Remove from project management")),
            )
            .on_hover_text(i.tr("The project files stay where they are"))
            .clicked()
        {
            result = state
                .management_db()
                .and_then(|mut db| db.remove_projects(&selected).map_err(|e| e.to_string()));
            m.selected.clear();
        }
        ui.separator();
        // Extras (PRJ-021).
        if ui.button(i.tr("Update data")).clicked() {
            result = state
                .management_db()
                .and_then(|mut db| db.update().map_err(|e| e.to_string()));
        }
        if ui.button(i.tr("Load directory…")).clicked()
            && let Some(dir) = state.picker.pick_folder(&state.projects_dir)
        {
            result = state.management_load(&dir, true).map(|n| {
                state.status = format!("{n} {}", i.tr("project(s) loaded"));
            });
        }
        if ui.button(i.tr("Output project list…")).clicked()
            && let Some(file) = state.picker.save_file(
                &state.projects_dir,
                "Projects.xml",
                crate::picker::FileKind::Xml,
            )
        {
            result = state
                .management_db()
                .and_then(|db| db.project_list_xml().map_err(|e| e.to_string()))
                .and_then(|xml| std::fs::write(&file, xml).map_err(|e| e.to_string()));
        }
        // PRJ-021: the projects of a project list join project management.
        if ui.button(i.tr("Load project information…")).clicked()
            && let Some(file) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Xml)
        {
            result = std::fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|xml| {
                    let mut db = state.management_db()?;
                    db.load_project_list_xml(&xml).map_err(|e| e.to_string())
                })
                .map(|n| {
                    state.status = format!("{n} {}", i.tr("project(s) loaded"));
                });
        }
        if ui
            .add_enabled(one.is_some(), egui::Button::new(i.tr("Edit directory")))
            .on_hover_text(i.tr("Open the project's folder in the file manager"))
            .clicked()
            && let Some(dir) = one.as_ref().and_then(|p| p.parent())
        {
            state.launch = Some(crate::state::file_url(dir));
        }
    });
    // Rename and Move need a text each.
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New name"));
        ui.add(egui::TextEdit::singleline(&mut m.rename).desired_width(140.0))
            .labelled_by(l.id);
        if ui
            .add_enabled(
                one.is_some() && !m.rename.trim().is_empty(),
                egui::Button::new(i.tr("Rename")),
            )
            .clicked()
            && let Some(p) = &one
        {
            let op = Operation::Rename {
                path: p.clone(),
                name: m.rename.trim().to_string(),
                overwrite: false,
            };
            result = start(state, i, m, op);
        }
        ui.separator();
        let l = ui.label(i.tr("Move to"));
        ui.add(egui::TextEdit::singleline(&mut m.move_target).desired_width(180.0))
            .labelled_by(l.id);
        if ui.button(i.tr("Browse…")).clicked()
            && let Some(dir) = state.picker.pick_folder(&state.projects_dir)
        {
            m.move_target = dir.display().to_string();
        }
        if ui
            .add_enabled(
                !selected.is_empty() && !m.move_target.trim().is_empty(),
                egui::Button::new(i.tr("Move")),
            )
            .clicked()
        {
            let op = Operation::Move {
                paths: selected.clone(),
                target: PathBuf::from(m.move_target.trim()),
            };
            result = start(state, i, m, op);
        }
    });
    if let Some((op, why)) = m.confirm.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().warn_fg_color, why);
            if ui.button(i.tr(op.go_on())).clicked() {
                m.confirm = None;
                result = run(state, i, m, op);
            }
            if ui.button(i.tr("Cancel")).clicked() {
                m.confirm = None;
            }
        });
    }
    // What failed stays readable until something else is clicked.
    if let Err(e) = result {
        m.message = Some(e);
    } else if ui.input(|inp| inp.pointer.any_pressed()) {
        m.message = None;
    }
}

/// Runs `op`, asking first when it takes a subproject or its original apart (PRJ-079).
fn start(
    state: &mut AppState,
    i: &I18n,
    m: &mut ManagementUi,
    op: Operation,
) -> Result<(), String> {
    if let Some(p) = op.paths().iter().find(|p| has_subproject_link(p)) {
        let name = p.file_stem().unwrap_or_default().to_string_lossy();
        let why = i.tr(
            "is a subproject or has subprojects filed off. Renamed, moved or deleted, it can no longer be stored back.",
        );
        m.confirm = Some((op.clone(), format!("{name} {why}")));
        return Ok(());
    }
    run(state, i, m, op)
}

fn run(state: &mut AppState, i: &I18n, m: &mut ManagementUi, op: Operation) -> Result<(), String> {
    match op {
        Operation::Rename {
            path,
            name,
            overwrite,
        } => match state.management_rename(&path, &name, overwrite) {
            Ok(new) => {
                m.selected = BTreeSet::from([new]);
                m.rename.clear();
                Ok(())
            }
            // PRJ-018: renaming onto an existing project asks first.
            Err(ProjectError::Exists(_)) if !overwrite => {
                let why = format!(
                    "{} {name}. {}",
                    i.tr("A project exists named"),
                    i.tr("Replace it (it goes to the trash)?")
                );
                let op = Operation::Rename {
                    path,
                    name,
                    overwrite: true,
                };
                m.confirm = Some((op, why));
                Ok(())
            }
            Err(e) => Err(e.to_string()),
        },
        Operation::Move { paths, target } => {
            m.selected.clear();
            state.management_move(&paths, &target)
        }
        Operation::Delete(paths) => {
            m.selected.clear();
            state.management_delete(&paths)
        }
    }
}

fn project_tree(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    m: &mut ManagementUi,
    projects: Vec<ManagedProject>,
) {
    // Project filter with quick input (PRJ-020).
    let out = crate::filter_ui::selector(ui, i, "projects", &mut state.project_filter);
    crate::filter_ui::apply_selector(state, crate::filter_ui::FilterTarget::Projects, out);
    let fmt = state.display_format();
    let projects: Vec<ManagedProject> = projects
        .into_iter()
        .filter(|p| {
            state
                .project_filter
                .passes(&crate::filter_ui::project_object(p), &fmt)
        })
        .collect();
    if projects.is_empty() {
        ui.weak(i.tr("No projects yet. Use Load directory."));
        return;
    }
    let open: Vec<PathBuf> = state.open_projects().map(|p| p.path.clone()).collect();
    let mut by_kind: BTreeMap<&str, Vec<(PathBuf, Folder)>> = BTreeMap::new();
    for (dir, folder) in tree(projects) {
        by_kind
            .entry(root_kind(&dir))
            .or_default()
            .push((dir, folder));
    }
    let ctrl = ui.input(|inp| inp.modifiers.command);
    for (kind, roots) in by_kind {
        egui::CollapsingHeader::new(i.tr(kind))
            .default_open(true)
            .show(ui, |ui| {
                for (dir, folder) in &roots {
                    folder_node(ui, i, m, &dir.display().to_string(), folder, &open, ctrl);
                }
            });
    }
}

fn folder_node(
    ui: &mut egui::Ui,
    i: &I18n,
    m: &mut ManagementUi,
    label: &str,
    f: &Folder,
    open: &[PathBuf],
    ctrl: bool,
) {
    let header = egui::CollapsingHeader::new(label)
        .id_salt(label)
        .default_open(true)
        .show(ui, |ui| {
            for (name, sub) in &f.folders {
                folder_node(ui, i, m, name, sub, open, ctrl);
            }
            for p in &f.projects {
                let mut text = RichText::new(p.name());
                // Open projects in bold (PRJ-017).
                if open.contains(&p.path) {
                    text = text.strong();
                }
                // PRJ-048: filed-off and archived projects show it.
                let state = seized_store::project_file::read_project_file(&p.path)
                    .map(|f| f.state)
                    .ok();
                if ui
                    .horizontal(|ui| {
                        use seized_store::project_file::ProjectState as S;
                        match state {
                            Some(S::FiledOff) => {
                                crate::icons::badge(
                                    ui,
                                    crate::icons::ui::FILED_OFF,
                                    i.tr("Filed-off project"),
                                );
                            }
                            Some(S::Archived) => {
                                crate::icons::badge(
                                    ui,
                                    crate::icons::ui::ARCHIVED,
                                    i.tr("Archived project"),
                                );
                            }
                            _ => {}
                        }
                        ui.selectable_label(m.selected.contains(&p.path), text)
                    })
                    .inner
                    .on_hover_text(p.path.display().to_string())
                    .clicked()
                {
                    if !ctrl {
                        m.selected.clear();
                    }
                    if !m.selected.remove(&p.path) || !ctrl {
                        m.selected.insert(p.path.clone());
                    }
                }
            }
        });
    // Selecting a directory node selects every project below it (PRJ-017).
    if header.header_response.secondary_clicked() || header.header_response.double_clicked() {
        let mut all = Vec::new();
        all_projects(f, &mut all);
        m.selected = all.into_iter().collect();
    }
}

/// The selected project's properties (PRJ-024): read-only in view mode; Edit makes the
/// text properties editable and Save writes them into the project.
fn details(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    m: &mut ManagementUi,
    projects: &[ManagedProject],
) {
    let fmt = state.display_format();
    match m.selected.len() {
        0 => {
            ui.weak(i.tr("Select a project."));
        }
        1 => {
            let path = m.selected.iter().next().expect("one").clone();
            let Some(p) = projects.iter().find(|p| p.path == path) else {
                return;
            };
            ui.label(RichText::new(p.name()).strong());
            ui.weak(p.path.display().to_string());
            ui.horizontal(|ui| {
                for (t, label) in [
                    (Tab::Properties, "Properties"),
                    (Tab::Structure, "Structure"),
                    (Tab::Statistics, "Statistics"),
                    (Tab::Status, "Status"),
                    (Tab::Users, "Users"),
                ] {
                    ui.selectable_value(&mut m.tab, t, i.tr(label));
                }
            });
            if m.tab != Tab::Properties {
                if m.loaded.as_ref().is_none_or(|l| l.path != path) {
                    m.loaded = read_doc(&path).ok();
                }
                let doc = m.loaded.as_ref().map(|l| l.doc.clone());
                if m.tab == Tab::Structure {
                    structure_tab(state, ui, i, m);
                    return;
                }
                match (m.tab, doc) {
                    (Tab::Users, _) => {
                        let users = project_file::present_users(&path).unwrap_or_default();
                        crate::info_page::users_view(ui, i, &users);
                    }
                    (_, None) => {
                        ui.weak(i.tr("The project's data cannot be read."));
                    }
                    (Tab::Statistics, Some(doc)) => {
                        let stats = crate::info_page::statistics_of(&doc);
                        crate::info_page::statistics_view(state, ui, &stats);
                    }
                    (_, Some(doc)) => {
                        crate::check_ui::status_view(ui, i, &state.display_format(), &doc);
                    }
                }
                return;
            }
            // PRJ-002: the state the project file records.
            if let Ok(f) = seized_store::project_file::read_project_file(&p.path) {
                use seized_store::project_file::ProjectState as S;
                let label = match f.state {
                    S::Normal => "Standard project",
                    S::Revision => "Revision project",
                    S::Completed => "Completed project",
                    S::Archived => "Archived project",
                    S::FiledOff => "Filed-off project",
                };
                ui.label(i.tr(label));
            }
            let registry = seized_core::props::PropertyRegistry::shared();
            let editable = |k: &str, v: &Value| {
                matches!(v, Value::Text(_) | Value::MlText(_))
                    && !registry
                        .get(seized_core::props::class::PROJECT, k)
                        .is_some_and(|d| d.read_only)
            };
            egui::Grid::new("management_props")
                .striped(true)
                .show(ui, |ui| {
                    for (k, v) in &p.properties {
                        let l = ui.label(crate::property_panel::class_label(k));
                        match m.editing.as_mut().and_then(|e| e.get_mut(k)) {
                            Some(text) => {
                                ui.text_edit_singleline(text).labelled_by(l.id);
                            }
                            None => {
                                ui.label(v.display(&fmt));
                            }
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| match &m.editing {
                None => {
                    if ui.button(i.tr("Edit")).clicked() {
                        m.editing = Some(
                            p.properties
                                .iter()
                                .filter(|(k, v)| editable(k, v))
                                .map(|(k, v)| (k.clone(), v.display(&fmt)))
                                .collect(),
                        );
                    }
                }
                Some(values) => {
                    if ui.button(i.tr("Save")).clicked() {
                        let values = values.clone();
                        match state.management_save_properties(&path, &values) {
                            Ok(()) => m.editing = None,
                            Err(e) => m.message = Some(e),
                        }
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        m.editing = None;
                    }
                }
            });
        }
        n => {
            ui.label(format!("{n} {}", i.tr("projects selected")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn filed_off_projects_are_kept_and_closed_projects_counted() {
        // PRJ-002, PRJ-018: a filed-off project cannot be renamed or deleted from here.
        // PRJ-025: the statistics of a selected project, read without opening it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.set_setting(
            "project.structure.page_scheme",
            seized_core::value::Value::Text("Mine".into()),
        )
        .unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        let loaded = read_doc(&path).unwrap();
        let stats = crate::info_page::statistics_of(&loaded.doc);
        assert_eq!(stats.total, 1);
        // PRJ-026: the Structure tab reads the project's own settings.
        assert_eq!(
            loaded.settings.get("project.structure.page_scheme"),
            Some(&seized_core::value::Value::Text("Mine".into()))
        );
        project_file::set_state(&path, project_file::ProjectState::FiledOff).unwrap();
        assert!(matches!(
            s.management_rename(&path, "Q", false),
            Err(ProjectError::Protected(
                project_file::ProjectState::FiledOff
            ))
        ));
        assert!(s.management_delete(std::slice::from_ref(&path)).is_err());
        assert!(path.exists());
    }

    #[test]
    fn selected_projects_are_compressed() {
        // PRJ-017 AC: projects selected in project management are compressed, each opened
        // for it and closed again; the open project stays current.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let mut paths = Vec::new();
        for name in ["A", "B"] {
            s.create_project(tmp.path(), name).unwrap();
            let root = s.project.as_ref().unwrap().root;
            let layers = seized_core::layers::Layers::of(&s.session().unwrap().doc);
            let from = layers.get(seized_core::layers::GRAPHICS).unwrap().clone();
            let (_, c) = seized_core::layers::create(&layers, root, &from);
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit_system("layer", c)
                .unwrap();
            paths.push(s.project.as_ref().unwrap().path.clone());
        }
        s.close_path(&paths[0]);
        let mut values = BTreeMap::new();
        values.insert("general.layers".to_string(), Value::Bool(true));
        let report = s
            .run_rules_on(
                &paths,
                crate::compress_ui::Run::Compress,
                "Default",
                &values,
            )
            .unwrap();
        assert_eq!(report, [("Unused layers", 2)]);
        assert_eq!(
            s.project.as_ref().unwrap().path,
            paths[1],
            "B stays current"
        );
        assert_eq!(s.open_projects().count(), 1, "A is closed again");
    }

    #[test]
    fn the_structure_of_a_closed_project_is_changed() {
        // PRJ-026: opened for the change and closed again; its device tags follow, the open
        // project keeps its own structure.
        use seized_core::device_structure::DeviceCategory;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "A").unwrap();
        let a = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.create_project(tmp.path(), "B").unwrap();
        let before = crate::info_page::StructureEdit::of(&s.settings);
        let mut edit = before.clone();
        let other = s
            .device_schemes
            .iter()
            .filter_map(|d| crate::state::device_scheme_of(d).ok())
            .find(|d| d != before.devices.of(DeviceCategory::General))
            .unwrap();
        edit.devices.set(DeviceCategory::General, other.clone());
        s.with_project(&a, |s| s.apply_structure(&edit)).unwrap();
        assert!(!crate::info_page::StructureEdit::of(&s.settings).differs(&before));
        assert_eq!(s.open_projects().count(), 1);
        let mut settings = s.settings.clone();
        let loaded = read_doc(&a).unwrap();
        settings.load_layer(
            seized_core::settings::Layer::Project,
            loaded.settings.as_ref().clone(),
        );
        let now = crate::info_page::StructureEdit::of(&settings);
        assert_eq!(now.devices.of(DeviceCategory::General), &other);
    }
}
