//! Harness project folders in the desktop (T10.32; spec HPRJ-002, HPRJ-008 … HPRJ-012):
//! Save as template, Clean up, Statistics, Restore backup with its overwrite choices,
//! deleting a project from the history, the structure reload on switching to the structure
//! view, and opening a project with a document from the command line; new projects from
//! templates are offered by the wizard.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_store::harness_files::{self as hf, Deletion, Restoring};
use seized_store::project_file::{OpenMode, PROJECT_EXT};

use seized_core::harness_prefs::PROJECT_TEMPLATES_DIR_SETTING;
use seized_core::harness_project as hpj;
use seized_core::harness_project_prefs::TEMPLATE_FREE_SETTING;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_project_ui::StructureTab;
use crate::picker::FileKind;
use crate::state::AppState;
use crate::widgets::text_field;

/// The Restore backup window (HPRJ-012).
#[derive(Debug, Clone, Default)]
pub struct RestoreBackup {
    pub backup: PathBuf,
    pub location: String,
    pub name: String,
    pub how: Restoring,
    pub error: Option<String>,
}

/// The Delete project from history window (HPRJ-011).
#[derive(Debug, Clone, Default)]
pub struct DeleteProject {
    pub project: PathBuf,
    pub what: Deletion,
    pub error: Option<String>,
}

impl AppState {
    /// Auto backup (HDOC-063), called every frame: with a harness project open and the auto
    /// backup on, a restore point when the project was opened since the last one (simple and
    /// advanced), and every interval after that (advanced). `None` when nothing was due.
    pub fn harness_auto_backup_tick(&mut self, now: i64) -> Option<Result<PathBuf, String>> {
        let mode = self.settings.text(hpj::BACKUP_MODE_SETTING);
        if mode == "off" || !self.is_harness_project() {
            return None;
        }
        let path = self.project.as_ref()?.path.clone();
        let every = self.settings.int(hpj::BACKUP_INTERVAL_SETTING).max(1) * 60;
        let due = match &self.harness_backup {
            Some((p, at)) if *p == path => mode == "advanced" && now - at >= every,
            _ => true,
        };
        if !due {
            return None;
        }
        self.harness_backup = Some((path, now));
        Some(self.harness_backup_now(now))
    }

    /// A restore point of the open harness project now (HDOC-063).
    pub fn harness_backup_now(&mut self, now: i64) -> Result<PathBuf, String> {
        let p = self.project.as_mut().ok_or("No project is open")?;
        let path = p.path.clone();
        let db = p
            .session
            .sink_mut::<seized_store::ProjectDb>()
            .ok_or("The project has no database")?;
        hf::auto_backup(db, &path, now).map_err(|e| e.to_string())
    }

    /// Restore (HDOC-063): the open harness project back to restore point `point`; it is
    /// closed for that and opened again.
    pub fn restore_harness_point(&mut self, point: &Path) -> Result<(), String> {
        let path = self
            .project
            .as_ref()
            .ok_or("No project is open")?
            .path
            .clone();
        self.with_closed(&path, |_| {
            hf::restore_point(point, &path).map_err(|e| e.to_string())
        })
    }

    /// Switches to the structure view (HPRJ-002): other users' changes are taken over now
    /// rather than at the next refresh, and unless the suppress setting is on the tab says
    /// the project was reloaded. Changes are taken over without asking, as everywhere in a
    /// shared project (ADR-0095); there is no older state to keep.
    pub fn show_harness_structure(&mut self) {
        let changed = self.refresh_shared();
        let note =
            (changed > 0 && !self.settings.bool(hpj::SUPPRESS_RELOAD_WARNING_SETTING)).then(|| {
                self.i18n
                    .tr("Another user changed the project: it was reloaded")
                    .to_string()
            });
        let t = self.harness_structure.get_or_insert_with(|| StructureTab {
            open_after: true,
            ..StructureTab::default()
        });
        if note.is_some() {
            t.message = note;
        }
    }

