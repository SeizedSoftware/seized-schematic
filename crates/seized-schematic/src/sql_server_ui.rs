//! SQL Server databases in the app (ADR-0105; spec PART-001…003, TRN-001, AUTO-053,
//! API-035): the connection dialog with its test and Create database, the parts data
//! source and `SetPartsDataSource`.

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::value::Value;
use seized_store::sql_server::{Kind, Login, Server};

use crate::i18n::I18n;
use crate::parts_ui::{DATABASE_SETTING, SOURCE_FILE, SOURCE_SERVER, SOURCE_SETTING};
use crate::state::AppState;

/// The SQL Server dialog: the connection as edited, and what it reported last.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SqlServerDialog {
    pub server: Server,
    /// The name a new parts database's root takes.
    pub name: String,
    pub message: Option<Result<String, String>>,
}

impl AppState {
    /// The server the settings below `prefix` name, with the session's `password`.
    pub fn server_of(&self, prefix: &str, password: &str) -> Server {
        let text = |k: &str| self.settings.text(&format!("{prefix}.{k}")).to_string();
        Server {
            server: text("sql_server"),
            catalog: text("sql_catalog"),
            login: if text("sql_login") == "server" {
                Login::Server
            } else {
                Login::Integrated
            },
            user: text("sql_user"),
            password: password.to_string(),
            connection_string: String::new(),
        }
    }

    /// Stores `server`, but for its password, in the settings below `prefix`.
    pub fn store_server(&mut self, prefix: &str, server: &Server) -> Result<(), String> {
        let login = match server.login {
            Login::Server => "server",
            Login::Integrated => "integrated",
        };
        for (k, v) in [
            ("sql_server", server.server.trim()),
            ("sql_catalog", server.catalog.trim()),
            ("sql_login", login),
            ("sql_user", server.user.trim()),
        ] {
            self.set_setting(&format!("{prefix}.{k}"), Value::Text(v.to_string()))?;
        }
        Ok(())
    }

    /// The parts database's server as the settings and the session's password give it.
    pub fn sql_server(&self) -> Server {
        self.server_of("user.parts", &self.sql_password)
    }

    pub fn sql_server_dialog(&self) -> SqlServerDialog {
        SqlServerDialog {
            server: self.sql_server(),
            name: "Parts".into(),
            message: None,
        }
    }

