//! The project management database (PRJ-016, ADR-0260): a file or an SQL Server database,
//! chosen, tested and created in "Settings: Project management database", and the projects
//! project management shows from it.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui;
use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::value::Value;
use seized_store::management::{DEFAULT_FILE, ManagedProject, Management};
use seized_store::sql_server::{Kind, Login, Server};

use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::{AppState, Dialog};

const FILE_SETTING: &str = "user.management.database";
const SOURCE_SETTING: &str = "user.management.source";
const RECENT_SETTING: &str = "user.management.sql_recent";
const SOURCE_FILE: &str = "file";
const SOURCE_SERVER: &str = "server";
/// How many servers' databases are remembered (PRJ-016).
const RECENT: usize = 15;
/// How long the projects read from a server are shown before they are read again: others
/// change them too, but the window is drawn many times a second.
const SHOWN_FOR: Duration = Duration::from_secs(60);

/// Settings: Project management database.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DatabaseDialog {
    pub on_server: bool,
    pub file: String,
    pub server: Server,
    /// The server's databases, once asked for.
    pub databases: Vec<String>,
    pub message: Option<Result<String, String>>,
}

/// The projects a server's database held when it was last read, or why it could not be.
pub struct Shown {
    read: Instant,
    projects: Result<Vec<ManagedProject>, String>,
}

/// A server's database as the list of recent ones keeps it: never its password.
fn recent_line(s: &Server) -> String {
    let login = match s.login {
        Login::Integrated => String::new(),
        Login::Server => s.user.trim().to_string(),
    };
    [s.server.trim(), s.catalog.trim(), login.as_str()].join("\t")
}

fn recent_server(line: &str) -> Server {
    let mut parts = line.split('\t').map(str::to_string);
    let mut next = || parts.next().unwrap_or_default();
    let (server, catalog, user) = (next(), next(), next());
    Server {
        server,
        catalog,
        login: if user.is_empty() {
            Login::Integrated
        } else {
            Login::Server
        },
        user,
        ..Server::default()
    }
}

impl AppState {
    fn management_on_server(&self) -> bool {
        self.settings.text(SOURCE_SETTING) == SOURCE_SERVER
    }

    /// The project management database of the user settings (PRJ-016). Whoever opens it may
    /// change it, so the projects shown are read again.
    pub fn management_db(&self) -> Result<Management, String> {
        self.management_shown.borrow_mut().take();
        self.open_management()
    }

    fn open_management(&self) -> Result<Management, String> {
        let missing = || "No project management database is set up. Create one or select one.";
        if self.management_on_server() {
            let server = self.management_server();
            if server.catalog.trim().is_empty() {
                return Err(missing().into());
            }
            return Ok(Management::on_server(&server));
        }
        let path = self.settings.text(FILE_SETTING);
        if path.trim().is_empty() {
            return Err(missing().into());
        }
        Management::open(Path::new(path.trim())).map_err(|e| e.to_string())
    }

    /// The projects to show. Those of a server are kept for a while: a window asks for them
    /// every time it is drawn.
    pub fn managed_projects(&self) -> Result<Vec<ManagedProject>, String> {
        let read = || {
            self.open_management()
                .and_then(|db| db.projects().map_err(|e| e.to_string()))
        };
        if !self.management_on_server() {
            return read();
        }
        let mut shown = self.management_shown.borrow_mut();
        let current = shown.take().filter(|s| s.read.elapsed() < SHOWN_FOR);
        let current = current.unwrap_or_else(|| {
            let projects = read();
            Shown {
                read: Instant::now(),
                projects,
            }
        });
        shown.insert(current).projects.clone()
    }

    /// What the database in use is called.
    pub fn management_name(&self) -> String {
        if self.management_on_server() {
            let s = self.management_server();
            format!("{} ({})", s.catalog.trim(), s.server.trim())
        } else {
            self.settings.text(FILE_SETTING).to_string()
        }
    }

    fn management_server(&self) -> Server {
        self.server_of("user.management", &self.management_password)
    }

