//! Rights management in the app (T7.41, ADR-0117; spec PART-040…043, NEWS-021, UI-045): the
//! rights database at start, the signed-in user's rights, and the Rights management dialog.

use std::collections::BTreeSet;
use std::path::PathBuf;

use eframe::egui;
use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::cloud::{Account, Team};
use seized_core::rights::{self, Database, Kind, Mode, Principal, Right, TriState};
use seized_core::settings::SettingDef;
use seized_core::value::Value;
use seized_store::os_directory::{Entry, Identity};
use seized_store::rights_store;
use seized_store::settings_store;

use crate::state::AppState;

/// The station setting naming the rights database (PART-041: set per workstation).
pub const PATH_SETTING: &str = "station.rights_database";
/// The station setting naming the central database the one of [`PATH_SETTING`] is a local
/// copy of (PART-041); empty: the database itself is used.
pub const SOURCE_SETTING: &str = "station.rights_database_source";
/// The user setting keeping the account the server confirmed last (PART-040): it signs in
/// while the server is out of reach.
pub const CLOUD_ACCOUNT_SETTING: &str = "user.rights.cloud_account";
/// Marks a station as installed: from then on the rights database must be there.
const INSTALLED_MARKER: &str = "installed";
/// The parts editor's name among the windows (PART-043).
pub const PARTS_WINDOW: &str = "Parts management";

/// The import of users and groups (PART-042), open.
#[derive(Debug, Clone, PartialEq)]
pub enum Import {
    System {
        find: String,
        /// The accounts found, each with whether it is chosen.
        found: Vec<(Entry, bool)>,
    },
    Server {
        find: String,
        accounts: Vec<Account>,
        teams: Vec<Team>,
        /// The names chosen.
        chosen: BTreeSet<String>,
    },
}

/// The Rights management dialog's state (PART-042, PART-043).
#[derive(Debug, Clone, PartialEq)]
pub struct RightsDialog {
    pub db: Database,
    pub write_protected: bool,
    pub user: Option<usize>,
    pub group: Option<usize>,
    pub find: String,
    pub import: Option<Import>,
    pub new_group: String,
    pub import_path: String,
    /// Where the database is, as typed: its path and, for a local copy, the central one's.
    pub path: String,
    pub source: String,
    pub error: Option<String>,
}

impl AppState {
    /// Where the rights database is (PART-041).
    pub fn rights_path(&self) -> PathBuf {
        self.expanded_path(&self.settings.text(PATH_SETTING))
            .unwrap_or_else(|| {
                self.config
                    .root
                    .join("station")
                    .join(rights_store::FILE_NAME)
            })
    }

    /// The central database a local copy is made of, none without a local copy.
    fn rights_source(&self) -> Option<PathBuf> {
        self.expanded_path(&self.settings.text(SOURCE_SETTING))
    }

