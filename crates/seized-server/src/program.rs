//! The command line program, which does for the server what needs the drawing code and the
//! project generator (ADR-0304). It reads what strangers uploaded, so it runs as a process of
//! its own: with a folder that goes away afterwards, without the server's environment, one at
//! a time and not for ever.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use seized_core::cloud::Progress;

use crate::{ApiError, internal};

/// Runs the program with arguments in a working folder; its error is what it said last.
pub type Run = Arc<dyn Fn(&[OsString], &Path) -> Result<(), String> + Send + Sync>;

/// The name of the program beside the server.
const NAME: &str = if cfg!(windows) {
    "seized-schematic-cli.exe"
} else {
    "seized-schematic-cli"
};

/// How long one run may take: a plant of thousands of pages is drawn in a few minutes.
const LONGEST: Duration = Duration::from_secs(30 * 60);

/// What the program gets of the server's environment: what a program needs to start at all.
/// A project can name environment variables in its paths and texts, and those of a server hold
/// secrets.
const ENVIRONMENT: [&str; 6] = [
    "PATH",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "LANG",
    "LC_ALL",
];

/// Runs waiting or running at once; more are refused.
const MOST: usize = 20;

/// The program installed beside the server, as the packages install it.
pub fn beside() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(NAME);
    path.is_file().then_some(path)
}

/// Runs `program` as a process.
pub fn process(program: PathBuf) -> Run {
    Arc::new(move |args, work| run(&program, args, work, LONGEST))
}

fn run(program: &Path, args: &[OsString], work: &Path, longest: Duration) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", program.display());
    let home = work.join("home");
    std::fs::create_dir_all(&home).map_err(failed)?;
    // Into a file: a pipe nobody reads would stop a program that says a lot.
    let said = work.join("messages");
    let messages = std::fs::File::create(&said).map_err(failed)?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(work)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(messages);
    for name in ENVIRONMENT {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    for name in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "TMP",
        "TEMP",
        "TMPDIR",
    ] {
        command.env(name, &home);
    }
    let mut child = command.spawn().map_err(failed)?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if start.elapsed() > longest {
            let _ = child.kill();
            let _ = child.wait();
            return Err("It took too long".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if status.success() {
        return Ok(());
    }
    let said = std::fs::read(&said).unwrap_or_default();
    let last = String::from_utf8_lossy(&said)
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or("it ended without a message")
        .trim_start_matches("seized-schematic-cli: ")
        .to_string();
    // Where the server keeps its files is not for whoever uploaded the project. The program may
    // name the folder as the system does, past the links on the way to it.
    let real = work.canonicalize().map_err(failed)?;
    Err(last
        .replace(&*real.to_string_lossy(), "…")
        .replace(&*work.to_string_lossy(), "…"))
}

/// The program and what it is doing.
pub(crate) struct Program {
    run: Option<Run>,
    /// One run at a time: each may take as much memory as the project is large.
    turn: tokio::sync::Semaphore,
    /// What runs, waits or failed, by what it is for.
    work: Mutex<BTreeMap<String, Progress>>,
}

/// Work that was begun: it ends as failed when it is dropped without [`Begun::done`].
pub(crate) struct Begun {
    state: crate::AppState,
    key: String,
    over: bool,
}

impl Begun {
    pub(crate) fn done(mut self) {
        self.over = true;
        self.state.program.lock().remove(&self.key);
    }

    pub(crate) fn failed(mut self, why: String) {
        self.over = true;
        self.state
            .program
            .lock()
            .insert(self.key.clone(), Progress::Failed(why));
    }
}

impl Drop for Begun {
    fn drop(&mut self) {
        if !self.over {
            let stopped = Progress::Failed("The server stopped the work".into());
            self.state.program.lock().insert(self.key.clone(), stopped);
        }
    }
}

impl Program {
    pub(crate) fn new(run: Option<Run>) -> Program {
        Program {
            run,
            turn: tokio::sync::Semaphore::new(1),
            work: Mutex::default(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Progress>> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether there is one: an operator can run the server alone.
    pub(crate) fn there(&self) -> bool {
        self.run.is_some()
    }

    /// How far the work for `key` is.
    pub(crate) fn progress(&self, key: &str) -> Progress {
        self.lock().get(key).cloned().unwrap_or_default()
    }

    /// Runs the program with `args` in `work` when it is its turn.
    pub(crate) async fn run(
        &self,
        args: Vec<OsString>,
        work: PathBuf,
    ) -> Result<Result<(), String>, ApiError> {
        let run = self.run.clone().ok_or_else(missing)?;
        let _turn = self.turn.acquire().await.map_err(internal)?;
        tokio::task::spawn_blocking(move || run(&args, &work))
            .await
            .map_err(internal)
    }
}

fn missing() -> ApiError {
    ApiError(
        StatusCode::NOT_IMPLEMENTED,
        "This server runs without the program that draws projects".into(),
    )
}

/// Begins the work for `key`; refused while it runs already, when too much waits, and on a
/// server without the program.
pub(crate) fn begin(s: &crate::AppState, key: String) -> Result<Begun, ApiError> {
    if !s.program.there() {
        return Err(missing());
    }
    let mut work = s.program.lock();
    if work.get(&key) == Some(&Progress::Running) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "This is being done already".into(),
        ));
    }
    if work.values().filter(|p| **p == Progress::Running).count() >= MOST {
        return Err(crate::accounts::busy());
    }
    // Failures nobody asked about any more do not pile up.
    if work.len() >= 1000 {
        work.retain(|_, p| *p == Progress::Running);
    }
    work.insert(key.clone(), Progress::Running);
    drop(work);
    Ok(Begun {
        state: s.clone(),
        key,
        over: false,
    })
}

/// A working folder below the data directory's uploads, removed when dropped.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new(dir: &Path) -> Result<Folder, ApiError> {
        let path = dir
            .join("blobs")
            .join("incoming")
            .join(format!("work-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&path).map_err(internal)?;
        // The program runs in it, so relative data directories must not matter.
        Ok(Folder(std::path::absolute(path).map_err(internal)?))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str, longest: u64) -> Result<(), String> {
        // Through a link, as the temporary folder of macOS and many a data directory are.
        let dir = tempfile::tempdir().unwrap();
        let (real, work) = (dir.path().join("real"), dir.path().join("work"));
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &work).unwrap();
        run(
            Path::new("/bin/sh"),
            &["-c".into(), script.into()],
            &work,
            Duration::from_millis(longest),
        )
    }

    #[test]
    fn a_run_is_ended_when_it_takes_too_long_and_says_why_it_failed() {
        assert_eq!(sh("exit 0", 5000), Ok(()));
        for folder in ["$(pwd -P)", "${HOME%/home}"] {
            let e = sh(
                &format!("echo first >&2; echo \"{folder}/x: no project\" >&2; exit 1"),
                5000,
            );
            assert_eq!(e.unwrap_err(), "…/x: no project");
        }
        assert_eq!(sh("sleep 30", 100).unwrap_err(), "It took too long");
    }

    #[test]
    fn a_run_sees_nothing_of_the_servers_environment() {
        // Cargo sets this for the tests: here it stands for a secret of the operator.
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        assert_eq!(sh("test -z \"$CARGO_MANIFEST_DIR\"", 5000), Ok(()));
        assert_eq!(sh("test \"$HOME\" -ef home", 5000), Ok(()));
    }
}