    /// Creates project management database `file` and makes it the active one.
    pub fn create_management_db(&mut self, file: &Path) -> Result<(), String> {
        Management::create(file).map_err(|e| e.to_string())?;
        self.use_management_file(&file.display().to_string())
    }

    fn use_management_file(&mut self, file: &str) -> Result<(), String> {
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_FILE.into()))?;
        self.set_setting(FILE_SETTING, Value::Text(file.trim().to_string()))
    }

    /// Makes `server`'s database the active one and the most recent of those remembered; its
    /// password is kept for the session (ADR-0105).
    fn use_management_server(&mut self, server: &Server) -> Result<(), String> {
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_SERVER.into()))?;
        self.store_server("user.management", server)?;
        self.management_password = server.password.clone();
        self.management_shown.take();
        let line = recent_line(server);
        let mut recent = self.recent_management_servers();
        recent.retain(|l| *l != line);
        recent.insert(0, line);
        recent.truncate(RECENT);
        self.set_setting(RECENT_SETTING, Value::Text(recent.join("\n")))
    }

    fn recent_management_servers(&self) -> Vec<String> {
        self.settings
            .text(RECENT_SETTING)
            .lines()
            .map(str::to_string)
            .collect()
    }

    pub fn management_database_dialog(&self) -> DatabaseDialog {
        DatabaseDialog {
            on_server: self.management_on_server(),
            file: self.settings.text(FILE_SETTING).to_string(),
            server: self.management_server(),
            databases: Vec::new(),
            message: None,
        }
    }

    /// Makes the database `d` names the active one, once it proved to be one.
    fn apply_management_database(&mut self, d: &DatabaseDialog) -> Result<(), String> {
        if d.on_server {
            if d.server.catalog.trim().is_empty() {
                return Err("Name the database on the server".into());
            }
            Management::on_server(&d.server)
                .directories()
                .map_err(|e| e.to_string())?;
            return self.use_management_server(&d.server);
        }
        let file = d.file.trim();
        // An empty name puts project management out of use.
        if !file.is_empty() {
            if !Path::new(file).is_file() {
                return Err(format!("{file} does not exist"));
            }
            Management::open(Path::new(file)).map_err(|e| e.to_string())?;
        }
        self.use_management_file(file)
    }
}

