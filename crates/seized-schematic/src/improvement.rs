//! The improvement program (CLD-006, ADR-0322): what this session used is counted in memory,
//! and sent to the company's own server once, when the program ends, if the person said yes.
//! Whatever could name somebody or something of theirs is left out here, and refused by
//! [`Report::check`] on both sides.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use eframe::egui;
use seized_core::action::Channel;
use seized_core::object::ObjectId;
use seized_core::settings::Layer;
use seized_core::usage::{Project, Report, Timing};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::state::AppState;

/// Kept beside the settings, not in them: settings are copied to other computers.
const FILE: &str = "usage.json";

/// How long the end of the program waits for the server.
const WAIT: Duration = Duration::from_secs(3);

/// What the person decided, and the number this computer is known by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Decision {
    takes_part: bool,
    machine: String,
}

fn decision(config: &Path) -> Option<Decision> {
    serde_json::from_str(&std::fs::read_to_string(config.join(FILE)).ok()?).ok()
}

/// What was used since the program started.
pub struct Usage {
    started: Instant,
    commands: BTreeMap<String, BTreeMap<String, u64>>,
    timings: BTreeMap<String, Timing>,
    projects: Vec<Project>,
    display_scale: f32,
    /// None until it is read from the file.
    decision: Option<Decision>,
}

impl Usage {
    pub fn new(config: &Path) -> Usage {
        Usage {
            started: Instant::now(),
            commands: BTreeMap::new(),
            timings: BTreeMap::new(),
            projects: Vec::new(),
            display_scale: 1.0,
            decision: decision(config),
        }
    }

    pub fn ran(&mut self, id: &str, channel: Option<Channel>) {
        let way = match channel {
            None => "window",
            Some(Channel::Ribbon) => "ribbon",
            Some(Channel::Script) => "script",
            Some(Channel::CommandLine) => "command-line",
        };
        let ways = self.commands.entry(id.to_string()).or_default();
        *ways.entry(way.to_string()).or_default() += 1;
    }

    pub fn took(&mut self, what: &str, time: Duration) {
        let ms = u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
        self.timings.entry(what.to_string()).or_default().add(ms);
    }

    pub fn takes_part(&self) -> bool {
        self.decision.as_ref().is_some_and(|d| d.takes_part)
    }
}

/// The number project `id` has in the reports of computer `machine`.
fn anonymous(machine: &str, id: &str) -> String {
    Sha256::digest(format!("{machine}/{id}"))
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `text` as far as it may be the name of something of the program's own.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-+".contains(c) {
                c
            } else {
                '-'
            }
        })
        .take(80)
        .collect()
}

