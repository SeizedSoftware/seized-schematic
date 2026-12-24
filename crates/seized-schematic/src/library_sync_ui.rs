//! The harness library's link to master data of its own, and its synchronizer (ADR-0286; spec
//! HLIB-024, HLIB-025, HLIB-066): the one inside the program, the status icon, and the
//! controller of the one in the background or the service.

use std::path::{Path, PathBuf};

use seized_core::harness_sync as hs;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_core::{APP_NAME, APP_VERSION};
use seized_store::harness_library::{self as store, Location};
use seized_store::library_sync::{self as sync, Entry, Request, Running, Settings, State, Status};

use crate::autostart;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;
use crate::widgets::text_field;

/// Seconds between two questions to the synchronizer while the controller is open.
const ASK_EVERY: f64 = 1.0;

/// The synchronizer inside the program, and the controller's window.
#[derive(Default)]
pub struct Synchronizer {
    /// The library it works on, with its thread.
    integrated: Option<(Entry, Running)>,
    pub controller: Option<Controller>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Synchronizer,
    History,
    Settings,
    About,
}

/// The controller (HLIB-025).
#[derive(Debug, Default)]
pub struct Controller {
    pub tab: Tab,
    /// As stored; every change is written at once.
    settings: Settings,
    port: String,
    interval: String,
    /// What the synchronizer in the background last said; none when none answers.
    status: Option<Status>,
    asked: f64,
    history: Vec<sync::Update>,
    message: Option<String>,
}

/// The dialog choosing a library's master data (HLIB-023, HLIB-025: the current library's
/// settings).
#[derive(Debug, Clone, Default)]
pub struct MasterForm {
    linked: bool,
    on_server: bool,
    file: String,
    server: String,
    database: String,
    error: Option<String>,
}

/// Location `l` as shown to people.
pub fn shown(l: &Location) -> String {
    match l {
        Location::File { path } => path.display().to_string(),
        Location::SqlServer {
            server, database, ..
        } => format!("{server} / {database}"),
    }
}

impl MasterForm {
    /// The open library's link; without one, the parts database of this program is offered.
    pub fn of(state: &AppState) -> MasterForm {
        let mut f = MasterForm {
            file: state
                .settings
                .text(crate::parts_ui::DATABASE_SETTING)
                .to_string(),
            ..MasterForm::default()
        };
        match state.harness_master() {
            Some(Location::File { path }) => {
                f.linked = true;
                f.file = path.display().to_string();
            }
            Some(Location::SqlServer {
                server, database, ..
            }) => {
                (f.linked, f.on_server) = (true, true);
                (f.server, f.database) = (server, database);
            }
            None => {}
        }
        f
    }

    fn location(&self) -> Result<Option<Location>, String> {
        if !self.linked {
            return Ok(None);
        }
        if self.on_server {
            if self.server.trim().is_empty() || self.database.trim().is_empty() {
                return Err("Enter the server and the database".into());
            }
            // No password is stored, so the synchronizer signs in as who runs it.
            return Ok(Some(Location::SqlServer {
                server: self.server.trim().into(),
                database: self.database.trim().into(),
                windows_authentication: true,
                user: String::new(),
            }));
        }
        let path = PathBuf::from(self.file.trim());
        if !path.is_file() {
            return Err("Choose the parts database that holds the master data".into());
        }
        let path = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
        Ok(Some(Location::File { path }))
    }
}