    /// Opens project `path` named on the command line (HPRJ-011) with the structure view,
    /// and in it the 3D document `document` names (by name, or a path whose file name is
    /// the name), when given.
    pub fn open_from_command_line(
        &mut self,
        path: &Path,
        document: Option<&str>,
    ) -> Result<(), String> {
        // HPRJ-012: a backup asks where it goes.
        if hf::is_backup(path) {
            self.start_harness_restore(path);
            return Ok(());
        }
        self.open_project(path, OpenMode::Default)?;
        if self.dialog.is_some() {
            // Opening waits for a confirmation (upgrade, sync folder): the document is left
            // for the user to open from the structure.
            return Ok(());
        }
        if !self.is_harness_project() {
            return document.map_or(Ok(()), |_| {
                Err("Only harness projects open a document from the command line".into())
            });
        }
        self.show_harness_structure();
        let Some(arg) = document else { return Ok(()) };
        let name = crate::cmdline::document_name(arg);
        let id = self
            .session()
            .and_then(|s| {
                s.doc
                    .iter()
                    .find(|o| {
                        o.class == hpj::DOCUMENT_CLASS
                            && o.text(hpj::NAME_KEY).eq_ignore_ascii_case(&name)
                    })
                    .map(|o| o.id)
            })
            .ok_or_else(|| format!("The project has no document named {name}"))?;
        self.open_harness_document(id)
    }

