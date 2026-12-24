//! The synchronizer of harness libraries kept apart from their master data (ADR-0286; spec
//! HLIB-024, HLIB-025): its settings and log, the passes over the libraries, one synchronizer
//! per library, and the port a controller on this computer reaches it on.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use seized_core::command::{Change, CommitError};
use seized_core::harness_library_exchange as lx;
use seized_core::harness_sync::{self as hs, Action, Side, Task};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;
use serde::{Deserialize, Serialize};

use crate::harness_library::{self as hl, Connection, Gate, Location};
use crate::parts_store::{Format, PartsDb};
use crate::sql_server;

/// The port a background synchronizer listens on unless the settings name another.
pub const PORT: u16 = 8652;
/// Seconds between two passes unless the settings say otherwise.
pub const INTERVAL: u64 = 30;
/// How many updates the controller's history shows (HLIB-025).
pub const HISTORY: usize = 25;
/// How long the port waits for a request, and a controller for the answer.
const PATIENCE: Duration = Duration::from_secs(5);
/// The name of the lease on a server database.
const LEASE: &str = "synchronizer";

/// A library in the controller's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Its connection file.
    pub connection: PathBuf,
    /// The stored hash of its password, as "Remember password" keeps it (ADR-0153).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub remembered: String,
}

/// What background synchronizer, service and controller share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Every request to the port starts with it.
    pub key: String,
    pub port: u16,
    pub interval: u64,
    /// Start after login (HLIB-025).
    #[serde(default)]
    pub start_synchronizer: bool,
    #[serde(default)]
    pub start_controller: bool,
    /// The service of the operating system that runs the synchronizer; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub service: String,
    #[serde(default)]
    pub libraries: Vec<Entry>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            key: uuid::Uuid::new_v4().simple().to_string(),
            port: PORT,
            interval: INTERVAL,
            start_synchronizer: false,
            start_controller: false,
            service: String::new(),
            libraries: Vec::new(),
        }
    }
}

/// The settings file below configuration directory `config`.
pub fn settings_file(config: &Path) -> PathBuf {
    config.join("harness").join("synchronizer.toml")
}

/// The log below configuration directory `config`: one update a line, as JSON.
pub fn log_file(config: &Path) -> PathBuf {
    config.join("harness").join("synchronizer.log")
}

impl Settings {
    /// The settings below `config`; written with a new key when there are none.
    pub fn load(config: &Path) -> Result<Settings, String> {
        let file = settings_file(config);
        match std::fs::read_to_string(&file) {
            Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let s = Settings::default();
                s.save(config)?;
                Ok(s)
            }
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    /// Writes the settings, readable by their owner alone: they hold the key.
    pub fn save(&self, config: &Path) -> Result<(), String> {
        let file = settings_file(config);
        let failed = |e: std::io::Error| format!("{}: {e}", file.display());
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(file.parent().expect("a file in a folder")).map_err(failed)?;
        // Beside it and renamed: a synchronizer reads it at any time.
        let new = file.with_extension("toml.new");
        let mut options = std::fs::OpenOptions::new();
        options.create(true).truncate(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&new)
            .and_then(|mut f| f.write_all(text.as_bytes()))
            .and_then(|()| keep_owner(&file, &new))
            .and_then(|()| std::fs::rename(&new, &file))
            .map_err(failed)
    }

    fn every(&self) -> Duration {
        Duration::from_secs(self.interval.max(1))
    }
}

/// Gives `new` the owner of `old`: an administrator who installs the service writes the
/// settings of the user whose controller goes on reading them.
#[cfg(unix)]
fn keep_owner(old: &Path, new: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    match std::fs::metadata(old) {
        Ok(m) if m.uid() != std::fs::metadata(new)?.uid() => {
            std::os::unix::fs::chown(new, Some(m.uid()), Some(m.gid()))
        }
        _ => Ok(()),
    }
}

#[cfg(not(unix))]
fn keep_owner(_: &Path, _: &Path) -> std::io::Result<()> {
    Ok(())
}

/// What an update did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    ToMaster,
    ToLibrary,
    DeletedInMaster,
    DeletedInLibrary,
    Failed,
}

/// One entry of the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    /// Seconds since the epoch.
    pub time: i64,
    pub library: String,
    /// The part; empty when the library itself failed.
    pub number: String,
    pub variant: String,
    pub what: What,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
}

