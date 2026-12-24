//! The parts database in the app (T5.1, ADR-0064; spec PART-001, PART-002): choosing,
//! creating and opening the central parts database file, its parts settings (unit system for
//! exchange, currencies) and the user's parts options.

use eframe::egui;
use seized_core::format::Choice;
use seized_core::parts::{UNIT_SYSTEM_KEY, UnitSystem};
use seized_core::value::Value;
use seized_store::parts_store::{EXTENSION, Format, PartsDb};

use crate::i18n::I18n;
use crate::parts_use::Source;
use crate::state::AppState;

/// The user setting naming the central parts database file (PART-002).
pub const DATABASE_SETTING: &str = "user.parts.database";
/// Where the parts database lies (PART-001, ADR-0105): `file` or `server`, and the server's
/// settings; the password is the session's.
pub const SOURCE_SETTING: &str = "user.parts.source";
pub const SOURCE_FILE: &str = "file";
pub const SOURCE_SERVER: &str = "server";

/// The user's parts options (PART-002), user settings.
pub const OPTIONS: [(&str, &str); 5] = [
    (
        "user.parts.edit_variants_together",
        "Edit the variants of a node together",
    ),
    (
        "user.parts.expand_linked_objects",
        "Expand the tree with linked objects",
    ),
    (
        "user.parts.summarize_function_templates",
        "Summarize function templates automatically",
    ),
    (
        "user.parts.break_up_assemblies",
        "Break up assemblies during part selection",
    ),
    (
        "user.parts.modify_during_selection",
        "Modification allowed during selection",
    ),
];

pub const CURRENCY_KEYS: [&str; 2] = ["parts_db.currency_1", "parts_db.currency_2"];

/// The parts database dialog (PART-002).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDialog {
    /// The database file chosen.
    pub path: String,
    /// "Other": the parts settings of the open database.
    pub unit_system: i64,
    pub currencies: [String; 2],
    /// Part selection's own parts database, as typed or chosen (PART-003).
    pub selection: String,
    pub error: Option<String>,
}

impl AppState {
    /// The open central parts database, opening the one the settings name when none is
    /// open (PART-002: most parts commands need it).
    pub fn parts_database(&mut self) -> Result<&mut PartsDb, String> {
        if self.parts.is_none() {
            let path = match self.parts_source()? {
                // ADR-0105: the database may lie on an SQL Server.
                Source::Server(server) => {
                    let (db, format) = seized_store::sql_server::open_parts(&server)?;
                    self.parts = Some(db);
                    self.parts_format = format;
                    self.install_open_parts_rules();
                    return Ok(self.parts.as_mut().expect("opened above"));
                }
                Source::File(path) => path,
            };
            // NEWS-001: a database of another format is viewed as it is, an older one until its
            // upgrade is confirmed; parts are selected from it meanwhile.
            let format = PartsDb::format_of(&path).map_err(|e| e.to_string())?;
            // CLD-065: a library collection's parts are not edited here.
            let read_only = self.library_parts_in_use();
            let db = if format == Format::Current {
                PartsDb::open(&path, read_only)
            } else {
                PartsDb::open_for_viewing(&path)
            };
            self.parts = Some(db.map_err(|e| e.to_string())?);
            self.parts_format = format;
            self.install_open_parts_rules();
        }
        Ok(self.parts.as_mut().expect("opened above"))
    }

    /// Upgrades the parts database to this format (NEWS-001) and closes it, so the next use
    /// opens the upgraded one. Returns the back-up of the old one: beside a file, in the
    /// projects folder for a database on a server.
    pub(crate) fn upgrade_parts_database(&mut self) -> Result<std::path::PathBuf, String> {
        let backup = if self.settings.text(SOURCE_SETTING) == SOURCE_SERVER {
            let server = self.sql_server();
            let name = self
                .parts
                .as_ref()
                .map(PartsDb::name)
                .unwrap_or_default()
                .replace(|c: char| !c.is_alphanumeric() && c != '-', "_");
            let backup = (1..)
                .map(|n| {
                    self.projects_dir
                        .join(format!("{name}_backup{n}.{EXTENSION}"))
                })
                .find(|p| !p.exists())
                .expect("a free name");
            seized_store::sql_server::upgrade_parts(&server, &backup)?;
            backup
        } else {
            let path = self.settings.text(DATABASE_SETTING).to_string();
            // The upgrade needs the file to itself.
            self.parts = None;
            PartsDb::upgrade(std::path::Path::new(&path)).map_err(|e| e.to_string())?
        };
        self.parts = None;
        Ok(backup)
    }

