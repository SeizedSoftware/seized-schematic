//! Startup and shutdown: session restore, settings migration, environment self-check
//! (T0.13; spec UI-001, UI-003, SYS-004, SYS-017).

use std::path::{Path, PathBuf};

use crate::i18n::I18n;
use seized_core::APP_VERSION;
use seized_core::compat;
use seized_core::object::ObjectId;
use seized_core::settings::Layer;
use seized_core::value::Value;
use seized_store::project_file::OpenMode;

use crate::state::AppState;

/// Minimum time between two session writes, in seconds. The current page changes on every
/// navigator click or key press, and each write rewrites the user settings file.
pub const SAVE_INTERVAL: f64 = 1.0;

/// The session settings as they should be stored now.
fn wanted(state: &AppState) -> [(&'static str, String); 2] {
    let project = state
        .project
        .as_ref()
        .map(|p| format!("{}|{}", p.mode.key(), p.path.display()))
        .unwrap_or_default();
    let page = state
        .selected_page
        .map(|id| id.0.to_string())
        .unwrap_or_default();
    [
        ("user.session.last_project", project),
        ("user.session.last_page", page),
    ]
}

/// Records the open project and page so the next start can restore them (UI-001). Called
/// every frame with the current time in seconds; writes at most once per [`SAVE_INTERVAL`].
/// Returns how many seconds remain until a pending change may be written, so the caller can
/// schedule a frame for it (otherwise it waits for the next input). [`flush`] on exit.
pub fn remember(state: &mut AppState, now: f64) -> Option<f64> {
    let wanted = wanted(state);
    if wanted
        .iter()
        .all(|(path, v)| state.settings.text(path) == *v)
    {
        return None;
    }
    if let Some(at) = state.session_saved_at {
        let wait = at + SAVE_INTERVAL - now;
        if wait > 0.0 {
            return Some(wait);
        }
    }
    write(state, wanted);
    state.session_saved_at = Some(now);
    None
}

/// Writes pending session changes now (on exit).
pub fn flush(state: &mut AppState) {
    let wanted = wanted(state);
    write(state, wanted);
}

fn write(state: &mut AppState, wanted: [(&'static str, String); 2]) {
    for (path, value) in wanted {
        if state.settings.text(path) != value
            && let Err(e) = state.set_setting(path, Value::Text(value))
        {
            state.report_error(format!("Saving the session failed: {e}"));
        }
    }
}

/// The project and page the last session left open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Last {
    pub project: PathBuf,
    mode: OpenMode,
    page: Option<ObjectId>,
}

/// What the last session left open, if anything. Read before the first frame: [`remember`]
/// then records what is open now.
pub fn last(state: &AppState) -> Option<Last> {
    let project = state.settings.text("user.session.last_project");
    let (mode, path) = project.split_once('|')?;
    Some(Last {
        project: PathBuf::from(path),
        mode: OpenMode::from_key(mode).unwrap_or(OpenMode::Default),
        page: ObjectId::parse(&state.settings.text("user.session.last_page")),
    })
}

/// Reopens the previous project and page if the user settings ask for it (UI-001).
pub fn restore(state: &mut AppState) {
    if state.settings.bool("user.session.restore")
        && let Some(last) = last(state)
    {
        reopen(state, last);
    }
}

/// Opens what [`last`] read.
pub fn reopen(state: &mut AppState, last: Last) {
    let path = last.project;
    if !path.exists() {
        state.status = format!("Last project no longer exists: {}", path.display());
        return;
    }
    if let Err(e) = state.open_project(&path, last.mode) {
        // A user-level condition (moved, locked by someone else), not an internal fault.
        state.status = format!("Could not reopen {}: {e}", path.display());
        return;
    }
    // PRJ-076: nobody chose to open this project now, so the dialog says why it appears.
    if let Some(crate::state::Dialog::WorkingSections(d)) = state.dialog.as_mut() {
        d.reopened = true;
    }
    if state.settings.bool("user.session.open_last_page")
        && let Some(page) = last.page
        && state.session().is_some_and(|s| s.doc.get(page).is_some())
    {
        state.open_page(page);
    }
}

/// Settings layers the user may keep when a new version starts for the first time (UI-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    pub from: String,
    pub keep_user: bool,
    pub keep_station: bool,
    pub keep_company: bool,
}

/// Returns a pending migration if the stored settings come from another version. On the very
/// first start the current version is simply recorded.
pub fn check_version(state: &mut AppState) -> Option<Migration> {
    let seen = state.settings.text("user.app.version_seen");
    if seen == APP_VERSION {
        return None;
    }
    if seen.is_empty() {
        mark_version(state);
        return None;
    }
    Some(Migration {
        from: seen,
        keep_user: true,
        keep_station: true,
        keep_company: true,
    })
}

/// Applies the user's migration choices: layers not kept are reset to defaults.
pub fn apply_migration(state: &mut AppState, m: &Migration) {
    for (keep, layer) in [
        (m.keep_user, Layer::User),
        (m.keep_station, Layer::Station),
        (m.keep_company, Layer::Company),
    ] {
        if !keep {
            let prefix = layer.key().to_string();
            if let Err(e) = state.reset_settings(&prefix) {
                state.report_error(format!("Resetting {prefix} settings failed: {e}"));
            }
        }
    }
    mark_version(state);
}

fn mark_version(state: &mut AppState) {
    if let Err(e) = state.set_setting("user.app.version_seen", Value::Text(APP_VERSION.into())) {
        state.report_error(format!("Saving the program version failed: {e}"));
    }
}

/// One result of the environment self-check (SYS-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub title: String,
    pub found: String,
    pub required: String,
    pub remedy: String,
    pub fatal: bool,
}

