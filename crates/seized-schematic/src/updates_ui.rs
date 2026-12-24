//! Updates, downloads and add-ons (T14.5, ADR-0228; spec UI-002, CLD-014, ECA-016, SYS-002,
//! SYS-011): the optional check for a newer version at start, the download manager with the
//! latest release, the archive, the tools and the add-ons, and the compatibility table.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui::{self, RichText};
use seized_cloud::fetch::{self, Access, Source};
use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::compat;
use seized_core::releases::{self, AddOn, File, List};
use seized_core::value::Value;
use seized_core::{APP_VERSION, features};
use seized_store::system_log::{Severity, modules};

use crate::i18n::I18n;
use crate::state::AppState;

/// The folder below the configuration folder add-ons from the release list are installed in.
const ADDONS_DIR: &str = "addons";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Latest,
    Tools,
    Archive,
    AddOns,
    Compatibility,
}

impl Tab {
    const ALL: [(Tab, &'static str); 5] = [
        (Tab::Latest, "Latest release"),
        (Tab::Tools, "Tools"),
        (Tab::Archive, "Earlier versions"),
        (Tab::AddOns, "Add-ons"),
        (Tab::Compatibility, "Compatibility"),
    ];
}

/// A download running on a thread of its own.
struct Download {
    file: File,
    /// The add-on it is, installed when it has arrived.
    addon: Option<AddOn>,
    progress: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    result: Receiver<Result<PathBuf, String>>,
}

/// The state of the update check and the download manager.
pub struct Updates {
    source: Arc<dyn Source>,
    open: bool,
    tab: Tab,
    /// The list being read, and whether it is the check at start.
    reading: Option<(Receiver<Result<List, String>>, bool)>,
    /// The address the list came from, and the list.
    list: Option<(String, List)>,
    error: Option<String>,
    download: Option<Download>,
    /// Downloaded, by file name.
    ready: std::collections::BTreeMap<String, PathBuf>,
    /// The add-on whose licence waits for an answer.
    licence: Option<AddOn>,
    /// The newer version the check found.
    newer: Option<String>,
}

impl Default for Updates {
    fn default() -> Updates {
        Updates {
            source: Arc::new(fetch::Network),
            open: false,
            tab: Tab::default(),
            reading: None,
            list: None,
            error: None,
            download: None,
            ready: Default::default(),
            licence: None,
            newer: None,
        }
    }
}

/// Where downloads go: the user's downloads folder, else the system's temporary one.
fn downloads_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(Path::to_path_buf))
        .unwrap_or_else(std::env::temp_dir)
}

impl AppState {
    /// UI-002: reads the release list in the background when the company switched the check
    /// on. Off, nothing is asked.
    pub(crate) fn check_updates_at_start(&mut self) {
        if self.settings.bool(releases::CHECK_SETTING) {
            self.read_releases(true);
        }
    }

