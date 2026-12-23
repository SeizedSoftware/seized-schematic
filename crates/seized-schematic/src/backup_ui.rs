//! Back up projects and restore them (T1.25; spec PRJ-047, PRJ-049, PRJ-050).
//!
//! A project is held closed while it is backed up or overwritten; when it is the project
//! open here, it is closed first and reopened afterwards in the same mode.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use seized_store::backup::{self, BackupInfo, BackupOptions, Method};
use seized_store::project_file::{OpenMode, PROJECT_EXT};
use seized_store::settings_store;

use crate::app::ok_cancel;
use crate::backstage::{field, show_error};
use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The Back up projects dialog (PRJ-049).
#[derive(Debug, Clone, PartialEq)]
pub struct BackupDialog {
    pub projects: Vec<PathBuf>,
    pub description: String,
    /// Backup file name; chosen only when one project is backed up, otherwise each backup
    /// is named after its project.
    pub file_name: String,
    pub file_choices: Vec<String>,
    pub target_dir: String,
    pub copy_referenced: bool,
    /// What backing up does to the projects (PRJ-048).
    pub method: Method,
    /// Split the backup into parts of this many MB; 0 keeps it whole (PRJ-047).
    pub split_mb: u64,
    pub error: Option<String>,
}

/// The user setting remembering the backup choices per project (PRJ-049): a line per
/// project, tab-separated: project file, method, directory, copy referenced, split MB.
pub const PER_PROJECT_SETTING: &str = "user.backup.per_project";

/// The choices remembered for `project`: method, directory, copy referenced, split MB.
fn remembered(text: &str, project: &Path) -> Option<(Method, String, bool, u64)> {
    let key = project.display().to_string();
    text.lines().find_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f.first() == Some(&key.as_str())).then(|| {
            (
                Method::from_key(f.get(1).copied().unwrap_or("")),
                f.get(2).copied().unwrap_or("").to_string(),
                f.get(3) == Some(&"1"),
                f.get(4).and_then(|x| x.parse().ok()).unwrap_or(0),
            )
        })
    })
}

/// `text` with `project`'s choices replaced by those of `d`.
fn remember(text: &str, project: &Path, d: &BackupDialog) -> String {
    let key = project.display().to_string();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| !l.is_empty() && l.split('\t').next() != Some(key.as_str()))
        .map(str::to_string)
        .collect();
    lines.push(
        [
            key,
            d.method.key().to_string(),
            d.target_dir.trim().replace('\t', " "),
            if d.copy_referenced { "1" } else { "0" }.to_string(),
            d.split_mb.to_string(),
        ]
        .join("\t"),
    );
    lines.join("\n")
}

/// The Restore projects dialog (PRJ-050).
#[derive(Debug, Clone, PartialEq)]
pub struct RestoreDialog {
    pub backup_dir: String,
    /// The backups found in `backup_dir`, with what each says about itself.
    pub available: Vec<(PathBuf, BackupInfo)>,
    pub selected: Vec<PathBuf>,
    pub target_dir: String,
    pub in_subdirectory: bool,
    /// Project name; editable only when one backup is restored.
    pub name: String,
    /// Projects the restore would replace, waiting for confirmation.
    pub confirm: Option<Vec<PathBuf>>,
    pub error: Option<String>,
}

