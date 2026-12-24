//! The network settings tool (SYS-016, ADR-0322): proxy, connection test, and TLS, log and
//! sign-in behaviour. It runs in the application (`tools.network`) and by itself with
//! `--network-settings`, for when the application or the sign-in does not get that far.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui;
use seized_cloud::network::{self, ProxyUse, Resource, Settings, Tested, Tls};
use seized_core::action::{ActionDef, ActionError, ActionRegistry};

use crate::i18n::I18n;
use crate::picker::{FileKind, FilePicker};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Proxy,
    Connection,
    General,
}

const TABS: [(Tab, &str); 3] = [
    (Tab::Proxy, "Proxy"),
    (Tab::Connection, "Connection"),
    (Tab::General, "General"),
];

/// The tool with what is entered but not saved.
pub struct NetworkTool {
    config: PathBuf,
    settings: Settings,
    /// Where the web resources are that the program uses.
    resources: Vec<Resource>,
    /// The server's page about its state.
    health: Option<String>,
    tab: Tab,
    running: Option<Receiver<Tested>>,
    tested: Vec<Tested>,
    message: Option<Result<String, String>>,
}

/// What the program asks for over the network: the server the user connected to, the release
/// list, and the project's page the help links to.
fn resources(config: &Path, releases: &str, i: &I18n) -> (Vec<Resource>, Option<String>) {
    let server = crate::cloud_ui::load_connection(config)
        .map(|c| c.url.trim().trim_end_matches('/').to_string())
        .filter(|u| !u.is_empty());
    let health = server.map(|u| {
        format!(
            "{u}{}{}",
            seized_core::cloud::API,
            seized_core::cloud::HEALTH
        )
    });
    let row = |name: &str, url: &str| Resource {
        name: i.tr(name).to_string(),
        url: url.to_string(),
    };
    let mut out = Vec::new();
    if let Some(h) = &health {
        out.push(row("Data management server", h));
    }
    if !releases.trim().is_empty() {
        out.push(row("Release list", releases.trim()));
    }
    out.push(row("Project page", crate::backstage::REPOSITORY_URL));
    (out, health)
}

impl NetworkTool {
    pub fn new(config: &Path, releases: &str, i: &I18n) -> NetworkTool {
        let (settings, message) = match Settings::load(config) {
            Ok(s) => (s, None),
            Err(e) => (Settings::default(), Some(Err(e))),
        };
        let (resources, health) = resources(config, releases, i);
        NetworkTool {
            config: config.to_path_buf(),
            settings,
            resources,
            health,
            tab: Tab::default(),
            running: None,
            tested: Vec::new(),
            message,
        }
    }

    /// Asks for every resource with the settings as they are entered, on a thread of its own.
    fn start_test(&mut self) {
        let (tx, rx) = channel();
        let (settings, resources) = (self.settings.clone(), self.resources.clone());
        self.tested.clear();
        self.running = Some(rx);
        std::thread::spawn(move || {
            for r in resources {
                if tx.send(network::test(&settings, r)).is_err() {
                    break;
                }
            }
        });
    }

    /// Takes the results there are; whether more are coming.
    fn poll(&mut self) -> bool {
        while let Some(rx) = &self.running {
            match rx.try_recv() {
                Ok(t) => self.tested.push(t),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => self.running = None,
            }
        }
        false
    }

    fn save(&mut self) -> Result<(), String> {
        self.settings.save(&self.config)?;
        network::apply(self.settings.clone(), &self.config);
        Ok(())
    }

    fn export(&self, picker: &dyn FilePicker) -> Result<Option<PathBuf>, String> {
        let Some(to) = picker.save_file(&self.config, "network.json", FileKind::Json) else {
            return Ok(None);
        };
        write(&to, &self.settings.exported()).map(|()| Some(to))
    }