fn log(config: &Path, updates: &[Update]) -> std::io::Result<()> {
    if updates.is_empty() {
        return Ok(());
    }
    let file = log_file(config);
    std::fs::create_dir_all(file.parent().expect("a file in a folder"))?;
    let mut text = String::new();
    for u in updates {
        text.push_str(&serde_json::to_string(u)?);
        text.push('\n');
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?
        .write_all(text.as_bytes())
}

/// The last `n` updates of the log below `config`, newest first (HLIB-025).
pub fn history(config: &Path, n: usize) -> Vec<Update> {
    // The end of the file is enough: an update is a few hundred bytes.
    const END: u64 = 64 * 1024;
    let read = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(log_file(config))?;
        let from = f.metadata()?.len().saturating_sub(END);
        f.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let bytes = read().unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str(l).ok())
        .take(n)
        .collect()
}

/// What a synchronizer is doing with a library (HLIB-024: the status icon's colours).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Nothing to do, or starting: green.
    Idle,
    /// In a pass: orange.
    Working,
    /// Another synchronizer has the library.
    Waiting,
    /// The last pass failed: red.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryStatus {
    pub connection: PathBuf,
    pub name: String,
    pub state: State,
    /// Why it failed.
    #[serde(default)]
    pub message: String,
}

/// What a synchronizer tells about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// The process, as the controller shows it (HLIB-025).
    pub process: String,
    pub libraries: Vec<LibraryStatus>,
}

/// The file whose lock says that library file `path` has its synchronizer.
pub fn lock_file(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".sync-lock");
    PathBuf::from(name)
}

/// The right to synchronize a library.
enum Held {
    /// The system frees the lock with the process.
    File { _lock: std::fs::File },
    Lease {
        server: sql_server::Server,
        holder: String,
    },
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Held::Lease { server, holder } = self {
            // It runs out by itself when the server cannot be reached.
            let _ = sql_server::end_lease(server, LEASE, holder);
        }
    }
}

/// Seconds a lease is good for: longer than any pass is late.
fn lease_time(every: Duration) -> i32 {
    i32::try_from(every.as_secs().saturating_mul(3).max(120)).unwrap_or(i32::MAX)
}

impl Held {
    fn take(c: &Connection, every: Duration) -> Result<Option<Held>, String> {
        match (&c.location, c.server("")) {
            (Location::File { path }, _) => {
                let file = lock_file(path);
                let lock = std::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(&file)
                    .map_err(|e| format!("{}: {e}", file.display()))?;
                Ok(lock
                    .try_lock()
                    .is_ok()
                    .then_some(Held::File { _lock: lock }))
            }
            (_, Some(server)) => {
                let holder = uuid::Uuid::new_v4().simple().to_string();
                Ok(
                    sql_server::take_lease(&server, LEASE, &holder, lease_time(every))?
                        .then_some(Held::Lease { server, holder }),
                )
            }
            (_, None) => Err("The library is neither a file nor on a server".into()),
        }
    }

    /// Keeps it for another round; whether it still is ours.
    fn keep(&self, every: Duration) -> Result<bool, String> {
        match self {
            Held::File { .. } => Ok(true),
            Held::Lease { server, holder } => {
                sql_server::take_lease(server, LEASE, holder, lease_time(every))
            }
        }
    }
}

/// The master database of a library.
struct Master {
    location: Location,
    db: PartsDb,
    /// [`crate::ProjectDb::data_version`] when it was read; none on a server.
    version: Option<i64>,
}

fn open_master(location: &Location) -> Result<Master, String> {
    let db = match location {
        Location::File { path } => {
            let shown = |e: crate::StoreError| format!("{}: {e}", path.display());
            // Opening an older one would change its format behind its users' backs.
            if PartsDb::format_of(path).map_err(shown)? != Format::Current {
                return Err(format!(
                    "The master data {} are of another format: open them in the parts editor first",
                    path.display()
                ));
            }
            PartsDb::open(path, false).map_err(shown)?
        }
        Location::SqlServer { database, .. } => {
            let c = Connection {
                name: String::new(),
                location: location.clone(),
            };
            let (db, format) = sql_server::open_parts(&c.server("").expect("a server location"))?;
            if format != Format::Current {
                return Err(format!(
                    "The master data {database} are of another format: open them in the parts editor first"
                ));
            }
            db
        }
    };
    let mut master = Master {
        location: location.clone(),
        db,
        version: None,
    };
    master.version = version(&mut master.db)?;
    Ok(master)
}