/// Checks that files can be created in `dir`, or, if it does not exist yet, in its nearest
/// existing parent. Never creates folders: a check must not change the user's file system.
fn writable(dir: &Path) -> Result<(), String> {
    let mut existing = None;
    for p in dir.ancestors() {
        if p.is_dir() {
            existing = Some(p);
            break;
        }
        if p.exists() {
            return Err(format!("{} exists but is not a folder", p.display()));
        }
    }
    let existing =
        existing.ok_or_else(|| format!("no existing parent folder of {}", dir.display()))?;
    let probe = existing.join(format!(
        ".seized-schematic-write-test-{}",
        std::process::id()
    ));
    std::fs::write(&probe, b"ok").map_err(|e| e.to_string())?;
    std::fs::remove_file(&probe).map_err(|e| e.to_string())
}

/// The configuration folder and projects folder a start with command line `cmd` uses, for the
/// checks run before anything else (SYS-004): the startup options' folders, the stored
/// settings and the startup's overrides, as the program reads them (ECA-018).
pub fn checked_folders(
    cmd: &crate::cmdline::CommandLine,
) -> (seized_store::settings_store::ConfigDirs, PathBuf) {
    use seized_store::settings_store as ss;
    let config = crate::state::config_dirs(&cmd.startup);
    let env = crate::cmdline::environment(cmd);
    let mut settings =
        seized_core::settings::Settings::new(seized_core::settings::SettingsRegistry::standard());
    ss::load_file_layers(&mut settings, &config, env.as_ref());
    for (path, value) in &cmd.startup.settings {
        let _ = settings.set_override(path, value.clone());
    }
    let vars = ss::program_path_vars(&config, &settings, env.as_ref());
    let projects = settings
        .expanded("user.projects_dir", 0, &vars)
        .map(PathBuf::from)
        .unwrap_or_else(|_| crate::state::default_projects_dir());
    (config, projects)
}

/// Runs the startup checks. Returns only the failed ones.
pub fn self_check(config_dir: &Path, projects_dir: &Path) -> Vec<Check> {
    let mut failed = Vec::new();
    for (title, dir, fatal) in [
        (
            "Settings folder is writable",
            config_dir.to_path_buf(),
            true,
        ),
        ("Temporary folder is writable", std::env::temp_dir(), true),
        (
            "Projects folder is writable",
            projects_dir.to_path_buf(),
            false,
        ),
    ] {
        if let Err(e) = writable(&dir) {
            failed.push(Check {
                title: title.into(),
                found: format!("{}: {e}", dir.display()),
                required: "a folder this user can create files in".into(),
                remedy: if fatal {
                    format!(
                        "Grant write access to {} or set {} to another folder.",
                        dir.display(),
                        seized_store::settings_store::CONFIG_DIR_ENV
                    )
                } else {
                    "Choose another projects folder in Settings > User > Paths.".into()
                },
                fatal,
            });
        }
    }
    failed
}

