//! Automated processing (ADR-0094; spec AUTO-001…006): saving schemes with their
//! scripts, running a scheme on the current project or its selected pages and on several
//! projects, and the Settings and Run dialogs.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, Channel};
use seized_core::automated::{self as au, Step};
use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin};
use seized_core::value::Value;
use seized_store::system_log::{Severity, modules};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// What a run did: steps run and steps that failed (each with a system message).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunReport {
    pub steps: usize,
    pub failed: usize,
}

impl std::ops::AddAssign for RunReport {
    fn add_assign(&mut self, o: RunReport) {
        self.steps += o.steps;
        self.failed += o.failed;
    }
}

impl AppState {
    /// The scripts directory of the company (`company.scripts_dir`, path variables
    /// expanded).
    pub fn scripts_dir(&self) -> Result<PathBuf, String> {
        seized_store::settings_store::program_path_vars(
            &self.config,
            &self.settings,
            self.env.as_ref(),
        )
        .expand(&self.settings.text(au::SCRIPTS_DIR_SETTING))
        .map(PathBuf::from)
        .map_err(|e| format!("Scripts folder: {e}"))
    }

    /// The script file of scheme `name`.
    pub fn automation_script(&self, name: &str) -> Result<PathBuf, String> {
        Ok(self.scripts_dir()?.join(au::script_file_name(name)))
    }

    /// The steps of scheme `name`.
    pub fn automation_steps(&self, name: &str) -> Result<Vec<Step>, String> {
        let s = self
            .automation_schemes
            .get(name)
            .ok_or_else(|| format!("There is no automated processing scheme {name}"))?;
        au::steps(&s.values)
    }

    /// Saves scheme `name` with `steps` (AUTO-003), creating it as a user scheme when it
    /// is new, and (re)writes its script into the scripts directory (AUTO-001).
    pub fn save_automation_scheme(&mut self, name: &str, steps: &[Step]) -> Result<(), String> {
        let script = au::script(name, steps)?;
        let values = au::values(steps);
        let set = &mut self.automation_schemes;
        if set.get(name).is_some() {
            set.save(name, values)
        } else {
            set.create(name, "", SchemeOrigin::User, values).map(drop)
        }
        .map_err(|e| e.to_string())?;
        let set = self.automation_schemes.clone();
        self.save_scheme_set(&set)?;
        self.write_automation_script(name, &script)
    }

    fn write_automation_script(&self, name: &str, script: &str) -> Result<(), String> {
        let file = self.automation_script(name)?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&file, script).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Runs `steps` in order on the current project (AUTO-005): the whole project with
    /// `entire`, else the pages selected in the page navigator. A failing step writes a
    /// system message and the next one runs (ADR-0094).
    pub fn run_automation(&mut self, steps: &[Step], entire: bool) -> RunReport {
        let project = self
            .project
            .as_ref()
            .map(|p| p.path.display().to_string())
            .unwrap_or_default();
        let mut report = RunReport::default();
        for (row, step) in steps.iter().enumerate() {
            report.steps += 1;
            let result = step.context(entire).and_then(|(action, params)| {
                let mut c: ActionContext = params.into_iter().collect();
                self.run_action(Some(Channel::Script), action, &mut c)
                    .map_err(|e| e.to_string())
            });
            if let Err(e) = result {
                report.failed += 1;
                let label = au::entry(&step.entry).map_or(step.entry.as_str(), |e| e.label);
                let text = format!("{project}: row {} ({label}): {e}", row + 1);
                self.log_message(modules::AUTOMATION, 1, Severity::Error, &text, None);
            }
        }
        report
    }

    /// Runs scheme `name` on each project of `projects` in turn with the project scope
    /// (AUTO-006); projects the run opened are closed again. A project that cannot be
    /// opened counts as one failed step.
    pub fn run_automation_on_projects(
        &mut self,
        name: &str,
        projects: &[PathBuf],
    ) -> Result<RunReport, String> {
        let steps = self.automation_steps(name)?;
        let mut report = RunReport::default();
        for path in projects {
            report += self.run_automation_on(path, &steps);
        }
        Ok(report)
    }