impl RestoreDialog {
    fn info(&self, path: &Path) -> Option<&BackupInfo> {
        self.available
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, i)| i)
    }

    /// Re-reads the backup directory; selected backups that are gone are dropped.
    pub fn scan(&mut self) {
        self.available = backup::backups_in(Path::new(self.backup_dir.trim()))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| backup::read_info(&p).ok().map(|i| (p, i)))
            .collect();
        let available = &self.available;
        self.selected
            .retain(|s| available.iter().any(|(p, _)| p == s));
        self.sync_name();
    }

    /// One backup: its project name, editable. Several: each keeps its own.
    fn sync_name(&mut self) {
        self.name = match self.selected.as_slice() {
            [one] => self
                .info(one)
                .map(|i| i.project.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
    }

    /// Where `backup` would be restored, and under which name.
    fn target(&self, backup: &Path) -> (PathBuf, String) {
        let info = self.info(backup).cloned().unwrap_or_default();
        let mut dir = PathBuf::from(self.target_dir.trim());
        if self.in_subdirectory && !info.subdirectory.is_empty() {
            dir.extend(info.subdirectory.split('/'));
        }
        let name = if self.selected.len() == 1 {
            self.name.trim().to_string()
        } else {
            info.project
        };
        (dir, name)
    }
}

impl AppState {
    /// The last backup directory used, else the project directory.
    pub(crate) fn backup_dir(&self) -> PathBuf {
        let last = self.settings.text("user.backup.directory");
        if last.trim().is_empty() {
            self.projects_dir.clone()
        } else {
            PathBuf::from(last.trim())
        }
    }

    /// A Back up projects dialog for `projects`.
    pub fn backup_dialog(&self, projects: Vec<PathBuf>) -> BackupDialog {
        let file_choices = match projects.as_slice() {
            [one] => backup::file_name_choices(one, &self.projects_dir),
            _ => Vec::new(),
        };
        let mut d = BackupDialog {
            file_name: file_choices.first().cloned().unwrap_or_default(),
            file_choices,
            description: String::new(),
            target_dir: self.backup_dir().display().to_string(),
            copy_referenced: false,
            method: Method::SaveAdditionally,
            split_mb: 0,
            error: None,
            projects,
        };
        // PRJ-049: the choices last made for the project are proposed again.
        if let [one] = d.projects.as_slice()
            && let Some((method, dir, copy, split)) =
                remembered(&self.settings.text(PER_PROJECT_SETTING), one)
        {
            d.method = method;
            if !dir.is_empty() {
                d.target_dir = dir;
            }
            d.copy_referenced = copy;
            d.split_mb = split;
        }
        d
    }

    /// A Restore projects dialog listing the backups of the last backup directory.
    pub fn restore_dialog(&self) -> Dialog {
        let mut d = RestoreDialog {
            backup_dir: self.backup_dir().display().to_string(),
            available: Vec::new(),
            selected: Vec::new(),
            target_dir: self.projects_dir.display().to_string(),
            in_subdirectory: true,
            name: String::new(),
            confirm: None,
            error: None,
        };
        d.scan();
        Dialog::Restore(d)
    }

    /// Runs `work` with the project at `path` closed wherever it is open here, and reopens
    /// it afterwards (also when `work` fails), keeping which project is current.
    pub(crate) fn with_closed<T>(
        &mut self,
        path: &Path,
        work: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let current = self.project.as_ref().map(|p| p.path.clone());
        let closed = self.close_path(path);
        let result = work(self);
        if let Some((mode, was_current)) = closed {
            self.open_project_confirmed(path, mode)?;
            // Reopening made it current; the project that was current is again.
            if !was_current && let Some(c) = current {
                self.make_current(&c)?;
            }
        }
        result
    }

    /// Backs up the dialog's projects one after another (PRJ-049).
    pub fn back_up_projects(&mut self, d: &BackupDialog) -> Result<(), String> {
        if d.target_dir.trim().is_empty() {
            return Err("Choose a backup directory.".into());
        }
        // PRJ-054: backing up the open project needs it to this user.
        if self
            .project
            .as_ref()
            .is_some_and(|p| d.projects.contains(&p.path))
        {
            self.lock_project()?;
        }
        // AUTO-007: the backup directory takes path variables, as every directory does.
        let dir = self.typed_path(&d.target_dir, PathBuf::new())?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let options = BackupOptions {
            method: d.method,
            split: (d.split_mb > 0).then(|| d.split_mb * 1024 * 1024),
            description: d.description.trim().to_string(),
            projects_dir: self.projects_dir.clone(),
            copy_referenced: d.copy_referenced,
            vars: self.project_path_vars(),
        };
        for project in &d.projects {
            let name = if d.projects.len() == 1 {
                d.file_name.trim().to_string()
            } else {
                backup::file_name_choices(project, &self.projects_dir).remove(0)
            };
            let target = dir.join(&name);
            let run = |s: &mut Self| {
                backup::back_up(project, &target, &options, s.env.as_ref())
                    .map_err(|e| format!("{}: {e}", project.display()))
            };
            if d.method == Method::Archive {
                // Archived, the project is gone: it is not reopened.
                self.close_path(project);
                run(self)?;
            } else {
                self.with_closed(project, run)?;
            }
            let text = remember(&self.settings.text(PER_PROJECT_SETTING), project, d);
            self.set_setting(PER_PROJECT_SETTING, seized_core::value::Value::Text(text))?;
        }
        self.set_setting(
            "user.backup.directory",
            seized_core::value::Value::Text(dir.display().to_string()),
        )?;
        self.status = format!(
            "{} {} {}",
            d.projects.len(),
            self.i18n.tr("project(s) backed up to"),
            dir.display()
        );
        Ok(())
    }

    /// Restores the dialog's backups one after another (PRJ-050). Returns the existing
    /// projects that would be replaced, without touching anything, unless `overwrite`.
    pub fn restore_projects(
        &mut self,
        d: &RestoreDialog,
        overwrite: bool,
    ) -> Result<Vec<PathBuf>, String> {
        if d.selected.is_empty() {
            return Err("Select the backups to restore.".into());
        }
        let targets: Vec<(PathBuf, PathBuf, String)> = d
            .selected
            .iter()
            .map(|b| {
                let (dir, name) = d.target(b);
                (b.clone(), dir, name)
            })
            .collect();
        let existing: Vec<PathBuf> = targets
            .iter()
            .map(|(_, dir, name)| dir.join(format!("{name}.{PROJECT_EXT}")))
            .filter(|p| p.exists())
            .collect();
        if !existing.is_empty() && !overwrite {
            return Ok(existing);
        }
        let mut restored = Vec::new();
        for (b, dir, name) in &targets {
            let path = dir.join(format!("{name}.{PROJECT_EXT}"));
            self.with_closed(&path, |s| {
                backup::restore(b, dir, name, overwrite, s.env.as_ref())
                    .map(drop)
                    .map_err(|e| format!("{name}: {e}"))
            })?;
            restored.push(path);
        }
        if let Ok(mut db) = self.management_db() {
            for p in &restored {
                db.add_project(p).map_err(|e| e.to_string())?;
            }
        }
        // A single restored project opens, as a copy does.
        if let [one] = restored.as_slice()
            && self.project.as_ref().is_none_or(|p| &p.path != one)
        {
            self.open_project_confirmed(one, OpenMode::Default)?;
            // PRJ-050: the restored master data compared with the pool; on differences
            // the user decides which to use.
            if self.master_data_differs() {
                self.dialog = Some(crate::state::Dialog::MasterDataSync(Box::new(
                    crate::master_data_ui::SyncDialog {
                        filter: seized_core::master_data::Filter::Differences,
                        ..Default::default()
                    },
                )));
            }
        }
        self.status = format!("{} {}", restored.len(), self.i18n.tr("project(s) restored"));
        Ok(Vec::new())
    }
}

/// The Back up projects dialog. Returns true when it closes.
pub fn backup_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut BackupDialog) -> bool {
    ui.label(RichText::new(i.tr("Selected projects")).strong());
    for p in &d.projects {
        ui.label(
            p.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
        .on_hover_text(p.display().to_string());
    }
    ui.horizontal(|ui| {
        ui.checkbox(
            &mut d.copy_referenced,
            i.tr("Copy referenced documents into the backup"),
        );
        // PAGE-026: the open project's files can be stored first.
        if ui
            .add_enabled(
                state.has_project(),
                egui::Button::new(i.tr("Store referenced files…")),
            )
            .clicked()
        {
            state.open_referenced_files(Some(crate::state::Dialog::Backup(d.clone())));
        }
    });
    egui::Grid::new("backup").num_columns(2).show(ui, |ui| {
        field(ui, i.tr("Description"), &mut d.description);
        ui.end_row();
        let l = ui.label(i.tr("Backup file name"));
        ui.horizontal(|ui| {
            // Several projects: each backup is named after its project (PRJ-049).
            let single = d.projects.len() == 1;
            ui.add_enabled(
                single,
                egui::TextEdit::singleline(&mut d.file_name).hint_text(if single {
                    ""
                } else {
                    i.tr("(project names)")
                }),
            )
            .labelled_by(l.id);
            if d.file_choices.len() > 1 {
                egui::ComboBox::from_id_salt("backup_names")
                    .selected_text("")
                    .width(24.0)
                    .show_ui(ui, |ui| {
                        for c in &d.file_choices {
                            ui.selectable_value(&mut d.file_name, c.clone(), c);
                        }
                    })
                    .response
                    .on_hover_text(i.tr("Names offered for the backup file"));
            }
        });
        ui.end_row();
        field(ui, i.tr("Backup directory"), &mut d.target_dir);
        let vars =
            settings_store::program_path_vars(&state.config, &state.settings, state.env.as_ref());
        crate::widgets::path_variable_menu(ui, i, &vars, &mut d.target_dir);
        if ui.button(i.tr("Browse…")).clicked()
            && let Some(dir) = state.picker.pick_folder(Path::new(d.target_dir.trim()))
        {
            d.target_dir = dir.display().to_string();
        }
        ui.end_row();
    });
    // PRJ-048: what backing up does to the projects; PRJ-047: split backups.
    ui.horizontal(|ui| {
        ui.label(i.tr("Method"));
        for m in Method::ALL {
            ui.radio_value(&mut d.method, m, i.tr(m.label()));
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Split into parts of (MB, 0: whole)"));
        ui.add(egui::DragValue::new(&mut d.split_mb).range(0..=1_000_000))
            .labelled_by(l.id);
    });
    ui.weak(i.tr(
        "The projects must not be open elsewhere. The project open here is closed for the backup and reopened.",
    ));
    show_error(ui, &d.error);
    match ok_cancel(ui, i, "Back up") {
        Some(true) => match state.back_up_projects(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(i.tr(&e).to_string());
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The Restore projects dialog. Returns true when it closes.
pub fn restore_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut RestoreDialog,
) -> bool {
    egui::Grid::new("restore_source")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Backup directory"));
            ui.horizontal(|ui| {
                if ui
                    .text_edit_singleline(&mut d.backup_dir)
                    .labelled_by(l.id)
                    .lost_focus()
                {
                    d.scan();
                }
                if ui.button(i.tr("Browse…")).clicked()
                    && let Some(dir) = state.picker.pick_folder(Path::new(d.backup_dir.trim()))
                {
                    d.backup_dir = dir.display().to_string();
                    d.scan();
                }
            });
            ui.end_row();
        });
    ui.label(RichText::new(i.tr("Projects")).strong());
    if d.available.is_empty() {
        ui.weak(i.tr("No backups in this directory."));
    }
    let mut changed = false;
    egui::ScrollArea::vertical()
        .max_height(160.0)
        .show(ui, |ui| {
            for (path, info) in &d.available {
                let mut on = d.selected.contains(path);
                let label = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if ui.checkbox(&mut on, label).changed() {
                    if on {
                        d.selected.push(path.clone());
                    } else {
                        d.selected.retain(|p| p != path);
                    }
                    changed = true;
                }
                if !info.description.is_empty() {
                    ui.weak(&info.description);
                }
            }
        });
    if changed {
        d.sync_name();
        d.confirm = None;
    }
    let single = d.selected.len() == 1;
    let subdirectory = match d.selected.as_slice() {
        [one] => d
            .info(one)
            .map(|i| i.subdirectory.clone())
            .unwrap_or_default(),
        _ => String::new(),
    };
    egui::Grid::new("restore_target")
        .num_columns(2)
        .show(ui, |ui| {
            field(ui, i.tr("Target directory"), &mut d.target_dir);
            ui.end_row();
            ui.label(i.tr("Subdirectory"));
            ui.weak(&subdirectory);
            ui.end_row();
            let l = ui.label(i.tr("Project name"));
            ui.add_enabled(single, egui::TextEdit::singleline(&mut d.name))
                .labelled_by(l.id);
            ui.end_row();
        });
    // Disabled when no selected backup recorded a sub-folder (PRJ-050).
    let any_sub = d
        .selected
        .iter()
        .any(|b| d.info(b).is_some_and(|i| !i.subdirectory.is_empty()));
    ui.add_enabled(
        any_sub,
        egui::Checkbox::new(&mut d.in_subdirectory, i.tr("Restore in subdirectory")),
    );
    if single
        && let Some(info) = d.selected.first().and_then(|b| d.info(b))
        && !info.description.is_empty()
    {
        ui.horizontal(|ui| {
            ui.label(i.tr("Description"));
            ui.weak(&info.description);
        });
    }
    show_error(ui, &d.error);
    if let Some(existing) = d.confirm.clone() {
        let open = state.project.as_ref().map(|p| p.path.clone());
        ui.separator();
        ui.colored_label(
            ui.visuals().warn_fg_color,
            i.tr("These projects exist and are replaced (the old ones go to the trash):"),
        );
        for p in &existing {
            if open.as_ref() == Some(p) {
                ui.label(format!(
                    "{} ({})",
                    p.display(),
                    i.tr(
                        "open here: it is closed, replaced and reopened; its current state is lost"
                    )
                ));
            } else {
                ui.label(p.display().to_string());
            }
        }
        return match ok_cancel(ui, i, "Replace") {
            Some(true) => match state.restore_projects(d, true) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    d.confirm = None;
                    false
                }
            },
            Some(false) => {
                d.confirm = None;
                false
            }
            None => false,
        };
    }
    match ok_cancel(ui, i, "Restore") {
        Some(true) => match state.restore_projects(d, false) {
            Ok(existing) if existing.is_empty() => true,
            Ok(existing) => {
                d.confirm = Some(existing);
                false
            }
            Err(e) => {
                d.error = Some(i.tr(&e).to_string());
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn filing_off_the_open_project_leaves_it_read_only() {
        // PRJ-048 AC: after file off the project cannot be edited and shows the filed-off
        // state; PRJ-049: the choices are proposed again for the project.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        assert!(s.can_edit());
        let mut d = s.backup_dialog(vec![path.clone()]);
        d.method = Method::FileOff;
        d.target_dir = tmp.path().join("backups").display().to_string();
        s.back_up_projects(&d).unwrap();
        assert!(
            s.project.as_ref().is_some_and(|p| p.path == path),
            "reopened"
        );
        assert!(!s.can_edit(), "read-only");
        assert_eq!(
            seized_store::project_file::read_project_file(&path)
                .unwrap()
                .state,
            seized_store::project_file::ProjectState::FiledOff
        );
        let again = s.backup_dialog(vec![path]);
        assert_eq!(again.method, Method::FileOff);
        assert_eq!(again.target_dir, d.target_dir);
    }
}
