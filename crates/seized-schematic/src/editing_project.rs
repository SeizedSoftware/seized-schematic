//! Editing projects (ADR-0027, ADR-0075): the symbol and form editors open master data as
//! pages of a project of their own beside the real one, with the real project's settings,
//! so editing never touches the real project, and the real project is current again when
//! the editor closes.

use std::path::{Path, PathBuf};

use seized_core::settings::Layer;

use crate::state::AppState;

impl AppState {
    /// Creates the editing project `name` in `dir` (emptied first: one left behind by a crash
    /// is of no use), with the open project's settings, and makes it current; its path and
    /// the real project's. The editing project stays out of the recent projects.
    pub(crate) fn create_editing_project(
        &mut self,
        dir: &Path,
        name: &str,
        why: &str,
    ) -> Result<(PathBuf, PathBuf), String> {
        let real = self
            .project
            .as_ref()
            .ok_or_else(|| format!("Open a project first: {why}"))?
            .path
            .clone();
        let values = self.settings.layer_values(Layer::Project);
        // EDT-058: the real project's user-defined properties, for placeholders and fields
        // to use and for saved forms and plot frames to carry.
        let properties: Vec<_> = self
            .session()
            .map(|s| seized_core::user_properties::all(&s.doc))
            .unwrap_or_default();
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let creator = self.editor();
        let p = seized_store::project_file::create_as(dir, name, &creator, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        let editing = p.path.clone();
        self.open_project_quietly(p);
        let settled = self
            .take_project_settings(values)
            .and_then(|()| self.take_user_properties(&properties));
        if let Err(e) = settled {
            let _ = self.close_editing_project(&editing, &real, dir);
            return Err(e);
        }
        Ok((editing, real))
    }

    /// The current (editing) project takes the definitions `properties`.
    fn take_user_properties(
        &mut self,
        properties: &[seized_core::user_properties::UserProperty],
    ) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let root = doc
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .ok_or("No project")?
            .id;
        let mut changes = Vec::new();
        for up in properties {
            changes.push(seized_core::user_properties::create(doc, root, up)?.1);
        }
        p.session
            .commit_system("Properties", changes)
            .map_err(|e| e.to_string())
    }

    /// The current (editing) project takes `values` as its project settings.
    fn take_project_settings(
        &mut self,
        values: seized_core::settings::LayerValues,
    ) -> Result<(), String> {
        self.settings.load_layer(Layer::Project, values);
        if let Some(p) = &self.project {
            let mut db =
                seized_store::ProjectDb::open(&p.db_path(), false).map_err(|e| e.to_string())?;
            seized_store::settings_store::save_project_layer(
                &mut self.settings,
                &mut db,
                self.env.now(),
            )
            .map_err(|e| e.to_string())?;
        }
        self.apply_settings();
        Ok(())
    }

    /// Closes editing project `editing`, makes `real` current again and removes `dir`.
    pub(crate) fn close_editing_project(
        &mut self,
        editing: &Path,
        real: &Path,
        dir: &Path,
    ) -> Result<(), String> {
        if self.project.as_ref().is_none_or(|p| p.path != editing) {
            self.make_current(editing)?;
        }
        self.close_project();
        if self.project.as_ref().is_none_or(|p| p.path != real) {
            let _ = self.make_current(real);
        }
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
