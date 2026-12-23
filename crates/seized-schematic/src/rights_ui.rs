//! Rights management in the app (T7.41, ADR-0117; spec PART-040…043, NEWS-021, UI-045): the
//! rights database at start, the signed-in user's rights, and the Rights management dialog.

use std::collections::BTreeSet;
use std::path::PathBuf;

use eframe::egui;
use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::rights::{self, Database, Kind, Mode, Principal, Right, TriState};
use seized_core::settings::SettingDef;
use seized_store::rights_store;
use seized_store::settings_store;

use crate::state::AppState;

/// The station setting naming the rights database (PART-041: set per workstation).
pub const PATH_SETTING: &str = "station.rights_database";
/// The user setting holding the cloud account a cloud sign-in uses (PART-040).
pub const CLOUD_ACCOUNT_SETTING: &str = "user.rights.cloud_account";
/// Marks a station as installed: from then on the rights database must be there.
const INSTALLED_MARKER: &str = "installed";

/// The Rights management dialog's state (PART-042, PART-043).
#[derive(Debug, Clone, PartialEq)]
pub struct RightsDialog {
    pub db: Database,
    pub write_protected: bool,
    pub user: Option<usize>,
    pub group: Option<usize>,
    pub find: String,
    /// The name typed for an imported operating-system user or directory group.
    pub import_name: String,
    pub import_group: bool,
    pub new_group: String,
    pub import_path: String,
    pub error: Option<String>,
}

impl AppState {
    /// Where the rights database is (PART-041).
    pub fn rights_path(&self) -> PathBuf {
        settings_store::program_path_vars(&self.config, &self.settings, self.env.as_ref())
            .expand(&self.settings.text(PATH_SETTING))
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                self.config
                    .root
                    .join("station")
                    .join(rights_store::FILE_NAME)
            })
    }

    fn installed_marker(&self) -> PathBuf {
        self.config.root.join("station").join(INSTALLED_MARKER)
    }

    /// The rights tree (PART-043): every action and settings page of this program.
    pub fn rights_catalogue(&self) -> Vec<Right> {
        let pages: BTreeSet<String> = self
            .settings
            .registry
            .iter()
            .filter(|d| !d.is_hidden())
            .map(SettingDef::page_path)
            .collect();
        let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
        rights::catalogue(self.actions.defs(), &pages)
    }

    /// The name the user signs in with (PART-040): the cloud account in cloud mode, else the
    /// operating-system user name.
    pub fn sign_in_name(&self) -> String {
        let cloud = self.settings.text(CLOUD_ACCOUNT_SETTING);
        match &self.rights_db {
            Some(db) if db.mode == Mode::Cloud && !cloud.trim().is_empty() => cloud.trim().into(),
            _ => self.env.user(),
        }
    }

    /// Installs the rights database on a station's first start, then loads it and signs the
    /// user in (PART-041). An error means the program must not start.
    pub fn start_rights(&mut self) -> Result<(), String> {
        let path = self.rights_path();
        let marker = self.installed_marker();
        if !marker.exists() {
            if !path.exists() {
                let db = rights::default_database(&self.rights_catalogue());
                rights_store::create(&path, &db)?;
            }
            if let Some(dir) = marker.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&marker, b"").map_err(|e| format!("{}: {e}", marker.display()))?;
        }
        let db = rights_store::load(&path)?;
        self.sign_in(db);
        Ok(())
    }

    /// Takes `db` as the rights database and computes the signed-in user's rights.
    pub fn sign_in(&mut self, db: Database) {
        self.rights_db = Some(db);
        let user = self.sign_in_name();
        let db = self.rights_db.as_ref().expect("just set");
        self.rights = rights::effective(db, &user, &[], &self.rights_catalogue());
    }

    /// The startup check of the rights database (PART-041): fatal when it is missing.
    pub fn rights_check(&mut self) -> Option<crate::session::Check> {
        let e = self.start_rights().err()?;
        Some(crate::session::Check {
            title: "Rights database is available".into(),
            found: e,
            required: "the rights database this workstation was installed with".into(),
            remedy: format!("Restore the rights database, or set {PATH_SETTING} to its location."),
            fatal: true,
        })
    }

    /// Whether the signed-in user may do `right`.
    pub fn may(&self, right: &str) -> bool {
        self.rights.allows(right)
    }

    /// Refuses saving master data without the right to edit it (ADR-0117).
    pub fn check_master_data_right(&self) -> Result<(), String> {
        if self.may(rights::EDIT_MASTER_DATA) {
            Ok(())
        } else {
            Err("You have no right to edit master data".into())
        }
    }

    /// Opens Rights management (PART-042): administrators only.
    pub fn open_rights_dialog(&mut self) -> Result<(), String> {
        if !self.rights.is_all() {
            return Err("Only an administrator manages rights".into());
        }
        let path = self.rights_path();
        let db = match &self.rights_db {
            Some(db) => db.clone(),
            None => rights_store::load(&path)?,
        };
        self.rights_dialog = Some(RightsDialog {
            db,
            write_protected: rights_store::is_write_protected(&path),
            user: None,
            group: None,
            find: String::new(),
            import_name: String::new(),
            import_group: false,
            new_group: String::new(),
            import_path: String::new(),
            error: None,
        });
        Ok(())
    }

    /// OK (PART-042): the dialog's database saved and the user signed in again.
    pub fn apply_rights(&mut self, d: &RightsDialog) -> Result<(), String> {
        rights_store::save(&self.rights_path(), &d.db)?;
        self.sign_in(d.db.clone());
        Ok(())
    }
}