    /// Gives the properties of the parts session the lists the user and the company added to
    /// (PART-029, NEWS-025).
    pub(crate) fn apply_part_lists(&mut self) {
        let own = self
            .settings
            .text(seized_core::part_data::CATEGORIES_SETTING)
            .to_string();
        let types = self.processing_types();
        let lang = self.lang.clone();
        if let Some(p) = self.parts.as_mut() {
            p.session
                .adapt_registry(|r| seized_core::part_lists::define_own(r, &own, &types, &lang));
        }
    }

    /// The company's own termination processing types (NEWS-025).
    pub fn processing_types(&self) -> Vec<seized_core::part_lists::ProcessingType> {
        seized_core::part_lists::processing_types(
            &self
                .settings
                .text(seized_core::part_lists::PROCESSING_SETTING),
        )
    }

    /// Gives the open parts databases their rules, after a setting of theirs changed.
    pub fn install_parts_rules(&mut self) {
        self.for_each_parts(Self::install_open_parts_rules);
    }

    /// Gives the parts session its rules: the stamps, and AutoCorrect and translation of
    /// typed part texts when they are on and a dictionary is chosen (TRN-011, TRN-022).
    fn install_open_parts_rules(&mut self) {
        if self.parts.is_none() {
            return;
        }
        self.mark_parts();
        self.apply_part_lists();
        let translate = self
            .settings
            .bool(seized_core::part_translation::ON_INPUT_SETTING);
        let autocorrect = self
            .settings
            .bool(seized_core::dictionary::AUTOCORRECT_SETTING);
        let mut rules: Vec<Box<dyn seized_core::command::Rules>> =
            vec![Box::new(seized_core::parts::Stamped::system())];
        if (translate || autocorrect)
            && let Ok(d) = self.dictionary()
        {
            let d = d.dict.clone();
            let registry = self
                .parts
                .as_ref()
                .map(|p| p.session.registry.clone())
                .unwrap_or_else(seized_core::props::PropertyRegistry::standard);
            rules.push(Box::new(seized_core::translation::OnInput::new(
                &d,
                seized_core::translation::Config::of_parts(&self.settings, &self.lang),
                registry,
                translate,
                autocorrect,
            )));
        }
        if let Some(p) = self.parts.as_mut() {
            p.session
                .set_rules(Some(Box::new(seized_core::command::RuleSet(rules))));
        }
    }

    /// Opens parts database `path` and makes it the user's (PART-002).
    pub fn open_parts_database(&mut self, path: &std::path::Path) -> Result<(), String> {
        // Read without changing it: an older format is upgraded only when confirmed
        // (NEWS-001).
        drop(PartsDb::open_for_viewing(path).map_err(|e| e.to_string())?);
        self.set_setting(DATABASE_SETTING, Value::Text(path.display().to_string()))?;
        self.close_managed_parts();
        let name = self.in_parts_management(|s| s.parts_database().map(|p| p.name()))?;
        self.status = format!("{}: {name}", self.i18n.tr("Parts database"));
        Ok(())
    }

    /// Creates parts database `path`, named after its file, and opens it (PART-002).
    pub fn create_parts_database(&mut self, path: &std::path::Path) -> Result<(), String> {
        let path = path.with_extension(EXTENSION);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        drop(PartsDb::create(&path, &name).map_err(|e| e.to_string())?);
        self.open_parts_database(&path)
    }