    /// The harness project's folder (ADR-0155: `<Location>/<Name>/`).
    pub(crate) fn harness_folder(&self) -> Result<PathBuf, String> {
        let p = self.project.as_ref().ok_or("No project is open")?;
        p.path
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "The project has no folder".into())
    }

    /// Attach (HDOC-059): `source` copied into the project folder, the original kept, as an
    /// attached document under `parent` (the project root or a variant).
    pub fn attach_harness_file(
        &mut self,
        parent: ObjectId,
        source: &Path,
    ) -> Result<ObjectId, String> {
        if source.as_os_str().is_empty() {
            return Err("Enter the file to attach in the name field".into());
        }
        let folder = self.harness_folder()?;
        let sep = self.settings.text(hpj::FILE_INDEX_SEPARATOR_SETTING);
        let file =
            hf::copy_in(&folder, hf::ATTACHED_DIR, source, &sep).map_err(|e| e.to_string())?;
        let creator = self.editor();
        let doc = &self.session().ok_or("No project is open")?.doc;
        let made = hpj::add_attached(
            doc,
            parent,
            &file,
            &creator,
            crate::harness_project_ui::now(),
        );
        let (id, c) = match made {
            Ok(x) => x,
            Err(e) => {
                // Nothing refers to the copy: it goes again.
                let _ = std::fs::remove_file(folder.join(hf::ATTACHED_DIR).join(&file));
                return Err(e);
            }
        };
        self.harness_project_commit("Attach document", vec![c])?;
        Ok(id)
    }

    /// The project's copy of attached document `id` (HDOC-059).
    pub fn attached_harness_file(&self, id: ObjectId) -> Result<PathBuf, String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let file = doc
            .get(id)
            .map(|o| o.text(hpj::FILE_KEY))
            .filter(|f| !f.is_empty())
            .ok_or("The document has no file")?;
        Ok(self.harness_folder()?.join(hf::ATTACHED_DIR).join(file))
    }

    /// Save as template (HPRJ-008): the open project without its documents at `target`.
    pub fn save_harness_template(&mut self, target: &Path, with_free: bool) -> Result<(), String> {
        let vars = self.project_path_vars();
        let p = self.project.as_ref().ok_or("No project is open")?;
        hf::save_template(p, target, &vars, with_free).map_err(|e| e.to_string())
    }

    /// A new harness project `name` in `<location>/<name>/` from template `template`
    /// (HPRJ-007), opened.
    pub fn new_harness_project_from_template(
        &mut self,
        location: &Path,
        name: &str,
        template: &Path,
    ) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("The project needs a name".into());
        }
        let p = hf::create_from_template(location, name, template, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        let path = p.path.clone();
        drop(p);
        self.open_project_confirmed(&path, OpenMode::Default)?;
        // HPRJ-007: its variants start with a workspace and a workdesk, as any new one.
        let changes = hpj::first_documents(
            self.project_doc()?,
            &self.editor(),
            crate::harness_project_ui::now(),
        );
        self.add_first_documents(changes)?;
        Ok(path)
    }

    /// Asks where backup `backup` is restored to (HPRJ-012).
    pub fn start_harness_restore(&mut self, backup: &Path) {
        let name = seized_store::backup::read_info(backup).map(|i| i.project);
        self.harness_restore = Some(RestoreBackup {
            backup: backup.to_path_buf(),
            location: self.projects_dir.display().to_string(),
            name: name.unwrap_or_default(),
            ..RestoreBackup::default()
        });
    }

    /// Clean up (HPRJ-009): the stored models nothing refers to, kept while Undo could bring
    /// their objects back, removed; the database compacted. How many files and bytes went.
    pub fn clean_up_harness_project(&mut self) -> Result<(usize, u64), String> {
        let p = self.project.as_mut().ok_or("No project is open")?;
        let keep = hf::referenced_models(p.session.doc.iter(), p.session.history.retained());
        let gone = hf::cleanup(&p.path, &keep).map_err(|e| e.to_string())?;
        if let Some(db) = p.session.sink_mut::<seized_store::ProjectDb>() {
            hf::compact(db).map_err(|e| e.to_string())?;
        }
        Ok(gone)
    }

    /// Statistics (HPRJ-010), with the open 3D document's parts as they are now.
    pub fn harness_statistics(&self) -> Result<seized_core::harness_project::Statistics, String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        Ok(seized_core::harness_project::statistics(
            doc,
            self.open_harness_document_id(),
        ))
    }

    /// Restore backup (HPRJ-012) as `name` in `<location>/<name>/`, then opens it.
    pub fn restore_harness_backup(
        &mut self,
        backup: &Path,
        location: &Path,
        name: &str,
        how: Restoring,
    ) -> Result<PathBuf, String> {
        let path = location.join(name).join(format!("{name}.{PROJECT_EXT}"));
        self.with_closed(&path, |s| {
            hf::restore(backup, location, name, how, s.env.as_ref())
                .map(drop)
                .map_err(|e| e.to_string())
        })?;
        self.open_project_confirmed(&path, OpenMode::Default)?;
        Ok(path)
    }

    /// Delete project from history (HPRJ-011): project file `project` leaves the recent and
    /// pinned lists; a harness project's files go with `d.files`, its backups too with
    /// `d.backups`. The files of the open project are not deleted.
    pub fn delete_from_history(&mut self, project: &Path, d: Deletion) -> Result<(), String> {
        if d.files {
            if self.project.as_ref().is_some_and(|p| p.path == project) {
                return Err("Close the project before deleting it".into());
            }
            let folder = project.parent().ok_or("The project has no folder")?;
            hf::delete(folder, d, self.env.as_ref()).map_err(|e| e.to_string())?;
        }
        self.recent.entries.retain(|e| e.path != project);
        self.recent.pinned.retain(|p| p != project);
        self.save_recent();
        Ok(())
    }

    /// The templates of harness projects in their folder (HPRJ-007), by name.
    pub fn harness_project_templates(&self) -> Vec<PathBuf> {
        let folder = self.harness_dir(PROJECT_TEMPLATES_DIR_SETTING);
        let mut out: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == hf::TEMPLATE_EXT))
            .collect();
        out.sort();
        out
    }
}