    fn run_automation_on(&mut self, path: &Path, steps: &[Step]) -> RunReport {
        // NEWS-022: a project of an older version opens only once it is imported.
        if let Some(step) = steps.iter().find(|s| s.entry == au::IMPORT_ENTRY) {
            let result = step.context(true).and_then(|(action, params)| {
                let mut c: ActionContext = params.into_iter().collect();
                c.set("Project", path.display().to_string());
                self.run_action(Some(Channel::Script), action, &mut c)
                    .map_err(|e| e.to_string())
            });
            if let Err(e) = result {
                let text = format!("{}: {e}", path.display());
                self.log_message(modules::AUTOMATION, 2, Severity::Error, &text, None);
                return RunReport {
                    steps: 1,
                    failed: 1,
                };
            }
        }
        let opened = match self.resolve_project(
            Some(&path.display().to_string()),
            seized_store::project_file::OpenMode::Default,
        ) {
            Ok(opened) => opened,
            Err(e) => {
                let text = format!("{}: {e}", path.display());
                self.log_message(modules::AUTOMATION, 2, Severity::Error, &text, None);
                return RunReport {
                    steps: 1,
                    failed: 1,
                };
            }
        };
        let report = self.run_automation(steps, true);
        if opened {
            self.close_path(path);
        }
        report
    }
}

/// The row being set up in the action settings of the Settings dialog (AUTO-003).
#[derive(Debug, Clone, PartialEq)]
pub struct StepEdit {
    /// The row it replaces; none appends it.
    pub row: Option<usize>,
    pub step: Step,
}

/// Settings: Automated processing (AUTO-004).
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsDialog {
    pub scheme: String,
    /// The name typed for New, Copy and Import.
    pub name: String,
    pub steps: Vec<Step>,
    /// The entry chosen in Available actions.
    pub available: Option<usize>,
    /// The row chosen in Selected actions.
    pub selected: Option<usize>,
    pub edit: Option<StepEdit>,
    /// The run dialog this one was opened from, shown again when it closes.
    pub then_run: Option<RunDialog>,
    pub error: Option<String>,
}

impl SettingsDialog {
    /// Adds catalogue entry `entry` (AUTO-003): one with settings is asked for them first,
    /// and added on OK.
    pub fn add(&mut self, entry: &au::Entry) {
        let step = Step::new(entry);
        if entry.offered.is_empty() {
            self.steps.push(step);
            self.selected = Some(self.steps.len() - 1);
        } else {
            self.edit = Some(StepEdit { row: None, step });
        }
    }

    /// The action settings confirmed with OK.
    pub fn confirm_edit(&mut self) {
        let Some(e) = self.edit.take() else {
            return;
        };
        match e.row.filter(|r| *r < self.steps.len()) {
            Some(r) => self.steps[r] = e.step,
            None => {
                self.steps.push(e.step);
                self.selected = Some(self.steps.len() - 1);
            }
        }
    }

    /// Moves the selected row up or down (the order is the execution order).
    pub fn move_selected(&mut self, up: bool) {
        let Some(r) = self.selected else {
            return;
        };
        let to = if up {
            r.checked_sub(1)
        } else {
            Some(r + 1).filter(|t| *t < self.steps.len())
        };
        if let Some(t) = to {
            self.steps.swap(r, t);
            self.selected = Some(t);
        }
    }

    pub fn remove_selected(&mut self) {
        if let Some(r) = self.selected.filter(|r| *r < self.steps.len()) {
            self.steps.remove(r);
            self.selected = (!self.steps.is_empty()).then(|| r.min(self.steps.len() - 1));
        }
    }
}