/// The dialog of `form`.
pub fn master_dialog(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    form: &mut Option<MasterForm>,
    ask: &mut Option<Ask>,
) {
    let Some(f) = form else { return };
    let (mut open, mut cancel) = (true, false);
    egui::Window::new(i.tr("Master data of the library"))
        .id(egui::Id::unique("harness_library_master"))
        .collapsible(false)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.radio_value(
                &mut f.linked,
                false,
                i.tr("The library is its own master data"),
            );
            ui.radio_value(
                &mut f.linked,
                true,
                i.tr("The master data are in another parts database"),
            );
            ui.add_enabled_ui(f.linked, |ui| {
                egui::Grid::new("harness_master_fields").show(ui, |ui| {
                    ui.label(i.tr("Provider"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut f.on_server, false, i.tr("File"));
                        ui.selectable_value(&mut f.on_server, true, i.tr("SQL Server"));
                    });
                    ui.end_row();
                    if f.on_server {
                        for (label, text) in
                            [("Server", &mut f.server), ("Database", &mut f.database)]
                        {
                            let l = ui.label(i.tr(label));
                            ui.add(text_field(text, 280.0)).labelled_by(l.id);
                            ui.end_row();
                        }
                    } else {
                        let l = ui.label(i.tr("Parts database"));
                        ui.horizontal(|ui| {
                            ui.add(text_field(&mut f.file, 280.0)).labelled_by(l.id);
                            if ui.button(i.tr("Browse…")).clicked()
                                && let Some(p) = state
                                    .picker
                                    .open_file(&state.projects_dir, FileKind::PartsDatabase)
                            {
                                f.file = p.display().to_string();
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.label(i.tr(
                    "The library becomes a shared one, and a synchronizer keeps both in step.",
                ));
            });
            if let Some(e) = &f.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("OK")).clicked() {
                    match f.location() {
                        Ok(l) => {
                            f.error = None;
                            *ask = Some(Box::new(move |s: &mut AppState| {
                                s.link_harness_library(l.as_ref())
                            }));
                            cancel = true;
                        }
                        Err(e) => f.error = Some(e),
                    }
                }
                cancel |= ui.button(i.tr("Cancel")).clicked();
            });
        });
    if !open || cancel {
        *form = None;
    }
}

impl AppState {
    /// The master database of the open library, none when it has none of its own.
    pub fn harness_master(&self) -> Option<Location> {
        sync::master_of(&self.harness_library.as_ref()?.db)
    }

    /// The parts of the open library waiting for synchronization (HLIB-024: shown grey).
    pub fn harness_waiting_parts(&self) -> Vec<ObjectId> {
        self.library_doc()
            .map(|d| hs::waiting(d).into_iter().collect())
            .unwrap_or_default()
    }

    /// Links the open library to `master`, or ends the link (ADR-0286). A linked library is a
    /// shared one, so this user joins it in place of holding it alone.
    pub fn link_harness_library(&mut self, master: Option<&Location>) -> Result<(), String> {
        let mut lib = self
            .harness_library
            .take()
            .ok_or("Open a harness library first")?;
        let done = sync::link(&lib.db, master).and_then(|changes| {
            lib.db
                .session
                .commit("Master data", changes)
                .map_err(|e| e.to_string())
        });
        if done.is_ok() && lib._presence.is_none() && store::is_shared(&lib.db) {
            lib._presence = self.join_harness_library(&mut lib.db, &lib.connection);
            lib._guard = None;
        }
        self.harness_library = Some(lib);
        done
    }

    /// The open library as a synchronizer finds it, when it has master data of its own.
    fn harness_sync_entry(&self) -> Option<Entry> {
        self.harness_master()?;
        let l = self.harness_library.as_ref()?;
        Some(Entry {
            connection: l.connection.clone(),
            remembered: store::stored_password(&l.db),
        })
    }

    /// Starts and ends the synchronizer inside the program as the setting and the open library
    /// ask (HLIB-024), and takes over what it wrote.
    pub fn poll_library_sync(&mut self, ctx: &egui::Context) {
        let wanted = self
            .settings
            .bool(hs::INTEGRATED_SETTING)
            .then(|| self.harness_sync_entry())
            .flatten();
        if self.library_sync.integrated.as_ref().map(|(e, _)| e) != wanted.as_ref() {
            // The old one ends before a new one asks for the same library.
            self.library_sync.integrated = None;
            if let Some(entry) = wanted {
                let config = self.config.root.clone();
                match list(&config, &entry) {
                    Ok(settings) => {
                        let (from, only) = (config.clone(), entry.clone());
                        let ctx = ctx.clone();
                        let running = Running::start(
                            &config,
                            move || {
                                let mut s = Settings::load(&from)?;
                                s.libraries = vec![only.clone()];
                                Ok(sync::Work::of(&s))
                            },
                            move || ctx.request_repaint(),
                        );
                        self.library_sync.integrated = Some((entry, running));
                        if let Some(c) = &mut self.library_sync.controller {
                            c.settings = settings;
                        }
                    }
                    Err(e) => self.report_error(e),
                }
            }
        }
        let written = match &self.library_sync.integrated {
            Some((_, r)) => r.take_written(),
            None => return,
        };
        let open = self.settings.text(crate::parts_ui::DATABASE_SETTING);
        let open = std::fs::canonicalize(open.trim()).ok();
        for (location, objects) in written {
            // The parts database open in this program is told; it has no other way to know.
            if let (Location::File { path }, Some(db)) = (&location, &mut self.parts)
                && std::fs::canonicalize(path).ok() == open
            {
                db.session.apply_external(objects);
            }
        }
    }