/// Imports an operating-system user or directory group by name (PART-042): no rights until
/// groups are assigned.
pub fn import_principal(db: &mut Database, name: &str, group: bool) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter the user's or group's name".into());
    }
    if db
        .principals
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(name))
    {
        return Err(format!("{name} is registered already"));
    }
    db.principals.push(Principal {
        name: name.into(),
        kind: if group {
            Kind::DirectoryGroup
        } else {
            Kind::OsUser
        },
        description: String::new(),
        team: String::new(),
        members: Vec::new(),
        groups: BTreeSet::new(),
    });
    Ok(())
}

fn tri_box(ui: &mut egui::Ui, state: TriState, label: &str) -> bool {
    let mut on = state == TriState::All;
    let r = ui.add(egui::Checkbox::new(&mut on, label).indeterminate(state == TriState::Some));
    r.clicked()
}

fn dialog_ui(state: &AppState, ui: &mut egui::Ui, d: &mut RightsDialog, catalogue: &[Right]) {
    let i = &state.i18n;
    ui.label(format!(
        "{}: {}",
        i.tr("Signed in as"),
        state.sign_in_name()
    ));
    ui.horizontal(|ui| {
        ui.label(i.tr("Operating mode"));
        for m in Mode::ALL {
            ui.radio_value(&mut d.db.mode, m, i.tr(m.label()));
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Import rights database"));
        ui.text_edit_singleline(&mut d.import_path)
            .labelled_by(l.id);
        if ui.button(i.tr("Import")).clicked() {
            match rights_store::import(std::path::Path::new(d.import_path.trim())) {
                Ok(db) => {
                    d.db = db;
                    d.user = None;
                    d.group = None;
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    ui.separator();
    ui.columns(3, |cols| {
        // Users (PART-042).
        let ui = &mut cols[0];
        ui.strong(i.tr("Users"));
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut d.import_name);
            ui.checkbox(&mut d.import_group, i.tr("Group"));
        });
        if ui.button(i.tr("Import from operating system")).clicked() {
            match import_principal(&mut d.db, &d.import_name, d.import_group) {
                Ok(()) => d.import_name.clear(),
                Err(e) => d.error = Some(e),
            }
        }
        let mut delete = None;
        for (k, p) in d.db.principals.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        d.user == Some(k),
                        format!("{} ({})", p.name, i.tr(p.kind.label())),
                    )
                    .clicked()
                {
                    d.user = Some(k);
                }
                if ui.small_button(i.tr("Delete")).clicked() {
                    delete = Some(k);
                }
            });
        }
        if let Some(k) = delete {
            d.db.principals.remove(k);
            d.user = None;
        }
        if let Some(p) = d.user.and_then(|k| d.db.principals.get_mut(k)) {
            ui.separator();
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Description"));
                ui.text_edit_singleline(&mut p.description)
                    .labelled_by(l.id);
            });
            for g in &d.db.groups {
                let mut on = p.groups.contains(&g.name);
                if ui.checkbox(&mut on, &g.name).changed() {
                    if on {
                        p.groups.insert(g.name.clone());
                    } else {
                        p.groups.remove(&g.name);
                    }
                }
            }
        }
        // Permission groups (PART-043).
        let ui = &mut cols[1];
        ui.strong(i.tr("Permission groups"));
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut d.new_group);
            if ui.button(i.tr("New")).clicked() {
                match rights::create_group(&mut d.db, &d.new_group, "", None, catalogue) {
                    Ok(()) => d.new_group.clear(),
                    Err(e) => d.error = Some(e),
                }
            }
            let source = d
                .group
                .and_then(|k| d.db.groups.get(k))
                .map(|g| g.name.clone());
            if ui
                .add_enabled(source.is_some(), egui::Button::new(i.tr("Copy")))
                .clicked()
            {
                let r =
                    rights::create_group(&mut d.db, &d.new_group, "", source.as_deref(), catalogue);
                match r {
                    Ok(()) => d.new_group.clear(),
                    Err(e) => d.error = Some(e),
                }
            }
        });
        for (k, g) in d.db.groups.iter().enumerate() {
            let name = if g.predefined.is_some() && !g.renamed {
                i.tr(&g.name).to_string()
            } else {
                g.name.clone()
            };
            if ui.selectable_label(d.group == Some(k), name).clicked() {
                d.group = Some(k);
            }
        }
        if let Some(name) = d
            .group
            .and_then(|k| d.db.groups.get(k))
            .map(|g| g.name.clone())
            && ui.button(i.tr("Delete")).clicked()
        {
            match rights::delete_group(&mut d.db, &name) {
                Ok(()) => d.group = None,
                Err(e) => d.error = Some(e),
            }
        }
        if let Some(g) = d.group.and_then(|k| d.db.groups.get(k)) {
            ui.separator();
            ui.label(i.tr("Assigned users"));
            for p in
                d.db.principals
                    .iter()
                    .filter(|p| p.groups.contains(&g.name))
            {
                ui.label(format!("{} {}", p.name, p.description));
            }
        }
        // The rights tree (PART-043).
        let ui = &mut cols[2];
        ui.strong(i.tr("Rights"));
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        });
        let Some(k) = d.group else {
            return;
        };
        let fixed = d.db.groups[k].is_fixed();
        let mut held = rights::group_rights(&d.db.groups[k], catalogue);
        let mut changed = false;
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                if !d.find.trim().is_empty() {
                    for r in rights::find(catalogue, d.find.trim()) {
                        let mut on = held.contains(&r.id);
                        if ui
                            .add_enabled(!fixed, egui::Checkbox::new(&mut on, &r.label))
                            .changed()
                        {
                            if on {
                                held.insert(r.id.clone());
                            } else {
                                held.remove(&r.id);
                            }
                            changed = true;
                        }
                    }
                    return;
                }
                let topics: BTreeSet<&str> = catalogue.iter().map(|r| r.topic.as_str()).collect();
                for t in topics {
                    let st = rights::topic_state(catalogue, t, &held);
                    ui.add_enabled_ui(!fixed, |ui| {
                        if tri_box(ui, st, t) {
                            rights::set_topic(catalogue, t, &mut held, st != TriState::All);
                            changed = true;
                        }
                    });
                    ui.indent(("rights_topic", t), |ui| {
                        for r in catalogue.iter().filter(|r| r.topic == t) {
                            let mut on = held.contains(&r.id);
                            if ui
                                .add_enabled(!fixed, egui::Checkbox::new(&mut on, &r.label))
                                .changed()
                            {
                                if on {
                                    held.insert(r.id.clone());
                                } else {
                                    held.remove(&r.id);
                                }
                                changed = true;
                            }
                        }
                    });
                }
            });
        if changed && !fixed {
            d.db.groups[k].rights = held;
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
}