    pub fn parts_source_dialog(&mut self) -> SourceDialog {
        let path = self.settings.text(DATABASE_SETTING).to_string();
        let (unit_system, currencies) = match self.parts_database() {
            Ok(db) => {
                let root = db.session.doc.get(db.root);
                let text = |k: &str| root.map(|o| o.text(k).to_string()).unwrap_or_default();
                let unit = root
                    .and_then(|o| o.get(UNIT_SYSTEM_KEY))
                    .and_then(Value::as_int)
                    .unwrap_or(0);
                (unit, [text(CURRENCY_KEYS[0]), text(CURRENCY_KEYS[1])])
            }
            Err(_) => (0, Default::default()),
        };
        SourceDialog {
            path,
            unit_system,
            currencies,
            selection: self
                .settings
                .text(crate::parts_use::SELECTION_DATABASE_SETTING)
                .to_string(),
            error: None,
        }
    }

    /// OK in the dialog (PART-002): the parts settings shown written into the open database.
    /// When the dialog names another file, that one is opened instead and `Ok(false)` tells
    /// the dialog to show its settings first, rather than giving it the other's.
    pub fn apply_parts_source(&mut self, d: &SourceDialog) -> Result<bool, String> {
        let chosen = d.path.trim();
        if self.parts.is_none() || self.settings.text(DATABASE_SETTING) != chosen {
            self.open_parts_database(std::path::Path::new(chosen))?;
            return Ok(false);
        }
        let db = self.parts_database()?;
        let root = db.root;
        let mut changes = vec![seized_core::command::Change::set(
            root,
            UNIT_SYSTEM_KEY,
            Value::Int(d.unit_system),
        )];
        for (k, v) in CURRENCY_KEYS.iter().zip(&d.currencies) {
            changes.push(seized_core::command::Change::SetProp {
                id: root,
                key: (*k).into(),
                slot: 0,
                value: (!v.trim().is_empty()).then(|| Value::Text(v.trim().into())),
            });
        }
        db.session
            .commit("Parts settings", changes)
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// The parts database dialog (PART-002); true when it closes.
pub fn source_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SourceDialog) -> bool {
    // Another database opened: the dialog shows its settings.
    let mut reload = false;
    ui.strong(i.tr("Parts database"));
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File"));
        ui.add(egui::TextEdit::singleline(&mut d.path).desired_width(320.0))
            .labelled_by(l.id);
        if ui.button(i.tr("Browse…")).clicked()
            && let Some(p) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::RevisionedFile)
        {
            match state.open_parts_database(&p) {
                Ok(()) => reload = true,
                Err(e) => d.error = Some(e),
            }
        }
        if ui
            .button(i.tr("New…"))
            .on_hover_text(i.tr("Create an empty parts database"))
            .clicked()
            && let Some(p) = state.picker.save_file(
                &state.projects_dir,
                &format!("Parts.{EXTENSION}"),
                crate::picker::FileKind::RevisionedFile,
            )
        {
            match state.create_parts_database(&p) {
                Ok(()) => reload = true,
                Err(e) => d.error = Some(e),
            }
        }
    });
    if reload {
        *d = state.parts_source_dialog();
    }
    ui.separator();
    if let Some(r) = selection_ui(state, ui, i, &mut d.selection) {
        d.error = r.err();
    }
    ui.separator();
    // "Other": the parts settings of the database.
    ui.strong(i.tr("Parts settings"));
    egui::Grid::new("parts_settings")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Unit system for import and export"));
            egui::ComboBox::from_id_salt("parts_unit_system")
                .selected_text(i.tr(UnitSystem::from_code(d.unit_system).name()))
                .show_ui(ui, |ui| {
                    for u in UnitSystem::ALL {
                        ui.selectable_value(&mut d.unit_system, u.code(), i.tr(u.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            for (k, label) in ["Currency 1", "Currency 2"].iter().enumerate() {
                let l = ui.label(i.tr(label));
                ui.text_edit_singleline(&mut d.currencies[k])
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    ui.separator();
    ui.strong(i.tr("Options"));
    for (key, label) in OPTIONS {
        let mut on = state.settings.bool(key);
        if ui.checkbox(&mut on, i.tr(label)).changed()
            && let Err(e) = state.set_setting(key, Value::Bool(on))
        {
            d.error = Some(e);
        }
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_parts_source(d) {
            Ok(true) => true,
            Ok(false) => {
                *d = state.parts_source_dialog();
                false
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

/// The database part selection finds its parts in (PART-003): that of parts management, or
/// one of its own. Returns how a change went.
fn selection_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    file: &mut String,
) -> Option<Result<(), String>> {
    let mut done = None;
    ui.strong(i.tr("Part selection"));
    ui.horizontal(|ui| {
        ui.label(i.tr("Parts are selected from"));
        ui.label(state.selection_parts_label());
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Own file"));
        ui.add(egui::TextEdit::singleline(file).desired_width(240.0))
            .labelled_by(l.id);
        if ui.button(i.tr("Browse…")).clicked()
            && let Some(p) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::RevisionedFile)
        {
            *file = p.display().to_string();
            done = Some(state.select_from_parts_file(&p));
        }
        if ui
            .add_enabled(!file.trim().is_empty(), egui::Button::new(i.tr("Use")))
            .on_hover_text(i.tr("Select parts from this file; parts management keeps its own"))
            .clicked()
        {
            done = Some(state.select_from_parts_file(std::path::Path::new(file.trim())));
        }
    });
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                state.own_selection_parts(),
                egui::Button::new(i.tr("Use the database of parts management")),
            )
            .clicked()
        {
            done = Some(state.select_from_managed_parts());
        }
        if ui
            .button(i.tr("Own SQL Server database…"))
            .on_hover_text(i.tr("The connection of part selection; parts management keeps its own"))
            .clicked()
        {
            state.dialog = Some(crate::state::Dialog::SqlServer(
                state.selection_server_dialog(),
            ));
        }
    });
    done
}

/// The check of a parts database after an abnormal end (NEWS-002).
#[derive(Debug, Clone, PartialEq)]
pub enum PartsCheck {
    /// Whether to check it.
    Ask,
    /// What the check found, to repair.
    Found(Vec<seized_core::parts::Damage>),
}

impl AppState {
    /// The marker of the open native parts database's editor, if it is a file.
    fn parts_marker(&self) -> Option<std::path::PathBuf> {
        if self.settings.text(SOURCE_SETTING) == SOURCE_SERVER {
            return None;
        }
        let path = self.settings.text(DATABASE_SETTING);
        (!path.trim().is_empty()).then(|| PartsDb::editing_marker(std::path::Path::new(&path)))
    }

    /// The parts editor opens (NEWS-002): a marker left by an abnormal end asks for the
    /// check; a new one marks this session's editing.
    pub(crate) fn mark_parts_editing(&mut self) {
        // CLD-038: a cloud source is checked when parts management opens and closes.
        self.check_cloud_parts();
        let Some(marker) = self.parts_marker() else {
            return;
        };
        if marker.exists() {
            self.parts_check = Some(PartsCheck::Ask);
        }
        if let Err(e) = std::fs::write(&marker, self.env.user()) {
            self.report_error(format!("{}: {e}", marker.display()));
        }
    }

    /// The parts editor closed properly (NEWS-002).
    pub(crate) fn unmark_parts_editing(&mut self) {
        if let Some(marker) = self.parts_marker() {
            let _ = std::fs::remove_file(marker);
        }
        self.check_cloud_parts();
    }

    /// The answer to "check the parts database?" (NEWS-002): Yes lists what is damaged.
    pub fn answer_parts_check(&mut self, check: bool) -> Result<(), String> {
        self.parts_check = None;
        if check {
            let found = self.in_parts_management(|s| {
                s.parts_database()
                    .map(|p| seized_core::parts::integrity(&p.session.doc))
            })?;
            self.parts_check = Some(PartsCheck::Found(found));
        }
        Ok(())
    }

    /// Repair (NEWS-002): the empty and duplicate entries found go.
    pub fn repair_parts(&mut self, found: &[seized_core::parts::Damage]) -> Result<usize, String> {
        self.in_parts_management(|s| {
            let db = s.parts_database()?;
            db.session
                .commit("Repair parts database", seized_core::parts::repair(found))
                .map_err(|e| e.to_string())?;
            s.parts_check = None;
            s.status = format!("{} {}", found.len(), s.i18n.tr("damaged entries removed"));
            Ok(found.len())
        })
    }
}

/// The check after an abnormal end (NEWS-002): the question, then the findings.
pub fn check_window(state: &mut AppState, ctx: &eframe::egui::Context) {
    use eframe::egui;
    use seized_core::parts::Damage;
    enum Choice {
        Check(bool),
        Repair,
        Close,
    }
    let Some(check) = state.parts_check.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut choice = None;
    egui::Window::new(i.tr("Check parts database"))
        .collapsible(false)
        .show(ctx, |ui| match &check {
            PartsCheck::Ask => {
                ui.label(i.tr(
                    "The parts database was not closed properly. Check it for empty and duplicate entries?",
                ));
                ui.horizontal(|ui| {
                    if ui.button(i.tr("Yes")).clicked() {
                        choice = Some(Choice::Check(true));
                    }
                    if ui.button(i.tr("No")).clicked() {
                        choice = Some(Choice::Check(false));
                    }
                });
            }
            PartsCheck::Found(found) => {
                if found.is_empty() {
                    ui.label(i.tr("No damaged entries were found"));
                }
                for d in found {
                    ui.label(match d {
                        Damage::Empty(_, r) => {
                            format!("{}: {}", i.tr("Entry without number or name"), i.tr(r.name()))
                        }
                        Damage::Duplicate(_, r, label) => {
                            format!("{}: {} {label}", i.tr("Duplicate entry"), i.tr(r.name()))
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!found.is_empty(), egui::Button::new(i.tr("Repair")))
                        .clicked()
                    {
                        choice = Some(Choice::Repair);
                    }
                    if ui.button(i.tr("Close")).clicked() {
                        choice = Some(Choice::Close);
                    }
                });
            }
        });
    let r = match (choice, &check) {
        (Some(Choice::Check(yes)), _) => state.answer_parts_check(yes),
        (Some(Choice::Repair), PartsCheck::Found(found)) => state.repair_parts(found).map(|_| ()),
        (Some(Choice::Close), _) => {
            state.parts_check = None;
            Ok(())
        }
        _ => Ok(()),
    };
    if let Err(e) = r {
        state.report_error(e);
    }
}

/// The question an older parts database asks when the parts editor opens (NEWS-001).
pub fn upgrade_prompt(state: &mut AppState, ctx: &eframe::egui::Context) {
    use eframe::egui;
    if !state.parts_upgrade_prompt {
        return;
    }
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Parts database"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "The parts database has an older format. Upgrade it now? Without the upgrade it opens for viewing only; parts can still be selected from it.",
            ));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Yes")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("No")).clicked() {
                    answer = Some(false);
                }
            });
        });
    if let Some(a) = answer
        && let Err(e) = state.answer_parts_upgrade(a)
    {
        state.report_error(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn switching_parts_databases() {
        // PART-002 acceptance: switch from one native database to another; the open store
        // follows, and each keeps its own parts settings.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        assert!(s.parts_database().is_err(), "none chosen yet");
        s.create_parts_database(&tmp.path().join("Company"))
            .unwrap();
        assert_eq!(s.parts_database().unwrap().name(), "Company");
        let mut d = s.parts_source_dialog();
        d.currencies[0] = "EUR".into();
        d.unit_system = UnitSystem::Imperial.code();
        assert!(s.apply_parts_source(&d).unwrap(), "written into Company");
        s.create_parts_database(&tmp.path().join("Other.spdb"))
            .unwrap();
        assert_eq!(s.parts_database().unwrap().name(), "Other");
        let other = s.parts_source_dialog();
        assert!(other.currencies[0].is_empty(), "Other has its own settings");
        // Naming Company again opens it and shows its settings; nothing is written.
        let mut back = other.clone();
        back.path = tmp.path().join("Company.spdb").display().to_string();
        assert!(!s.apply_parts_source(&back).unwrap());
        assert_eq!(s.parts_database().unwrap().name(), "Company");
        let company = s.parts_source_dialog();
        assert_eq!(company.currencies[0], "EUR");
        assert_eq!(company.unit_system, UnitSystem::Imperial.code());
    }

    #[test]
    fn an_older_parts_database_opens_for_viewing_unless_upgraded() {
        // NEWS-001 AC: No still allows selection but no editing; Yes on reopening makes
        // it editable and keeps a back-up of the old file.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("Old.spdb");
        {
            let mut db = PartsDb::create(&path, "Old").unwrap();
            let (_, c) = seized_core::parts::new_part(&db.session.doc, db.root, "A", "").unwrap();
            db.session.commit("part", vec![c]).unwrap();
        }
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP TABLE journal; DROP TABLE locks; DROP TABLE leases; PRAGMA user_version = 1;",
        )
        .unwrap();
        drop(conn);
        let mut s = test_state(tmp.path());
        s.open_parts_database(&path).unwrap();
        assert_eq!(s.parts_format, Format::Older);
        // Selection reads it.
        assert!(
            seized_core::parts::find(&s.parts_database().unwrap().session.doc, "A", "").is_some()
        );
        s.open_parts_editor().unwrap();
        assert!(
            s.parts_upgrade_prompt && s.parts_editor.is_none(),
            "asked first"
        );
        s.answer_parts_upgrade(false).unwrap();
        assert!(s.parts_editor.as_ref().unwrap().read_only);
        assert!(
            s.parts.as_ref().unwrap().session.read_only,
            "nothing is written"
        );
        // Reopening: Yes.
        s.parts_editor = None;
        s.open_parts_editor().unwrap();
        s.answer_parts_upgrade(true).unwrap();
        assert_eq!(s.parts_format, Format::Current);
        assert!(!s.parts_editor.as_ref().unwrap().read_only);
        assert!(tmp.path().join("Old.spdb.v1.bak").is_file());
    }

    #[test]
    fn an_abnormal_end_asks_for_the_check_and_repairs_duplicates() {
        // NEWS-002 AC: the editor left open (the process killed), the next opening asks;
        // confirming lists the duplicate record and repair removes it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Company"))
            .unwrap();
        s.open_parts_editor().unwrap();
        assert!(s.parts_check.is_none(), "closed properly before");
        let db = s.parts_database().unwrap();
        let root = db.root;
        let (_, c) = seized_core::parts::new_part(&db.session.doc, root, "A", "").unwrap();
        db.session.commit("a", vec![c]).unwrap();
        let mut dup = seized_core::object::Object::new(seized_core::parts::CLASS);
        dup.parent = Some(root);
        dup.props
            .insert_raw(seized_core::parts::NUMBER_KEY, 0, Value::Text("A".into()));
        // The damage a crash leaves, written past the session's rules.
        s.parts = None;
        let path = tmp.path().join("Company.spdb");
        seized_store::ProjectDb::open(&path, false)
            .unwrap()
            .write(&[seized_core::command::Change::Insert(dup)])
            .unwrap();
        // A new session: the marker is still there.
        let mut s2 = test_state(tmp.path());
        s2.open_parts_database(&path).unwrap();
        s2.open_parts_editor().unwrap();
        assert_eq!(s2.parts_check, Some(PartsCheck::Ask));
        s2.answer_parts_check(true).unwrap();
        let Some(PartsCheck::Found(found)) = s2.parts_check.clone() else {
            panic!("findings expected");
        };
        assert_eq!(found.len(), 1);
        assert_eq!(s2.repair_parts(&found).unwrap(), 1);
        assert_eq!(
            seized_core::parts::variants(&s2.parts_database().unwrap().session.doc, "A").len(),
            1
        );
        // Closing properly removes the marker.
        s2.parts_editor = None;
        s2.unmark_parts_editing();
        assert!(!PartsDb::editing_marker(&path).exists());
    }
}