/// The data version of a file database, none on a server.
fn version(db: &mut PartsDb) -> Result<Option<i64>, String> {
    db.session
        .sink_mut::<crate::ProjectDb>()
        .map(|d| d.data_version())
        .transpose()
        .map_err(|e| e.to_string())
}

/// Reads file database `db` again when another connection wrote to it since `seen`; whether
/// its objects changed.
fn reread(db: &mut PartsDb, seen: &mut Option<i64>) -> Result<bool, String> {
    let now = version(db)?;
    if now == *seen {
        return Ok(false);
    }
    let stored = db
        .session
        .sink_mut::<crate::ProjectDb>()
        .ok_or("The database is no file")?
        .load()
        .map_err(|e| e.to_string())?;
    let doc = &db.session.doc;
    let mut objects: Objects = stored
        .iter()
        .filter(|o| doc.get(o.id) != Some(*o))
        .map(|o| (o.id, Some(o.clone())))
        .collect();
    objects.extend(
        doc.iter()
            .filter(|o| stored.get(o.id).is_none())
            .map(|o| (o.id, None)),
    );
    let changed = !objects.is_empty();
    db.session.apply_external(objects);
    // Of before the reading: a write during it is read next time.
    *seen = now;
    Ok(changed)
}

/// The master database library `db` names, none when it is not synchronizable.
pub fn master_of(db: &PartsDb) -> Option<Location> {
    let text = hs::master(&db.session.doc);
    (!text.is_empty())
        .then(|| serde_json::from_str(text).ok())
        .flatten()
}

/// The changes linking library `db` to `master` (HLIB-024), which makes it a shared one, or
/// ending the link.
pub fn link(db: &PartsDb, master: Option<&Location>) -> Result<Vec<Change>, String> {
    let text = match master {
        Some(m) => serde_json::to_string(m).map_err(|e| e.to_string())?,
        None => String::new(),
    };
    let mut out = vec![Change::set(db.root, hs::MASTER_KEY, Value::Text(text))];
    if master.is_some() {
        out.push(Change::set(db.root, lx::SHARED_KEY, Value::Bool(true)));
    }
    // Another master has other parts: what was alike is not any more.
    out.extend(
        db.session
            .doc
            .of_class(hs::RECORD_CLASS)
            .map(|o| Change::Remove(o.id)),
    );
    Ok(out)
}

/// A library being synchronized.
struct Linked {
    name: String,
    location: Location,
    held: Held,
    library: PartsDb,
    /// [`crate::ProjectDb::data_version`] when it was read; none on a server.
    version: Option<i64>,
    /// Held while the library is joined (HLIB-008).
    _presence: Option<std::fs::File>,
    master: Master,
    /// Whether the last pass left something that waits.
    again: bool,
    /// The failures reported, by part, so that each is reported once.
    reported: BTreeMap<(String, String), String>,
}

/// Objects as a database now holds them, or gone, for
/// [`seized_core::command::Session::apply_external`].
pub type Objects = Vec<(ObjectId, Option<Object>)>;

/// What a pass gave.
#[derive(Default)]
struct Pass {
    updates: Vec<Update>,
    /// The objects it wrote in the master database.
    master: Objects,
}

impl Linked {
    /// Opens the library of `entry` with its master; none when another synchronizer has it.
    fn open(entry: &Entry, every: Duration) -> Result<Option<Linked>, String> {
        let c = hl::read_connection(&entry.connection)?;
        let Some(held) = Held::take(&c, every)? else {
            return Ok(None);
        };
        let (library, presence) = open_library(&c, &entry.remembered)?;
        let location = master_of(&library)
            .ok_or("The library names no master data: choose them under Master data")?;
        if same(&location, &c.location) {
            return Err("The library is its own master data".into());
        }
        let master = open_master(&location)?;
        Ok(Some(Linked {
            name: c.name,
            location: c.location,
            held,
            library,
            // Not known, because it was opened before: the first pass reads it once more.
            version: None,
            _presence: presence,
            master,
            again: true,
            reported: BTreeMap::new(),
        }))
    }

