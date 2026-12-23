//! Parts management and part selection on databases of their own (ADR-0271; spec PART-003):
//! the connection made for the one does not apply to the other. Without a connection of its
//! own, part selection uses the database of parts management.
//!
//! `AppState::parts` is the database in use. That is part selection's, and with it that of
//! everything the project does with parts; the parts editor, its dialogs and the actions of
//! parts management run between `enter_parts_management` and `leave_parts_management`, which
//! put theirs in its place.

use seized_core::value::Value;
use seized_store::parts_store::{Format, PartsDb};
use seized_store::sql_server::Server;

use crate::parts_ui::{DATABASE_SETTING, SOURCE_FILE, SOURCE_SERVER, SOURCE_SETTING};
use crate::state::AppState;

/// Where part selection's database lies: that of parts management, a file or a server.
pub const SELECTION_SOURCE_SETTING: &str = "user.parts.selection.source";
pub const SELECTION_DATABASE_SETTING: &str = "user.parts.selection.database";
/// The settings of part selection's server lie below this.
const SELECTION_SERVER: &str = "user.parts.selection";
pub const SOURCE_SAME: &str = "same";

/// The actions that work on the database of parts management.
const MANAGEMENT_ACTIONS: [&str; 13] = [
    "ExportPartsForEdit",
    "ImportPartsFromEdit",
    "RemoveUnusedUserProperties",
    "customizing.get_parts_data",
    "customizing.sync_parts_xml_to_db",
    "master.parts",
    "parts.library_delete_local",
    "parts.library_update",
    "parts.upload_to_library",
    "partslist",
    "partsmanagementapi",
    "tools.parts_database",
    "tools.sql_server",
];

/// What of the parts is not in use at the moment.
#[derive(Default)]
pub struct PartsAside {
    /// Whether parts management's database is the one in use.
    managing: bool,
    /// The other database, once opened, with its format.
    parts: Option<PartsDb>,
    format: Format,
    /// Whether the dialog shown was opened by parts management.
    dialog: bool,
    /// The password of part selection's server: the session's, never stored.
    password: String,
}

/// Parts management's turn, to be ended by `leave_parts_management`.
#[must_use]
pub struct Turn {
    /// Whether a dialog was shown before; none when parts management had its turn already.
    dialog: Option<bool>,
}

/// Where a parts database is opened from.
pub(crate) enum Source {
    File(std::path::PathBuf),
    Server(Server),
}

impl AppState {
    /// Whether part selection has a database of its own.
    pub fn own_selection_parts(&self) -> bool {
        self.settings.text(SELECTION_SOURCE_SETTING) != SOURCE_SAME
    }

    fn swap_parts(&mut self) {
        if self.own_selection_parts() {
            std::mem::swap(&mut self.parts, &mut self.parts_aside.parts);
            std::mem::swap(&mut self.parts_format, &mut self.parts_aside.format);
        }
    }

    /// From now on parts management's database is the one in use.
    pub fn enter_parts_management(&mut self) -> Turn {
        if self.parts_aside.managing {
            return Turn { dialog: None };
        }
        self.swap_parts();
        self.parts_aside.managing = true;
        Turn {
            dialog: Some(self.dialog.is_some()),
        }
    }

    /// Part selection's database is the one in use again. A dialog opened meanwhile belongs
    /// to parts management.
    pub fn leave_parts_management(&mut self, turn: Turn) {
        let Some(shown) = turn.dialog else { return };
        self.parts_aside.managing = false;
        self.swap_parts();
        if self.dialog.is_none() {
            self.parts_aside.dialog = false;
        } else if !shown {
            self.parts_aside.dialog = true;
        }
    }