    /// Opens the controller (HLIB-025).
    pub fn open_synchronizer(&mut self) -> Result<(), String> {
        let settings = Settings::load(&self.config.root)?;
        self.library_sync.controller = Some(Controller {
            port: settings.port.to_string(),
            interval: settings.interval.to_string(),
            settings,
            asked: f64::MIN,
            ..Controller::default()
        });
        Ok(())
    }
}

/// The settings below `config` with `entry` in the controller's list (HLIB-024: a library
/// synchronized once is listed).
fn list(config: &Path, entry: &Entry) -> Result<Settings, String> {
    let mut s = Settings::load(config)?;
    if !s.libraries.contains(entry) {
        s.libraries.retain(|l| l.connection != entry.connection);
        s.libraries.push(entry.clone());
        s.save(config)?;
    }
    Ok(s)
}

/// The colour of `state` and what it says (HLIB-024): green, orange, red, grey.
fn look(state: Option<State>) -> (egui::Color32, &'static str) {
    match state {
        Some(State::Idle) => (
            egui::Color32::from_rgb(0x2e, 0x9e, 0x4f),
            "In step with the master data",
        ),
        Some(State::Working) => (
            egui::Color32::from_rgb(0xe0, 0x7b, 0x1f),
            "Synchronizing with the master data",
        ),
        Some(State::Failed) => (
            egui::Color32::from_rgb(0xd0, 0x3a, 0x3a),
            "Synchronizing failed",
        ),
        Some(State::Waiting) => (
            egui::Color32::GRAY,
            "Another synchronizer works on this library",
        ),
        None => (egui::Color32::GRAY, "Not synchronized"),
    }
}

/// A dot in the colour of `state`.
fn dot(ui: &mut egui::Ui, state: Option<State>, label: &str) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
    ui.painter()
        .circle_filled(rect.center(), 5.0, look(state).0);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    r
}

/// The status bar's icon (HLIB-024), only for a library with master data of its own while
/// the integrated synchronization is on; a click opens the controller.
pub fn status_icon(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    if !state.settings.bool(hs::INTEGRATED_SETTING) || state.harness_master().is_none() {
        return;
    }
    let status = state
        .library_sync
        .integrated
        .as_ref()
        .and_then(|(_, r)| r.status().libraries.into_iter().next());
    let mut text = i.tr(look(status.as_ref().map(|s| s.state)).1).to_string();
    if let Some(s) = status.as_ref().filter(|s| !s.message.is_empty()) {
        text = format!("{text}: {}", i.tr(&s.message));
    }
    let r = dot(ui, status.map(|s| s.state), i.tr("Synchronizer")).on_hover_text(text);
    if r.clicked()
        && let Err(e) = state.open_synchronizer()
    {
        state.report_error(e);
    }
}

