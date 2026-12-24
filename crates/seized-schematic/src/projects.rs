//! Several projects open at once (T1.28; spec UI-019, PAGE-001).
//!
//! One project is current: commands, settings, schemes and the page structure apply to it.
//! The others stay open beside it with what the navigator needs to show them. Selecting a
//! page of another project (or activating its editor tab) makes that project current; its
//! settings and schemes are loaded as on opening.

use std::path::Path;

use seized_core::object::ObjectId;
use seized_core::page::{self, PageRef, PageStructure};
use seized_core::settings::Layer;
use seized_store::project_file::{OpenMode, OpenProject};

use crate::state::AppState;

/// A project open besides the current one.
pub struct OtherProject {
    pub project: OpenProject,
    /// Its page structure, from its own settings.
    pub structure: PageStructure,
    /// The page selected when it was last current.
    pub selected_page: Option<ObjectId>,
    /// Its project group (UI-046), from its own settings.
    pub group: i64,
}

impl AppState {
    /// Every open project, the current one first.
    pub fn open_projects(&self) -> impl Iterator<Item = &OpenProject> {
        self.project
            .iter()
            .chain(self.others.iter().map(|o| &o.project))
    }

    /// The open project holding object `id`.
    pub fn project_of(&self, id: ObjectId) -> Option<&OpenProject> {
        self.open_projects()
            .find(|p| p.session.doc.get(id).is_some())
    }

    /// A page's full name for its editor tab: of the current project, or prefixed with its
    /// project's name when it belongs to another open project.
    pub fn page_title(&self, id: ObjectId) -> Option<String> {
        if let Some(o) = self.session().and_then(|s| s.doc.get(id)) {
            return Some(PageRef(o).full_name(&self.page_structure));
        }
        self.others.iter().find_map(|o| {
            let page = o.project.session.doc.get(id).map(PageRef)?;
            Some(format!(
                "{}: {}",
                o.project.name(),
                page.full_name(&o.structure)
            ))
        })
    }

    /// Whether every selected page belongs to the current project. Editing commands need
    /// it (PAGE-001: a selection spanning projects allows only open and print).
    pub fn selection_in_one_project(&self) -> bool {
        self.other_selection.is_empty()
    }

    /// Moves the current project among the others and clears what belonged to it on screen.
    pub(crate) fn stash_current(&mut self) {
        if let Some(p) = self.project.take() {
            self.others.push(OtherProject {
                project: p,
                structure: self.page_structure.clone(),
                selected_page: self.selected_page,
                group: self
                    .settings
                    .int(seized_core::project_groups::PROJECT_SETTING),
            });
        }
        self.forget_current();
    }

    /// Clears the state that belongs to the current project: selection, caches keyed by
    /// document revision (another document may have the same revision), project settings.
    fn forget_current(&mut self) {
        self.selected_page = None;
        self.extra_selection.clear();
        self.other_selection.clear();
        self.element_selection = Default::default();
        self.reset_page_index();
        self.nav.reset_cache();
        if let Some(owner) = self.canvas_owner.take() {
            let view = std::mem::take(&mut self.canvas);
            self.canvases.insert(owner, view);
        }
        self.settings.load_layer(Layer::Project, Default::default());
    }

    /// Makes the open project at `path` current (UI-019: the navigator selection decides).
    pub fn make_current(&mut self, path: &Path) -> Result<(), String> {
        if self.project.as_ref().is_some_and(|p| p.path == path) {
            return Ok(());
        }
        let i = self
            .others
            .iter()
            .position(|o| o.project.path == path)
            .ok_or_else(|| format!("{} is not open", path.display()))?;
        let o = self.others.remove(i);
        self.stash_current();
        self.activate(o);
        Ok(())
    }

    /// Makes an open project current again.
    fn activate(&mut self, o: OtherProject) {
        self.load_project_data(&o.project.db_path());
        let doc = &o.project.session.doc;
        self.selected_page = o
            .selected_page
            .filter(|id| doc.get(*id).is_some())
            .or_else(|| {
                page::pages(doc, &self.page_structure)
                    .first()
                    .map(PageRef::id)
            });
        self.status = format!("{}: {}", self.i18n.tr("Current project"), o.project.name());
        self.project = Some(o.project);
        self.apply_settings();
    }

    /// Runs `work` with the project at `path` current: an open one made current, another
    /// opened for it and closed afterwards; the project that was current is again.
    pub fn with_project<T>(
        &mut self,
        path: &Path,
        work: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let current = self.project.as_ref().map(|p| p.path.clone());
        let was_open = self.open_projects().any(|p| p.path == path);
        if was_open {
            self.make_current(path)?;
        } else {
            self.open_project_confirmed(path, OpenMode::Default)?;
        }
        let result = work(self);
        if !was_open {
            self.close_path(path);
        }
        if let Some(c) = current
            && self.open_projects().any(|p| p.path == c)
        {
            self.make_current(&c)?;
        }
        result
    }

    /// Closes the current project; another open project becomes current.
    pub fn close_project(&mut self) {
        if let Err(e) = self.save_edited_macro() {
            self.report_error(e);
        }
        if self.project.is_some() {
            self.fire_event(crate::scripting::PROJECT_CLOSING);
        }
        if let Some(p) = self.project.take() {
            self.status = "Project closed".into();
            self.recent.closed(&p.path, self.env.now());
            drop(p);
            self.save_recent();
        }
        self.forget_current();
        if !self.others.is_empty() {
            let o = self.others.remove(0);
            self.activate(o);
        }
        self.prune_closed_pages();
    }

    /// Closes every open project.
    pub fn close_all_projects(&mut self) {
        while self.project.is_some() {
            self.close_project();
        }
    }

    /// Closes the project at `path` wherever it is open. Returns its mode and whether it was
    /// the current one, or `None` when it was not open.
    pub fn close_path(&mut self, path: &Path) -> Option<(OpenMode, bool)> {
        if let Some(p) = self.project.as_ref().filter(|p| p.path == path) {
            let mode = p.mode;
            self.close_project();
            return Some((mode, true));
        }
        let i = self.others.iter().position(|o| o.project.path == path)?;
        // What was drawn becomes the macro, for which its project has to be the current one.
        if self.edits_macro_in(path) {
            let current = self.project.as_ref().map(|p| p.path.clone());
            let mode = self.others[i].project.mode;
            self.make_current(path).ok()?;
            self.close_project();
            if let Some(c) = current {
                let _ = self.make_current(&c);
            }
            return Some((mode, false));
        }
        self.fire_event(crate::scripting::PROJECT_CLOSING);
        let o = self.others.remove(i);
        let mode = o.project.mode;
        self.recent.closed(&o.project.path, self.env.now());
        drop(o);
        self.save_recent();
        self.prune_closed_pages();
        // Alone again: its project-specific filters are available again (UI-023).
        if self.others.is_empty()
            && let Some(db) = self.project.as_ref().map(OpenProject::db_path)
        {
            self.load_project_data(&db);
        }
        Some((mode, false))
    }

    /// Closes the editor tabs of pages no open project has.
    fn prune_closed_pages(&mut self) {
        let exists = |s: &Self, id: ObjectId| s.project_of(id).is_some();
        let gone: Vec<ObjectId> = crate::dock::page_tabs(&self.dock)
            .into_iter()
            .chain(self.canvases.keys().copied())
            .filter(|id| !exists(self, *id))
            .collect();
        self.canvases.retain(|id, _| !gone.contains(id));
        crate::dock::prune_pages(&mut self.dock, |id| !gone.contains(&id));
    }
}
