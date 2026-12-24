//! The model variables editor and exchange (T11.59; spec ECA-033, ECA-035, ECA-048): the
//! variables of `seized_core::config_model_vars` as a tree with name and value, export of the
//! selected ones (unsaved edits included) and import into the editor without saving, and the
//! whole-model export and import that overwrites every variable and stores.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, ActionRegistry, Channels, Param};
use seized_core::config_model_vars::{self as mv, Kind};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The editor's state: the values as edited, not yet saved, and the variables chosen for
/// export.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelVarsDialog {
    pub values: BTreeMap<String, String>,
    pub selected: BTreeSet<String>,
    /// Reset the variables not in an imported file to their defaults.
    pub reset_others: bool,
    pub error: Option<String>,
}

impl ModelVarsDialog {
    /// Whether the values differ from those of model `doc`.
    pub fn dirty(&self, doc: &seized_core::object::Document) -> bool {
        self.values != mv::all(doc)
    }

    /// Takes in the variables of `.mdv` file `path` (ECA-033): those in the file are
    /// overwritten, the others kept or, with the reset option, set to their defaults; nothing
    /// is saved.
    pub fn import(&mut self, path: &Path) -> Result<usize, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = mv::read(&text)?;
        self.values = mv::imported(&self.values, &file, self.reset_others);
        Ok(file.len())
    }

    /// Writes the selected variables, as edited, to `.mdv` file `path` (ECA-033).
    pub fn export(&self, path: &Path) -> Result<usize, String> {
        if self.selected.is_empty() {
            return Err("Choose the variables to export".into());
        }
        let chosen: BTreeMap<String, String> = self
            .values
            .iter()
            .filter(|(k, _)| self.selected.contains(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        write(path, &chosen)?;
        Ok(chosen.len())
    }
}

/// Whether variable `key` is a password.
fn secret(key: &str) -> bool {
    mv::variable(key).is_some_and(|v| v.kind == Kind::Secret)
}

fn write(path: &Path, values: &BTreeMap<String, String>) -> Result<(), String> {
    std::fs::write(path, mv::export(values)).map_err(|e| format!("{}: {e}", path.display()))
}

impl AppState {
    /// Opens the model variables editor on the open model's values.
    pub fn open_model_variables(&mut self) {
        let values = self.config_doc().map(mv::all).unwrap_or_default();
        self.dialog = Some(Dialog::ModelVariables(ModelVarsDialog {
            values,
            ..ModelVarsDialog::default()
        }));
    }

    /// Sets the model variables of `values` (key → text) through the unit of work.
    pub fn set_model_variables(&mut self, values: &BTreeMap<String, String>) -> Result<(), String> {
        let mut values = values.clone();
        for (_, v) in values.iter_mut().filter(|(k, _)| secret(k)) {
            if let Some(typed) = v.strip_prefix(mv::TYPED) {
                *v = seized_core::config_secret::seal(&self.config_key()?, typed)?;
            }
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let cs = mv::set(doc, &values)?;
        self.config_commit("Model variables", cs)
    }

    /// Sets one model variable.
    #[cfg(test)]
    pub fn set_model_variable(&mut self, key: &str, text: &str) -> Result<(), String> {
        self.set_model_variables(&BTreeMap::from([(key.to_string(), text.to_string())]))
    }

    /// The value of model variable `key` in the open model; without one, its default.
    pub fn model_var(&self, key: &str) -> String {
        debug_assert!(mv::variable(key).is_some(), "{key} is no model variable");
        match self.config_doc() {
            Some(doc) => mv::get(doc, key),
            None => mv::variable(key).map_or_else(String::new, |v| v.default.to_string()),
        }
    }

    /// Whether model variable `key` is on in the open model.
    pub fn model_flag(&self, key: &str) -> bool {
        self.model_var(key) == "true"
    }

    /// Exports every variable of the open model to `.mdv` file `path` (ECA-033).
    pub fn export_model_variables(&self, path: &Path) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        write(path, &mv::all(doc))
    }

    /// Imports `.mdv` file `path` into the open model and saves it (ECA-033): every variable
    /// is overwritten, those not in the file with their defaults.
    pub fn import_model_variables(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = mv::read(&text)?;
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let values = mv::imported(&mv::all(doc), &file, true);
        self.set_model_variables(&values)?;
        self.save_model()
    }
}

/// One variable's value editor, labelled by `label`.
fn value_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    v: &mv::ModelVariable,
    value: &mut String,
    label: egui::Id,
) {
    match v.kind {
        Kind::Text => {
            ui.text_edit_singleline(value).labelled_by(label);
        }
        Kind::Secret => {
            // What is stored is not shown; typing replaces it.
            let mut typed = value
                .strip_prefix(mv::TYPED)
                .unwrap_or_default()
                .to_string();
            let hint = if value.is_empty() { "" } else { i.tr("Stored") };
            let r = ui
                .add(
                    egui::TextEdit::singleline(&mut typed)
                        .password(true)
                        .hint_text(hint),
                )
                .labelled_by(label);
            if r.changed() {
                *value = if typed.is_empty() {
                    String::new()
                } else {
                    format!("{}{typed}", mv::TYPED)
                };
            }
        }
        Kind::Bool => {
            let mut on = value == "true";
            if ui.checkbox(&mut on, "").labelled_by(label).changed() {
                *value = on.to_string();
            }
        }
        Kind::Int { min, max } => {
            let mut n = value.parse::<i64>().unwrap_or(min);
            if ui
                .add(egui::DragValue::new(&mut n).range(min..=max))
                .labelled_by(label)
                .changed()
            {
                *value = n.to_string();
            }
        }
        Kind::Choice(choices) => {
            egui::ComboBox::from_id_salt(ui.make_persistent_id(v.key))
                .selected_text(i.tr(value))
                .show_ui(ui, |ui| {
                    for c in choices {
                        if ui.selectable_label(value == c, i.tr(c)).clicked() {
                            *value = (*c).to_string();
                        }
                    }
                })
                .response
                .labelled_by(label);
        }
    }
}