    fn import(&mut self, picker: &dyn FilePicker) -> Result<bool, String> {
        let Some(from) = picker.open_file(&self.config, FileKind::Json) else {
            return Ok(false);
        };
        let text =
            std::fs::read_to_string(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        self.settings = Settings::parse(&text)?;
        Ok(true)
    }

    fn export_results(&self, picker: &dyn FilePicker) -> Result<Option<PathBuf>, String> {
        let Some(to) = picker.save_file(&self.config, "connection-test.csv", FileKind::Csv) else {
            return Ok(None);
        };
        write(&to, &network::csv(&self.tested)).map(|()| Some(to))
    }

    /// Draws the tool; whether the sign-in data is to be deleted.
    pub fn ui(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker) -> bool {
        if self.poll() {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        let mut forget = false;
        let written =
            |to: Option<PathBuf>| to.map(|to| format!("{} {}", i.tr("Written to"), to.display()));
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in TABS {
                ui.selectable_value(&mut self.tab, tab, i.tr(label));
            }
            ui.menu_button(i.tr("Settings"), |ui| {
                if ui.button(i.tr("Reset to defaults")).clicked() {
                    self.settings = Settings::default();
                    self.message = Some(Ok(i.tr("Save to use the defaults").into()));
                }
                if ui.button(i.tr("Export…")).clicked() {
                    self.message = self.export(picker).map(written).transpose();
                }
                if ui.button(i.tr("Import…")).clicked() {
                    self.message = match self.import(picker) {
                        Ok(true) => Some(Ok(i.tr("Save to use the imported settings").into())),
                        Ok(false) => None,
                        Err(e) => Some(Err(e)),
                    };
                }
                if ui.button(i.tr("Delete sign-in data")).clicked() {
                    forget = true;
                    self.message = Some(Ok(i.tr("The sign-in is deleted").into()));
                }
            });
        });
        ui.separator();
        match self.tab {
            Tab::Proxy => proxy(ui, i, &mut self.settings),
            Tab::Connection => {
                if self.connection(ui, i) {
                    self.message = self.export_results(picker).map(written).transpose();
                }
            }
            Tab::General => self.general(ui, i, picker),
        }
        ui.separator();
        match &self.message {
            Some(Ok(m)) => {
                ui.label(m);
            }
            Some(Err(e)) => crate::backstage::show_error(ui, &Some(i.tr(e).to_string())),
            None => {}
        }
        if ui.button(i.tr("Save")).clicked() {
            self.message = Some(self.save().map(|()| i.tr("Saved").to_string()));
        }
        forget
    }

    /// The connection test; whether its results are to be exported.
    fn connection(&mut self, ui: &mut egui::Ui, i: &I18n) -> bool {
        let mut export = false;
        ui.horizontal_wrapped(|ui| {
            let idle = self.running.is_none();
            if ui
                .add_enabled(idle, egui::Button::new(i.tr("Start test")))
                .clicked()
            {
                self.start_test();
            }
            if !idle {
                ui.spinner();
            }
            let done = idle && !self.tested.is_empty();
            export = ui
                .add_enabled(done, egui::Button::new(i.tr("Export as CSV…")))
                .clicked();
            if let Some(h) = &self.health {
                ui.hyperlink_to(i.tr("State of the server"), h);
            }
        });
        ui.label(i.tr("The test uses the settings as they are entered, also unsaved ones."));
        egui::Grid::new("network_test")
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                for r in &self.resources {
                    let found = self.tested.iter().find(|t| t.resource == *r);
                    ui.label(&r.name).on_hover_text(&r.url);
                    match found {
                        None => {
                            ui.weak("–");
                        }
                        Some(t) if t.reached() => {
                            ui.label(i.tr("Reached"));
                        }
                        Some(_) => {
                            ui.colored_label(ui.visuals().error_fg_color, i.tr("Not reached"));
                        }
                    }
                    ui.label(
                        found
                            .map(|t| i.tr(&t.message()).to_string())
                            .unwrap_or_default(),
                    );
                    ui.end_row();
                }
            });
        export
    }

    fn general(&mut self, ui: &mut egui::Ui, i: &I18n, picker: &dyn FilePicker) {
        let s = &mut self.settings;
        let log = network::log_file(&self.config);
        ui.horizontal_wrapped(|ui| {
            ui.label(i.tr("Log file"));
            ui.monospace(log.display().to_string());
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(i.tr("Log level"));
            ui.radio_value(&mut s.log_all, false, i.tr("INFO: requests that fail"));
            ui.radio_value(&mut s.log_all, true, i.tr("ALL: every request"));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(i.tr("TLS"));
            for (tls, label) in [
                (Tls::Standard, i.tr("1.2 and 1.3 (recommended)")),
                (Tls::Only12, i.tr("only 1.2")),
                (Tls::Only13, i.tr("only 1.3")),
            ] {
                ui.radio_value(&mut s.tls, tls, label);
            }
        });
        if s.tls != Tls::Standard {
            ui.label(i.tr("Forcing a version is for finding a fault only."));
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(i.tr("Browser for the sign-in"));
            ui.add(
                egui::TextEdit::singleline(&mut s.browser)
                    .hint_text(i.tr("the default browser"))
                    .desired_width(260.0),
            );
            if ui.button(i.tr("Choose…")).clicked()
                && let Some(p) = picker.open_file(Path::new(""), FileKind::Document)
            {
                s.browser = p.display().to_string();
            }
        });
        ui.checkbox(
            &mut s.single_sign_on,
            i.tr("Sign in with the account of the browser or the operating system, without asking which one"),
        );
    }
}

fn write(to: &Path, text: &str) -> Result<(), String> {
    std::fs::write(to, text).map_err(|e| format!("{}: {e}", to.display()))
}