/// The controller's window (HLIB-025).
pub fn controller(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut c) = state.library_sync.controller.take() else {
        return;
    };
    let now = ctx.input(|i| i.time);
    if now - c.asked >= ASK_EVERY {
        c.asked = now;
        c.status = sync::ask(&c.settings, Request::Status).ok();
        c.history = sync::history(&state.config.root, sync::HISTORY);
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(ASK_EVERY));
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Library synchronizer"))
        .id(egui::Id::unique("harness_synchronizer"))
        .open(&mut open)
        .default_size([620.0, 360.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (Tab::Synchronizer, "Synchronizer"),
                    (Tab::History, "History"),
                    (Tab::Settings, "Settings"),
                    (Tab::About, "About"),
                ] {
                    ui.selectable_value(&mut c.tab, tab, i.tr(label));
                }
            });
            ui.separator();
            if let Some(m) = &c.message {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(m));
            }
            let done = match c.tab {
                Tab::Synchronizer => synchronizer_tab(state, ui, &i, &mut c),
                Tab::History => history_tab(state, ui, &i, &c),
                Tab::Settings => settings_tab(state, ui, &i, &mut c),
                Tab::About => {
                    ui.strong(i.tr("Library synchronizer"));
                    ui.label(format!("{APP_NAME} {} {APP_VERSION}", i.tr("Version")));
                    ui.label("© 2026 SeizedSoftware, AGPL-3.0-or-later");
                    Ok(())
                }
            };
            if let Err(e) = done {
                c.message = Some(e);
            }
        });
    // A click may have opened it anew.
    if open && state.library_sync.controller.is_none() {
        state.library_sync.controller = Some(c);
    }
}

fn synchronizer_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    c: &mut Controller,
) -> Result<(), String> {
    let mut result = Ok(());
    let running = c.status.is_some();
    ui.horizontal(|ui| {
        let start = ui
            .add_enabled(!running, egui::Button::new(i.tr("Start synchronizer")))
            .clicked();
        let stop = ui
            .add_enabled(running, egui::Button::new(i.tr("Stop synchronizer")))
            .clicked();
        if ui
            .add_enabled(running, egui::Button::new(i.tr("Synchronize now")))
            .clicked()
        {
            result = sync::ask(&c.settings, Request::Now).map(drop);
        }
        if start || stop {
            c.message = None;
            // Asked again at once, not in a second.
            c.asked = f64::MIN;
            result = match (c.settings.service.as_str(), start) {
                ("", true) => start_background(&state.config.root),
                ("", false) => sync::ask(&c.settings, Request::Stop).map(drop),
                (service, start) => sync::control_service(service, start),
            };
        }
    });
    if !c.settings.service.is_empty() {
        ui.label(format!("{} {}", i.tr("Service:"), c.settings.service));
        ui.weak(i.tr("Starting and stopping a service needs an administrator."));
    }
    let shown: Vec<(&str, Status)> = [
        ("In the background:", c.status.clone()),
        (
            "In this program:",
            state
                .library_sync
                .integrated
                .as_ref()
                .map(|(_, r)| r.status()),
        ),
    ]
    .into_iter()
    .filter_map(|(l, s)| Some((l, s?)))
    .collect();
    if shown.is_empty() {
        ui.label(i.tr("No synchronizer is running."));
    }
    for (label, status) in shown {
        ui.separator();
        ui.label(format!("{} {}", i.tr(label), status.process));
        for l in &status.libraries {
            ui.horizontal(|ui| {
                let text = i.tr(look(Some(l.state)).1);
                dot(ui, Some(l.state), text);
                ui.label(&l.name)
                    .on_hover_text(l.connection.display().to_string());
                ui.weak(text);
            });
            if !l.message.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(&l.message));
            }
        }
    }
    result
}

fn history_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    c: &Controller,
) -> Result<(), String> {
    let fmt = state.display_format();
    egui::ScrollArea::vertical()
        .id_salt("harness_sync_history")
        .max_height(280.0)
        .show(ui, |ui| {
            if c.history.is_empty() {
                ui.label(i.tr("Nothing has been synchronized yet."));
                return;
            }
            egui::Grid::new("harness_sync_updates")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Library", "Time", "Part", "Update"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for u in &c.history {
                        ui.label(&u.library);
                        ui.label(Value::DateTime(u.time).display(&fmt));
                        ui.label(if u.variant.is_empty() {
                            u.number.clone()
                        } else {
                            format!("{} ({})", u.number, u.variant)
                        });
                        let what = i.tr(match u.what {
                            sync::What::ToMaster => "From the library to the master data",
                            sync::What::ToLibrary => "From the master data to the library",
                            sync::What::DeletedInMaster => "Deleted in the master data",
                            sync::What::DeletedInLibrary => "Deleted in the library",
                            sync::What::Failed => "Failed",
                        });
                        if u.message.is_empty() {
                            ui.label(what);
                        } else {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                format!("{what}: {}", i.tr(&u.message)),
                            );
                        }
                        ui.end_row();
                    }
                });
        });
    let log = sync::log_file(&state.config.root);
    if ui
        .add_enabled(log.is_file(), egui::Button::new(i.tr("Open the full log")))
        .clicked()
    {
        return crate::session::open_with_system(&log);
    }
    Ok(())
}