    /// Makes `server` the parts data source (PART-001): its settings stored, the password
    /// kept for the session, the open parts database closed so the next use opens the
    /// server's.
    pub fn use_sql_server_parts(&mut self, server: &Server) -> Result<(), String> {
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_SERVER.into()))?;
        self.store_server("user.parts", server)?;
        self.sql_password = server.password.clone();
        self.parts = None;
        Ok(())
    }

    /// Makes parts database file `path` the source (PART-002).
    pub fn use_parts_file(&mut self, path: &str) -> Result<(), String> {
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_FILE.into()))?;
        self.set_setting(DATABASE_SETTING, Value::Text(path.to_string()))?;
        self.parts = None;
        Ok(())
    }

    /// SetPartsDataSource (AUTO-053, API-035): DataSourceType 0 a parts database file, 1 an
    /// SQL Server, 3 a cloud parts database named by CloudDatabase (CLD-038).
    fn set_parts_data_source(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let failed = |e: String| ActionError::Failed(e);
        match c
            .get("DataSourceType")
            .filter(|t| !t.is_empty())
            .unwrap_or("0")
        {
            "0" => {
                let file = c
                    .get("DataBaseFileName")
                    .filter(|f| !f.is_empty())
                    .ok_or_else(|| {
                        ActionError::InvalidArgument("DataBaseFileName is needed".into())
                    })?;
                self.use_parts_file(file).map_err(failed)
            }
            "1" => {
                let full = c.get("SqlFullName").unwrap_or_default().to_string();
                let login = c.get("SqlLogin").unwrap_or("0");
                let singles = ["SqlServer", "SqlCatalog", "SqlUserName", "SqlPassword"]
                    .iter()
                    .any(|k| c.get(k).is_some_and(|v| !v.is_empty()));
                if !full.is_empty() && (login != "1" || singles) {
                    return Err(ActionError::InvalidArgument(
                        "SqlFullName needs SqlLogin 1 and stands alone".into(),
                    ));
                }
                let server = Server {
                    server: c.get("SqlServer").unwrap_or_default().to_string(),
                    catalog: c.get("SqlCatalog").unwrap_or_default().to_string(),
                    login: if login == "1" {
                        Login::Server
                    } else {
                        Login::Integrated
                    },
                    user: c.get("SqlUserName").unwrap_or_default().to_string(),
                    password: c.get("SqlPassword").unwrap_or_default().to_string(),
                    connection_string: full,
                };
                if server.connection_string.is_empty() && server.server.trim().is_empty() {
                    return Err(ActionError::InvalidArgument("SqlServer is needed".into()));
                }
                self.use_sql_server_parts(&server).map_err(failed)
            }
            // CLD-038: a cloud parts database, by id or name, through the kept connection.
            "3" => {
                let id = c
                    .get("ContainerId")
                    .map(str::trim)
                    .filter(|v| !v.is_empty());
                let name = c
                    .get("ContainerName")
                    .map(str::trim)
                    .filter(|v| !v.is_empty());
                if id.is_none() && name.is_none() {
                    return Err(ActionError::InvalidArgument(
                        "ContainerId or ContainerName is needed".into(),
                    ));
                }
                let conn = crate::cloud_ui::load_connection(&self.config.root)
                    .ok_or_else(|| failed("Connect to the data management server first".into()))?;
                let id = self
                    .cloud_client(&conn)
                    .and_then(|client| client.parts_databases())
                    .map_err(failed)?
                    .into_iter()
                    .find(|d| {
                        id.is_some_and(|i| d.id == i)
                            || name.is_some_and(|n| d.name.eq_ignore_ascii_case(n))
                    })
                    .map(|d| d.id)
                    .ok_or_else(|| failed("There is no such cloud parts database".into()))?;
                self.use_cloud_parts(&conn, &id).map_err(failed)
            }
            other => Err(ActionError::InvalidArgument(format!(
                "DataSourceType is 0, 1 or 3, not {other}"
            ))),
        }
    }
}

/// Where a database lies and how to log in.
pub fn connection_fields(ui: &mut egui::Ui, i: &I18n, server: &mut Server) {
    egui::Grid::new("sql_server").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Server"));
        ui.text_edit_singleline(&mut server.server)
            .labelled_by(l.id)
            .on_hover_text(i.tr("host, host,port or host\\instance,port"));
        ui.end_row();
        let l = ui.label(i.tr("Database"));
        ui.text_edit_singleline(&mut server.catalog)
            .labelled_by(l.id);
        ui.end_row();
        ui.label(i.tr("Login"));
        ui.horizontal(|ui| {
            ui.radio_value(
                &mut server.login,
                Login::Integrated,
                i.tr("Operating system"),
            );
            ui.radio_value(&mut server.login, Login::Server, i.tr("Server login"));
        });
        ui.end_row();
        let server_login = server.login == Login::Server;
        let l = ui.label(i.tr("User"));
        ui.add_enabled(server_login, egui::TextEdit::singleline(&mut server.user))
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Password"));
        ui.add_enabled(
            server_login,
            egui::TextEdit::singleline(&mut server.password).password(true),
        )
        .labelled_by(l.id)
        .on_hover_text(i.tr("Kept for this session only, never stored"));
        ui.end_row();
    });
}