impl AppState {
    /// Counts the open project of a person who takes part.
    pub(crate) fn note_project(&mut self) {
        let Some(machine) = self.usage.decision.as_ref().map(|d| d.machine.clone()) else {
            return;
        };
        let Some(project) = &mut self.project else {
            return;
        };
        let id = anonymous(&machine, &project.file.project_id);
        let pages = project
            .session
            .doc
            .of_class(seized_core::props::class::PAGE)
            .count() as u64;
        let others = project
            .session
            .sink_mut::<seized_store::ProjectDb>()
            .and_then(|db| db.other_users().ok())
            .map_or(0, |u| u.len() as u64);
        match self.usage.projects.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                p.pages = pages;
                p.users = p.users.max(1 + others);
            }
            None => self.usage.projects.push(Project {
                id,
                pages,
                users: 1 + others,
            }),
        }
    }

    /// Keeps the person's decision, here and at the server when somebody is signed in.
    pub(crate) fn decide_improvement(&mut self, takes_part: bool) -> Result<(), String> {
        let machine = match self.usage.decision.take() {
            Some(d) => d.machine,
            // Drawn at random: it says nothing about the computer.
            None => plain(&ObjectId::new().to_string()),
        };
        let d = Decision {
            takes_part,
            machine,
        };
        let text = serde_json::to_string_pretty(&d).map_err(|e| e.to_string())?;
        self.usage.decision = Some(d);
        seized_cloud::private_file::write(&self.config.root.join(FILE), &text)?;
        // The privacy section of the person's settings on the server shows the same.
        let client =
            crate::cloud_ui::load_connection(&self.config.root).map(|c| self.client_at(&c));
        let person = self
            .services
            .info
            .as_mut()
            .and_then(|i| i.session.as_mut())
            .and_then(|s| s.identity.as_mut());
        if let (Some(person), Some(client)) = (person, client) {
            person.settings.improvement = takes_part;
            client.put_settings(&person.settings)?;
        }
        Ok(())
    }

    /// Whether this session is reported: the person said yes here and has not said no on the
    /// server's pages.
    pub(crate) fn improvement_on(&self) -> bool {
        let refused = self
            .services
            .info
            .as_ref()
            .and_then(|i| i.session.as_ref())
            .and_then(|s| s.identity.as_ref())
            .is_some_and(|p| !p.settings.improvement);
        self.usage.takes_part() && !refused
    }

    fn usage_report(&self) -> Report {
        // Actions of scripts, plugins and add-ons may carry a company's names.
        let own = crate::actions::build_registry();
        let minimized = self.settings.bool("user.ribbon.minimized");
        let mut layout = vec![plain(&self.settings.text("user.gui.command_bar"))];
        layout.extend(minimized.then(|| "minimized".to_string()));
        layout.extend(self.dock.iter_all_tabs().filter_map(|(_, t)| {
            // The variant's name; a page's or navigator's number stays out.
            let name = format!("{t:?}");
            name.split('(').next().map(plain)
        }));
        layout.sort();
        layout.dedup();
        let changed = |layer| {
            let values = self.settings.layer_values(layer);
            let paths: Vec<String> = values
                .keys()
                .map(|k| seized_core::settings::split_index(k).0.to_string())
                .filter(|p| self.settings.default_of(p).is_ok())
                .collect();
            paths
        };
        let mut settings = changed(Layer::User);
        settings.extend(changed(Layer::Company));
        settings.sort();
        settings.dedup();
        let os = seized_core::compat::this_os();
        Report {
            machine: self
                .usage
                .decision
                .as_ref()
                .map(|d| d.machine.clone())
                .unwrap_or_default(),
            version: seized_core::APP_VERSION.into(),
            system: std::env::consts::OS.into(),
            system_version: os.map(|o| plain(&o.build)).unwrap_or_default(),
            processor: std::env::consts::ARCH.into(),
            processors: std::thread::available_parallelism().map_or(0, |n| n.get() as u64),
            display_scale: (self.usage.display_scale * 100.0).round() as u64,
            language: plain(self.i18n.lang()),
            minutes: self.usage.started.elapsed().as_secs() / 60,
            layout,
            modules: seized_core::features::FEATURES
                .iter()
                .filter(|f| self.settings.bool(f.setting))
                .map(|f| f.key.to_string())
                .collect(),
            settings,
            commands: self
                .usage
                .commands
                .iter()
                .filter(|(id, _)| own.get(id).is_some())
                .map(|(id, ways)| (id.clone(), ways.clone()))
                .collect(),
            projects: self.usage.projects.clone(),
            timings: self.usage.timings.clone(),
        }
    }

    /// Sends the session's report, once; whether the server took it. Without the person's
    /// yes nothing is asked for, and out of reach the report is dropped.
    pub(crate) fn send_usage(&mut self) -> bool {
        let Some(c) = crate::cloud_ui::load_connection(&self.config.root) else {
            return false;
        };
        if !self.improvement_on() || seized_cloud::insecure(&c.url) {
            return false;
        }
        let (client, report) = (self.client_at(&c), self.usage_report());
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send(client.send_usage(&report).is_ok()));
        rx.recv_timeout(WAIT).unwrap_or(false)
    }
}

/// Asks once, when the program first knows a server to send to.
pub fn question(state: &mut AppState, ctx: &egui::Context) {
    state.usage.display_scale = ctx.pixels_per_point();
    if state.usage.decision.is_some() || state.services.info.is_none() {
        return;
    }
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Improvement program"))
        .id(egui::Id::unique("improvement_program"))
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.label(i.tr("May the program send how it is used, without names, to your company's server when it ends?"));
            what(ui, &i);
            ui.horizontal(|ui| {
                for (label, yes) in [("Yes", true), ("No", false)] {
                    if ui.button(i.tr(label)).clicked() {
                        answer = Some(yes);
                    }
                }
            });
        });
    if let Some(yes) = answer {
        decide(state, yes);
    }
}

fn what(ui: &mut egui::Ui, i: &crate::i18n::I18n) {
    ui.weak(i.tr("Sent: which commands and settings are used and how often, times, the size of projects, version, operating system and screen. Never sent: names, addresses, paths, texts or any content."));
}

fn decide(state: &mut AppState, yes: bool) {
    if let Err(e) = state.decide_improvement(yes) {
        state.report_error(e);
    }
}