    fn read_releases(&mut self, at_start: bool) {
        let (address, access) = (self.releases_address(), self.releases_access());
        let source = self.updates.source.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            // Nobody waits any more when the program has ended.
            let _ = tx.send(fetch::list(&*source, &address, access.as_ref()));
        });
        self.updates.error = None;
        self.updates.reading = Some((rx, at_start));
    }

    pub(crate) fn releases_address(&self) -> String {
        self.settings
            .text(releases::ADDRESS_SETTING)
            .trim()
            .to_string()
    }

    /// The token of the company's own server, for a list it serves (CLD-014).
    fn releases_access(&self) -> Option<Access> {
        crate::cloud_ui::load_connection(&self.config.root).map(|c| Access {
            server: c.url,
            token: c.token,
        })
    }

    /// Takes what the threads have finished; whether one is still at work.
    fn poll_updates(&mut self) -> bool {
        if let Some((rx, at_start)) = &self.updates.reading {
            let at_start = *at_start;
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(list)) => {
                    self.updates.reading = None;
                    self.take_releases(list, at_start);
                }
                Ok(Err(e)) => {
                    self.updates.reading = None;
                    self.releases_failed(&e, at_start);
                }
                Err(TryRecvError::Disconnected) => {
                    self.updates.reading = None;
                    self.releases_failed("Reading the release list ended", at_start);
                }
            }
        }
        if let Some(d) = &self.updates.download {
            let result = match d.result.try_recv() {
                Err(TryRecvError::Empty) => None,
                Ok(r) => Some(r),
                Err(TryRecvError::Disconnected) => Some(Err("The download ended".into())),
            };
            if let Some(result) = result
                && let Some(d) = self.updates.download.take()
            {
                self.take_download(d.file, d.addon, result);
            }
        }
        self.updates.reading.is_some() || self.updates.download.is_some()
    }

    fn take_releases(&mut self, list: List, at_start: bool) {
        let newer = list.newer(APP_VERSION).map(|r| r.version.clone());
        if at_start && let Some(v) = &newer {
            let text = self.i18n.tr("Version {} is available").replace("{}", v);
            self.report_error(text);
        }
        self.updates.newer = newer;
        self.updates.list = Some((self.releases_address(), list));
    }

    /// Without a network the check at start is no message, only a note in the log (SYS-017).
    fn releases_failed(&mut self, e: &str, at_start: bool) {
        if at_start {
            self.log_message(modules::APPLICATION, 8, Severity::Note, e, None);
        } else {
            self.updates.error = Some(e.to_string());
        }
    }

    fn take_download(&mut self, file: File, addon: Option<AddOn>, r: Result<PathBuf, String>) {
        let done = r.and_then(|path| match addon {
            None => {
                self.updates.ready.insert(file.name, path);
                Ok(())
            }
            Some(a) => {
                let installed = self.install_addon(&a, &path);
                // The archive was only the way here.
                let _ = std::fs::remove_file(&path);
                installed.map(|()| {
                    self.status = format!("{} {}: {}", a.name, a.version, self.i18n.tr("installed"))
                })
            }
        });
        self.updates.error = done.err();
    }

    fn start_download(&mut self, file: &File, addon: Option<AddOn>) {
        let Some((address, _)) = &self.updates.list else {
            return;
        };
        let (address, access, file) = (address.clone(), self.releases_access(), file.clone());
        let source = self.updates.source.clone();
        let progress = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        self.updates.error = None;
        self.updates.download = Some(Download {
            file: file.clone(),
            addon,
            progress: progress.clone(),
            cancel: cancel.clone(),
            result: rx,
        });
        std::thread::spawn(move || {
            let folder = downloads_dir();
            let r = fetch::download(&*source, &address, &file, &folder, access.as_ref(), |n| {
                progress.store(n, Ordering::Relaxed);
                !cancel.load(Ordering::Relaxed)
            });
            let _ = tx.send(r);
        });
    }

    /// Installs add-on `a` from ZIP archive `archive` (ECA-016) into a folder of its own below
    /// the configuration folder and registers it; an older version of it is replaced. One that
    /// does not register leaves nothing behind.
    fn install_addon(&mut self, a: &AddOn, archive: &Path) -> Result<(), String> {
        let bytes = std::fs::read(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
        let dir = self.config.root.join(ADDONS_DIR).join(&a.id);
        let descriptor = dir.join(crate::addons::DESCRIPTOR);
        let files = seized_io::list_file::unzip(&bytes)?;
        if !files.iter().any(|(n, _)| n == crate::addons::DESCRIPTOR) {
            return Err(format!(
                "{}: the archive holds no {}",
                a.name,
                crate::addons::DESCRIPTOR
            ));
        }
        if self.registered_addons().contains(&descriptor) {
            self.unregister_addon(&descriptor)?;
        }
        seized_io::folder_archive::unpack(&files, &dir)?;
        self.register_addon(&descriptor).map(drop).inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&dir);
        })
    }

    /// SYS-002: says a known issue of this operating system build, or that the build is not
    /// approved yet, once per release and build.
    pub(crate) fn check_compatibility(&mut self) {
        let Some(os) = compat::this_os() else {
            return;
        };
        let key = format!("{APP_VERSION} {} {}", os.system, os.build);
        if self.settings.text("user.app.compatibility_seen") == key {
            return;
        }
        if let Some(remark) = crate::session::os_remark(&compat::Table::shipped(), &os, &self.i18n)
        {
            self.report_error(remark);
        }
        if let Err(e) = self.set_setting("user.app.compatibility_seen", Value::Text(key)) {
            self.report_error(format!("Saving the program version failed: {e}"));
        }
    }
}