/// The variables of group path `group` and below, as a tree.
fn tree_ui(ui: &mut egui::Ui, i: &I18n, d: &mut ModelVarsDialog, group: &str) {
    let depth = if group.is_empty() {
        0
    } else {
        group.split('/').count()
    };
    let within = |g: &str| group.is_empty() || g == group || g.starts_with(&format!("{group}/"));
    // The sub-groups one level down, in catalogue order.
    let mut subs: Vec<&str> = Vec::new();
    for v in mv::VARIABLES {
        if within(v.group) && v.group != group {
            let end = v
                .group
                .match_indices('/')
                .nth(depth)
                .map_or(v.group.len(), |(n, _)| n);
            let sub = &v.group[..end];
            if !subs.contains(&sub) {
                subs.push(sub);
            }
        }
    }
    for sub in subs {
        let name = sub.rsplit('/').next().unwrap_or(sub);
        egui::CollapsingHeader::new(i.tr(name))
            .id_salt(("model_vars", sub))
            .default_open(true)
            .show(ui, |ui| tree_ui(ui, i, d, sub));
    }
    if group.is_empty() {
        return;
    }
    egui::Grid::new(("model_vars_grid", group))
        .num_columns(3)
        .show(ui, |ui| {
            for v in mv::VARIABLES.iter().filter(|v| v.group == group) {
                let mut chosen = d.selected.contains(v.key);
                if ui
                    .checkbox(&mut chosen, "")
                    .on_hover_text(i.tr("Export this variable"))
                    .changed()
                {
                    if chosen {
                        d.selected.insert(v.key.to_string());
                    } else {
                        d.selected.remove(v.key);
                    }
                }
                // ECA-035: an obsolete variable stays editable for older models, flagged.
                let label = if v.obsolete {
                    format!("{} ({})", i.tr(v.label), i.tr("obsolete"))
                } else {
                    i.tr(v.label).to_string()
                };
                let l = ui.label(label).on_hover_text(i.tr(v.help));
                let value = d.values.entry(v.key.to_string()).or_default();
                value_ui(ui, i, v, value, l.id);
                ui.end_row();
            }
        });
}