fn settings_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    c: &mut Controller,
) -> Result<(), String> {
    let config = &state.config.root;
    let before = c.settings.clone();
    let service = !c.settings.service.is_empty();
    ui.add_enabled_ui(!service, |ui| {
        ui.checkbox(
            &mut c.settings.start_synchronizer,
            i.tr("Start the synchronizer after login"),
        )
        .on_disabled_hover_text(i.tr("The service starts with the computer."));
    });
    ui.checkbox(
        &mut c.settings.start_controller,
        i.tr("Start this controller after login"),
    );
    egui::Grid::new("harness_sync_settings").show(ui, |ui| {
        let l = ui.label(i.tr("Local TCP port"));
        if ui
            .add(text_field(&mut c.port, 80.0))
            .labelled_by(l.id)
            .on_hover_text(i.tr(
                "Only programs on this computer reach it; a running synchronizer changes it when it is started again.",
            ))
            .lost_focus()
        {
            match c.port.trim().parse() {
                Ok(p) if p >= 1024 => c.settings.port = p,
                _ => c.port = c.settings.port.to_string(),
            }
        }
        ui.end_row();
        let l = ui.label(i.tr("Interval (seconds)"));
        if ui
            .add(text_field(&mut c.interval, 80.0))
            .labelled_by(l.id)
            .lost_focus()
        {
            match c.interval.trim().parse() {
                Ok(n) if (1..=86_400).contains(&n) => c.settings.interval = n,
                _ => c.interval = c.settings.interval.to_string(),
            }
        }
        ui.end_row();
    });
    ui.separator();
    ui.strong(i.tr("Libraries"));
    let known = store::connections(&state.harness_connections_dir());
    let name = |path: &Path| {
        known
            .iter()
            .find(|(p, _)| p == path)
            .map_or_else(|| path.display().to_string(), |(_, k)| k.name.clone())
    };
    let mut remove = None;
    for (n, e) in c.settings.libraries.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(name(&e.connection))
                .on_hover_text(e.connection.display().to_string());
            let r = ui.small_button(i.tr("Remove"));
            r.widget_info(|| {
                let label = format!("{} {}", i.tr("Remove"), name(&e.connection));
                egui::WidgetInfo::labeled(egui::Role::Button, true, label)
            });
            if r.clicked() {
                remove = Some(n);
            }
        });
    }
    if let Some(n) = remove {
        c.settings.libraries.remove(n);
    }
    let listed = |p: &Path| before.libraries.iter().any(|e| e.connection == p);
    ui.menu_button(i.tr("Add library"), |ui| {
        let mut none = true;
        for (path, k) in known.iter().filter(|(p, _)| !listed(p)) {
            none = false;
            if ui
                .button(&k.name)
                .on_hover_text(path.display().to_string())
                .clicked()
            {
                let open = state
                    .harness_library
                    .as_ref()
                    .filter(|l| l.connection == *path);
                c.settings.libraries.push(Entry {
                    connection: path.clone(),
                    remembered: open.map_or_else(
                        || state.remembered_password(path),
                        |l| store::stored_password(&l.db),
                    ),
                });
                ui.close();
            }
        }
        if none {
            ui.weak(i.tr("Every library this program knows is listed."));
        }
    });
    if c.settings == before {
        return Ok(());
    }
    c.message = None;
    // The start after login first: a system that refuses it leaves the box as it was.
    let result = login(config, &before, &c.settings);
    if result.is_err() {
        c.settings.start_synchronizer = before.start_synchronizer;
        c.settings.start_controller = before.start_controller;
    }
    c.settings.save(config).and(result)
}