fn proxy(ui: &mut egui::Ui, i: &I18n, s: &mut Settings) {
    for (which, label) in [
        (ProxyUse::System, i.tr("As the operating system is set")),
        (ProxyUse::None, i.tr("No proxy")),
        (ProxyUse::Manual, i.tr("This proxy:")),
    ] {
        ui.radio_value(&mut s.proxy, which, label);
    }
    ui.add_enabled_ui(s.proxy == ProxyUse::Manual, |ui| {
        egui::Grid::new("network_proxy")
            .num_columns(2)
            .show(ui, |ui| {
                let line = |ui: &mut egui::Ui, label: &str, edit: egui::TextEdit| {
                    let l = ui.label(i.tr(label));
                    ui.add(edit.desired_width(260.0)).labelled_by(l.id);
                    ui.end_row();
                };
                line(ui, "Address", egui::TextEdit::singleline(&mut s.host));
                let l = ui.label(i.tr("Port"));
                ui.add(egui::DragValue::new(&mut s.port)).labelled_by(l.id);
                ui.end_row();
                line(ui, "User name", egui::TextEdit::singleline(&mut s.user));
                line(
                    ui,
                    "Password",
                    egui::TextEdit::singleline(&mut s.password).password(true),
                );
                line(
                    ui,
                    "Without the proxy",
                    egui::TextEdit::singleline(&mut s.bypass).hint_text("intranet.example, .local"),
                );
            });
    });
}

/// The tool in its own window (`--network-settings`).
pub struct Standalone {
    tool: NetworkTool,
    i18n: std::rc::Rc<I18n>,
}

impl Standalone {
    pub fn new(state: &AppState) -> Standalone {
        Standalone {
            tool: NetworkTool::new(&state.config.root, &state.releases_address(), &state.i18n),
            i18n: state.i18n.clone(),
        }
    }
}

impl eframe::App for Standalone {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.tool.ui(ui, &self.i18n, &crate::picker::NativePicker) {
                    let config = &self.tool.config;
                    let kept = crate::cloud_ui::load_connection(config);
                    let client = kept.map(|c| seized_cloud::Client::new(&c.url, &c.token));
                    crate::cloud_services::forget_connection(config, client.as_ref());
                }
            });
        });
    }
}

/// The tool in the application.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut tool) = state.network_tool.take() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut open, mut forget) = (true, false);
    egui::Window::new(i.tr("Network settings"))
        .id(egui::Id::unique("network_settings"))
        .open(&mut open)
        .default_width(560.0)
        .show(ctx, |ui| forget = tool.ui(ui, &i, &*state.picker));
    if forget {
        state.cloud_sign_out();
    }
    if open {
        state.network_tool = Some(tool);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "tools.network",
            "Network settings…",
            "Set the proxy, test the connections the program uses, and choose TLS version, log and sign-in browser",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            let releases = s.releases_address();
            s.network_tool = Some(Box::new(NetworkTool::new(&s.config.root, &releases, &s.i18n)));
            Ok::<(), ActionError>(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::picker::NoPicker;

    #[test]
    fn the_connection_test_has_a_row_for_each_resource_without_a_network() {
        // SYS-016 AC: nothing is reached; the table for support has one row per resource.
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "http://127.0.0.1:1".into(),
                token: "t".into(),
            },
        )
        .unwrap();
        let mut tool = NetworkTool::new(
            &s.config.root,
            "https://nowhere.invalid/releases.json",
            &s.i18n,
        );
        assert_eq!(tool.resources.len(), 3);
        // The project page would be asked for on the real network.
        tool.resources[2].url = "http://127.0.0.1:1/".into();
        tool.settings.proxy = ProxyUse::None;
        tool.start_test();
        while tool.poll() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(tool.tested.len(), 3);
        assert!(
            tool.tested.iter().all(|t| !t.reached()),
            "{:?}",
            tool.tested
        );
        let file = tmp.path().join("test.csv");
        let picker = NoPicker {
            file: Some(file.clone()),
            ..NoPicker::default()
        };
        tool.export_results(&picker).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 1 + 3, "{text}");
        assert!(text.lines().skip(1).all(|l| l.contains(";no;")), "{text}");
    }

    #[test]
    fn settings_move_to_another_computer_through_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        let picker = NoPicker {
            file: Some(tmp.path().join("network.json")),
            ..NoPicker::default()
        };
        let mut one = NetworkTool::new(&s.config.root, "", &s.i18n);
        one.settings = Settings {
            proxy: ProxyUse::Manual,
            host: "proxy.example".into(),
            port: 3128,
            password: "secret".into(),
            ..Settings::default()
        };
        one.export(&picker).unwrap();
        let mut other = NetworkTool::new(&s.config.root, "", &s.i18n);
        assert!(other.import(&picker).unwrap());
        assert_eq!(
            (other.settings.host.as_str(), other.settings.port),
            ("proxy.example", 3128)
        );
        assert_eq!(other.settings.password, "");
    }
}