    /// Runs `f` on the database of parts management.
    pub fn in_parts_management<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let turn = self.enter_parts_management();
        let r = f(self);
        self.leave_parts_management(turn);
        r
    }

    /// Whether the dialog shown works on the database of parts management.
    pub fn parts_management_dialog(&mut self) -> bool {
        self.parts_aside.dialog &= self.dialog.is_some();
        self.parts_aside.dialog
    }

    /// Whether action `id` works on the database of parts management.
    pub(crate) fn is_parts_management_action(id: &str) -> bool {
        MANAGEMENT_ACTIONS.contains(&id)
    }

    /// Closes parts management's database; the next use opens it anew.
    pub fn close_managed_parts(&mut self) {
        if self.parts_aside.managing || !self.own_selection_parts() {
            self.parts = None;
        } else {
            self.parts_aside.parts = None;
        }
    }

    /// Closes part selection's own database; the next use reads it anew, with what parts
    /// management changed in it if both lie in the same place.
    pub fn close_selection_parts(&mut self) {
        if !self.own_selection_parts() {
            return;
        }
        if self.parts_aside.managing {
            self.parts_aside.parts = None;
        } else {
            self.parts = None;
        }
    }

    /// The server of part selection as the settings and the session's password give it.
    pub fn selection_server(&self) -> Server {
        self.server_of(SELECTION_SERVER, &self.parts_aside.password)
    }

    /// Whether the database in use is a library collection's, which is not edited here
    /// (CLD-065).
    pub(crate) fn library_parts_in_use(&self) -> bool {
        (self.parts_aside.managing || !self.own_selection_parts()) && self.parts_from_library()
    }

    /// Runs `f` for the database in use and for the other one.
    pub(crate) fn for_each_parts(&mut self, f: impl Fn(&mut Self)) {
        f(self);
        self.swap_parts();
        if self.own_selection_parts() {
            f(self);
        }
        self.swap_parts();
    }

    /// Where the database in use is opened from.
    pub(crate) fn parts_source(&self) -> Result<Source, String> {
        let own = self.own_selection_parts() && !self.parts_aside.managing;
        let (source, database) = if own {
            (SELECTION_SOURCE_SETTING, SELECTION_DATABASE_SETTING)
        } else {
            (SOURCE_SETTING, DATABASE_SETTING)
        };
        if self.settings.text(source) == SOURCE_SERVER {
            let server = if own {
                self.selection_server()
            } else {
                self.sql_server()
            };
            // ADR-0105: neither a password nor a connection string outlives the session.
            return if server.is_complete() {
                Ok(Source::Server(server))
            } else if own {
                Err("Enter the connection of part selection (Parts database…)".into())
            } else {
                Err("Enter the parts database's connection (SQL Server database…)".into())
            };
        }
        let path = self.settings.text(database).to_string();
        if path.trim().is_empty() {
            return Err("Choose a parts database first (Parts database…)".into());
        }
        Ok(Source::File(path.into()))
    }

    /// Changes where part selection finds its parts, by `store`, with both databases closed:
    /// the next use opens what the settings then name.
    fn change_selection(
        &mut self,
        store: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.parts = None;
        self.parts_aside.parts = None;
        store(self)
    }

    /// Part selection uses the database of parts management.
    pub fn select_from_managed_parts(&mut self) -> Result<(), String> {
        self.change_selection(|s| {
            s.set_setting(SELECTION_SOURCE_SETTING, Value::Text(SOURCE_SAME.into()))
        })
    }

    /// Part selection uses parts database file `path`.
    pub fn select_from_parts_file(&mut self, path: &std::path::Path) -> Result<(), String> {
        // Read without changing it, as parts management does (NEWS-001).
        drop(PartsDb::open_for_viewing(path).map_err(|e| e.to_string())?);
        let path = path.display().to_string();
        self.change_selection(|s| {
            s.set_setting(SELECTION_DATABASE_SETTING, Value::Text(path))?;
            s.set_setting(SELECTION_SOURCE_SETTING, Value::Text(SOURCE_FILE.into()))
        })
    }

    /// Part selection uses the parts database on `server`; its password is kept for the
    /// session.
    pub fn select_from_server(&mut self, server: &Server) -> Result<(), String> {
        self.change_selection(|s| {
            s.store_server(SELECTION_SERVER, server)?;
            s.parts_aside.password = server.password.clone();
            s.set_setting(SELECTION_SOURCE_SETTING, Value::Text(SOURCE_SERVER.into()))
        })
    }

    /// Where part selection finds its parts, as the Parts database dialog shows it.
    pub fn selection_parts_label(&self) -> String {
        match self.settings.text(SELECTION_SOURCE_SETTING).as_ref() {
            SOURCE_FILE => self.settings.text(SELECTION_DATABASE_SETTING).to_string(),
            SOURCE_SERVER => {
                let s = self.selection_server();
                format!("{} / {}", s.server, s.catalog)
            }
            _ => self.i18n.tr("The database of parts management").to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use crate::state::Dialog;
    use seized_core::action::ActionContext;
    use seized_store::sql_server::Login;

    fn two_databases(dir: &std::path::Path) -> Checked {
        let mut s = test_state(dir);
        s.create_parts_database(&dir.join("Supplier")).unwrap();
        s.create_parts_database(&dir.join("Company")).unwrap();
        s
    }

    fn add_part(s: &mut AppState, number: &str) {
        let db = s.parts_database().unwrap();
        let (_, insert) =
            seized_core::parts::new_part(&db.session.doc, db.root, number, "1").unwrap();
        db.session.commit("part", vec![insert]).unwrap();
    }

    fn has_part(s: &mut AppState, number: &str) -> bool {
        let db = s.parts_database().unwrap();
        seized_core::parts::find(&db.session.doc, number, "1").is_some()
    }

    fn name(s: &mut AppState) -> String {
        s.parts_database().unwrap().name()
    }

    #[test]
    fn part_selection_and_parts_management_keep_databases_of_their_own() {
        // PART-003: "connection settings made for the parts editor do not apply to part
        // selection and vice versa".
        let tmp = tempfile::tempdir().unwrap();
        let mut s = two_databases(tmp.path());
        assert_eq!(name(&mut s), "Company", "one database for both at first");
        let supplier = tmp.path().join("Supplier.spdb");
        s.select_from_parts_file(&supplier).unwrap();
        assert_eq!(name(&mut s), "Supplier");
        assert_eq!(s.in_parts_management(name), "Company");

        // Another database for parts management leaves part selection's alone.
        s.create_parts_database(&tmp.path().join("New")).unwrap();
        assert_eq!(name(&mut s), "Supplier");
        assert_eq!(s.in_parts_management(name), "New");

        // The editor edits parts management's; parts are still selected from the other.
        s.open_parts_editor().unwrap();
        assert!(s.parts_editor.is_some());
        s.in_parts_management(|s| add_part(s, "NEW.1"));
        assert!(!has_part(&mut s, "NEW.1"));

        // What parts management opens belongs to it, what the project opens does not.
        let mut c = ActionContext::default();
        s.run_action(None, "tools.parts_database", &mut c).unwrap();
        let Some(Dialog::PartsSource(d)) = &s.dialog else {
            panic!("the dialog opened")
        };
        assert!(d.path.ends_with("New.spdb") && d.selection.ends_with("Supplier.spdb"));
        assert!(s.parts_management_dialog());
        s.dialog = None;
        assert!(!s.parts_management_dialog());

        // Back to one database for both.
        s.select_from_managed_parts().unwrap();
        assert!(has_part(&mut s, "NEW.1"));
    }

    #[test]
    fn part_selection_on_the_managed_file_reads_what_the_editor_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = two_databases(tmp.path());
        s.select_from_parts_file(&tmp.path().join("Company.spdb"))
            .unwrap();
        assert!(!has_part(&mut s, "NEW.1"));
        s.open_parts_editor().unwrap();
        s.in_parts_management(|s| add_part(s, "NEW.1"));
        s.close_selection_parts();
        assert!(has_part(&mut s, "NEW.1"));
    }

    #[test]
    fn the_servers_of_both_are_set_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = two_databases(tmp.path());
        let server = |name: &str| Server {
            server: name.into(),
            catalog: "Parts".into(),
            login: Login::Server,
            user: "reader".into(),
            password: "secret".into(),
            ..Default::default()
        };
        s.select_from_server(&server("selection")).unwrap();
        assert_eq!(s.in_parts_management(name), "Company");
        s.use_sql_server_parts(&server("management")).unwrap();
        assert_eq!(s.selection_server(), server("selection"));
        assert_eq!(s.sql_server(), server("management"));

        // The password is the session's: after a restart it is asked for again.
        s.parts_aside.password.clear();
        let e = s.parts_database().err().unwrap();
        assert!(e.contains("part selection"), "{e}");
        assert_eq!(
            s.selection_server_dialog().use_for,
            crate::sql_server_ui::Use::Selection
        );
    }

    #[test]
    fn the_parts_database_dialog_sets_part_selection_up() {
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = two_databases(tmp.path());
        let mut d = s.parts_source_dialog();
        d.selection = tmp.path().join("Supplier.spdb").display().to_string();
        let mut h = egui_kittest::Harness::builder()
            .with_size(eframe::egui::vec2(700.0, 700.0))
            .build_ui_state(
                |ui, (s, d): &mut (Checked, crate::parts_ui::SourceDialog)| {
                    let i = s.i18n.clone();
                    let turn = s.enter_parts_management();
                    crate::parts_ui::source_ui(s, ui, &i, d);
                    s.leave_parts_management(turn);
                },
                (s, d),
            );
        h.run_steps(2);
        h.get_by_label("Use").click();
        h.run_steps(2);
        assert_eq!(h.state().1.error, None);
        assert_eq!(name(&mut h.state_mut().0), "Supplier");
        assert_eq!(h.state_mut().0.in_parts_management(name), "Company");
        h.get_by_label("Use the database of parts management")
            .click();
        h.run_steps(2);
        assert_eq!(name(&mut h.state_mut().0), "Company");
    }
}