/// The Project files window beside the structure; `message` is what its last command said.
pub fn panel(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    message: &mut Option<String>,
) {
    // HPRJ-002: the folder is the application's.
    ui.colored_label(
        ui.visuals().warn_fg_color,
        i.tr("Do not change the project folder outside the application."),
    );
    let mut result: Option<Result<String, String>> = None;
    // HPRJ-008: Save as template is a command of the project's node.
    let mut free = state.settings.bool(TEMPLATE_FREE_SETTING);
    if ui
        .checkbox(&mut free, i.tr("Free properties in project templates"))
        .changed()
        && let Err(e) = state.set_setting(TEMPLATE_FREE_SETTING, Value::Bool(free))
    {
        result = Some(Err(e));
    }
    if ui.button(i.tr("Clean up")).clicked() {
        result = Some(
            state
                .clean_up_harness_project()
                .map(|(n, bytes)| format!("{} {n} ({} kB)", i.tr("Files removed:"), bytes / 1024)),
        );
    }
    // HPRJ-010: refreshed each time it is shown.
    egui::CollapsingHeader::new(i.tr("Statistics"))
        .id_salt("harness_statistics")
        .show(ui, |ui| {
            if let Ok(st) = state.harness_statistics() {
                egui::Grid::new("harness_statistics_grid").show(ui, |ui| {
                    ui.label(i.tr("Documents"));
                    ui.label(st.documents.to_string());
                    ui.end_row();
                    ui.label(i.tr("Attached documents"));
                    ui.label(st.attached.to_string());
                    ui.end_row();
                    ui.label(i.tr("Active library"));
                    ui.label(st.active_library.unwrap_or_default());
                    ui.end_row();
                    for (number, variant, n) in st.parts {
                        ui.label(if variant.is_empty() {
                            number
                        } else {
                            format!("{number} / {variant}")
                        });
                        ui.label(n.to_string());
                        ui.end_row();
                    }
                });
            }
        });
    // HDOC-063: the auto backup's restore points, newest first.
    if let Some(p) = state.project.as_ref().map(|p| p.path.clone()) {
        let points = hf::restore_points(&p);
        egui::CollapsingHeader::new(i.tr("Restore points"))
            .id_salt("harness_restore_points")
            .show(ui, |ui| {
                if points.is_empty() {
                    ui.label(i.tr("No restore points: switch the auto backup on in the settings"));
                }
                for point in points {
                    ui.horizontal(|ui| {
                        ui.label(
                            point
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        );
                        if ui.small_button(i.tr("Restore")).clicked() {
                            result = Some(
                                state
                                    .restore_harness_point(&point)
                                    .map(|()| i.tr("Project restored").to_string()),
                            );
                        }
                    });
                }
            });
    }
    if let Some(r) = result {
        *message = Some(r.unwrap_or_else(|e| e));
    }
    if let Some(m) = message {
        ui.label(m.as_str());
    }
}

