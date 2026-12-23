//! Backing up and restoring master data categories in the app (T5.33, ADR-0085; spec
//! PRJ-052): the Back up master data dialog (type, directory, the items with their order,
//! sub-folders, file name, description, target directory) and the Restore master data
//! dialog (type, backup directory, the backups with Show contents, description, target
//! directory, sub-folder and Restore in subdirectory).

use std::collections::BTreeSet;
use std::path::PathBuf;

use eframe::egui;
use seized_store::master_data_backup::{self as mb, Entry, Kind};
use seized_store::settings_store;

use crate::i18n::I18n;
use crate::state::AppState;

/// How the items are listed (PRJ-052: ascending, descending or as found).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    Ascending,
    Descending,
    Original,
}

/// The Back up master data dialog (PRJ-052).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BackupDialog {
    pub kind: Kind,
    /// The folder backed up from; empty: the category's master data folder.
    pub directory: String,
    pub order: Order,
    pub subdirectories: bool,
    pub chosen: BTreeSet<String>,
    pub file_name: String,
    pub description: String,
    pub target: String,
    pub message: Option<String>,
}

/// The Restore master data dialog (PRJ-052).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RestoreDialog {
    pub kind: Kind,
    pub backup_directory: String,
    pub backup: Option<PathBuf>,
    pub show_contents: bool,
    /// The target folder; empty: the category's master data folder.
    pub target: String,
    pub in_subdirectory: bool,
    /// Restoring needs the confirmation of what it overwrites or creates.
    pub confirm: Option<String>,
    pub message: Option<String>,
}

impl AppState {
    /// The master data folder of a category (PRJ-052: the default directory).
    pub fn master_data_root(&self, kind: Kind) -> PathBuf {
        match kind {
            Kind::SymbolLibraries => self.symbols_dir.clone(),
            Kind::Forms => self.forms_dir.clone(),
            Kind::PlotFrames => self.plot_frames_dir.clone(),
            Kind::BasicProjects => self.templates_dir.clone(),
            Kind::PartsData => PathBuf::from(self.settings.text(crate::parts_ui::DATABASE_SETTING))
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| self.projects_dir.clone()),
            Kind::Settings => self.config.root.join("user"),
        }
    }

    /// A path typed with path variables (PRJ-052: every directory takes them); empty is
    /// `default`.
    pub(crate) fn typed_path(&self, text: &str, default: PathBuf) -> Result<PathBuf, String> {
        if text.trim().is_empty() {
            return Ok(default);
        }
        settings_store::program_path_vars(&self.config, &self.settings, self.env.as_ref())
            .expand(text.trim())
            .map(PathBuf::from)
            .map_err(|e| e.to_string())
    }

    /// The items the backup dialog lists, in its order.
    pub fn backup_entries(&self, d: &BackupDialog) -> Result<Vec<Entry>, String> {
        let dir = self.typed_path(&d.directory, self.master_data_root(d.kind))?;
        let mut v = mb::entries(d.kind, &dir, d.subdirectories);
        match d.order {
            Order::Ascending | Order::Original => {}
            Order::Descending => v.reverse(),
        }
        Ok(v)
    }

    /// Backs up the dialog's chosen items (PRJ-052); returns the backup file.
    pub fn back_up_master_data(&mut self, d: &BackupDialog) -> Result<PathBuf, String> {
        if self.master_data_editor_open() {
            return Err("Close the master data editors first".into());
        }
        let root = self.master_data_root(d.kind);
        let dir = self.typed_path(&d.directory, root.clone())?;
        let items: Vec<Entry> = self
            .backup_entries(d)?
            .into_iter()
            .filter(|e| d.chosen.contains(&e.name))
            .collect();
        let target_dir = self.typed_path(&d.target, self.backup_dir())?;
        let stem = match d.file_name.trim() {
            "" => d.kind.label().to_lowercase().replace(' ', "_"),
            n => n.to_string(),
        };
        let file = target_dir.join(format!("{stem}.{}", d.kind.backup_extension()));
        mb::back_up(
            d.kind,
            &dir,
            &root,
            &items,
            &d.description,
            &file,
            self.env.now(),
        )?;
        Ok(file)
    }

    /// Where a restore writes (PRJ-052): the target, in the backup's sub-folder when asked.
    pub fn restore_target(&self, d: &RestoreDialog) -> Result<PathBuf, String> {
        let target = self.typed_path(&d.target, self.master_data_root(d.kind))?;
        let info = mb::read_info(d.backup.as_ref().ok_or("Choose a backup")?)?;
        Ok(if d.in_subdirectory && !info.subdirectory.is_empty() {
            target.join(&info.subdirectory)
        } else {
            target
        })
    }

    /// Restores the dialog's backup; without `confirmed`, what it would overwrite or the
    /// folder it would create is asked first (`Err(Ok(question))`).
    pub fn restore_master_data(
        &mut self,
        d: &RestoreDialog,
        confirmed: bool,
    ) -> Result<Vec<String>, Result<String, String>> {
        if self.master_data_editor_open() {
            return Err(Err("Close the master data editors first".into()));
        }
        let backup = d.backup.clone().ok_or(Err("Choose a backup".to_string()))?;
        let target = self.restore_target(d).map_err(Err)?;
        if !confirmed {
            if !target.exists() {
                return Err(Ok(format!(
                    "{} {}",
                    self.i18n.tr("The folder does not exist. Create it?"),
                    target.display()
                )));
            }
            let clash = mb::existing(&backup, &target).map_err(Err)?;
            if !clash.is_empty() {
                return Err(Ok(format!(
                    "{} {}",
                    self.i18n.tr("Overwrite existing master data?"),
                    clash.join(", ")
                )));
            }
        }
        let restored = mb::restore(&backup, &target, true).map_err(Err)?;
        let text = format!(
            "{} {}",
            restored.len(),
            self.i18n.tr("master data item(s) restored")
        );
        self.log_message(
            seized_store::system_log::modules::MASTER_DATA,
            2,
            seized_store::system_log::Severity::Note,
            &text,
            None,
        );
        Ok(restored)
    }
}