/// The model variables editor (ECA-033); whether it closes.
pub fn editor_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ModelVarsDialog,
) -> bool {
    let Some(doc) = state.config_doc() else {
        ui.weak(i.tr("Choose a model file"));
        return ui.button(i.tr("Close")).clicked();
    };
    let dirty = d.dirty(doc);
    egui::ScrollArea::vertical()
        .max_height(420.0)
        .show(ui, |ui| tree_ui(ui, i, d, ""));
    ui.checkbox(
        &mut d.reset_others,
        i.tr("Reset model variables not contained in the import file to default values"),
    );
    crate::backstage::show_error(ui, &d.error);
    let base = state.config_base_dir();
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Export…")).clicked()
            && let Some(f) = state.picker.save_file(
                &base,
                "model_variables.mdv",
                crate::picker::FileKind::ModelVariables,
            )
        {
            match d.export(&f) {
                Ok(n) => state.status = format!("{} {n}", i.tr("Model variables exported:")),
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Import…")).clicked()
            && let Some(f) = state
                .picker
                .open_file(&base, crate::picker::FileKind::ModelVariables)
        {
            match d.import(&f) {
                Ok(n) => state.status = format!("{} {n}", i.tr("Model variables imported:")),
                Err(e) => d.error = Some(e),
            }
        }
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            let values = d.values.clone();
            match state
                .set_model_variables(&values)
                .and_then(|()| state.save_model())
            {
                Ok(()) => d.error = None,
                Err(e) => d.error = Some(e),
            }
        }
        close = ui.button(i.tr("Close")).clicked();
    });
    close
}

fn failed(e: impl std::fmt::Display) -> ActionError {
    ActionError::Failed(e.to_string())
}

const FILE: &[Param] = &[Param::required(
    "FileName",
    "The model variables file (.mdv)",
)];