    fn expanded_path(&self, text: &str) -> Option<PathBuf> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        settings_store::program_path_vars(&self.config, &self.settings, self.env.as_ref())
            .expand(text)
            .map(PathBuf::from)
            .ok()
    }

    /// Why the location of the rights database cannot change (PART-041): only an
    /// administrator changes it.
    pub(crate) fn rights_location_locked(&self, path: &str) -> Option<String> {
        ([PATH_SETTING, SOURCE_SETTING].contains(&path) && !self.rights.is_all())
            .then(|| "Only an administrator changes where the rights database is".into())
    }

    fn installed_marker(&self) -> PathBuf {
        self.config.root.join("station").join(INSTALLED_MARKER)
    }

    /// The settings saying where the rights database is.
    pub(crate) fn rights_location(&self) -> [String; 2] {
        [PATH_SETTING, SOURCE_SETTING].map(|s| self.settings.text(s))
    }

    /// Puts `location` back after settings were read or reset as a whole, unless the user is
    /// an administrator (PART-041).
    pub(crate) fn keep_rights_location(&mut self, location: [String; 2]) -> Result<(), String> {
        if self.rights.is_all() || self.rights_location() == location {
            return Ok(());
        }
        for (setting, text) in [PATH_SETTING, SOURCE_SETTING].into_iter().zip(location) {
            self.settings
                .set(setting, Value::Text(text))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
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
        let mut windows: Vec<&str> = crate::dock::Tab::PANELS.iter().map(|t| t.title()).collect();
        windows.push(PARTS_WINDOW);
        rights::catalogue(self.actions.defs(), &windows, &pages)
    }

    /// Who signs in (PART-040): the account the server confirms in cloud mode, the account
    /// the operating system signed in with rights management, else the user's name.
    fn identity(&mut self, mode: Mode) -> Identity {
        let named = |name: String| Identity {
            name,
            groups: Vec::new(),
        };
        match mode {
            Mode::Without => named(self.env.user()),
            Mode::OsUser => self.env.identity().unwrap_or_else(|e| {
                self.report_error(format!("Nobody is signed in: {e}"));
                Identity::default()
            }),
            Mode::Cloud => named(self.cloud_account().unwrap_or_else(|e| {
                self.report_error(format!("Nobody is signed in: {e}"));
                String::new()
            })),
        }
    }

    /// The account of the kept server connection, confirmed by the server; out of its reach,
    /// the one it confirmed last. Empty without a connection.
    fn cloud_account(&mut self) -> Result<String, String> {
        let Some(c) = crate::cloud_ui::load_connection(&self.config.root) else {
            return Ok(String::new());
        };
        match self.cloud_client(&c)?.me() {
            Ok(me) => {
                let name = me.account.email;
                self.set_setting(CLOUD_ACCOUNT_SETTING, Value::Text(name.clone()))?;
                Ok(name)
            }
            Err(e) if e.starts_with(seized_cloud::UNREACHABLE) => {
                Ok(self.settings.text(CLOUD_ACCOUNT_SETTING))
            }
            Err(e) => Err(e),
        }
    }

    /// Signs in again after the server connection changed, when it decides who signs in.
    pub(crate) fn cloud_connection_changed(&mut self) {
        if let Some(db) = self.rights_db.clone().filter(|db| db.mode == Mode::Cloud) {
            self.sign_in(db);
        }
    }

    /// Takes the central database over into the local copy (PART-041); out of its reach the
    /// copy stays as it is, which is what it is for.
    fn refresh_rights_copy(&mut self) -> Result<(), String> {
        let Some(source) = self.rights_source() else {
            return Ok(());
        };
        let path = self.rights_path();
        match rights_store::load(&source) {
            Ok(db) if rights_store::load(&path).as_ref() == Ok(&db) => Ok(()),
            Ok(db) => rights_store::create(&path, &db),
            Err(e) => {
                self.log_message(
                    seized_store::system_log::modules::APPLICATION,
                    3,
                    seized_store::system_log::Severity::Warning,
                    &format!("The local copy of the rights database is used: {e}"),
                    None,
                );
                Ok(())
            }
        }
    }

    /// Installs the rights database on a station's first start, then loads it and signs the
    /// user in (PART-041). An error means the program must not start.
    pub fn start_rights(&mut self) -> Result<(), String> {
        self.refresh_rights_copy()?;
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
    pub fn sign_in(&mut self, mut db: Database) {
        let catalogue = self.rights_catalogue();
        rights::adopt_windows(&mut db, &catalogue);
        let me = self.identity(db.mode);
        self.rights = rights::effective(&db, &me.name, &me.groups, &catalogue);
        self.signed_in = me.name;
        self.rights_db = Some(db);
    }

    /// The name working sections know the user by (PRJ-076): who signed in (PART-040), before
    /// that the operating system's user name.
    pub fn sign_in_name(&self) -> String {
        if self.rights_db.is_some() {
            self.signed_in.clone()
        } else {
            self.env.user()
        }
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
        if self.may(rights::EDIT_MASTER_DATA) && !self.window_locked {
            Ok(())
        } else {
            Err("You have no right to edit master data".into())
        }
    }

    /// Runs `show`, the contents of window `title`; without its right they change nothing
    /// (PART-043).
    pub fn in_window<R>(&mut self, title: &str, show: impl FnOnce(&mut Self) -> R) -> R {
        let locked = self.window_locked || !self.may(&rights::window(title));
        let outer = std::mem::replace(&mut self.window_locked, locked);
        let r = show(self);
        self.window_locked = outer;
        r
    }

    /// The members and teams of the server (PART-042).
    fn server_directory(&self) -> Result<(Vec<Account>, Vec<Team>), String> {
        let c = crate::cloud_ui::load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let client = self.cloud_client(&c)?;
        Ok((client.accounts()?, client.teams()?))
    }

    /// Whether command `id` is hidden because its right is revoked (PART-043). Commands also
    /// used elsewhere stay, disabled, and say why.
    pub fn is_revoked(&self, id: &str) -> bool {
        !rights::SHARED_ACTIONS.contains(&id) && !self.actions.is_allowed(self, id)
    }

    /// Opens Rights management (PART-042): administrators only.
    pub fn open_rights_dialog(&mut self) -> Result<(), String> {
        if !self.rights.is_all() {
            return Err("Only an administrator manages rights".into());
        }
        let path = self.rights_path();
        let mut db = match &self.rights_db {
            Some(db) => db.clone(),
            None => rights_store::load(&path)?,
        };
        rights::adopt_windows(&mut db, &self.rights_catalogue());
        self.rights_dialog = Some(RightsDialog {
            db,
            write_protected: rights_store::is_write_protected(
                &self.rights_source().unwrap_or(path),
            ),
            user: None,
            group: None,
            find: String::new(),
            import: None,
            new_group: String::new(),
            import_path: String::new(),
            path: self.settings.text(PATH_SETTING),
            source: self.settings.text(SOURCE_SETTING),
            error: None,
        });
        Ok(())
    }

    /// Uses the rights database at `path` from now on, as a local copy of the one at `source`
    /// if that is not empty (PART-041). A database there is taken as it is; where there is
    /// none, one is made of the current one.
    pub fn move_rights_database(&mut self, path: &str, source: &str) -> Result<(), String> {
        if !self.rights.is_all() {
            return Err("Only an administrator changes where the rights database is".into());
        }
        let current = self.rights_db.clone().ok_or("no rights database is open")?;
        let file = self
            .expanded_path(path)
            .ok_or("Enter where the rights database is")?;
        let central = self.expanded_path(source);
        if central.as_ref() == Some(&file) {
            return Err("A local copy needs another place than the central database".into());
        }
        let main = central.as_ref().unwrap_or(&file);
        let db = if main.exists() {
            rights_store::load(main)?
        } else {
            rights_store::create(main, &current)?;
            current
        };
        rights::check_administrator(&db)?;
        if central.is_some() {
            rights_store::create(&file, &db)?;
        }
        self.set_setting(PATH_SETTING, Value::Text(path.trim().into()))?;
        self.set_setting(SOURCE_SETTING, Value::Text(source.trim().into()))?;
        self.sign_in(db);
        Ok(())
    }

    /// OK (PART-042): the dialog's database saved and the user signed in again.
    pub fn apply_rights(&mut self, d: &RightsDialog) -> Result<(), String> {
        rights::check_administrator(&d.db)?;
        // The central database first: the local copy follows what everybody gets.
        if let Some(source) = self.rights_source() {
            rights_store::save(&source, &d.db)?;
        }
        rights_store::save(&self.rights_path(), &d.db)?;
        self.sign_in(d.db.clone());
        Ok(())
    }
}

fn tri_box(ui: &mut egui::Ui, state: TriState, label: &str) -> bool {
    let mut on = state == TriState::All;
    let r = ui.add(egui::Checkbox::new(&mut on, label).indeterminate(state == TriState::Some));
    r.clicked()
}

/// The import from the operating system or the server (PART-042); false once closed.
fn import_ui(state: &AppState, ui: &mut egui::Ui, db: &mut Database, import: &mut Import) -> bool {
    let i = &state.i18n;
    let mut error = None;
    let mut chosen_now: Vec<Principal> = Vec::new();
    match import {
        Import::System { find, found } => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                let r = ui.text_edit_singleline(find).labelled_by(l.id);
                let enter = r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter));
                if ui.button(i.tr("Search")).clicked() || enter {
                    match seized_store::os_directory::entries(find) {
                        Ok(all) => *found = all.into_iter().map(|e| (e, false)).collect(),
                        Err(e) => error = Some(e),
                    }
                }
            });
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .show(ui, |ui| {
                    for (e, on) in found.iter_mut() {
                        let icon = if e.group { "👥" } else { "👤" };
                        ui.checkbox(on, format!("{icon} {}  {}", e.name, e.description));
                    }
                });
            chosen_now.extend(found.iter().filter(|(_, on)| *on).map(|(e, _)| Principal {
                name: e.name.clone(),
                kind: if e.group {
                    Kind::DirectoryGroup
                } else {
                    Kind::OsUser
                },
                description: e.description.clone(),
                team: String::new(),
                members: Vec::new(),
                groups: BTreeSet::new(),
            }));
        }
        Import::Server {
            find,
            accounts,
            teams,
            chosen,
        } => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                ui.text_edit_singleline(find).labelled_by(l.id);
            });
            let (alone, in_teams) = rights::cloud_choices(accounts, teams, find);
            let mut row = |ui: &mut egui::Ui, p: &Principal| {
                let mut on = chosen.contains(&p.name);
                if ui.checkbox(&mut on, principal_text(p)).changed() {
                    if on {
                        chosen.insert(p.name.clone());
                    } else {
                        chosen.remove(&p.name);
                    }
                }
            };
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .show(ui, |ui| {
                    for p in &alone {
                        row(ui, p);
                    }
                    for (team, members) in &in_teams {
                        row(ui, team);
                        // Find opens the teams of the members it matches.
                        egui::CollapsingHeader::new(i.tr("Members"))
                            .id_salt(("team", &team.name))
                            .open((!find.trim().is_empty()).then_some(true))
                            .show(ui, |ui| {
                                for m in members {
                                    row(ui, m);
                                }
                            });
                    }
                });
            // Chosen stays chosen, whatever Find shows now.
            let (alone, in_teams) = rights::cloud_choices(accounts, teams, "");
            let mut all = alone;
            for (team, members) in in_teams {
                all.push(team);
                all.extend(members);
            }
            for p in all {
                if chosen.contains(&p.name) && !chosen_now.iter().any(|c| c.name == p.name) {
                    chosen_now.push(p);
                }
            }
        }
    }
    let mut open = true;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!chosen_now.is_empty(), egui::Button::new(i.tr("Import")))
            .clicked()
        {
            for p in std::mem::take(&mut chosen_now) {
                if let Err(e) = rights::register(db, p) {
                    error = Some(e);
                }
            }
            open = error.is_some();
        }
        if ui.button(i.tr("Cancel")).clicked() {
            open = false;
        }
    });
    let shown = egui::Id::unique("rights_import_error");
    if let Some(e) = error {
        ui.data_mut(|d| d.insert_temp(shown, e));
    }
    if !open {
        ui.data_mut(|d| d.remove::<String>(shown));
    } else if let Some(e) = ui.data(|d| d.get_temp::<String>(shown)) {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    open
}