/// The dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DatabaseDialog,
) -> bool {
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.on_server, false, i.tr("File"));
        ui.radio_value(&mut d.on_server, true, i.tr("SQL Server"));
    });
    if d.on_server {
        recent_ui(state, ui, i, &mut d.server);
        if let Some(m) =
            crate::sql_server_ui::connection_fields(ui, i, &mut d.server, &mut d.databases)
        {
            d.message = Some(m);
        }
        ui.horizontal(|ui| {
            if ui.button(i.tr("Test connection")).clicked() {
                d.message = Some(crate::sql_server_ui::test_connection(i, &d.server));
            }
            if ui.button(i.tr("New")).clicked() {
                // PRJ-016: a new database is the active one at once.
                let created = d.server.create(Kind::Management, "");
                d.message = Some(
                    created
                        .and_then(|()| state.use_management_server(&d.server))
                        .map(|()| i.tr("The database was created").to_string()),
                );
            }
        });
    } else {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("File name"));
            ui.text_edit_singleline(&mut d.file).labelled_by(l.id);
            if ui.button(i.tr("Browse…")).clicked()
                && let Some(f) = state
                    .picker
                    .open_file(&state.projects_dir, FileKind::ManagementDatabase)
            {
                d.file = f.display().to_string();
            }
            if ui.button(i.tr("New")).clicked()
                && let Some(f) = state.picker.save_file(
                    &state.projects_dir,
                    DEFAULT_FILE,
                    FileKind::ManagementDatabase,
                )
            {
                d.message = Some(state.create_management_db(&f).map(|()| {
                    d.file = f.display().to_string();
                    i.tr("The database was created").to_string()
                }));
            }
        });
    }
    match &d.message {
        Some(Ok(m)) => {
            ui.label(m);
        }
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
        }
        None => {}
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_management_database(d) {
            Ok(()) => true,
            Err(e) => {
                d.message = Some(Err(e));
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The databases used last, the most recent first (PRJ-016).
fn recent_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, server: &mut Server) {
    let recent = state.recent_management_servers();
    let name = |s: &Server| format!("{} ({})", s.catalog, s.server);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Used last"));
        egui::ComboBox::from_id_salt("management_recent")
            .selected_text(i.tr("Choose…"))
            .show_ui(ui, |ui| {
                for line in &recent {
                    let s = recent_server(line);
                    if ui
                        .selectable_label(recent_line(server) == *line, name(&s))
                        .clicked()
                    {
                        // The password typed may be this server's too.
                        let password = std::mem::take(&mut server.password);
                        *server = Server { password, ..s };
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .add_enabled(
                !recent.is_empty(),
                egui::Button::new(i.tr("Delete entries")),
            )
            .on_hover_text(i.tr("Forgets every database but the one in use"))
            .clicked()
        {
            let used = recent_line(&state.management_server());
            let kept: Vec<String> = recent.iter().filter(|l| **l == used).cloned().collect();
            if let Err(e) = state.set_setting(RECENT_SETTING, Value::Text(kept.join("\n"))) {
                state.report_error(e);
            }
        }
    });
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "project.management_database",
            "Project management database…",
            "Choose or create the file or SQL Server database project management keeps its lists in",
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::ManagementDatabase(s.management_database_dialog()));
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    fn server(n: usize) -> Server {
        Server {
            server: format!("db{n},1450"),
            catalog: "Projects".into(),
            login: Login::Server,
            user: "planner".into(),
            password: "secret".into(),
            ..Server::default()
        }
    }

    #[test]
    fn the_last_fifteen_servers_are_remembered_without_their_passwords() {
        // PRJ-016: the most recent first; the seventeenth evicts the oldest two.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        for n in 0..17 {
            s.use_management_server(&server(n)).unwrap();
        }
        s.use_management_server(&server(5)).unwrap();
        let recent = s.recent_management_servers();
        assert_eq!(recent.len(), RECENT);
        let first = recent_server(&recent[0]);
        assert_eq!(first.server, "db5,1450");
        assert_eq!(
            (first.login, first.user.as_str()),
            (Login::Server, "planner")
        );
        assert!(!recent.concat().contains("secret"));
        assert_eq!(s.management_server(), server(5), "for this session");
        assert_eq!(s.management_name(), "Projects (db5,1450)");
    }

    #[test]
    fn a_server_that_does_not_answer_is_not_taken_and_not_asked_again_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_management_db(&tmp.path().join("Mine.db")).unwrap();
        // Port 1 of this machine: nothing listens.
        let nowhere = Server {
            server: "127.0.0.1,1".into(),
            ..server(0)
        };
        let d = DatabaseDialog {
            on_server: true,
            server: nowhere.clone(),
            ..s.management_database_dialog()
        };
        assert!(s.apply_management_database(&d).is_err());
        assert!(
            s.managed_projects().unwrap().is_empty(),
            "the file stays in use"
        );
        s.use_management_server(&nowhere).unwrap();
        assert!(s.managed_projects().is_err());
        let read = s.management_shown.borrow().as_ref().unwrap().read;
        assert!(s.managed_projects().is_err());
        assert_eq!(s.management_shown.borrow().as_ref().unwrap().read, read);
    }

    #[test]
    fn a_file_must_exist_and_an_empty_name_is_no_database() {
        // PRJ-016 acceptance: with the setting removed, the message.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("Mine.db");
        s.create_management_db(&file).unwrap();
        let mut d = s.management_database_dialog();
        assert_eq!(d.file, file.display().to_string());
        d.file = tmp.path().join("None.db").display().to_string();
        assert!(s.apply_management_database(&d).is_err());
        assert!(!tmp.path().join("None.db").exists());
        d.file.clear();
        s.apply_management_database(&d).unwrap();
        let e = s.managed_projects().unwrap_err();
        assert!(e.contains("No project management database"), "{e}");
    }
}