/// The choice in the dashboard, where it can be changed at any time.
pub fn choice(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let mut on = state.improvement_on();
    if ui
        .checkbox(&mut on, i.tr("Take part in the improvement program"))
        .changed()
    {
        decide(state, on);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::Transport;

    /// Notes the requests and gives them to a server, when there is one.
    struct Watched {
        server: Option<seized_server::InProcess>,
        asked: Mutex<Vec<(String, String, Vec<u8>)>>,
    }

    impl Transport for Watched {
        fn send(
            &self,
            method: &str,
            path: &str,
            token: &str,
            body: Option<Vec<u8>>,
        ) -> Result<(u16, Vec<u8>), String> {
            let mut asked = self.asked.lock().unwrap();
            asked.push((path.into(), token.into(), body.clone().unwrap_or_default()));
            match &self.server {
                Some(s) => s.send(method, path, token, body),
                None => Err(seized_cloud::UNREACHABLE.into()),
            }
        }

        fn upload(&self, _: &str, _: &str, _: &str, _: &Path) -> Result<(u16, Vec<u8>), String> {
            Err("not used".into())
        }

        fn download(&self, _: &str, _: &str, _: &Path) -> Result<(u16, Vec<u8>), String> {
            Err("not used".into())
        }
    }

    fn connected(dir: &Path, online: bool) -> (crate::actions::tests::Checked, Arc<Watched>) {
        let data = dir.join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let watched = Arc::new(Watched {
            server: online.then(|| seized_server::InProcess::new(&data).unwrap()),
            asked: Mutex::default(),
        });
        let mut s = test_state(dir);
        s.cloud_transport = Some(watched.clone());
        let c = crate::cloud_ui::Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        crate::cloud_ui::save_connection(&s.config.root, &c).unwrap();
        (s, watched)
    }

    #[test]
    fn nothing_is_asked_for_at_the_end_without_a_yes() {
        // CLD-006 AC.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, watched) = connected(tmp.path(), true);
        assert!(!s.send_usage(), "nobody was asked yet");
        s.decide_improvement(false).unwrap();
        watched.asked.lock().unwrap().clear();
        assert!(!s.send_usage());
        assert!(watched.asked.lock().unwrap().is_empty());
        // Not in the clear either.
        s.decide_improvement(true).unwrap();
        let c = crate::cloud_ui::Connection {
            url: "http://cloud.example.com".into(),
            token: "t".into(),
        };
        crate::cloud_ui::save_connection(&s.config.root, &c).unwrap();
        watched.asked.lock().unwrap().clear();
        assert!(!s.send_usage());
        assert!(watched.asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_yes_sends_counts_and_no_names() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, watched) = connected(tmp.path(), true);
        s.decide_improvement(true).unwrap();
        s.create_project(tmp.path(), "Secret plant of Acme")
            .unwrap();
        s.run_action(
            Some(Channel::Ribbon),
            "view.minimize_ribbon",
            &mut Default::default(),
        )
        .unwrap();
        s.usage.ran("script.acme_secret", Some(Channel::Script));
        assert!(s.send_usage());
        let (path, token, body) = watched.asked.lock().unwrap().last().unwrap().clone();
        assert_eq!(
            (path.as_str(), token.as_str()),
            (seized_core::usage::PATH, "")
        );
        let text = String::from_utf8(body).unwrap();
        for name in [
            "ecret",
            "cme",
            "tester",
            "Ada",
            "box",
            &tmp.path().display().to_string(),
        ] {
            assert!(!text.contains(name), "{name} in {text}");
        }
        let r: Report = serde_json::from_str(&text).unwrap();
        assert_eq!(r.commands["view.minimize_ribbon"]["ribbon"], 1);
        assert_eq!(r.projects.len(), 1);
        assert_eq!(
            seized_server::usage_reports(&tmp.path().join("server"))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn out_of_reach_the_report_is_dropped() {
        // CLD-006 AC.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, watched) = connected(tmp.path(), false);
        s.decide_improvement(true).unwrap();
        assert!(!s.send_usage());
        assert_eq!(watched.asked.lock().unwrap().len(), 1);
        let kept: Vec<_> = std::fs::read_dir(&s.config.root)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.contains("usage"))
            .collect();
        assert_eq!(kept, [FILE]);
        assert!(
            !std::fs::read_to_string(s.config.root.join(FILE))
                .unwrap()
                .contains("commands")
        );
    }
}