/// The status bar's icon while a newer version is available: a click opens the download
/// manager (UI-002).
pub fn status_icon(state: &mut AppState, ui: &mut egui::Ui) {
    let Some(version) = state.updates.newer.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let text = i.tr("Version {} is available").replace("{}", &version);
    let size = ui.text_style_height(&egui::TextStyle::Button).round();
    let colour = ui.visuals().hyperlink_color;
    let label = RichText::new(&version).color(colour);
    let button = match crate::icons::image(ui.ctx(), "UpdatesOpen", size, colour) {
        Some(img) => egui::Button::image_and_text(img, label),
        None => egui::Button::new(label),
    };
    let r = ui.add(button).on_hover_text(&text);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &text));
    if r.clicked() {
        state.updates.open = true;
        state.updates.tab = Tab::Latest;
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// What the user asked for in the window, done after it is drawn.
enum Request {
    Read,
    Download(File),
    Open(PathBuf),
    AddOn(AddOn),
    Accept(AddOn),
    Decline,
    Feature(&'static str, bool),
}

/// The download manager's window, and the threads' results.
pub fn show(state: &mut AppState, ctx: &egui::Context) {
    if state.poll_updates() {
        // Nothing else wakes the window when a thread has finished.
        ctx.request_repaint_after(Duration::from_millis(200));
    }
    if !state.updates.open {
        return;
    }
    let i = state.i18n.clone();
    let mut open = true;
    let mut request = None;
    egui::Window::new(i.tr("Updates and add-ons"))
        .id(egui::Id::unique("updates"))
        .open(&mut open)
        .default_size([720.0, 440.0])
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in Tab::ALL {
                    ui.selectable_value(&mut state.updates.tab, tab, i.tr(label));
                }
            });
            ui.separator();
            ui.label(format!("{}: {APP_VERSION}", i.tr("Installed version")));
            if state.updates.tab != Tab::Compatibility {
                source(state, ui, &i, &mut request);
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| match state.updates.tab {
                    Tab::Latest | Tab::Tools | Tab::Archive => {
                        files_tab(state, ui, &i, &mut request);
                    }
                    Tab::AddOns => addons_tab(state, ui, &i, &mut request),
                    Tab::Compatibility => compatibility(ui, &i),
                });
        });
    state.updates.open = open;
    if let Some(a) = state.updates.licence.clone() {
        licence(ctx, &i, a, &mut request);
    }
    if let Some(r) = request {
        run(state, r);
    }
}

fn run(state: &mut AppState, r: Request) {
    match r {
        Request::Read => state.read_releases(false),
        Request::Download(f) => state.start_download(&f, None),
        Request::Open(p) => {
            if let Err(e) = crate::session::open_with_system(&p) {
                state.updates.error = Some(e);
            }
        }
        Request::AddOn(a) if !a.licence.trim().is_empty() => state.updates.licence = Some(a),
        Request::AddOn(a) | Request::Accept(a) => {
            state.updates.licence = None;
            state.start_download(&a.file.clone(), Some(a));
        }
        Request::Decline => state.updates.licence = None,
        Request::Feature(setting, on) => {
            if let Err(e) = state.set_setting(setting, Value::Bool(on)) {
                state.updates.error = Some(e.to_string());
            }
        }
    }
}