fn kind_choice(ui: &mut egui::Ui, i: &I18n, id: &str, kind: &mut Kind) -> bool {
    let before = *kind;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Master data type"));
        egui::ComboBox::from_id_salt(id)
            .selected_text(i.tr(kind.label()))
            .show_ui(ui, |ui| {
                for k in Kind::ALL {
                    ui.selectable_value(kind, k, i.tr(k.label()));
                }
            })
            .response
            .labelled_by(l.id);
    });
    *kind != before
}

fn path_field(ui: &mut egui::Ui, i: &I18n, label: &str, text: &mut String, hint: &std::path::Path) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(label));
        ui.add(
            egui::TextEdit::singleline(text)
                .hint_text(hint.display().to_string())
                .desired_width(360.0),
        )
        .labelled_by(l.id);
    });
}

/// The Back up master data dialog; true when it closes.
pub fn backup_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut BackupDialog) -> bool {
    if kind_choice(ui, i, "backup_kind", &mut d.kind) {
        d.chosen.clear();
        d.directory.clear();
    }
    let root = state.master_data_root(d.kind);
    path_field(ui, i, "Directory", &mut d.directory, &root);
    ui.horizontal(|ui| {
        ui.checkbox(&mut d.subdirectories, i.tr("Back up subdirectories"));
        for (o, label) in [
            (Order::Ascending, "Ascending"),
            (Order::Descending, "Descending"),
            (Order::Original, "Original order"),
        ] {
            ui.radio_value(&mut d.order, o, i.tr(label));
        }
    });
    match state.backup_entries(d) {
        Ok(entries) => {
            egui::ScrollArea::vertical()
                .id_salt("backup_entries")
                .max_height(220.0)
                .show(ui, |ui| {
                    for e in &entries {
                        let mut on = d.chosen.contains(&e.name);
                        if ui.checkbox(&mut on, &e.name).changed() {
                            if on {
                                d.chosen.insert(e.name.clone());
                            } else {
                                d.chosen.remove(&e.name);
                            }
                        }
                    }
                    if entries.is_empty() {
                        ui.label(i.tr("No master data of this type in the directory"));
                    }
                });
        }
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File name"));
        ui.text_edit_singleline(&mut d.file_name).labelled_by(l.id);
        ui.label(format!(".{}", d.kind.backup_extension()));
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Description"));
        ui.text_edit_singleline(&mut d.description)
            .labelled_by(l.id);
    });
    let backups = state.backup_dir();
    path_field(ui, i, "Target directory", &mut d.target, &backups);
    if let Some(m) = &d.message {
        ui.label(m);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "Back up") {
        Some(true) => match state.back_up_master_data(d) {
            Ok(f) => {
                state.status = format!("{} {}", i.tr("Backed up to"), f.display());
                true
            }
            Err(e) => {
                d.message = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The Restore master data dialog; true when it closes.
pub fn restore_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut RestoreDialog,
) -> bool {
    if kind_choice(ui, i, "restore_kind", &mut d.kind) {
        d.backup = None;
    }
    let backups = state.backup_dir();
    path_field(ui, i, "Backup directory", &mut d.backup_directory, &backups);
    let dir = if d.backup_directory.trim().is_empty() {
        backups
    } else {
        PathBuf::from(d.backup_directory.trim())
    };
    egui::ScrollArea::vertical()
        .id_salt("restore_backups")
        .max_height(160.0)
        .show(ui, |ui| {
            for b in mb::backups_in(&dir, Some(d.kind)) {
                let name = b
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if ui
                    .selectable_label(d.backup.as_ref() == Some(&b), name)
                    .clicked()
                {
                    d.in_subdirectory = mb::read_info(&b).is_ok_and(|x| !x.subdirectory.is_empty());
                    d.backup = Some(b);
                    d.confirm = None;
                }
            }
        });
    let info = d.backup.as_ref().map(|b| mb::read_info(b));
    match &info {
        Some(Ok(info)) => {
            ui.label(format!("{}: {}", i.tr("Description"), info.description));
            ui.checkbox(&mut d.show_contents, i.tr("Show contents"));
            if d.show_contents {
                for n in &info.items {
                    ui.label(format!("· {n}"));
                }
            }
            let root = state.master_data_root(d.kind);
            path_field(ui, i, "Target directory", &mut d.target, &root);
            ui.label(format!("{}: {}", i.tr("Subdirectory"), info.subdirectory));
            // Disabled when the data came from the master data folder itself.
            ui.add_enabled(
                !info.subdirectory.is_empty(),
                egui::Checkbox::new(&mut d.in_subdirectory, i.tr("Restore in subdirectory")),
            );
        }
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        None => {}
    }
    let mut run: Option<bool> = None;
    if let Some(q) = d.confirm.clone() {
        ui.colored_label(ui.visuals().warn_fg_color, q);
        ui.horizontal(|ui| {
            if ui.button(i.tr("Yes")).clicked() {
                run = Some(true);
            }
            if ui.button(i.tr("No")).clicked() {
                d.confirm = None;
            }
        });
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    ui.separator();
    let mut close = false;
    match crate::app::ok_cancel(ui, i, "Restore") {
        Some(true) => run = Some(false),
        Some(false) => close = true,
        None => {}
    }
    if let Some(confirmed) = run {
        match state.restore_master_data(d, confirmed) {
            Ok(items) => {
                state.status = format!("{} {}", items.len(), i.tr("master data item(s) restored"));
                close = true;
            }
            Err(Ok(q)) => d.confirm = Some(q),
            Err(Err(e)) => {
                d.confirm = None;
                d.message = Some(e);
            }
        }
    }
    close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn a_form_backup_restores_into_its_sub_folder_after_asking() {
        // PRJ-052 acceptance (with forms): backed up from a sub-folder of the forms
        // folder; restoring asks before creating the folder, then recreates it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let forms = tmp.path().join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        let sub = forms.join("customer");
        seized_store::forms_store::save(&sub, &seized_core::form::Form::new("Parts", "parts_list"))
            .unwrap();
        let backups = tmp.path().join("backups");
        let mut d = BackupDialog {
            kind: Kind::Forms,
            subdirectories: true,
            target: backups.display().to_string(),
            file_name: "customer".into(),
            ..Default::default()
        };
        let entries = s.backup_entries(&d).unwrap();
        assert_eq!(entries[0].name, "customer/Parts.sschform");
        assert!(s.back_up_master_data(&d).is_err(), "nothing chosen");
        // From the sub-folder itself, as the acceptance does.
        d.directory = sub.display().to_string();
        d.chosen = s
            .backup_entries(&d)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        let file = s.back_up_master_data(&d).unwrap();
        assert_eq!(file, backups.join("customer.sschbform"));
        // Restored into another forms folder.
        let other = tmp.path().join("other");
        let mut r = RestoreDialog {
            kind: Kind::Forms,
            backup: Some(file),
            target: other.display().to_string(),
            in_subdirectory: true,
            ..Default::default()
        };
        assert_eq!(s.restore_target(&r).unwrap(), other.join("customer"));
        assert!(
            matches!(s.restore_master_data(&r, false), Err(Ok(_))),
            "asks"
        );
        assert_eq!(s.restore_master_data(&r, true).unwrap(), ["Parts.sschform"]);
        assert!(other.join("customer/Parts.sschform").is_file());
        // Directly into the target.
        r.in_subdirectory = false;
        r.target = other.display().to_string();
        assert_eq!(s.restore_target(&r).unwrap(), other);
    }
}