/// A user, team or group in a list: its kind's icon (PART-042), name and description.
fn principal_text(p: &Principal) -> String {
    let icon = match p.kind {
        Kind::CloudUser => "☁👤",
        Kind::CloudTeam => "☁👥",
        Kind::OsUser => "👤",
        Kind::DirectoryGroup => "👥",
    };
    format!("{icon} {}  {}", p.name, p.description)
}

fn dialog_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    d: &mut RightsDialog,
    catalogue: &[Right],
) -> bool {
    let i = &state.i18n;
    let mut relocate = false;
    ui.label(format!("{}: {}", i.tr("Signed in as"), state.signed_in));
    // PART-041: the location, for administrators, who alone open this dialog.
    egui::CollapsingHeader::new(i.tr("Location of the rights database")).show(ui, |ui| {
        egui::Grid::new("rights_location")
            .num_columns(2)
            .show(ui, |ui| {
                let l = ui.label(i.tr("Rights database"));
                ui.add(egui::TextEdit::singleline(&mut d.path).desired_width(420.0))
                    .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Local copy of"));
                ui.add(egui::TextEdit::singleline(&mut d.source).desired_width(420.0))
                    .labelled_by(l.id)
                    .on_hover_text(i.tr(
                        "The central database this one is copied from at each start; empty: no copy, the database above is used directly",
                    ));
                ui.end_row();
            });
        relocate = ui
            .button(i.tr("Use this location"))
            .on_hover_text(i.tr(
                "A database there is taken as it is; without one, the current one is stored there. Unsaved changes in this window are lost",
            ))
            .clicked();
    });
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
        if ui
            .button(i.tr("Import from the operating system…"))
            .clicked()
        {
            d.import = Some(Import::System {
                find: String::new(),
                found: Vec::new(),
            });
        }
        if ui.button(i.tr("Import from the server…")).clicked() {
            match state.server_directory() {
                Ok((accounts, teams)) => {
                    d.import = Some(Import::Server {
                        find: String::new(),
                        accounts,
                        teams,
                        chosen: BTreeSet::new(),
                    });
                }
                Err(e) => d.error = Some(e),
            }
        }
        let mut delete = None;
        for (k, p) in d.db.principals.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(d.user == Some(k), principal_text(p))
                    .on_hover_text(i.tr(p.kind.label()))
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
    relocate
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
    let (mut ok, mut cancel, mut relocate) = (false, false, false);
    egui::Window::new(title)
        .id(egui::Id::unique("rights_management"))
        .default_size([900.0, 520.0])
        .show(ctx, |ui| {
            relocate = dialog_ui(state, ui, &mut d, &catalogue);
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if let Some(mut import) = d.import.take() {
        let title = match &import {
            Import::System { .. } => "Import from the operating system",
            Import::Server { .. } => "Import from the server",
        };
        let mut keep = true;
        egui::Window::new(i.tr(title))
            .id(egui::Id::unique("rights_import"))
            .default_width(420.0)
            .show(ctx, |ui| {
                keep = import_ui(state, ui, &mut d.db, &mut import);
            });
        d.import = keep.then_some(import);
    }
    if relocate {
        match state
            .move_rights_database(&d.path, &d.source)
            .and_then(|()| state.open_rights_dialog())
        {
            // Opened again on the database now used, unless it made the user no administrator.
            Ok(()) => return,
            Err(e) if state.rights.is_all() => d.error = Some(e),
            Err(e) => {
                state.report_error(e);
                return;
            }
        }
    }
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
        s.rights.is_all()
            || rights::SIGN_IN_ACTIONS.contains(&def.id)
            || s.rights.allows(&rights::required(def, channel))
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

    fn principal(name: &str, kind: Kind, group: &str) -> Principal {
        Principal {
            name: name.into(),
            kind,
            description: String::new(),
            team: String::new(),
            members: Vec::new(),
            groups: [group.to_string()].into(),
        }
    }

    /// Rights management by operating-system user, with an administrator who is not the
    /// signed-in one, and the signed-in user in `group`.
    fn sign_in_as(s: &mut AppState, group: &str) {
        s.open_rights_dialog().unwrap();
        let mut d = s.rights_dialog.take().unwrap();
        d.db.mode = Mode::OsUser;
        let me = s.env.user();
        d.db.principals = vec![
            principal("boss", Kind::OsUser, "Administrators"),
            principal(&me, Kind::OsUser, group),
        ];
        s.apply_rights(&d).unwrap();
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
        assert_eq!(s.signed_in, s.env.user());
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
        sign_in_as(&mut s, "Guests");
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

    #[test]
    fn rights_management_without_an_administrator_is_not_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = installed(tmp.path());
        s.open_rights_dialog().unwrap();
        let mut d = s.rights_dialog.take().unwrap();
        d.db.mode = Mode::OsUser;
        assert!(s.apply_rights(&d).is_err());
        s.start_rights().unwrap();
        assert!(s.rights.is_all(), "the stored database is as it was");
    }

    #[test]
    fn revoked_commands_are_hidden_and_windows_locked() {
        // PART-043: a revoked command is not offered, one also used elsewhere stays disabled;
        // a window without its right opens and changes nothing.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = installed(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.open_rights_dialog().unwrap();
        let mut d = s.rights_dialog.take().unwrap();
        let editors =
            d.db.groups
                .iter_mut()
                .find(|g| g.name == "Schematic editors")
                .unwrap();
        for r in [
            rights::command("page.new"),
            rights::command("edit.delete"),
            rights::window("Pages"),
        ] {
            assert!(editors.rights.remove(&r), "{r} is in the tree");
        }
        s.apply_rights(&d).unwrap();
        sign_in_as(&mut s, "Schematic editors");
        assert!(!s.offers("page.new"));
        assert!(s.offers("page.open"));
        assert!(s.offers("edit.delete") && !s.action_enabled("edit.delete"));
        let e = s
            .run_action(None, "edit.delete", &mut Default::default())
            .unwrap_err();
        assert!(e.to_string().contains("rights settings"), "{e}");
        assert!(s.can_edit());
        assert!(!s.in_window("Pages", |s| s.can_edit()));
        assert!(s.in_window("Devices", |s| s.can_edit()));
        assert!(s.can_edit(), "locked only while the window is drawn");
    }

    #[test]
    fn only_an_administrator_moves_the_database() {
        // PART-041: the location, and the central database a local copy follows.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = installed(tmp.path());
        let share = tmp.path().join("share").join("rights.srdb");
        let copy = tmp.path().join("copy.srdb");
        let text = |p: &std::path::Path| p.display().to_string();
        s.move_rights_database(&text(&copy), &text(&share)).unwrap();
        assert!(share.is_file() && copy.is_file());
        assert_eq!(s.rights_path(), copy);
        assert!(s.move_rights_database(&text(&copy), &text(&copy)).is_err());
        // Saved to both.
        sign_in_as(&mut s, "Guests");
        assert_eq!(rights_store::load(&share), rights_store::load(&copy));
        for setting in [PATH_SETTING, SOURCE_SETTING] {
            assert!(s.set_setting(setting, Value::Text("x".into())).is_err());
        }
        assert!(s.move_rights_database("x", "").is_err());
        s.reset_settings("station").unwrap();
        assert_eq!(s.rights_path(), copy, "nor by resetting everything");
        // The central database changes elsewhere: taken over at the next start.
        let mut db = rights_store::load(&share).unwrap();
        db.principals[1].groups = ["Administrators".to_string()].into();
        rights_store::save(&share, &db).unwrap();
        s.start_rights().unwrap();
        assert!(s.rights.is_all());
        // Out of reach, the copy signs in.
        std::fs::remove_file(&share).unwrap();
        s.start_rights().unwrap();
        assert!(s.rights.is_all());
        assert_eq!(rights_store::load(&copy).unwrap(), db);
    }

    #[test]
    fn directory_groups_of_the_system_give_their_rights() {
        // PART-042: the groups come from the operating system, not from a member list.
        struct Member;
        impl seized_store::project_file::Environment for Member {
            fn user(&self) -> String {
                "somebody else".into()
            }
            fn identity(&self) -> Result<Identity, String> {
                Ok(Identity {
                    name: "DOM\\anna".into(),
                    groups: vec!["DOM\\Engineers".into()],
                })
            }
            fn host(&self) -> String {
                "host".into()
            }
            fn pid(&self) -> u32 {
                1
            }
            fn now(&self) -> i64 {
                0
            }
            fn trash(&self, _: &std::path::Path) -> std::io::Result<()> {
                Ok(())
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut s = installed(tmp.path());
        s.open_rights_dialog().unwrap();
        let mut d = s.rights_dialog.take().unwrap();
        d.db.mode = Mode::OsUser;
        d.db.principals = vec![principal(
            "DOM\\Engineers",
            Kind::DirectoryGroup,
            "Administrators",
        )];
        s.apply_rights(&d).unwrap();
        assert!(!s.rights.is_all());
        s.env = Box::new(Member);
        s.start_rights().unwrap();
        assert!(s.rights.is_all());
        assert_eq!(s.signed_in, "DOM\\anna");
    }
}