/// Where the list comes from, reading it, and the download running.
fn source(state: &AppState, ui: &mut egui::Ui, i: &I18n, request: &mut Option<Request>) {
    let u = &state.updates;
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Release list:"));
        ui.monospace(state.releases_address());
        let idle = u.reading.is_none();
        if ui
            .add_enabled(idle, egui::Button::new(i.tr("Check now")))
            .clicked()
        {
            *request = Some(Request::Read);
        }
        if !idle {
            ui.spinner();
        }
    });
    if let Some(d) = &u.download {
        ui.horizontal(|ui| {
            let done = d.progress.load(Ordering::Relaxed);
            let part = done as f32 / d.file.size.max(1) as f32;
            ui.add(
                egui::ProgressBar::new(part)
                    .desired_width(320.0)
                    .text(format!("{} {}", d.file.name, megabytes(done))),
            );
            if ui.button(i.tr("Cancel")).clicked() {
                d.cancel.store(true, Ordering::Relaxed);
            }
        });
    }
    crate::backstage::show_error(ui, &u.error);
}

fn files_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, request: &mut Option<Request>) {
    let u = &state.updates;
    let Some((_, list)) = &u.list else {
        ui.weak(i.tr("Check for releases to see what can be downloaded."));
        return;
    };
    let entries: Vec<(String, &str, &[File])> = match u.tab {
        Tab::Tools => list
            .tools
            .iter()
            .map(|t| {
                let title = format!("{} {}", t.name, t.version);
                (title, t.description.as_str(), t.files.as_slice())
            })
            .collect(),
        tab => {
            let releases = if tab == Tab::Archive {
                list.archive(APP_VERSION)
            } else {
                list.latest(APP_VERSION).into_iter().collect()
            };
            releases
                .into_iter()
                .map(|r| {
                    let title = format!("{} ({})", r.version, r.date);
                    (title, r.notes.as_str(), r.files.as_slice())
                })
                .collect()
        }
    };
    if entries.is_empty() {
        ui.weak(i.tr("There is nothing to download here."));
    }
    let (system, arch) = releases::this_computer();
    for (title, text, files) in entries {
        ui.strong(title);
        if !text.is_empty() {
            ui.label(text);
        }
        for f in files.iter().filter(|f| f.runs_on(system, arch)) {
            ui.horizontal_wrapped(|ui| {
                match u.ready.get(&f.name) {
                    Some(p) => {
                        // The system's own installer takes over: a setup, a disk image, a package.
                        if ui.button(i.tr("Open")).clicked() {
                            *request = Some(Request::Open(p.clone()));
                        }
                    }
                    None => {
                        let idle = u.download.is_none();
                        let b = egui::Button::new(i.tr("Download"));
                        if ui.add_enabled(idle, b).clicked() {
                            *request = Some(Request::Download(f.clone()));
                        }
                    }
                }
                ui.label(&f.name);
                ui.weak(megabytes(f.size));
            });
        }
        ui.add_space(8.0);
    }
}

fn addons_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, request: &mut Option<Request>) {
    // ECA-016: the optional features that come with the program are switched, not downloaded.
    ui.strong(i.tr("Optional features"));
    for f in &features::FEATURES {
        let mut on = state.feature_on(f.key);
        if ui.checkbox(&mut on, i.tr(f.label)).changed() {
            *request = Some(Request::Feature(f.setting, on));
        }
    }
    ui.add_space(8.0);
    ui.strong(i.tr("From the release list"));
    let list = state.updates.list.as_ref().map(|(_, l)| l);
    let addons = list.map(|l| l.addons.as_slice()).unwrap_or_default();
    if addons.is_empty() {
        ui.weak(i.tr("The release list names no add-ons."));
    }
    let registered = state.registered_addons();
    let (system, arch) = releases::this_computer();
    for a in addons.iter().filter(|a| a.file.runs_on(system, arch)) {
        let folder = state.config.root.join(ADDONS_DIR).join(&a.id);
        let installed = Some(folder.join(crate::addons::DESCRIPTOR))
            .filter(|d| registered.contains(d))
            .and_then(|d| crate::addons::Descriptor::read(&d).ok());
        ui.horizontal_wrapped(|ui| {
            let current = installed.as_ref().is_some_and(|d| d.version == a.version);
            let label = match installed {
                Some(_) if !current => "Update",
                _ => "Install add-on",
            };
            let b = egui::Button::new(i.tr(label));
            if ui
                .add_enabled(!current && state.updates.download.is_none(), b)
                .clicked()
            {
                *request = Some(Request::AddOn(a.clone()));
            }
            ui.label(format!("{} {}", a.name, a.version));
            ui.weak(&a.description);
        });
    }
}