/// The Restore backup window (HPRJ-012).
pub fn restore_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut r) = state.harness_restore.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut go = false;
    egui::Window::new(i.tr("Restore backup"))
        .id(egui::Id::unique("harness_restore"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            egui::Grid::new("harness_restore").show(ui, |ui| {
                ui.label(i.tr("Backup"));
                ui.horizontal(|ui| {
                    let file = r.backup.file_name().unwrap_or_default();
                    ui.label(file.to_string_lossy())
                        .on_hover_text(r.backup.display().to_string());
                    let start = state.backup_dir();
                    if ui.button(i.tr("Browse…")).clicked()
                        && let Some(f) = state.picker.open_file(&start, FileKind::ProjectBackup)
                    {
                        r.backup = f;
                    }
                });
                ui.end_row();
                let l = ui.label(i.tr("Name"));
                ui.add(text_field(&mut r.name, 260.0)).labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Location"));
                ui.horizontal(|ui| {
                    ui.add(text_field(&mut r.location, 260.0)).labelled_by(l.id);
                    let start = PathBuf::from(&r.location);
                    if ui.button(i.tr("Browse…")).clicked()
                        && let Some(d) = state.picker.pick_folder(&start)
                    {
                        r.location = d.display().to_string();
                    }
                });
                ui.end_row();
            });
            let h = &mut r.how;
            ui.checkbox(&mut h.overwrite, i.tr("Overwrite existing project"));
            ui.add_enabled_ui(h.overwrite, |ui| {
                ui.checkbox(&mut h.clean_first, i.tr("Clean project folder first"));
            });
            ui.add_enabled_ui(h.overwrite && h.clean_first, |ui| {
                ui.checkbox(
                    &mut h.preserve_backups,
                    i.tr("Preserve backup from cleaning"),
                );
            });
            h.clean_first &= h.overwrite;
            h.preserve_backups &= h.clean_first;
            let ready = !r.name.trim().is_empty() && !r.location.trim().is_empty();
            go = ui
                .add_enabled(ready, egui::Button::new(i.tr("Finish")))
                .clicked();
            if let Some(e) = &r.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
        });
    if go {
        let to = Path::new(r.location.trim());
        match state.restore_harness_backup(&r.backup, to, r.name.trim(), r.how) {
            Ok(_) => return,
            Err(e) => r.error = Some(e),
        }
    }
    if open {
        state.harness_restore = Some(r);
    }
}

