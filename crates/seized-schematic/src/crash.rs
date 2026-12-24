//! Crash reports (T14.33, ADR-0310): a panic writes a report into the configuration folder
//! before the program ends, and the next start of the desktop shows it.
//!
//! Every run holds the lock of a marker file, `crashes/<run>.run`, and removes it when it
//! ends in order. A marker nobody holds is a run that did not: it crashed, was killed or lost
//! power. The operating system releases the lock however the process ends, so a marker cannot
//! be stale the way a stored process number can. The panic hook writes `crashes/<run>.txt`
//! at once instead of after unwinding: a panic that crosses a window system callback aborts
//! the process. A panic the program catches (a STEP file that cannot be converted, a check
//! rule that fails) writes one too, which the ordered end of the run removes with the marker.

use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};

use seized_core::support::now;
use seized_store::file_lock::FileLock;

/// The folder below the configuration folder.
const FOLDER: &str = "crashes";
/// How many reports of earlier runs are kept.
const KEEP: usize = 20;
/// How many of the last actions a report names.
const TRAIL: usize = 25;

/// This run: its marker (locked for as long as the file is open) and where its report goes.
struct Run {
    marker: PathBuf,
    report: PathBuf,
    lock: FileLock,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static ACTIONS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static HOOK: Once = Once::new();

/// A panic may have happened while a lock was held; what it guards stays usable.
fn locked<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How earlier runs ended that did not end in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unfinished {
    /// The reports of those that crashed, the newest last.
    pub reports: Vec<PathBuf>,
    /// The number of runs that ended without writing one: killed, a power failure, or a
    /// fault below the program (a graphics driver, a full stack).
    pub without_report: usize,
}

pub fn folder(config: &Path) -> PathBuf {
    config.join(FOLDER)
}

/// The report files in `config`'s folder, the oldest first.
pub fn reports(config: &Path) -> Vec<PathBuf> {
    files(&folder(config), "txt")
}

/// The files in `dir` with `extension`, by name: a run's name starts with its time.
fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == extension))
        .collect();
    found.sort();
    found
}

/// Takes note of the runs that did not end in order: each is told of once. Only the desktop
/// asks, because a run without a window has nobody to show it to.
pub fn take_unfinished(config: &Path) -> Unfinished {
    let mut found = Unfinished::default();
    for marker in files(&folder(config), "run") {
        let free = File::open(&marker).is_ok_and(|f| FileLock::exclusive(f).is_ok());
        if !free || std::fs::remove_file(&marker).is_err() {
            continue;
        }
        let report = marker.with_extension("txt");
        if report.is_file() {
            found.reports.push(report);
        } else {
            found.without_report += 1;
        }
    }
    let all = reports(config);
    for old in all.iter().take(all.len().saturating_sub(KEEP)) {
        let _ = std::fs::remove_file(old);
    }
    found
}

/// Starts this run's record in `config`'s folder: from here on a panic leaves a report.
pub fn begin(config: &Path) -> std::io::Result<()> {
    let dir = folder(config);
    std::fs::create_dir_all(&dir)?;
    let name = format!(
        "{}_{}",
        now().format("%Y-%m-%d_%H-%M-%S"),
        std::process::id()
    );
    let marker = dir.join(format!("{name}.run"));
    let lock = FileLock::exclusive(File::create(&marker)?)?;
    *locked(&RUN) = Some(Run {
        marker,
        report: dir.join(format!("{name}.txt")),
        lock,
    });
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            write_report(info);
            previous(info);
        }));
    });
    Ok(())
}

/// Ends this run in order: nothing of it is left to report.
pub fn end() {
    if let Some(run) = locked(&RUN).take() {
        // Closed first: Windows does not remove an open file.
        drop(run.lock);
        let _ = std::fs::remove_file(&run.marker);
        let _ = std::fs::remove_file(&run.report);
    }
}

/// This run's report, when a panic wrote one.
pub fn report() -> Option<PathBuf> {
    let report = locked(&RUN).as_ref()?.report.clone();
    report.is_file().then_some(report)
}

/// Notes that action `id` runs, for the report's list of the last ones. Its parameters are
/// left out: they hold project data, and a report is made to be passed on.
pub fn note_action(id: &str) {
    let mut actions = locked(&ACTIONS);
    if actions.len() == TRAIL {
        actions.pop_front();
    }
    actions.push_back(id.to_string());
}

fn write_report(info: &std::panic::PanicHookInfo) {
    // Never waits: the thread that panics may be the one holding a lock.
    let Some(path) = RUN
        .try_lock()
        .ok()
        .and_then(|r| r.as_ref().map(|r| r.report.clone()))
    else {
        return;
    };
    let actions: Vec<String> = ACTIONS
        .try_lock()
        .map(|a| a.iter().cloned().collect())
        .unwrap_or_default();
    let text = report_text(
        &info.to_string(),
        std::thread::current().name().unwrap_or("unnamed"),
        &actions,
        &Backtrace::force_capture(),
    );
    // Appended: a panic caught earlier in the run may be what led to this one.
    let _ = File::options()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()));
}