    /// Reads what others changed since the last pass; whether there is anything to compare.
    fn refresh(&mut self) -> Result<bool, String> {
        let mut changed = std::mem::take(&mut self.again);
        match self.library.session.sink_mut::<crate::ProjectDb>() {
            Some(d) => {
                // What joined users changed is seen now, for the conflicts of ADR-0095. The
                // parts editor writes without joining, so the journal is not enough to go by.
                let objects = d.refresh().map_err(|e| e.to_string())?;
                changed |= !objects.is_empty();
                self.library.session.apply_external(objects);
                changed |= reread(&mut self.library, &mut self.version)?;
            }
            None => {
                let c = Connection {
                    name: self.name.clone(),
                    location: self.location.clone(),
                };
                self.library = open_library(&c, "")?.0;
                changed = true;
            }
        }
        let location =
            master_of(&self.library).ok_or("The library names no master data any more")?;
        if location != self.master.location || self.master.version.is_none() {
            self.master = open_master(&location)?;
            changed = true;
        } else {
            changed |= reread(&mut self.master.db, &mut self.master.version)?;
        }
        Ok(changed)
    }

    /// One pass (ADR-0286). Failures of single parts are updates; an error ends the library's
    /// turn.
    fn pass(&mut self, ending: &AtomicBool, working: &dyn Fn()) -> Result<Pass, String> {
        let mut out = Pass::default();
        let since = now();
        if !self.refresh()? {
            return Ok(out);
        }
        let now = now();
        working();
        let busy: BTreeSet<ObjectId> = match self.library.session.sink_mut::<crate::ProjectDb>() {
            Some(d) => d
                .locked_by_others()
                .map_err(|e| e.to_string())?
                .into_iter()
                .collect(),
            None => BTreeSet::new(),
        };
        let plan = hs::plan(
            &self.library.session.doc,
            &self.master.db.session.doc,
            &busy,
            since..=now,
        );
        self.again |= plan.later;
        let mut failed: BTreeMap<(String, String), String> = BTreeMap::new();
        for task in &plan.tasks {
            let part = (task.number.clone(), task.variant.clone());
            if ending.load(Ordering::Relaxed) {
                break;
            }
            // Somebody wrote to the master meanwhile: what was planned may be wrong.
            if version(&mut self.master.db)? != self.master.version {
                self.again = true;
                break;
            }
            match self.carry_out(task, &mut out.master) {
                Ok(true) => {
                    if let Some(what) = what(task) {
                        out.updates
                            .push(self.update(now, &part, what, String::new()));
                    }
                }
                Ok(false) => self.again = true,
                Err(e) => {
                    if self.reported.get(&part) != Some(&e) {
                        out.updates
                            .push(self.update(now, &part, What::Failed, e.clone()));
                    }
                    failed.insert(part, e);
                }
            }
        }
        self.reported = failed;
        Ok(out)
    }

    /// Carries out `task`; false when its part is open at another user's.
    fn carry_out(&mut self, task: &Task, written: &mut Objects) -> Result<bool, String> {
        const LABEL: &str = "Synchronize";
        let (library, master) = (&mut self.library.session, &mut self.master.db.session);
        let changes = hs::changes(task, &library.doc, &master.doc)?;
        if !changes.master.is_empty() {
            let before = master.feed.position();
            master
                .commit_system(LABEL, changes.master)
                .map_err(|e| e.to_string())?;
            for id in master.feed.changed_since(before).unwrap_or_default() {
                written.push((id, master.doc.get(id).cloned()));
            }
        }
        match library.commit_system(LABEL, changes.library) {
            Ok(()) => {}
            Err(CommitError::Conflict(_)) => return Ok(false),
            Err(e) => return Err(e.to_string()),
        }
        if matches!(
            task.action,
            Action::Copy {
                from: Side::Master,
                ..
            }
        ) && let Some(part) =
            seized_core::parts::find(&library.doc, &task.number, &task.variant).map(|o| o.id)
        {
            // Pins, wires and colours the master data only imply (HLIB-028, HLIB-029). What
            // the checks refuse is left to the people who edit the part.
            let changes = seized_core::harness_master::complete(&library.doc, part);
            if !changes.is_empty() {
                let _ = library.commit_system(LABEL, changes);
            }
        }
        Ok(true)
    }

    fn update(&self, time: i64, part: &(String, String), what: What, message: String) -> Update {
        Update {
            time,
            library: self.name.clone(),
            number: part.0.clone(),
            variant: part.1.clone(),
            what,
            message,
        }
    }
}

/// What `task` is in the history; nothing for one that only keeps the records.
fn what(task: &Task) -> Option<What> {
    match task.action {
        Action::Copy { from, .. } => Some(match from {
            Side::Library => What::ToMaster,
            Side::Master => What::ToLibrary,
        }),
        Action::Delete { side, .. } => Some(match side {
            Side::Library => What::DeletedInLibrary,
            Side::Master => What::DeletedInMaster,
        }),
        Action::Agree { .. } | Action::Forget => None,
    }
}