/// What the compatibility table says about operating system `os` (SYS-002): the known issue of
/// its build with the fix, or that the build is not approved; none when it is fine or unknown.
pub fn os_remark(t: &compat::Table, os: &compat::Os, i: &I18n) -> Option<String> {
    let name = |r: &compat::OsRow| format!("{} ({})", r.name, os.build);
    match t.os_row(os) {
        Some(r) => match (t.issue(r), r.state) {
            (Some(issue), _) => Some(format!(
                "{}: {} {}",
                name(r),
                i.tr(&issue.text),
                i.tr(&issue.fix)
            )),
            (None, compat::OsState::Approved) => None,
            (None, s) => Some(format!("{}: {}", name(r), i.tr(s.label()))),
        },
        None => t.is_newer(os).then(|| {
            format!(
                "{} {}: {}",
                os.system,
                os.build,
                i.tr(compat::OsState::NotApproved.label())
            )
        }),
    }
}

/// The self-check's line on the operating system (SYS-002, SYS-004).
pub fn os_check(t: &compat::Table, os: &compat::Os) -> Option<Check> {
    Some(Check {
        title: "Operating system build".into(),
        // The report is English throughout.
        found: os_remark(t, os, &I18n::new("en"))?,
        required: "a build this version was tested on, without known issues".into(),
        remedy: "See the compatibility table (Help > Updates and add-ons).".into(),
        fatal: false,
    })
}

/// Text report for `seized-schematic --self-check`.
pub fn report(checks: &[Check]) -> String {
    if checks.is_empty() {
        return "Seized Schematic environment check: all checks passed.\n".into();
    }
    let mut out = String::from("Seized Schematic environment check found problems:\n");
    for c in checks {
        out.push_str(&format!(
            "\n[{}] {}\n  found:    {}\n  required: {}\n  fix:      {}\n",
            if c.fatal { "FATAL" } else { "WARNING" },
            c.title,
            c.found,
            c.required,
            c.remedy
        ));
    }
    out
}