/// Has the operating system start at login what `now` asks for in place of `before`.
fn login(config: &Path, before: &Settings, now: &Settings) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = config.display().to_string();
    if now.start_synchronizer != before.start_synchronizer {
        autostart::set(
            &autostart::Entry {
                name: "seized-library-synchronizer",
                title: "Seized Schematic library synchronizer",
                program: &program,
                args: &["--synchronizer", &dir],
            },
            now.start_synchronizer,
        )?;
    }
    if now.start_controller != before.start_controller {
        autostart::set(
            &autostart::Entry {
                name: "seized-library-synchronizer-controller",
                title: "Seized Schematic synchronizer controller",
                program: &program,
                args: &["/SynchronizerController"],
            },
            now.start_controller,
        )?;
    }
    Ok(())
}

/// Starts the synchronizer of the settings below `config` as a process of its own, which
/// goes on when this one ends.
fn start_background(config: &Path) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = Command::new(program)
        .arg("--synchronizer")
        .arg(config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = child.map_err(|e| e.to_string())?;
    // Its end is collected while this program runs; nothing else waits for it.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part::NewItem;
    use seized_core::parts::{self, Part};
    use seized_store::parts_store::PartsDb;
    use std::time::{Duration, Instant};

    #[test]
    fn the_integrated_synchronizer_keeps_the_open_library_and_the_parts_database_in_step() {
        // HLIB-024, HLIB-025 AC: a part made in the library is in the master data and in the
        // history one interval after it is saved and closed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ctx = egui::Context::default();
        let master = tmp.path().join("Company");
        s.create_parts_database(&master).unwrap();
        s.parts_database().unwrap();
        s.create_harness_library(tmp.path(), "Harness", "").unwrap();
        let form = MasterForm {
            linked: true,
            ..MasterForm::of(&s)
        };
        let to = form.location().unwrap().expect("the open parts database");
        s.link_harness_library(Some(&to)).unwrap();
        assert_eq!(s.harness_master(), Some(to));
        assert!(s.harness_library.as_ref().unwrap()._guard.is_none());
        let mut settings = Settings::load(&s.config.root).unwrap();
        settings.interval = 1;
        settings.save(&s.config.root).unwrap();
        s.poll_library_sync(&ctx);
        assert!(s.library_sync.integrated.is_none(), "off by default");
        s.set_setting(hs::INTEGRATED_SETTING, Value::Bool(true))
            .unwrap();
        s.poll_library_sync(&ctx);

        let data = NewItem {
            number: "PLUG-1".into(),
            category: "Plugs".into(),
            ..NewItem::default()
        };
        let id = s.create_harness_item(ItemType::Connector, &data).unwrap();
        assert!(s.harness_waiting_parts().is_empty(), "a draft");
        s.save_harness_parts(&[id], true).unwrap();
        assert_eq!(s.harness_waiting_parts(), vec![id]);
        let number = |db: &PartsDb| {
            parts::parts(&db.session.doc)
                .map(|p| Part(p).number().to_string())
                .next()
        };
        let state_of = |s: &AppState| {
            let r = s.library_sync.integrated.as_ref().map(|(_, r)| r.status());
            (
                r,
                sync::history(&s.config.root, 5),
                s.harness_waiting_parts(),
            )
        };
        let since = Instant::now();
        while s.parts.as_ref().and_then(number).is_none() || !s.harness_waiting_parts().is_empty() {
            assert!(
                since.elapsed() < Duration::from_secs(30),
                "{:?}",
                state_of(&s)
            );
            std::thread::sleep(Duration::from_millis(100));
            s.refresh_harness_library();
            s.poll_library_sync(&ctx);
        }
        assert_eq!(s.parts.as_ref().and_then(number).unwrap(), "PLUG-1");
        let h = sync::history(&s.config.root, sync::HISTORY);
        assert_eq!((h.len(), h[0].what), (1, sync::What::ToMaster), "{h:?}");
        // Listed for the synchronizer in the background too, and ended with the setting.
        assert_eq!(Settings::load(&s.config.root).unwrap().libraries.len(), 1);
        s.set_setting(hs::INTEGRATED_SETTING, Value::Bool(false))
            .unwrap();
        s.poll_library_sync(&ctx);
        assert!(s.library_sync.integrated.is_none());
        s.link_harness_library(None).unwrap();
        assert_eq!(s.harness_master(), None);
    }
}