pub(crate) fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "config.model_variables",
            "Model variables",
            "Edit, export and import the model's variables (ECA-033)",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.config_doc()
                .ok_or_else(|| failed("Choose a model file"))?;
            s.open_model_variables();
            Ok(())
        },
    );
    let off_ribbon = Channels::new(true, true, false);
    r.register(
        ActionDef::new(
            "config.export_model_variables",
            "Export model variables",
            "Write every variable of the model to a model variables file (ECA-033)",
        )
        .params(FILE)
        .channels(off_ribbon),
        |s: &mut AppState, c| {
            let f = PathBuf::from(c.get("FileName").unwrap_or_default().trim());
            s.export_model_variables(&f).map_err(failed)
        },
    );
    r.register(
        ActionDef::new(
            "config.import_model_variables",
            "Import model variables",
            "Overwrite every variable of the model from a model variables file and save (ECA-033)",
        )
        .params(FILE)
        .channels(off_ribbon),
        |s: &mut AppState, c| {
            let f = PathBuf::from(c.get("FileName").unwrap_or_default().trim());
            s.import_model_variables(&f).map_err(failed)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::action::ActionContext;
    use seized_core::config_model_vars::POSITIVE_LOGIC_KEY;
    use seized_core::support::SUPPORT_ADDRESS_KEY;

    #[test]
    fn the_editor_exports_selected_edits_and_imports_without_saving() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                seized_core::value::Value::Text("empty".into()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        s.open_model_variables();
        let Some(Dialog::ModelVariables(mut d)) = s.dialog.take() else {
            panic!("the editor opens");
        };
        // ECA-033 AC: export two variables (one an unsaved edit), change both, import: only
        // those two revert.
        d.values.insert(POSITIVE_LOGIC_KEY.into(), "true".into());
        d.values
            .insert(SUPPORT_ADDRESS_KEY.into(), "help@acme.example".into());
        d.selected = [POSITIVE_LOGIC_KEY, SUPPORT_ADDRESS_KEY]
            .map(String::from)
            .into();
        let file = tmp.path().join("v.mdv");
        assert_eq!(d.export(&file), Ok(2));
        d.values.insert(POSITIVE_LOGIC_KEY.into(), "false".into());
        d.values
            .insert(SUPPORT_ADDRESS_KEY.into(), "other@acme.example".into());
        let unit = seized_core::config_layout3d::ANGLE_UNIT_KEY;
        d.values.insert(unit.into(), "Radians".into());
        assert_eq!(d.import(&file), Ok(2));
        assert_eq!(d.values[POSITIVE_LOGIC_KEY], "true");
        assert_eq!(d.values[SUPPORT_ADDRESS_KEY], "help@acme.example");
        assert_eq!(d.values[unit], "Radians", "not in the file: kept");
        // Not saved by the import.
        assert!(d.dirty(s.config_doc().unwrap()));
        assert!(!mv::flag(s.config_doc().unwrap(), POSITIVE_LOGIC_KEY));
        // With the reset option the others go back to their defaults.
        d.reset_others = true;
        d.import(&file).unwrap();
        assert_eq!(d.values[unit], "Degrees");
        // Nothing chosen, nothing exported.
        d.selected.clear();
        assert!(d.export(&file).is_err());
        // The whole-model path: export all, then import overwrites all and stores.
        s.set_model_variables(&BTreeMap::from([(unit.to_string(), "Radians".to_string())]))
            .unwrap();
        let all = tmp.path().join("all.mdv");
        let mut c = ActionContext::from([("FileName", all.to_str().unwrap())]);
        s.run_action(None, "config.export_model_variables", &mut c)
            .unwrap();
        std::fs::write(
            &file,
            mv::export(&BTreeMap::from([(
                POSITIVE_LOGIC_KEY.to_string(),
                "true".to_string(),
            )])),
        )
        .unwrap();
        let mut c = ActionContext::from([("FileName", file.to_str().unwrap())]);
        s.run_action(None, "config.import_model_variables", &mut c)
            .unwrap();
        let doc = s.config_doc().unwrap();
        assert!(mv::flag(doc, POSITIVE_LOGIC_KEY));
        assert_eq!(
            mv::get(doc, unit),
            "Degrees",
            "overwritten with its default"
        );
        assert!(!s.config_model_dirty(), "stored");
        assert!(mv::read(&std::fs::read_to_string(&all).unwrap()).unwrap()[unit] == "Radians");
    }

    #[test]
    fn the_editor_renders_the_tree_with_the_obsolete_flag() {
        // ECA-035 AC: the office version is shown flagged obsolete.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                seized_core::value::Value::Text("empty".into()),
            )
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        s.open_model_variables();
        let Some(Dialog::ModelVariables(d)) = s.dialog.take() else {
            panic!("the editor opens");
        };
        let i = I18n::new("en");
        let mut h = egui_kittest::Harness::<(Checked, ModelVarsDialog)>::builder()
            .with_size(egui::vec2(800.0, 700.0))
            .build_ui_state(
                |ui: &mut egui::Ui, (s, d): &mut (Checked, ModelVarsDialog)| {
                    editor_ui(s, ui, &i, d);
                },
                (s, d),
            );
        h.run();
        use egui_kittest::kittest::Queryable;
        h.get_by_label("Default office version (obsolete)");
        h.get_by_label("Disciplines");
        h.get_by_label("Mechatronic");
        h.get_by_label("Activation formulas enable");
    }
}