/// The add-on's licence, to be accepted before it is downloaded (ECA-016).
fn licence(ctx: &egui::Context, i: &I18n, a: AddOn, request: &mut Option<Request>) {
    egui::Window::new(format!("{}: {}", i.tr("License"), a.name))
        .id(egui::Id::unique("addon_licence"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| ui.label(&a.licence));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Accept")).clicked() {
                    *request = Some(Request::Accept(a.clone()));
                }
                if ui.button(i.tr("Decline")).clicked() {
                    *request = Some(Request::Decline);
                }
            });
        });
}

/// The rows of the compatibility table for this release (SYS-002, SYS-011, SYS-012).
fn compatibility(ui: &mut egui::Ui, i: &I18n) {
    let t = compat::Table::shipped();
    let series = compat::series(APP_VERSION);
    if let Some(os) = compat_os(ui) {
        ui.label(format!(
            "{}: {} {}",
            i.tr("This computer"),
            os.system,
            os.build
        ));
        if let Some(remark) = crate::session::os_remark(&t, &os, i) {
            ui.label(remark);
        }
    }
    ui.strong(i.tr("Operating systems"));
    egui::Grid::new("compat_os").striped(true).show(ui, |ui| {
        for h in ["System", "Build", "Tested with this version", "State"] {
            ui.strong(i.tr(h));
        }
        ui.end_row();
        for r in &t.os {
            ui.label(&r.name);
            ui.label([r.build.as_str(), &r.update].join(" "));
            ui.label(i.tr(if r.tested.contains(&series) {
                "Yes"
            } else {
                "No"
            }));
            let state = ui.label(i.tr(r.state.label()));
            if let Some(issue) = t.issue(r) {
                state.on_hover_text(format!("{} {}", i.tr(&issue.text), i.tr(&issue.fix)));
            }
            ui.end_row();
        }
    });
    ui.add_space(8.0);
    ui.strong(i.tr("Companion tools and other systems"));
    egui::Grid::new("compat_partners")
        .striped(true)
        .show(ui, |ui| {
            for h in ["Area", "Name", "Versions", "State"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for r in t.partners(APP_VERSION) {
                ui.label(i.tr(&r.family));
                ui.label(i.tr(&r.name));
                let versions: Vec<&str> = r.versions.iter().map(|v| i.tr(v)).collect();
                ui.label(versions.join(", "));
                let state = ui.label(i.tr(r.state.label()));
                if !r.remark.is_empty() {
                    state.on_hover_text(i.tr(&r.remark));
                }
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.label(format!(
        "{} {}",
        i.tr("Parts data services answer programs of versions:"),
        t.served().join(", ")
    ));
}

/// This computer's system, asked once: on Windows and macOS a command answers.
fn compat_os(ui: &egui::Ui) -> Option<compat::Os> {
    let id = egui::Id::unique("compat_this_os");
    if let Some(os) = ui.data(|d| d.get_temp::<Option<compat::Os>>(id)) {
        return os;
    }
    let os = compat::this_os();
    ui.data_mut(|d| d.insert_temp(id, os.clone()));
    os
}

pub(crate) fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "UpdatesOpen",
            "Updates and add-ons",
            "Download new versions, tools and add-ons, and see what this version works with (UI-002)",
        ),
        |s: &mut AppState, _| {
            s.updates.open = true;
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;

    fn list(json: serde_json::Value) -> List {
        List::parse(json.to_string().as_bytes()).unwrap()
    }

    fn release(version: &str) -> List {
        list(
            serde_json::json!({"product": releases::PRODUCT, "releases": [
            {"version": version, "date": "2027-01-01", "files": []}]}),
        )
    }

    /// Polls until the threads are done.
    fn settle(s: &mut AppState) {
        let since = std::time::Instant::now();
        while s.poll_updates() {
            assert!(since.elapsed() < Duration::from_secs(20), "no answer");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Answers every request with the same, and counts them.
    struct Prepared(Result<Vec<u8>, String>, Arc<AtomicU64>);

    impl Source for Prepared {
        fn get(&self, _: &str, _: Option<&str>) -> Result<Box<dyn std::io::Read>, String> {
            self.1.fetch_add(1, Ordering::Relaxed);
            let body = self.0.clone()?;
            Ok(Box::new(std::io::Cursor::new(body)))
        }
    }

    #[test]
    fn the_check_runs_only_when_switched_on() {
        // UI-002 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let body = serde_json::to_vec(&release("99.0.0")).unwrap();
        let asked = Arc::new(AtomicU64::new(0));
        s.updates.source = Arc::new(Prepared(Ok(body), asked.clone()));
        s.check_updates_at_start();
        settle(&mut s);
        assert_eq!(asked.load(Ordering::Relaxed), 0, "off by default: no check");
        assert_eq!(s.updates.newer, None);
        s.set_setting(releases::CHECK_SETTING, Value::Bool(true))
            .unwrap();
        s.check_updates_at_start();
        settle(&mut s);
        assert_eq!(asked.load(Ordering::Relaxed), 1);
        assert_eq!(s.updates.newer.as_deref(), Some("99.0.0"));
        assert!(s.errors.iter().any(|e| e.contains("99.0.0")));
        s.errors.clear();
        assert!(!s.updates.open, "the icon opens the manager");
    }

    #[test]
    fn without_a_network_the_start_stays_quiet_and_the_button_says_why() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.updates.source = Arc::new(Prepared(Err("no network".into()), Arc::default()));
        s.set_setting(releases::CHECK_SETTING, Value::Bool(true))
            .unwrap();
        s.check_updates_at_start();
        settle(&mut s);
        assert!(s.errors.is_empty(), "{:?}", s.errors);
        assert_eq!(s.updates.error, None);
        s.read_releases(false);
        settle(&mut s);
        assert_eq!(s.updates.error.as_deref(), Some("no network"));
    }

    #[test]
    fn this_version_and_older_ones_are_no_news() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        for v in [APP_VERSION, "0.0.1"] {
            s.take_releases(release(v), true);
            assert_eq!(s.updates.newer, None, "{v}");
        }
        assert!(s.errors.is_empty(), "{:?}", s.errors);
    }

    fn addon(version: &str) -> AddOn {
        AddOn {
            id: "greeter".into(),
            name: "Greeter".into(),
            version: version.into(),
            ..AddOn::default()
        }
    }

    fn archive(dir: &Path, version: &str, script: &str) -> PathBuf {
        let descriptor =
            format!("name = \"Greeter\"\nversion = \"{version}\"\nscripts = [\"greet.rhai\"]\n");
        let zip = seized_io::list_file::zip(&[
            ("addon.toml", descriptor.into_bytes()),
            ("greet.rhai", script.as_bytes().to_vec()),
        ]);
        let file = dir.join("greeter.zip");
        std::fs::write(&file, zip).unwrap();
        file
    }

    #[test]
    fn an_addon_is_installed_replaced_and_removed_again_when_it_is_broken() {
        // ECA-016.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let good = "/// @action Greet\nfn greet() { }\n";
        s.install_addon(&addon("1"), &archive(tmp.path(), "1", good))
            .unwrap();
        let descriptor = s.config.root.join("addons/greeter/addon.toml");
        assert_eq!(s.registered_addons(), std::slice::from_ref(&descriptor));
        s.install_addon(&addon("2"), &archive(tmp.path(), "2", good))
            .unwrap();
        assert_eq!(
            s.registered_addons(),
            std::slice::from_ref(&descriptor),
            "once"
        );
        let d = crate::addons::Descriptor::read(&descriptor).unwrap();
        assert_eq!(d.version, "2");
        s.install_addon(&addon("3"), &archive(tmp.path(), "3", "fn ("))
            .unwrap_err();
        assert!(s.registered_addons().is_empty());
        assert!(!descriptor.exists());
        // An archive that is no add-on touches nothing.
        let zip = tmp.path().join("x.zip");
        std::fs::write(&zip, seized_io::list_file::zip(&[("a", vec![1])])).unwrap();
        let e = s.install_addon(&addon("4"), &zip).unwrap_err();
        assert!(e.contains("addon.toml"), "{e}");
    }

    #[test]
    fn an_addon_with_a_licence_waits_for_the_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.take_releases(release("0.0.1"), false);
        let mut a = addon("1");
        a.licence = "Terms".into();
        run(&mut s, Request::AddOn(a.clone()));
        assert_eq!(s.updates.licence.as_ref(), Some(&a));
        assert!(s.updates.download.is_none());
        run(&mut s, Request::Decline);
        assert!(s.updates.licence.is_none() && s.updates.download.is_none());
    }

    #[test]
    fn installing_the_job_server_feature_offers_its_perspective() {
        // ECA-016 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        assert!(!s.offers("JobServerOpen"));
        let f = features::feature(features::JOB_SERVER).unwrap();
        run(&mut s, Request::Feature(f.setting, true));
        assert!(s.offers("JobServerOpen"));
    }

    #[test]
    fn the_window_draws_every_tab_and_the_icon_opens_it() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (system, arch) = releases::this_computer();
        s.take_releases(
            list(
                serde_json::json!({"product": releases::PRODUCT, "releases": [
                {"version": "99.0.0", "date": "2027-01-01", "notes": "Better", "files": [
                    {"system": system, "arch": arch, "name": "mine.pkg", "url": "mine.pkg",
                     "size": 3_145_728, "sha256": "0".repeat(64)},
                    {"system": "other", "arch": arch, "name": "theirs.pkg", "url": "x",
                     "size": 1, "sha256": "0".repeat(64)}]}]}),
            ),
            false,
        );
        let mut h = Harness::builder()
            .with_size([1000.0, 700.0])
            .build_ui_state(
                |ui, s: &mut crate::actions::tests::Checked| {
                    status_icon(s, ui);
                    let ctx = ui.ctx().clone();
                    show(s, &ctx);
                },
                s,
            );
        h.get_by_label("Version 99.0.0 is available").click();
        h.run();
        h.get_by_label("mine.pkg");
        h.get_by_label("3.0 MB");
        assert!(h.query_by_label("theirs.pkg").is_none());
        for (tab, shown) in [
            ("Earlier versions", "There is nothing to download here."),
            ("Add-ons", "Optional features"),
            ("Compatibility", "Companion tools and other systems"),
        ] {
            h.get_by_label(tab).click();
            h.run();
            h.get_by_label(shown);
        }
    }

    #[test]
    fn a_remark_on_this_system_is_shown_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.check_compatibility();
        let first = s.errors.len();
        s.check_compatibility();
        assert_eq!(s.errors.len(), first);
        s.errors.clear();
        let mut c = ActionContext::new();
        s.run_action(None, "UpdatesOpen", &mut c).unwrap();
        assert!(s.updates.open);
    }
}