/// Run: Automated processing (AUTO-005), or on the projects chosen in project management
/// (AUTO-006).
#[derive(Debug, Clone, PartialEq)]
pub struct RunDialog {
    pub scheme: String,
    /// Apply to entire project: the page selection is ignored.
    pub entire: bool,
    /// The projects of project management; empty: the current project.
    pub projects: Vec<PathBuf>,
    pub error: Option<String>,
}

impl AppState {
    /// Opens the run dialog on the scheme last run; `projects` from project management.
    pub fn ask_automation(&mut self, projects: Vec<PathBuf>) {
        let last = self.settings.text(au::LAST_SCHEME_SETTING).to_string();
        let scheme = if self.automation_schemes.get(&last).is_some() {
            last
        } else {
            DEFAULT_SCHEME.to_string()
        };
        self.dialog = Some(Dialog::AutomationRun(RunDialog {
            scheme,
            entire: !projects.is_empty(),
            projects,
            error: None,
        }));
    }

    /// The Settings dialog on scheme `scheme`.
    pub fn automation_settings_dialog(
        &self,
        scheme: &str,
        then_run: Option<RunDialog>,
    ) -> SettingsDialog {
        let (steps, error) = match self.automation_steps(scheme) {
            Ok(s) => (s, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        SettingsDialog {
            scheme: scheme.to_string(),
            name: String::new(),
            steps,
            available: None,
            selected: None,
            edit: None,
            then_run,
            error,
        }
    }

    /// Runs what the run dialog says and remembers its scheme.
    pub fn run_automation_dialog(&mut self, d: &RunDialog) -> Result<RunReport, String> {
        let report = if d.projects.is_empty() {
            if self.project.is_none() {
                return Err("No project is open".into());
            }
            let steps = self.automation_steps(&d.scheme)?;
            self.run_automation(&steps, d.entire)
        } else {
            self.run_automation_on_projects(&d.scheme, &d.projects)?
        };
        self.set_setting(au::LAST_SCHEME_SETTING, Value::Text(d.scheme.clone()))?;
        Ok(report)
    }
}

/// The scheme drop-down of the run dialog.
fn scheme_combo(ui: &mut egui::Ui, i: &I18n, state: &AppState, scheme: &mut String) {
    let label = ui.label(i.tr("Scheme"));
    egui::ComboBox::from_id_salt("automation_run_scheme")
        .selected_text(scheme.as_str())
        .show_ui(ui, |ui| {
            for n in state.automation_schemes.names() {
                ui.selectable_value(scheme, n.to_string(), n);
            }
        })
        .response
        .labelled_by(label.id);
}

/// The steps as the table shows them: row, action and description.
fn steps_table(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    steps: &mut [Step],
    mut selected: Option<&mut Option<usize>>,
    editable: bool,
) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(260.0)
        .show(ui, |ui| {
            egui::Grid::new(id).striped(true).show(ui, |ui| {
                ui.strong(i.tr("Row"));
                ui.strong(i.tr(if editable {
                    "Selected actions"
                } else {
                    "Actions in selected script"
                }));
                ui.strong(i.tr("Description"));
                ui.end_row();
                for (row, step) in steps.iter_mut().enumerate() {
                    ui.label((row + 1).to_string());
                    let label = au::entry(&step.entry).map_or(step.entry.as_str(), |e| e.label);
                    match selected.as_deref_mut() {
                        Some(sel) => {
                            if ui
                                .selectable_label(*sel == Some(row), i.tr(label))
                                .clicked()
                            {
                                *sel = Some(row);
                            }
                        }
                        None => {
                            ui.label(i.tr(label));
                        }
                    }
                    if editable {
                        ui.text_edit_singleline(&mut step.description);
                    } else {
                        ui.label(&step.description);
                    }
                    ui.end_row();
                }
            });
        });
}

/// The run dialog; true when it closes.
pub fn run_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) -> bool {
    let mut open_settings = false;
    ui.horizontal(|ui| {
        scheme_combo(ui, i, state, &mut d.scheme);
        open_settings = ui
            .button("…")
            .on_hover_text(i.tr("Settings: Automated processing"))
            .clicked();
    });
    if open_settings {
        let back = d.clone();
        state.dialog = Some(Dialog::AutomationSettings(Box::new(
            state.automation_settings_dialog(&d.scheme, Some(back)),
        )));
        return true;
    }
    let mut steps = state.automation_steps(&d.scheme).unwrap_or_default();
    steps_table(ui, i, "automation_run_steps", &mut steps, None, false);
    if d.projects.is_empty() {
        ui.checkbox(&mut d.entire, i.tr("Apply to entire project"));
    } else {
        // AUTO-006: several projects are processed whole.
        ui.label(format!(
            "{} {}",
            d.projects.len(),
            i.tr("project(s) processed one after another")
        ));
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.run_automation_dialog(d) {
            Ok(r) => {
                state.status = format!(
                    "{} {}, {} {}",
                    r.steps,
                    i.tr("action(s) run"),
                    r.failed,
                    i.tr("failed (see the system messages)")
                );
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The settings of one step (AUTO-002): the parameters its entry offers, as the action
/// declares them; true when it closes.
fn step_settings_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    e: &mut StepEdit,
) -> Option<bool> {
    let entry = au::entry(&e.step.entry)?;
    let def = state.actions.get(entry.action)?;
    ui.strong(i.tr(entry.label));
    egui::Grid::new("automation_step_settings").show(ui, |ui| {
        for name in entry.offered {
            let Some(p) = def.params.iter().find(|p| p.name == *name) else {
                continue;
            };
            let label = ui.label(*name).on_hover_text(p.description);
            let value = e.step.params.entry(name.to_string()).or_default();
            if p.allowed == ["0", "1"] {
                let mut on = if value.is_empty() {
                    p.default == "1"
                } else {
                    value == "1"
                };
                if ui.checkbox(&mut on, "").labelled_by(label.id).changed() {
                    *value = if on { "1" } else { "0" }.to_string();
                }
            } else if !p.allowed.is_empty() {
                let shown = if value.is_empty() {
                    p.default.to_string()
                } else {
                    value.clone()
                };
                egui::ComboBox::from_id_salt(("automation_param", *name))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for v in p.allowed {
                            ui.selectable_value(value, v.to_string(), *v);
                        }
                    })
                    .response
                    .labelled_by(label.id);
            } else {
                ui.text_edit_singleline(value)
                    .labelled_by(label.id)
                    .on_hover_text(p.description);
            }
            ui.end_row();
        }
    });
    crate::app::ok_cancel(ui, i, "OK")
}

/// Settings: Automated processing; true when it closes.
pub fn settings_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SettingsDialog,
) -> bool {
    // The action settings of the step being added or changed take the dialog over.
    if let Some(e) = d.edit.as_mut() {
        match step_settings_ui(state, ui, i, e) {
            Some(true) => d.confirm_edit(),
            Some(false) => d.edit = None,
            None => {}
        }
        return false;
    }
    let set = state.automation_schemes.clone();
    let cmd = crate::widgets::scheme_bar(ui, i, "automation_schemes", &set, &d.scheme);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    if let Some(cmd) = cmd {
        let deleted = (cmd == crate::widgets::SchemeCmd::Delete).then(|| d.scheme.clone());
        let config_root = state.config.root.clone();
        let values = au::values(&d.steps);
        match crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: &mut state.automation_schemes,
                selected: &d.scheme,
                origin: SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || values,
            i,
        ) {
            Ok(out) => {
                if out.changed {
                    let set = state.automation_schemes.clone();
                    let mut result = state.save_scheme_set(&set);
                    if let Some(name) = &deleted {
                        // The script goes with its scheme.
                        if let Ok(f) = state.automation_script(name) {
                            let _ = std::fs::remove_file(f);
                        }
                    }
                    // Every user scheme's script follows its steps (Save, New, Copy,
                    // Import).
                    for s in set.of_origin(SchemeOrigin::User) {
                        if result.is_ok() {
                            result = au::steps(&s.values)
                                .and_then(|steps| au::script(&s.name, &steps))
                                .and_then(|text| state.write_automation_script(&s.name, &text));
                        }
                    }
                    if let Err(e) = result {
                        d.error = Some(e);
                    }
                }
                if let Some(n) = out.selected {
                    *d = state.automation_settings_dialog(&n, d.then_run.take());
                }
                if let Some(s) = out.status {
                    state.status = s;
                }
            }
            Err(e) => d.error = Some(e),
        }
    }
    ui.separator();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.strong(i.tr("Available actions"));
            egui::ScrollArea::vertical()
                .id_salt("automation_available")
                .max_height(260.0)
                .show(ui, |ui| {
                    for (n, e) in au::CATALOGUE.iter().enumerate() {
                        let r = ui.selectable_label(d.available == Some(n), i.tr(e.label));
                        if r.clicked() {
                            d.available = Some(n);
                        }
                        if r.double_clicked() {
                            d.add(e);
                        }
                    }
                });
        });
        ui.vertical(|ui| {
            if ui
                .add_enabled(d.available.is_some(), egui::Button::new(">"))
                .on_hover_text(i.tr("Add the action to the scheme"))
                .clicked()
                && let Some(e) = d.available.and_then(|n| au::CATALOGUE.get(n))
            {
                d.add(e);
            }
            let row = d.selected.filter(|r| *r < d.steps.len());
            if ui
                .add_enabled(row.is_some(), egui::Button::new(i.tr("Up")))
                .clicked()
            {
                d.move_selected(true);
            }
            if ui
                .add_enabled(row.is_some(), egui::Button::new(i.tr("Down")))
                .clicked()
            {
                d.move_selected(false);
            }
            let has_settings = row
                .and_then(|r| au::entry(&d.steps[r].entry))
                .is_some_and(|e| !e.offered.is_empty());
            if ui
                .add_enabled(has_settings, egui::Button::new(i.tr("Settings…")))
                .clicked()
                && let Some(r) = row
            {
                d.edit = Some(StepEdit {
                    row: Some(r),
                    step: d.steps[r].clone(),
                });
            }
            if ui
                .add_enabled(row.is_some(), egui::Button::new(i.tr("Remove")))
                .clicked()
            {
                d.remove_selected();
            }
        });
        ui.vertical(|ui| {
            steps_table(
                ui,
                i,
                "automation_steps",
                &mut d.steps,
                Some(&mut d.selected),
                true,
            );
        });
    });
    crate::backstage::show_error(ui, &d.error);
    let editable = state
        .automation_schemes
        .get(&d.scheme)
        .is_some_and(|s| !s.origin.read_only());
    let mut close = false;
    ui.separator();
    ui.horizontal(|ui| {
        let save = |state: &mut AppState, d: &mut SettingsDialog| {
            let r = state.save_automation_scheme(&d.scheme, &d.steps);
            if let Err(e) = &r {
                d.error = Some(e.clone());
            }
            r.is_ok()
        };
        if ui
            .add_enabled(editable, egui::Button::new(i.tr("Save")))
            .on_hover_text(i.tr("Save the scheme and write its script"))
            .clicked()
        {
            save(state, d);
        }
        if ui.button(i.tr("OK")).clicked() && (!editable || save(state, d)) {
            close = true;
        }
        if ui.button(i.tr("Cancel")).clicked() {
            close = true;
        }
    });
    if close && let Some(mut run) = d.then_run.take() {
        run.scheme = d.scheme.clone();
        state.dialog = Some(Dialog::AutomationRun(run));
    }
    close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    fn step(key: &str, params: &[(&str, &str)]) -> Step {
        Step {
            entry: key.into(),
            description: String::new(),
            params: params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    #[test]
    fn the_catalogue_runs_registered_actions_with_their_parameters() {
        // ADR-0094: every entry names a script-enabled action and only parameters it
        // declares, with allowed values where it lists them.
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        for e in au::CATALOGUE {
            let def = s
                .actions
                .get(e.action)
                .unwrap_or_else(|| panic!("{}: no action {}", e.key, e.action));
            assert!(def.channels.script, "{}: not offered to scripts", e.key);
            let declared = |k: &str, v: Option<&str>| {
                let p = def
                    .params
                    .iter()
                    .find(|p| p.name == k)
                    .unwrap_or_else(|| panic!("{}: {} has no {k}", e.key, e.action));
                if let Some(v) = v {
                    assert!(
                        p.allowed.is_empty() || p.allowed.contains(&v),
                        "{}: {k} {v}",
                        e.key
                    );
                }
            };
            for (k, v) in e.fixed {
                declared(k, Some(v));
            }
            if let Some(sc) = e.scope {
                declared(sc.key, Some(sc.project));
                declared(sc.key, Some(sc.pages));
            }
            for k in e.offered {
                declared(k, None);
            }
        }
    }

    #[test]
    fn saving_a_scheme_writes_its_script_into_the_scripts_directory() {
        // AUTO-001 acceptance: a scheme with two actions run on a project; both ran, in
        // order, and the scheme's script is in the company scripts directory.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let dest = tmp.path().join("out");
        let steps = [
            step("project.compress", &[]),
            step(
                "output.backup",
                &[("DESTINATIONPATH", dest.to_str().unwrap())],
            ),
        ];
        s.save_automation_scheme("Release", &steps).unwrap();
        let script = std::fs::read_to_string(s.automation_script("Release").unwrap()).unwrap();
        assert!(script.contains("execute(\"compress\""), "{script}");
        assert!(
            s.automation_script("Release")
                .unwrap()
                .starts_with(s.config.root.join("company"))
        );
        assert_eq!(s.automation_steps("Release").unwrap(), steps);
        let report = s.run_automation(&steps, true);
        assert_eq!(
            report,
            RunReport {
                steps: 2,
                failed: 0
            }
        );
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
    }

    #[test]
    fn a_failing_step_is_logged_and_the_next_one_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let dest = tmp.path().join("out");
        let steps = [
            step("project.check", &[("VERIFICATIONSCHEME", "no such scheme")]),
            step(
                "output.backup",
                &[("DESTINATIONPATH", dest.to_str().unwrap())],
            ),
        ];
        let report = s.run_automation(&steps, true);
        assert_eq!(
            report,
            RunReport {
                steps: 2,
                failed: 1
            }
        );
        assert!(dest.is_dir(), "the backup after the failed check was made");
    }

    #[test]
    fn projects_of_an_older_version_are_imported_by_the_shipped_scheme() {
        // NEWS-022: many projects at once from project management.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let folder = tmp.path().join("projects");
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["A", "B"] {
            s.create_project(&folder, name).unwrap();
            s.close_project();
        }
        let projects = crate::maintenance_actions::projects_in(&folder).unwrap();
        for p in &projects {
            let db = seized_store::project_file::db_path_of(p).unwrap();
            seized_store::downgrade(&db, 1).unwrap();
        }
        let older = |projects: &[PathBuf]| {
            projects
                .iter()
                .filter(|p| AppState::project_needs_upgrade(p).unwrap())
                .count()
        };
        // Any other scheme leaves them as they are: nothing is upgraded unasked.
        s.save_automation_scheme("Compress", &[step("project.compress", &[])])
            .unwrap();
        let report = s.run_automation_on_projects("Compress", &projects).unwrap();
        assert_eq!((report.failed, older(&projects)), (2, 2));
        let report = s
            .run_automation_on_projects(au::IMPORT_SCHEME, &projects)
            .unwrap();
        assert_eq!((report.failed, older(&projects)), (0, 0));
        for name in ["A", "B"] {
            assert!(folder.join(format!("{name}.schema1.sschbak")).is_file());
        }
        assert!(s.project.is_none(), "closed again");
    }

    #[test]
    fn a_batch_over_a_folder_runs_compress_and_backup_on_each_project() {
        // T6.32 acceptance (AUTO-006): each project of a folder compressed and backed up
        // in turn, and closed again.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let folder = tmp.path().join("projects");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        s.create_project(&folder, "A").unwrap();
        s.create_project(&folder.join("sub"), "B").unwrap();
        s.close_project();
        s.close_project();
        let dest = tmp.path().join("backups");
        s.save_automation_scheme(
            "Nightly",
            &[
                step("project.compress", &[]),
                step(
                    "output.backup",
                    &[("DESTINATIONPATH", dest.to_str().unwrap())],
                ),
            ],
        )
        .unwrap();
        let projects = crate::maintenance_actions::projects_in(&folder).unwrap();
        assert_eq!(projects.len(), 2);
        let report = s.run_automation_on_projects("Nightly", &projects).unwrap();
        assert_eq!(
            report,
            RunReport {
                steps: 4,
                failed: 0
            }
        );
        let mut names: Vec<String> = std::fs::read_dir(&dest)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(
            names[0].starts_with('A') && names[1].starts_with('B'),
            "{names:?}"
        );
        assert!(s.project.is_none() && s.others.is_empty());
        assert!(s.run_automation_on_projects("Missing", &projects).is_err());
    }

    #[test]
    fn the_settings_dialog_adds_orders_and_removes_actions() {
        // AUTO-003: an action with settings is asked for them first; the list order is
        // the execution order. AUTO-004: a description is kept when the scheme is saved.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.run_action(None, "tools.automation_settings", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::AutomationSettings(mut d)) = s.dialog.take() else {
            panic!("no settings dialog")
        };
        assert_eq!(d.scheme, DEFAULT_SCHEME);
        d.add(au::entry("output.print").unwrap());
        assert!(d.steps.is_empty(), "print asks for its settings first");
        d.edit
            .as_mut()
            .unwrap()
            .step
            .params
            .insert("NUMBER".into(), "2".into());
        d.confirm_edit();
        d.add(au::entry("project.compress").unwrap());
        d.confirm_edit();
        d.add(au::entry("reports.update").unwrap());
        assert_eq!(
            d.steps.len(),
            3,
            "an action without settings is added at once"
        );
        d.selected = Some(1);
        d.move_selected(true);
        assert_eq!(d.steps[0].entry, "project.compress");
        assert_eq!(d.steps[1].params["NUMBER"], "2");
        d.selected = Some(2);
        d.remove_selected();
        assert_eq!(d.selected, Some(1));
        d.steps[0].description = "first".into();
        s.save_automation_scheme("Release", &d.steps).unwrap();
        let again = s.automation_settings_dialog("Release", None);
        assert_eq!(again.steps, d.steps);
    }

    #[test]
    fn the_run_dialog_runs_on_the_current_project_and_remembers_the_scheme() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.save_automation_scheme("Tidy", &[step("project.compress", &[])])
            .unwrap();
        s.run_action(None, "tools.automation_run", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::AutomationRun(mut d)) = s.dialog.take() else {
            panic!("no run dialog")
        };
        assert!(!d.entire && d.projects.is_empty());
        d.scheme = "Tidy".into();
        let r = s.run_automation_dialog(&d).unwrap();
        assert_eq!(
            r,
            RunReport {
                steps: 1,
                failed: 0
            }
        );
        s.ask_automation(Vec::new());
        let Some(Dialog::AutomationRun(d)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(d.scheme, "Tidy");
    }
}