/// The Rights management window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.rights_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let catalogue = state.rights_catalogue();
    let mut title = i.tr("Rights management").to_string();
    if d.write_protected {
        title = format!("{title} ({})", i.tr("write-protected"));
    }
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new(title)
        .id(egui::Id::unique("rights_management"))
        .default_size([900.0, 520.0])
        .show(ctx, |ui| {
            dialog_ui(state, ui, &mut d, &catalogue);
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if ok {
        match state.apply_rights(&d) {
            Ok(()) => return,
            Err(e) => {
                // PART-041: a write-protected database discards the changes, with a message.
                state.report_error(e.clone());
                d.error = Some(e);
            }
        }
    }
    if !cancel {
        state.rights_dialog = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "settings.rights_management",
            "Rights management…",
            "Operating mode, users and permission groups with their rights; administrators only",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.open_rights_dialog().map_err(crate::actions::fail),
    );
    r.enabled_when("settings.rights_management", |s: &AppState| {
        s.rights.is_all()
    });
    // ADR-0117: every action passes the signed-in user's rights.
    r.set_guard(|s: &AppState, def, channel| {
        s.rights.is_all() || s.rights.allows(&rights::required(def, channel))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    fn installed(tmp: &std::path::Path) -> crate::actions::tests::Checked {
        let mut s = test_state(tmp);
        s.start_rights().unwrap();
        s
    }

    #[test]
    fn a_station_installs_its_database_and_refuses_to_start_without_it() {
        // PART-041 AC: with the database removed the program refuses to start.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = installed(tmp.path());
        assert!(s.rights_path().is_file());
        assert!(
            s.rights.is_all(),
            "without rights management everyone is administrator"
        );
        assert!(s.rights_check().is_none());
        std::fs::remove_file(s.rights_path()).unwrap();
        let check = s.rights_check().expect("a missing database is a finding");
        assert!(check.fatal);
        assert!(check.found.contains("missing"), "{}", check.found);
    }

    #[test]
    fn a_read_only_user_cannot_edit() {
        // T7.41 AC: a guest looks but cannot change anything.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = installed(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        assert!(s.can_edit());
        let mut db = s.rights_db.clone().unwrap();
        db.mode = Mode::OsUser;
        import_principal(&mut db, &s.env.user(), false).unwrap();
        db.principals[0].groups.insert("Guests".into());
        let d = RightsDialog {
            db,
            write_protected: false,
            user: None,
            group: None,
            find: String::new(),
            import_name: String::new(),
            import_group: false,
            new_group: String::new(),
            import_path: String::new(),
            error: None,
        };
        s.apply_rights(&d).unwrap();
        assert!(!s.can_edit());
        let actions = s.actions.clone();
        assert!(
            !actions.is_enabled(&s, "project.delete"),
            "an editing command"
        );
        assert!(
            actions.is_enabled(&s, "project.close"),
            "looking is allowed"
        );
        assert!(!actions.is_enabled(&s, "settings.rights_management"));
        assert!(s.open_rights_dialog().is_err());
        // The settings pages a guest holds stay visible; an editor group without the
        // page's right does not see it.
        assert!(!crate::settings_ui::visible_pages(&s).is_empty());
        // Signed in again from the saved database: still a guest.
        s.start_rights().unwrap();
        assert!(!s.can_edit());
    }
}