/// The Delete project from history window (HPRJ-011). Only a harness project has a folder of
/// its own whose files can go with it.
pub fn delete_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.harness_delete.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut go = false;
    egui::Window::new(i.tr("Delete project from history"))
        .id(egui::Id::unique("harness_delete"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(d.project.display().to_string());
            let own = d.project.parent().is_some_and(hf::is_project_folder);
            let w = &mut d.what;
            ui.add_enabled_ui(own, |ui| {
                ui.checkbox(&mut w.files, i.tr("Delete project files"));
            });
            ui.add_enabled_ui(w.files, |ui| {
                ui.checkbox(&mut w.backups, i.tr("Delete project backup files"));
            });
            w.backups &= w.files;
            go = ui.button(i.tr("OK")).clicked();
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
        });
    if go {
        match state.delete_from_history(&d.project, d.what) {
            Ok(()) => return,
            Err(e) => d.error = Some(e),
        }
    }
    if open {
        state.harness_delete = Some(d);
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "harness.restore_backup",
            "Restore harness backup",
            "Bring a harness project back from its backup, as a new project or over an old one",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let start = s.backup_dir();
            if let Some(f) = s.picker.open_file(&start, FileKind::ProjectBackup) {
                s.start_harness_restore(&f);
            }
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::{other_user, test_state};
    use seized_core::command::{Change, CommitError};
    use seized_core::harness_project as hpj;
    use seized_core::value::Value;

    #[test]
    fn new_workdesks_take_the_rays_setting_and_fewer_than_four_are_refused() {
        // HLIB-067 AC.
        use seized_core::harness_workdesk as hw;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(&tmp.path().join("cfg"));
        assert!(s.settings.set(hw::RAYS_SETTING, Value::Int(3)).is_err());
        s.settings.set(hw::RAYS_SETTING, Value::Int(8)).unwrap();
        s.create_harness_project(
            tmp.path(),
            "Car",
            &["Sedan".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let wd = hpj::documents(doc, v, hpj::DocKind::Workdesk)[0].id;
        assert_eq!(hw::radial(doc, wd).segments, 8);
        s.settings.set(hw::RAYS_SETTING, Value::Int(5)).unwrap();
        let wd2 = s
            .add_harness_document(v, hpj::DocKind::Workdesk, "", false)
            .unwrap();
        assert_eq!(hw::radial(&s.session().unwrap().doc, wd2).segments, 5);
    }

    #[test]
    fn advanced_auto_backup_makes_restore_points_and_one_restores_the_project() {
        // HDOC-063 AC: advanced every 5 minutes offers restore points.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(&tmp.path().join("cfg"));
        s.create_harness_project(
            tmp.path(),
            "Car",
            &["Sedan".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        assert!(
            s.harness_auto_backup_tick(1_000).is_none(),
            "off by default"
        );
        s.settings
            .set(hpj::BACKUP_MODE_SETTING, Value::Text("advanced".into()))
            .unwrap();
        s.settings
            .set(hpj::BACKUP_INTERVAL_SETTING, Value::Int(5))
            .unwrap();
        let first = s.harness_auto_backup_tick(1_000).unwrap().unwrap();
        assert!(s.harness_auto_backup_tick(1_200).is_none(), "not due yet");
        let cs = hpj::add_variant(&s.session().unwrap().doc, "Coupe", "t", 2)
            .unwrap()
            .1;
        s.harness_project_commit("v", cs).unwrap();
        let second = s.harness_auto_backup_tick(1_300).unwrap().unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        assert_eq!(
            seized_store::harness_files::restore_points(&path),
            vec![second, first.clone()]
        );
        s.restore_harness_point(&first).unwrap();
        assert_eq!(hpj::variants(&s.session().unwrap().doc).len(), 1);
        // HDOC-061 AC: the file index separator names new files.
        s.settings
            .set(hpj::FILE_INDEX_SEPARATOR_SETTING, Value::Text("-".into()))
            .unwrap();
        let src = tmp.path().join("spec.pdf");
        std::fs::write(&src, b"%PDF").unwrap();
        let root = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PROJECT)
            .find(|o| o.parent.is_none())
            .unwrap()
            .id;
        s.attach_harness_file(root, &src).unwrap();
        s.attach_harness_file(root, &src).unwrap();
        let docs = s
            .harness_folder()
            .unwrap()
            .join(seized_store::harness_files::ATTACHED_DIR);
        assert!(docs.join("spec-2.pdf").is_file());
    }

    #[test]
    fn a_second_session_gets_the_document_read_only_and_the_new_variant_on_switching() {
        // HPRJ-002 AC, with HPRJ-011's command-line opening.
        let tmp = tempfile::tempdir().unwrap();
        let mut a = test_state(&tmp.path().join("a"));
        a.settings
            .set("user.identity.name", Value::Text("Anna".into()))
            .unwrap();
        a.create_harness_project(
            tmp.path(),
            "Car",
            &["Sedan".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let variant = hpj::variants(&a.session().unwrap().doc)[0].id;
        let ws = a
            .add_harness_document(variant, hpj::DocKind::Workspace, "Body", false)
            .unwrap();
        a.open_harness_document(ws).unwrap();
        a.refresh_shared();
        let path = a.project.as_ref().unwrap().path.clone();
        let mut b = other_user(&tmp.path().join("b"));
        b.open_from_command_line(&path, Some("Body.wsp")).unwrap();
        assert_eq!(b.open_harness_document_id(), Some(ws));
        assert!(b.harness_structure.is_some(), "opens with the structure");
        // A has the workspace: B views it only, told by whom.
        assert!(b.status.contains("Anna"), "{}", b.status);
        let edit = vec![Change::set(
            ws,
            hpj::DESCRIPTION_KEY,
            Value::Text("B's".into()),
        )];
        assert!(matches!(
            b.project.as_mut().unwrap().session.commit("Edit", edit),
            Err(CommitError::Conflict(_))
        ));
        b.take_conflict();
        // A adds a variant; B sees it on switching to the structure view, and is told.
        a.add_harness_variant("Van").unwrap();
        b.show_harness_structure();
        let names: Vec<String> = hpj::variants(&b.session().unwrap().doc)
            .iter()
            .map(|v| v.text(hpj::NAME_KEY).to_string())
            .collect();
        assert!(names.contains(&"Van".to_string()), "{names:?}");
        assert!(b.harness_structure.as_ref().unwrap().message.is_some());
        // With the warning suppressed the reload is silent.
        b.harness_structure.as_mut().unwrap().message = None;
        b.settings
            .set(hpj::SUPPRESS_RELOAD_WARNING_SETTING, Value::Bool(true))
            .unwrap();
        a.add_harness_variant("Coupe").unwrap();
        b.show_harness_structure();
        assert_eq!(hpj::variants(&b.session().unwrap().doc).len(), 3);
        assert!(b.harness_structure.as_ref().unwrap().message.is_none());
        // A document the project does not have.
        assert!(b.open_from_command_line(&path, Some("Nothing")).is_err());
    }

    #[test]
    fn an_attached_pdf_is_copied_into_the_project_folder() {
        // HDOC-059 AC, at project and variant level.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let folder = s
            .create_harness_project(
                tmp.path(),
                "Car",
                &["Sedan".to_string()],
                None,
                hpj::Flavour::Harness,
            )
            .unwrap();
        let pdf = tmp.path().join("spec.pdf");
        std::fs::write(&pdf, b"%PDF-1.7").unwrap();
        let doc = &s.session().unwrap().doc;
        let root = doc
            .of_class(seized_core::props::class::PROJECT)
            .find(|o| o.parent.is_none())
            .unwrap()
            .id;
        let variant = hpj::variants(doc)[0].id;
        let a = s.attach_harness_file(root, &pdf).unwrap();
        let b = s.attach_harness_file(variant, &pdf).unwrap();
        assert!(pdf.exists(), "the original stays");
        let copy = s.attached_harness_file(a).unwrap();
        assert!(copy.starts_with(&folder), "{}", copy.display());
        assert_eq!(std::fs::read(&copy).unwrap(), b"%PDF-1.7");
        // The second copy has a name of its own.
        assert_ne!(s.attached_harness_file(b).unwrap(), copy);
        let doc = &s.session().unwrap().doc;
        assert_eq!(hpj::documents(doc, root, hpj::DocKind::Attached).len(), 1);
        assert_eq!(
            hpj::documents(doc, variant, hpj::DocKind::Attached).len(),
            1
        );
        assert!(
            s.attach_harness_file(root, &tmp.path().join("none.pdf"))
                .is_err()
        );
    }

    #[test]
    fn a_project_from_a_template_cleanup_and_statistics_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let folder = s
            .create_harness_project(
                tmp.path(),
                "Car",
                &["Sedan".to_string()],
                None,
                hpj::Flavour::Harness,
            )
            .unwrap();
        // HPRJ-002: the folder warns against editing it by hand.
        assert!(
            folder
                .join(seized_store::harness_files::WARNING_FILE)
                .exists()
        );
        let doc = &s.session().unwrap().doc;
        let cs = seized_core::harness_options::paste_options(doc, "ABS\nAC\n").unwrap();
        s.harness_project_commit("options", cs).unwrap();
        let template = tmp.path().join("Car.sschtpl");
        s.save_harness_template(&template, false).unwrap();
        // HPRJ-007, HPRJ-008: only name and location; the options come along.
        let path = s
            .new_harness_project_from_template(tmp.path(), "Van", &template)
            .unwrap();
        assert!(path.starts_with(tmp.path().join("Van")));
        let doc = &s.session().unwrap().doc;
        assert_eq!(seized_core::harness_options::options(doc).len(), 2);
        assert!(s.is_harness_project());
        // Nothing to clean up yet; the statistics count the documents.
        assert_eq!(s.clean_up_harness_project().unwrap().0, 0);
        let st = s.harness_statistics().unwrap();
        assert_eq!(st.documents, 2, "a workspace and a workdesk");
        // The open project is not deleted from the history.
        assert!(
            s.delete_from_history(
                &path,
                seized_store::harness_files::Deletion {
                    files: true,
                    backups: true
                }
            )
            .is_err()
        );
    }
}