/// The SQL Server dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SqlServerDialog,
) -> bool {
    connection_fields(ui, i, &mut d.server);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name of a new parts database"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("Test connection")).clicked() {
            d.message = Some(
                d.server
                    .test()
                    .map(|()| i.tr("The connection works").to_string()),
            );
        }
        for (label, kind) in [
            ("Create parts database", Kind::Parts),
            ("Create dictionary", Kind::Dictionary),
        ] {
            if ui.button(i.tr(label)).clicked() {
                d.message = Some(
                    d.server
                        .create(kind, d.name.trim())
                        .map(|()| i.tr("The database was created").to_string()),
                );
            }
        }
    });
    match &d.message {
        Some(Ok(m)) => {
            ui.label(m);
        }
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        None => {}
    }
    ui.separator();
    ui.horizontal(|ui| {
        let mut close = false;
        if ui
            .button(i.tr("Use as parts database"))
            .on_hover_text(i.tr("The parts come from this database from now on"))
            .clicked()
        {
            match state.use_sql_server_parts(&d.server) {
                Ok(()) => close = true,
                Err(e) => d.message = Some(Err(e)),
            }
        }
        if ui.button(i.tr("Close")).clicked() {
            close = true;
        }
        close
    })
    .inner
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const PARAMS: &[Param] = &[
        Param::optional(
            "DataSourceType",
            "0 a parts database file, 1 an SQL Server, 3 a cloud parts database",
            "0",
        )
        .one_of(&["0", "1", "3"]),
        Param::optional("DataBaseFileName", "The parts database file (type 0)", ""),
        Param::optional(
            "SqlServer",
            "The server: host, host,port or host\\instance,port",
            "",
        ),
        Param::optional("SqlCatalog", "The database", ""),
        Param::optional("SqlUserName", "The user of a server login", ""),
        Param::optional(
            "SqlPassword",
            "The password of a server login, kept for the session",
            "",
        ),
        Param::optional(
            "SqlLogin",
            "0 the operating system's login, 1 a server login",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "SqlFullName",
            "A connection string; server login only, instead of the single parameters",
            "",
        ),
        Param::optional(
            "ContainerName",
            "The cloud parts database's name (type 3)",
            "",
        ),
        Param::optional("ContainerId", "The cloud parts database's id (type 3)", ""),
    ];
    r.register(
        ActionDef::new(
            "SetPartsDataSource",
            "Set parts data source",
            "Switch the parts database to a file or an SQL Server database",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.set_parts_data_source(c),
    );
    r.register(
        ActionDef::new(
            "tools.sql_server",
            "SQL Server database…",
            "Test the connection to an SQL Server database, create one, or use it for the parts",
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::SqlServer(s.sql_server_dialog()));
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;

    #[test]
    fn the_parts_data_source_switches_by_action() {
        // AUTO-053 SetPartsDataSource: a file, a server (its password the session's only), a
        // cloud container refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let file = std::path::PathBuf::from(s.settings.text(DATABASE_SETTING));
        assert!(file.is_file());
        let mut c = ActionContext::from([
            ("DataSourceType", "1"),
            ("SqlServer", "db01,1450"),
            ("SqlCatalog", "Parts"),
            ("SqlLogin", "1"),
            ("SqlUserName", "parts"),
            ("SqlPassword", "secret"),
        ]);
        s.run_action(Some(Channel::CommandLine), "SetPartsDataSource", &mut c)
            .unwrap();
        assert_eq!(s.settings.text(SOURCE_SETTING), SOURCE_SERVER);
        assert_eq!(s.sql_server().catalog, "Parts");
        assert_eq!(s.sql_server().password, "secret");
        assert!(s.parts.is_none(), "the next use opens the server's");
        assert_eq!(s.sql_server().user, "parts");
        assert_eq!(s.sql_server().server, "db01,1450");
        // A connection string stands alone.
        let mut c = ActionContext::from([
            ("DataSourceType", "1"),
            ("SqlLogin", "1"),
            ("SqlFullName", "server=tcp:db01;database=Parts"),
            ("SqlServer", "db01"),
        ]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "SetPartsDataSource", &mut c)
                .is_err()
        );
        // Back to the file.
        let mut c = ActionContext::from([
            ("DataSourceType", "0"),
            ("DataBaseFileName", file.to_str().unwrap()),
        ]);
        s.run_action(Some(Channel::CommandLine), "SetPartsDataSource", &mut c)
            .unwrap();
        assert_eq!(s.settings.text(SOURCE_SETTING), SOURCE_FILE);
        s.parts_database().unwrap();
        let mut c = ActionContext::from([("DataSourceType", "3")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "SetPartsDataSource", &mut c)
                .is_err()
        );
    }
}
