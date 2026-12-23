//! Project exchange (PRJ-010, PRJ-011, AUTO-027, AUTO-030): a project exported to a
//! project exchange file and imported from one into a new project, from File, project
//! management and the `export`/`import` actions.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_store::project_file::{OpenMode, PROJECT_EXT};
use seized_store::project_xml;

use crate::i18n::I18n;
use crate::state::AppState;

/// The Import project dialog (PRJ-011).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportDialog {
    pub file: String,
    /// The target project, with its path.
    pub target: String,
    /// Synchronize the parts after the import.
    pub sync_parts: bool,
    pub error: Option<String>,
}

impl AppState {
    /// Exports project `project` (the current one without) into folder `dir` (PRJ-010).
    /// Returns the file written.
    pub fn export_project_xml(
        &self,
        project: Option<&Path>,
        dir: &Path,
    ) -> Result<PathBuf, String> {
        let path = match project {
            Some(p) => p.to_path_buf(),
            None => self
                .project
                .as_ref()
                .ok_or("no project is open")?
                .path
                .clone(),
        };
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let xml = project_xml::export(&path).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = dir.join(format!("{name}.{}", project_xml::EXT));
        std::fs::write(&file, xml).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(file)
    }

    /// Imports exchange file `file` as the new project `target` (a project file path, its
    /// extension optional) and opens it; with `sync_parts` its parts are brought up to the
    /// parts database (PRJ-011). Returns the project's file.
    pub fn import_project_xml(
        &mut self,
        file: &Path,
        target: &Path,
        sync_parts: bool,
    ) -> Result<PathBuf, String> {
        let xml = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
        let name = target
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .ok_or("Name the target project")?;
        let p =
            project_xml::import(&xml, &dir, &name, self.env.as_ref()).map_err(|e| e.to_string())?;
        let path = p.path.clone();
        drop(p);
        self.open_project(&path, OpenMode::Default)?;
        if sync_parts {
            let n = self.update_project_parts()?;
            self.status = format!("{n} {}", self.i18n.tr("part(s) synchronized"));
        }
        Ok(path)
    }

    /// The target an import of `file` gets by default: the projects folder, the file's name.
    pub fn default_import_target(&self, file: &Path) -> PathBuf {
        let name = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.projects_dir.join(format!("{name}.{PROJECT_EXT}"))
    }
}

/// The Import project dialog; true when it closes.
pub fn import_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ImportDialog) -> bool {
    let vars = state.project_path_vars();
    egui::Grid::new("project_import")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("XML file"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut d.file).labelled_by(l.id);
                crate::widgets::path_variable_menu(ui, i, &vars, &mut d.file);
                if ui.button(i.tr("Browse…")).clicked()
                    && let Some(f) = state.picker.open_file(
                        &state.projects_dir,
                        crate::picker::FileKind::ProjectExchange,
                    )
                {
                    if d.target.trim().is_empty() {
                        d.target = state.default_import_target(&f).display().to_string();
                    }
                    d.file = f.display().to_string();
                }
            });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut d.sync_parts, i.tr("Synchronize parts"));
            ui.end_row();
            let l = ui.label(i.tr("Target project"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut d.target).labelled_by(l.id);
                crate::widgets::path_variable_menu(ui, i, &vars, &mut d.target);
            });
            ui.end_row();
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Import") {
        Some(true) => {
            let expand = |t: &str| {
                vars.expand(t.trim())
                    .map(PathBuf::from)
                    .map_err(|e| e.to_string())
            };
            let result = expand(&d.file)
                .and_then(|f| expand(&d.target).map(|t| (f, t)))
                .and_then(|(f, t)| state.import_project_xml(&f, &t, d.sync_parts));
            match result {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::{ActionContext, Channel};

    #[test]
    fn a_project_exports_and_imports_as_a_new_project_by_action() {
        // PRJ-010, PRJ-011: export to a folder, import as project B.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let out = tmp.path().join("exchange");
        let mut c = ActionContext::from([
            ("TYPE", "PXFPROJECT"),
            ("DESTINATIONPATH", out.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "export", &mut c)
            .unwrap();
        let file = out.join(format!("P.{}", project_xml::EXT));
        assert!(file.is_file());
        let target = tmp.path().join("b").join("B.ssch");
        let mut c = ActionContext::from([
            ("TYPE", "PXFPROJECT"),
            ("IMPORTFILE", file.to_str().unwrap()),
            ("PROJECTNAME", target.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "import", &mut c)
            .unwrap();
        let p = s.project.as_ref().unwrap();
        assert_eq!(p.name(), "B");
        assert!(
            p.session.doc.get(page).is_none(),
            "a project of its own, fresh ids"
        );
        let pages = p
            .session
            .doc
            .of_class(seized_core::props::class::PAGE)
            .count();
        assert_eq!(pages, 1, "the page came along");
    }
}