/// Opens `path` in the application the system associates with it (RPT-014: the converted
/// log), without the main window.
pub fn open_with_system(path: &Path) -> Result<(), String> {
    let opener = if cfg!(target_os = "windows") {
        "rundll32"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut cmd = std::process::Command::new(opener);
    if cfg!(target_os = "windows") {
        // Not through `cmd /C start`: it would run what follows an `&` in a web address or a
        // file name.
        cmd.arg("url.dll,FileProtocolHandler");
    }
    cmd.arg(path)
        .spawn()
        .map(|_| ())
        // What is missing is the opener, not the file.
        .map_err(|e| format!("{opener} {}: {e}", path.display()))
}

/// Opens web page `url` in `browser`, the default browser without one.
pub fn open_page(browser: &str, url: &str) -> Result<(), String> {
    if browser.is_empty() {
        return open_with_system(Path::new(url));
    }
    let mut cmd = std::process::Command::new(browser);
    // An application of macOS is a folder, which `open` starts.
    if cfg!(target_os = "macos") && Path::new(browser).is_dir() {
        cmd = std::process::Command::new("open");
        cmd.args(["-a", browser]);
    }
    cmd.arg(url)
        .spawn()
        .map(drop)
        .map_err(|e| format!("{browser}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::PageType;
    use seized_store::project_file::FixedEnv;

    fn state(dir: &Path) -> AppState {
        AppState::with_env(
            Box::new(FixedEnv {
                user: "t".into(),
                host: "h".into(),
            }),
            dir.to_path_buf(),
        )
    }

    #[test]
    fn restores_last_project_and_page() {
        // UI-001 acceptance (without the window layout part, covered by the workspace test).
        let tmp = tempfile::tempdir().unwrap();
        let mut a = state(tmp.path());
        a.create_project(tmp.path(), "P").unwrap();
        a.create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let p2 = a.create_page("2", PageType::Overview, "", "", "").unwrap();
        a.selected_page = Some(p2);
        flush(&mut a);
        drop(a); // releases the project lock, like exiting

        let mut b = state(tmp.path());
        restore(&mut b);
        assert!(b.has_project());
        assert_eq!(b.selected_page, Some(p2));
        assert!(b.errors.is_empty(), "{:?}", b.errors);

        // With restore off, the program starts without a project.
        b.set_setting("user.session.restore", Value::Bool(false))
            .unwrap();
        flush(&mut b);
        drop(b);
        let mut c = state(tmp.path());
        restore(&mut c);
        assert!(!c.has_project());
    }

    #[test]
    fn page_changes_are_saved_at_most_once_per_interval() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let p1 = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let p2 = s
            .create_page("2", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let stored = |s: &AppState| s.settings.text("user.session.last_page");
        s.selected_page = Some(p1);
        assert_eq!(
            remember(&mut s, 10.0),
            None,
            "first change: written at once"
        );
        assert_eq!(stored(&s), p1.0.to_string());
        assert_eq!(remember(&mut s, 10.2), None, "nothing changed");

        s.selected_page = Some(p2);
        let wait = remember(&mut s, 10.25).expect("deferred");
        assert!((wait - 0.75).abs() < 1e-9, "{wait}");
        assert_eq!(
            stored(&s),
            p1.0.to_string(),
            "not written within the interval"
        );
        assert_eq!(remember(&mut s, 11.0), None);
        assert_eq!(
            stored(&s),
            p2.0.to_string(),
            "written once the interval passed"
        );

        s.selected_page = Some(p1);
        assert!(remember(&mut s, 11.1).is_some());
        flush(&mut s);
        assert_eq!(stored(&s), p1.0.to_string(), "exit writes a pending change");
        assert!(s.errors.is_empty(), "{:?}", s.errors);
    }

    #[test]
    fn migration_keeps_or_resets_layers() {
        // UI-003 acceptance: "user only" keeps user settings and resets the company layer.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        assert_eq!(
            check_version(&mut s),
            None,
            "first start just records the version"
        );
        s.set_setting("user.gui.language", Value::Text("de".into()))
            .unwrap();
        s.set_setting("company.name", Value::Text("Acme".into()))
            .unwrap();
        s.set_setting("user.app.version_seen", Value::Text("0.0.1".into()))
            .unwrap();
        let mut m = check_version(&mut s).expect("older version detected");
        assert_eq!(m.from, "0.0.1");
        m.keep_company = false;
        m.keep_station = false;
        apply_migration(&mut s, &m);
        assert_eq!(s.settings.text("user.gui.language"), "de");
        assert_eq!(s.settings.text("company.name"), "Basic");
        assert_eq!(check_version(&mut s), None);
        assert!(s.errors.is_empty(), "{:?}", s.errors);
    }

    #[test]
    fn the_self_check_shows_the_remark_of_a_matching_build() {
        // SYS-002 acceptance, on the shipped table: the first row with an issue.
        let t = compat::Table::shipped();
        let row = t.os.iter().find(|r| t.issue(r).is_some()).unwrap();
        let mut os = compat::Os {
            system: row.system.clone(),
            build: format!("{}.1", row.build),
        };
        let report = report(&[os_check(&t, &os).unwrap()]);
        assert!(report.contains(&t.issue(row).unwrap().fix), "{report}");
        os.build = "999".into();
        assert!(
            os_remark(&t, &os, &I18n::new("de"))
                .unwrap()
                .contains("Derzeit nicht freigegeben")
        );
        os.system = "unknown".into();
        assert_eq!(os_check(&t, &os), None);
    }

    #[test]
    fn self_check_reports_unwritable_folders() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(self_check(tmp.path(), tmp.path()).is_empty());
        let file = tmp.path().join("not-a-dir");
        std::fs::write(&file, "x").unwrap();
        let failed = self_check(&file.join("cfg"), tmp.path());
        assert_eq!(failed.len(), 1);
        assert!(failed[0].fatal);
        assert!(report(&failed).contains("FATAL"));
    }
}