fn report_text(panic: &str, thread: &str, actions: &[String], trace: &Backtrace) -> String {
    let mut t = String::new();
    let _ = writeln!(
        t,
        "{} {} crash report",
        seized_core::APP_NAME,
        seized_core::APP_VERSION
    );
    let _ = writeln!(t, "Time: {}", now().format("%Y-%m-%d %H:%M:%S"));
    let _ = writeln!(
        t,
        "System: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(t, "Remote session: {}", crate::remote_session::active());
    let _ = writeln!(t, "Thread: {thread}\n\n{panic}\n");
    let _ = writeln!(t, "Last actions, the newest last: {}\n", actions.join(", "));
    let _ = writeln!(t, "{trace}\n");
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_store::project_file::OpenMode;

    /// Set in the process a test starts to crash: the folder it works in.
    const CRASH_IN: &str = "SEIZED_TEST_CRASH_IN";
    /// Set to have it edit without end until it is killed.
    const ENDLESS: &str = "SEIZED_TEST_ENDLESS";

    /// Not a test of its own: the process that crashes in the middle of an edit.
    #[test]
    fn crashing_process() {
        let Some(dir) = std::env::var_os(CRASH_IN).map(PathBuf::from) else {
            return;
        };
        begin(&dir).unwrap();
        // A panic that is caught leaves the run going.
        let _ = std::panic::catch_unwind(|| panic!("caught"));
        let mut s = test_state(&dir);
        s.create_project(&dir, "Plant").unwrap();
        for name in ["1", "2", "3"] {
            s.create_page(name, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
        }
        while std::env::var_os(ENDLESS).is_some() {
            let name = (s.page_index().unwrap().order().len() + 1).to_string();
            s.create_page(&name, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
            if name == "10" {
                std::fs::write(dir.join("editing"), "").unwrap();
            }
        }
        note_action("page.new");
        let root = s.project.as_ref().unwrap().root;
        let changes = (0..500).map(|k| {
            // The edit is being put together when the program fails.
            assert!(k < 400, "forced crash");
            let mut o = seized_core::object::Object::new(seized_core::props::class::PAGE);
            o.parent = Some(root);
            seized_core::command::Change::Insert(o)
        });
        let _ = s
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("edit", changes.collect());
        // Reached only if nothing crashed.
        std::process::exit(0);
    }

    fn crashing(dir: &Path) -> std::process::Command {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "crash::tests::crashing_process"])
            .env(CRASH_IN, dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        c
    }

    /// The project the process worked on opens, for this user alone, and its database is
    /// whole; the number of its pages.
    fn pages_after_crash(dir: &Path) -> usize {
        let mut s = test_state(dir);
        let file = dir.join("Plant.ssch");
        s.open_project(&file, OpenMode::Exclusive).unwrap();
        let pages = s.page_index().unwrap().order().len();
        drop(s);
        let db = seized_store::project_file::data_dir_of(&file)
            .join(seized_store::project_file::DB_FILE);
        let ok: String = rusqlite::Connection::open(db)
            .unwrap()
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ok, "ok");
        pages
    }

    #[test]
    fn a_crash_leaves_a_report_and_an_undamaged_project() {
        let tmp = tempfile::tempdir().unwrap();
        let status = crashing(tmp.path()).status().unwrap();
        assert!(!status.success(), "the process crashed");
        let found = take_unfinished(tmp.path());
        assert_eq!((found.reports.len(), found.without_report), (1, 0));
        let text = std::fs::read_to_string(&found.reports[0]).unwrap();
        for want in [
            "forced crash",
            "crash.rs:",
            "Last actions, the newest last: ",
            "page.new",
            seized_core::APP_VERSION,
            "caught",
        ] {
            assert!(text.contains(want), "{want} in {text}");
        }
        assert_eq!(
            take_unfinished(tmp.path()),
            Unfinished::default(),
            "told of once"
        );
        assert_eq!(reports(tmp.path()).len(), 1, "the report stays");

        // Every edit made before the crash is there, and none of the one that was not finished.
        assert_eq!(pages_after_crash(tmp.path()), 3);
    }

    #[test]
    fn a_run_killed_while_editing_leaves_an_undamaged_project() {
        let tmp = tempfile::tempdir().unwrap();
        let mut child = crashing(tmp.path()).env(ENDLESS, "1").spawn().unwrap();
        while !tmp.path().join("editing").exists() {
            assert!(child.try_wait().unwrap().is_none(), "still editing");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(pages_after_crash(tmp.path()) >= 10);
        let found = take_unfinished(tmp.path());
        assert!(found.reports.len() + found.without_report == 1, "{found:?}");
    }

    #[test]
    fn a_killed_run_is_told_apart_from_a_running_one() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = folder(tmp.path());
        std::fs::create_dir_all(&dir).unwrap();
        // A marker nobody holds, and one of a run that still goes.
        std::fs::write(dir.join("2026-01-01_08-00-00_7.run"), "").unwrap();
        let running = File::create(dir.join("2026-01-02_08-00-00_8.run")).unwrap();
        let _running = FileLock::exclusive(running).unwrap();
        let found = take_unfinished(tmp.path());
        assert_eq!((found.reports.len(), found.without_report), (0, 1));
        assert_eq!(
            files(&dir, "run").len(),
            1,
            "the running one's marker stays"
        );
    }

    #[test]
    fn old_reports_go() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = folder(tmp.path());
        std::fs::create_dir_all(&dir).unwrap();
        for k in 0..KEEP + 3 {
            std::fs::write(dir.join(format!("2026-01-01_08-00-{k:02}_1.txt")), "x").unwrap();
        }
        take_unfinished(tmp.path());
        let left = reports(tmp.path());
        assert_eq!(left.len(), KEEP);
        assert!(left[0].ends_with("2026-01-01_08-00-03_1.txt"), "{left:?}");
    }
}