/// Opens the library of `c` to write to it beside its users.
fn open_library(
    c: &Connection,
    remembered: &str,
) -> Result<(PartsDb, Option<std::fs::File>), String> {
    let mut db = match hl::open_library(c, "", remembered, false)? {
        Ok(o) => o.db,
        Err(Gate::Password) => {
            return Err("The library has a password: add it to the list again".into());
        }
        Err(Gate::Upgrade { .. }) => {
            return Err("The library is of an older format: open it in the editor first".into());
        }
    };
    if !hl::is_shared(&db) {
        return Err("The library is not shared: set its master data again".into());
    }
    let presence = match &c.location {
        Location::File { path } => hl::join(&mut db, path, "Synchronizer")?,
        Location::SqlServer { .. } => None,
    };
    Ok((db, presence))
}

/// Whether two locations are the same database.
fn same(a: &Location, b: &Location) -> bool {
    match (a, b) {
        (Location::File { path: a }, Location::File { path: b }) => {
            let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            real(a) == real(b)
        }
        (a, b) => a == b,
    }
}

/// What a synchronizer works on in its next pass.
#[derive(Debug, Clone, Default)]
pub struct Work {
    pub libraries: Vec<Entry>,
    pub every: Duration,
}

impl Work {
    /// The libraries and the interval of settings `s`.
    pub fn of(s: &Settings) -> Work {
        Work {
            libraries: s.libraries.clone(),
            every: s.every(),
        }
    }
}

/// What a synchronizer's thread shares with who started it.
#[derive(Default)]
struct Shared {
    status: Mutex<Status>,
    /// Set when it is to end: a long pass ends after the part it is at.
    ending: AtomicBool,
    /// What it wrote in the master databases, until taken.
    written: Mutex<Vec<(Location, Objects)>>,
}

impl Shared {
    fn end(&self, commands: &mpsc::Sender<Command>) {
        self.ending.store(true, Ordering::Relaxed);
        let _ = commands.send(Command::Stop);
    }
}

/// The data behind `m`. A thread that panicked while it held it left plain data.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

enum Command {
    Now,
    Stop,
}

/// A synchronizer on a thread of its own; dropped, it ends after the part it is at.
pub struct Running {
    shared: Arc<Shared>,
    commands: mpsc::Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shared.end(&self.commands);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Running {
    /// Starts one that logs below configuration directory `config`. `work` is asked before
    /// every pass; `wake` is called when the status changed.
    pub fn start(
        config: &Path,
        work: impl Fn() -> Result<Work, String> + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> Running {
        let shared = Arc::new(Shared::default());
        lock(&shared.status).process = process();
        let (commands, inbox) = mpsc::channel();
        let theirs = Arc::clone(&shared);
        let config = config.to_path_buf();
        let thread = std::thread::spawn(move || run(&config, &theirs, &inbox, &work, &wake));
        Running {
            shared,
            commands,
            thread: Some(thread),
        }
    }

    pub fn status(&self) -> Status {
        lock(&self.shared.status).clone()
    }

    /// Asks for a pass before the interval is over.
    pub fn now(&self) {
        let _ = self.commands.send(Command::Now);
    }

    /// What was written in master databases since the last call.
    pub fn take_written(&self) -> Vec<(Location, Objects)> {
        std::mem::take(&mut lock(&self.shared.written))
    }

    /// Waits until the synchronizer is stopped through its port.
    fn wait(mut self) {
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The name of this process and its number.
fn process() -> String {
    let name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    format!("{name} ({})", std::process::id())
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn run(
    config: &Path,
    shared: &Shared,
    inbox: &mpsc::Receiver<Command>,
    work: &dyn Fn() -> Result<Work, String>,
    wake: &dyn Fn(),
) {
    let mut linked: BTreeMap<PathBuf, Linked> = BTreeMap::new();
    let mut every = Duration::from_secs(INTERVAL);
    loop {
        // Settings that cannot be read now, half written by hand, leave things as they are.
        if let Ok(w) = work() {
            every = w.every.max(Duration::from_secs(1));
            let listed = |c: &Path| w.libraries.iter().any(|e| e.connection == c);
            linked.retain(|c, _| listed(c));
            lock(&shared.status)
                .libraries
                .retain(|l| listed(&l.connection));
            for entry in &w.libraries {
                turn(config, shared, &mut linked, entry, every, wake);
                match inbox.try_recv() {
                    Ok(Command::Now) | Err(mpsc::TryRecvError::Empty) => {}
                    Ok(Command::Stop) | Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
        }
        match inbox.recv_timeout(every) {
            Ok(Command::Now) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// One library's turn. Its failure is its own: the next library has its turn all the same.
fn turn(
    config: &Path,
    shared: &Shared,
    linked: &mut BTreeMap<PathBuf, Linked>,
    entry: &Entry,
    every: Duration,
    wake: &dyn Fn(),
) {
    let report = |state: State, message: &str, name: Option<&str>| -> bool {
        let mut status = lock(&shared.status);
        let at = status
            .libraries
            .iter()
            .position(|l| l.connection == entry.connection)
            .unwrap_or_else(|| {
                status.libraries.push(LibraryStatus {
                    connection: entry.connection.clone(),
                    name: entry
                        .connection
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    state: State::Idle,
                    message: String::new(),
                });
                status.libraries.len() - 1
            });
        let l = &mut status.libraries[at];
        let before = l.clone();
        l.state = state;
        l.message = message.to_string();
        if let Some(n) = name {
            l.name = n.to_string();
        }
        let changed = *l != before;
        // Failing again for the same reason is no news.
        let news = l.message != before.message;
        drop(status);
        if changed {
            wake();
        }
        news
    };
    let result = (|| -> Result<Option<State>, String> {
        if let Some(l) = linked.get(&entry.connection)
            && !l.held.keep(every)?
        {
            linked.remove(&entry.connection);
        }
        if !linked.contains_key(&entry.connection) {
            match Linked::open(entry, every)? {
                Some(l) => {
                    linked.insert(entry.connection.clone(), l);
                }
                None => return Ok(Some(State::Waiting)),
            }
        }
        let l = linked.get_mut(&entry.connection).expect("opened above");
        let name = l.name.clone();
        let pass = l.pass(&shared.ending, &|| {
            report(State::Working, "", Some(&name));
        })?;
        if !pass.master.is_empty() {
            lock(&shared.written).push((l.master.location.clone(), pass.master));
        }
        // The program goes on without its log; the status says what is wrong with it.
        log(config, &pass.updates).map_err(|e| format!("{}: {e}", log_file(config).display()))?;
        match l.reported.iter().next() {
            Some(((number, _), e)) => Err(format!("{number}: {e}")),
            None => Ok(None),
        }
    })();
    match result {
        Ok(state) => {
            report(state.unwrap_or(State::Idle), "", None);
        }
        Err(e) => {
            let parts_failed = linked
                .get(&entry.connection)
                .is_some_and(|l| !l.reported.is_empty());
            let news = report(State::Failed, &e, None);
            if !parts_failed {
                // Opened anew next time: whatever was wrong with it, a fresh start is best.
                linked.remove(&entry.connection);
                if news {
                    let name = lock(&shared.status)
                        .libraries
                        .iter()
                        .find(|l| l.connection == entry.connection)
                        .map(|l| l.name.clone())
                        .unwrap_or_default();
                    let _ = log(
                        config,
                        &[Update {
                            time: now(),
                            library: name,
                            number: String::new(),
                            variant: String::new(),
                            what: What::Failed,
                            message: e,
                        }],
                    );
                }
            }
        }
    }
}

/// What a controller asks a synchronizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Status,
    /// A pass now.
    Now,
    Stop,
}

impl Request {
    fn word(self) -> &'static str {
        match self {
            Request::Status => "status",
            Request::Now => "now",
            Request::Stop => "stop",
        }
    }
}

/// Asks the synchronizer of settings `s` on this computer; every request is answered with its
/// status. An error when none answers.
pub fn ask(s: &Settings, request: Request) -> Result<Status, String> {
    let to = (Ipv4Addr::LOCALHOST, s.port).into();
    let mut stream =
        TcpStream::connect_timeout(&to, Duration::from_millis(500)).map_err(|e| e.to_string())?;
    let mut answer = String::new();
    stream
        .set_read_timeout(Some(PATIENCE))
        .and_then(|()| writeln!(stream, "{} {}", s.key, request.word()))
        .and_then(|()| BufReader::new(&stream).read_line(&mut answer))
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&answer)
        .map_err(|_| format!("Port {} answers, but not as this synchronizer", s.port))
}

/// Starts or stops service `name` (HLIB-025); the operating system asks for an administrator
/// or refuses.
pub fn control_service(name: &str, start: bool) -> Result<(), String> {
    let word = if start { "start" } else { "stop" };
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("sc");
        c.args([word, name]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("launchctl");
        let target = format!("system/{name}");
        if start {
            c.args(["kickstart", &target]);
        } else {
            c.args(["kill", "SIGTERM", &target]);
        }
        c
    } else {
        let mut c = std::process::Command::new("systemctl");
        c.args([word, name]);
        c
    };
    let out = command.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    // `sc` writes its errors to the output.
    let said = [out.stderr, out.stdout].concat();
    Err(String::from_utf8_lossy(&said).trim().to_string())
}

/// Answers controllers on `listener` for the synchronizer behind `shared` until it is stopped.
fn answer(listener: &TcpListener, config: &Path, shared: &Shared, to: &mpsc::Sender<Command>) {
    for stream in listener.incoming().flatten() {
        // Longer than any request: a stranger's line has no end to wait for.
        let mut line = String::new();
        let read = stream
            .set_read_timeout(Some(PATIENCE))
            .and_then(|()| BufReader::new((&stream).take(200)).read_line(&mut line));
        let (Ok(_), Ok(settings)) = (read, Settings::load(config)) else {
            continue;
        };
        let Some((key, request)) = line.trim_end().split_once(' ') else {
            continue;
        };
        if settings.key.is_empty() || key != settings.key {
            continue;
        }
        let stop = request == Request::Stop.word();
        if request == Request::Now.word() {
            let _ = to.send(Command::Now);
        }
        let status = lock(&shared.status).clone();
        let _ = writeln!(
            &stream,
            "{}",
            serde_json::to_string(&status).unwrap_or_default()
        );
        if stop {
            shared.end(to);
            return;
        }
    }
}

/// Starts the synchronizer of the settings below `config` with its port, for the background
/// and the service. A port that is taken is no reason not to work: `warn` is told.
pub fn start_background(config: &Path, warn: &dyn Fn(String)) -> Result<Running, String> {
    let settings = Settings::load(config)?;
    let from = config.to_path_buf();
    let running = Running::start(
        config,
        move || Settings::load(&from).map(|s| Work::of(&s)),
        || {},
    );
    match TcpListener::bind((Ipv4Addr::LOCALHOST, settings.port)) {
        Ok(listener) => {
            let (config, shared, commands) = (
                config.to_path_buf(),
                Arc::clone(&running.shared),
                running.commands.clone(),
            );
            // Ends with the process: nothing is lost with a request nobody waits for.
            std::thread::spawn(move || answer(&listener, &config, &shared, &commands));
        }
        Err(e) => warn(format!(
            "Port {} cannot be used, the controller does not reach this synchronizer: {e}",
            settings.port
        )),
    }
    Ok(running)
}

/// Runs the background synchronizer until a controller stops it.
pub fn run_background(config: &Path, warn: &dyn Fn(String)) -> Result<(), String> {
    start_background(config, warn)?.wait();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::harness_library::{self as chl, ItemType};
    use seized_core::harness_part::{self as hp, NewItem};
    use seized_core::parts::{self, Part};
    use std::time::Instant;

    struct Setup {
        _tmp: tempfile::TempDir,
        config: PathBuf,
        library: PathBuf,
        master: PathBuf,
        entry: Entry,
    }

    /// A library linked to a master, both empty, and in the synchronizer's list.
    fn setup() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let (library, master) = (tmp.path().join("L.spdb"), tmp.path().join("M.spdb"));
        PartsDb::create(&master, "Master").unwrap();
        let dir = hl::connections_dir(&config);
        let (mut db, connection) =
            hl::create_file_library(&library, "Harness", "secret", &dir).unwrap();
        let to = Location::File {
            path: master.clone(),
        };
        let changes = link(&db, Some(&to)).unwrap();
        db.session.commit("link", changes).unwrap();
        assert_eq!(master_of(&db), Some(to));
        let entry = Entry {
            connection,
            remembered: hl::stored_password(&db),
        };
        Settings {
            interval: 1,
            port: 0,
            libraries: vec![entry.clone()],
            ..Settings::default()
        }
        .save(&config)
        .unwrap();
        Setup {
            _tmp: tmp,
            config,
            library,
            master,
            entry,
        }
    }

    fn add(file: &Path, number: &str) -> ObjectId {
        let mut db = PartsDb::open(file, false).unwrap();
        let cats = chl::add_category(
            &chl::categories(&db.session.doc),
            &[],
            number,
            ItemType::Connector,
        );
        let data = NewItem {
            number: number.into(),
            category: number.into(),
            ..NewItem::default()
        };
        let set = Change::set(
            db.root,
            chl::CATEGORIES_KEY,
            Value::Text(chl::categories_text(&cats.unwrap())),
        );
        let (id, insert) =
            hp::new_item(&db.session.doc, db.root, ItemType::Connector, &data).unwrap();
        db.session.commit("part", vec![set, insert]).unwrap();
        id
    }

    fn numbers(file: &Path) -> Vec<String> {
        let db = PartsDb::open(file, true).unwrap();
        let mut n: Vec<String> = parts::parts(&db.session.doc)
            .map(|p| Part(p).number().to_string())
            .collect();
        n.sort();
        n
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let since = Instant::now();
        while !done() {
            assert!(
                since.elapsed() < Duration::from_secs(30),
                "waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn state(r: &Running) -> Option<State> {
        r.status().libraries.first().map(|l| l.state)
    }

    #[test]
    fn of_two_synchronizers_one_works_and_the_other_takes_over() {
        // HLIB-024 AC: two in the background, only one synchronizes.
        let s = setup();
        let quiet = |_: String| {};
        let first = start_background(&s.config, &quiet).unwrap();
        until("the first", || state(&first) == Some(State::Idle));
        let second = start_background(&s.config, &quiet).unwrap();
        until("the second", || state(&second) == Some(State::Waiting));
        add(&s.library, "W1");
        add(&s.master, "W2");
        until("both parts", || {
            numbers(&s.library) == ["W1", "W2"] && numbers(&s.master) == ["W1", "W2"]
        });
        assert_eq!(state(&second), Some(State::Waiting));
        // HLIB-025 AC: the history names the library and the parts.
        until("the history", || history(&s.config, HISTORY).len() == 2);
        let h = history(&s.config, HISTORY);
        assert!(h.iter().all(|u| u.library == "Harness"), "{h:?}");
        assert!(
            h.iter()
                .any(|u| u.number == "W1" && u.what == What::ToMaster)
        );
        assert!(
            h.iter()
                .any(|u| u.number == "W2" && u.what == What::ToLibrary)
        );
        assert_eq!(first.take_written().len(), 1);
        drop(first);
        until("the second", || state(&second) == Some(State::Idle));
        add(&s.library, "W3");
        until("the third part", || numbers(&s.master).len() == 3);
    }

    #[test]
    fn a_library_that_fails_does_not_stop_the_others_and_is_reported_once() {
        let s = setup();
        let gone = Entry {
            connection: s.config.join("gone.toml"),
            remembered: String::new(),
        };
        let mut settings = Settings::load(&s.config).unwrap();
        settings.libraries.insert(0, gone);
        settings.save(&s.config).unwrap();
        add(&s.library, "W1");
        let r = start_background(&s.config, &|_| {}).unwrap();
        until("the part", || numbers(&s.master) == ["W1"]);
        until("another pass", || {
            r.now();
            r.status().libraries.len() == 2
        });
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(r.status().libraries[0].state, State::Failed);
        let failures = |u: &&Update| u.what == What::Failed;
        assert_eq!(history(&s.config, 25).iter().filter(failures).count(), 1);
        // Without the remembered password the library stays closed.
        let e = Linked::open(
            &Entry {
                remembered: String::new(),
                ..s.entry.clone()
            },
            Duration::from_secs(1),
        );
        drop(r);
        assert!(e.is_err() || matches!(e, Ok(None)));
    }

    #[test]
    fn a_controller_with_the_key_reads_the_status_and_stops_it() {
        let s = setup();
        // A port of the system's choosing, free again at once.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|l| l.local_addr())
            .unwrap()
            .port();
        let mut settings = Settings::load(&s.config).unwrap();
        settings.port = port;
        settings.save(&s.config).unwrap();
        assert!(ask(&settings, Request::Status).is_err());
        let r = start_background(&s.config, &|e| panic!("{e}")).unwrap();
        until("a status", || {
            ask(&settings, Request::Status).is_ok_and(|s| s.libraries.len() == 1)
        });
        for key in ["", "guess"] {
            let stranger = Settings {
                key: key.into(),
                ..settings.clone()
            };
            assert!(ask(&stranger, Request::Stop).is_err(), "{key}");
        }
        assert!(ask(&settings, Request::Stop).is_ok());
        r.wait();
    }
}
