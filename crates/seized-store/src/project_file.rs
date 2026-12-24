//! Project files on disk: `<Name>.ssch` + `<Name>.sschdata/` (T1.6, ADR-0001, PRJ-001/002/005).

use crate::os_directory::Identity;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use seized_core::command::{Change, Session};
use seized_core::object::{Object, ObjectId};
use seized_core::props::{PropertyRegistry, class};
use seized_core::value::Value;
use serde::{Deserialize, Serialize};

use crate::file_lock::FileLock;
use crate::{ProjectDb, StoreError};

pub const PROJECT_EXT: &str = "ssch";
pub const DATA_DIR_EXT: &str = "sschdata";
pub const DB_FILE: &str = "project.db";
const LOCK_FILE: &str = "lock";
const LOCK_INFO_FILE: &str = "lock.info";
const FORMAT_VERSION: u32 = 1;

/// OS-dependent services, behind a trait so tests are deterministic.
pub trait Environment {
    fn user(&self) -> String;
    /// The account the operating system signed in, with its groups (PART-040): what rights
    /// follow, whatever other user [`Self::user`] stands for.
    fn identity(&self) -> std::result::Result<Identity, String> {
        Ok(Identity {
            name: self.user(),
            groups: Vec::new(),
        })
    }
    fn host(&self) -> String;
    fn pid(&self) -> u32;
    /// Seconds since the Unix epoch.
    fn now(&self) -> i64;
    /// Moves a file or directory to the system trash.
    fn trash(&self, path: &Path) -> std::io::Result<()>;
}

/// The real operating system.
pub struct SystemEnv;

impl Environment for SystemEnv {
    fn user(&self) -> String {
        whoami::username().unwrap_or_else(|_| "unknown".into())
    }
    fn identity(&self) -> std::result::Result<Identity, String> {
        // Without the system's tool the name alone remains: rights through groups are missing
        // then, never added.
        crate::os_directory::identity().or_else(|e| match whoami::username() {
            Ok(name) => Ok(Identity {
                name,
                groups: Vec::new(),
            }),
            Err(_) => Err(e),
        })
    }
    fn host(&self) -> String {
        whoami::hostname().unwrap_or_else(|_| "unknown".into())
    }
    fn pid(&self) -> u32 {
        std::process::id()
    }
    fn now(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
    fn trash(&self, path: &Path) -> std::io::Result<()> {
        trash::delete(path).map_err(std::io::Error::other)
    }
}

/// A fixed environment for tests and headless use: given user and host, real clock,
/// "trash" deletes permanently.
pub struct FixedEnv {
    pub user: String,
    pub host: String,
}

impl Environment for FixedEnv {
    fn user(&self) -> String {
        self.user.clone()
    }
    fn host(&self) -> String {
        self.host.clone()
    }
    fn pid(&self) -> u32 {
        std::process::id()
    }
    fn now(&self) -> i64 {
        SystemEnv.now()
    }
    fn trash(&self, path: &Path) -> std::io::Result<()> {
        if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    }
}

/// Lifecycle state of a project file (PRJ-002): set by revisions (ADR-0090) and by filing
/// off and archiving backups (PRJ-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectState {
    Normal,
    Archived,
    Completed,
    Revision,
    /// Filed off for external editing (PRJ-048): opened read-only until the edited copy is
    /// restored over it.
    FiledOff,
}

/// Contents of the `.ssch` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFile {
    pub format_version: u32,
    pub project_id: String,
    /// Name of the data directory next to the project file.
    pub data_dir: String,
    pub state: ProjectState,
    pub created_by: String,
    pub created_at: i64,
}

/// How a project is opened (PRJ-005).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenMode {
    #[default]
    Default,
    Exclusive,
    ReadOnly,
}

impl OpenMode {
    pub const ALL: [OpenMode; 3] = [OpenMode::Default, OpenMode::Exclusive, OpenMode::ReadOnly];

    /// The key stored in settings, lock files and script arguments.
    pub fn key(self) -> &'static str {
        match self {
            OpenMode::Default => "default",
            OpenMode::Exclusive => "exclusive",
            OpenMode::ReadOnly => "readonly",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }

    /// English name for people (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            OpenMode::Default => "Default",
            OpenMode::Exclusive => "Exclusive",
            OpenMode::ReadOnly => "Read-only",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockInfo {
    pub user: String,
    pub host: String,
    pub pid: u32,
    pub mode: OpenMode,
}

#[derive(Debug)]
pub enum ProjectError {
    /// A folder that is not a harness project's own is not emptied (HPRJ-011).
    NotAHarnessFolder(PathBuf),
    Exists(PathBuf),
    NotFound(PathBuf),
    InvalidName(String),
    BadProjectFile(String),
    /// What was asked for cannot be done with the project's content; the message says why.
    Refused(String),
    /// Opened elsewhere in a conflicting mode; holder details when known.
    Locked(Option<LockInfo>),
    NotOpenable(ProjectState),
    /// A filed-off, archived or completed project cannot be renamed or deleted (PRJ-002).
    Protected(ProjectState),
    Io(std::io::Error),
    Store(StoreError),
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectError::Exists(p) => write!(f, "a project already exists at {}", p.display()),
            ProjectError::NotAHarnessFolder(p) => {
                write!(f, "{} is not a harness project's folder", p.display())
            }
            ProjectError::NotFound(p) => write!(f, "project not found: {}", p.display()),
            ProjectError::InvalidName(n) => write!(f, "'{n}' is not a valid project name"),
            ProjectError::BadProjectFile(e) => write!(f, "invalid project file: {e}"),
            ProjectError::Refused(e) => f.write_str(e),
            ProjectError::Locked(Some(l)) => write!(
                f,
                "the project is open exclusively by {} on {}",
                l.user, l.host
            ),
            ProjectError::Locked(None) => {
                write!(f, "the project is open in another session")
            }
            ProjectError::Protected(s) => {
                write!(f, "a project in state {s:?} cannot be renamed or deleted")
            }
            ProjectError::NotOpenable(ProjectState::FiledOff) => write!(
                f,
                "the project is filed off for external editing and locked; it opens read-only"
            ),
            ProjectError::NotOpenable(s) => write!(f, "a project in state {s:?} cannot be opened"),
            ProjectError::Io(e) => e.fmt(f),
            ProjectError::Store(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ProjectError {}

impl From<std::io::Error> for ProjectError {
    fn from(e: std::io::Error) -> Self {
        ProjectError::Io(e)
    }
}

impl From<StoreError> for ProjectError {
    fn from(e: StoreError) -> Self {
        ProjectError::Store(e)
    }
}

pub type Result<T> = std::result::Result<T, ProjectError>;

/// Path of the data directory belonging to a project file.
pub fn data_dir_of(project_file: &Path) -> PathBuf {
    project_file.with_extension(DATA_DIR_EXT)
}

/// The database of the project at `path` (read from its project file).
pub fn db_path_of(path: &Path) -> Result<PathBuf> {
    let file = read_project_file(path)?;
    Ok(data_dir_named(path, &file).join(DB_FILE))
}

/// The data directory `file` (read from the project file at `path`) names, next to it.
fn data_dir_named(path: &Path, file: &ProjectFile) -> PathBuf {
    path.parent()
        .unwrap_or_else(|| Path::new("."))
        .join(&file.data_dir)
}

fn validate_name(name: &str) -> Result<()> {
    let bad = name.trim().is_empty()
        || name.trim() != name
        || name.chars().any(|c| {
            matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
        })
        || name == "."
        || name == "..";
    if bad {
        Err(ProjectError::InvalidName(name.into()))
    } else {
        Ok(())
    }
}

/// Holds the OS lock on the project's lock file for as long as the project is open.
#[derive(Debug)]
pub struct LockGuard {
    _file: FileLock,
    /// `lock.info` written by an exclusive holder; removed on close.
    info_path: Option<PathBuf>,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if let Some(p) = &self.info_path {
            let _ = fs::remove_file(p);
        }
    }
}

/// An open project: its files, mode and editing session.
pub struct OpenProject {
    pub path: PathBuf,
    pub file: ProjectFile,
    pub mode: OpenMode,
    pub session: Session,
    pub root: ObjectId,
    _lock: Option<LockGuard>,
    /// This session's entry in the project's user list (PRJ-038).
    presence: Option<PresenceGuard>,
}

impl OpenProject {
    pub fn name(&self) -> String {
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn is_read_only(&self) -> bool {
        self.mode == OpenMode::ReadOnly
    }

    /// Path of the project database.
    pub fn db_path(&self) -> PathBuf {
        data_dir_named(&self.path, &self.file).join(DB_FILE)
    }
}

/// Creates a new, empty project `<dir>/<name>.ssch` and opens it in default mode; the
/// sign-in name is its creator.
pub fn create(dir: &Path, name: &str, env: &dyn Environment) -> Result<OpenProject> {
    create_as(dir, name, &env.user(), env)
}

/// Like [`create`], with the creator to record (the user code or the sign-in name, PRJ-057).
pub fn create_as(
    dir: &Path,
    name: &str,
    creator: &str,
    env: &dyn Environment,
) -> Result<OpenProject> {
    create_with(dir, name, env, |_| {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut changes = vec![
            Change::Insert(root),
            Change::set(id, "project_name", Value::Text(name.into())),
            Change::set(id, "creator", Value::Text(creator.into())),
            Change::set(id, "creation_date", Value::DateTime(env.now())),
        ];
        // New projects receive the delivered libraries (DEV-017): the starter symbols, their
        // single-line counterparts (FLU-001) and the special library of connection symbols
        // (CON-002).
        for lib in [
            seized_core::symbol_starter::library(),
            seized_core::symbol_starter::single_line_library(),
            seized_core::connection_symbol::library(),
        ] {
            changes.extend(
                seized_core::project_symbols::add(&seized_core::object::Document::new(), id, &lib)
                    .expect("an empty project has no libraries")
                    .1,
            );
        }
        // PRE-005: the nine built-in segment definitions.
        changes.extend(seized_core::segments::ensure_builtin(
            &seized_core::object::Document::new(),
            id,
        ));
        Ok((id, changes))
    })
}

/// Creates the project file, data folder and database, then commits the objects `build`
/// returns (with the id of the project object, which becomes the project id). `build` gets
/// the new data folder, for content that lives next to the database.
pub(crate) fn create_with(
    dir: &Path,
    name: &str,
    env: &dyn Environment,
    build: impl FnOnce(&Path) -> Result<(ObjectId, Vec<Change>)>,
) -> Result<OpenProject> {
    validate_name(name)?;
    let path = dir.join(format!("{name}.{PROJECT_EXT}"));
    let data = data_dir_of(&path);
    if path.exists() || data.exists() {
        return Err(ProjectError::Exists(path));
    }
    fs::create_dir_all(dir)?;
    fs::create_dir(&data)?;
    for sub in ["masterdata", "documents"] {
        fs::create_dir(data.join(sub))?;
    }
    let db = ProjectDb::create(&data.join(DB_FILE))?;
    let (root_id, changes) = build(&data)?;
    let file = ProjectFile {
        format_version: FORMAT_VERSION,
        project_id: root_id.to_string(),
        data_dir: format!("{name}.{DATA_DIR_EXT}"),
        state: ProjectState::Normal,
        created_by: env.user(),
        created_at: env.now(),
    };
    let text =
        toml::to_string_pretty(&file).map_err(|e| ProjectError::BadProjectFile(e.to_string()))?;
    fs::File::create_new(&path)?.write_all(text.as_bytes())?;

    let mut session =
        Session::new(Default::default(), PropertyRegistry::standard()).with_sink(Box::new(db));
    session
        .commit_system("Create project", changes)
        .map_err(|e| ProjectError::BadProjectFile(e.to_string()))?;
    session.history.clear();
    let lock = take_lock(&data, OpenMode::Default, env)?;
    Ok(OpenProject {
        path,
        file,
        mode: OpenMode::Default,
        session,
        root: root_id,
        _lock: lock,
        presence: None,
    })
}

/// Sets the state a `.ssch` file records (PRJ-002, ADR-0090): what project management shows
/// and how the project may be opened (a completed one only read-only).
pub fn set_state(path: &Path, state: ProjectState) -> Result<()> {
    let mut f = read_project_file(path)?;
    if f.state == state {
        return Ok(());
    }
    f.state = state;
    let text = toml::to_string(&f).map_err(|e| ProjectError::BadProjectFile(e.to_string()))?;
    fs::write(path, text).map_err(ProjectError::Io)
}

/// Reads and validates a `.ssch` file.
pub fn read_project_file(path: &Path) -> Result<ProjectFile> {
    let text = fs::read_to_string(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => ProjectError::NotFound(path.into()),
        _ => ProjectError::Io(e),
    })?;
    let file: ProjectFile =
        toml::from_str(&text).map_err(|e| ProjectError::BadProjectFile(e.to_string()))?;
    if file.format_version > FORMAT_VERSION {
        return Err(ProjectError::BadProjectFile(format!(
            "format version {} is newer than supported ({FORMAT_VERSION})",
            file.format_version
        )));
    }
    Ok(file)
}

/// Who holds the project exclusively, if recorded (informational only).
fn read_lock_info(data: &Path) -> Option<LockInfo> {
    let text = fs::read_to_string(data.join(LOCK_INFO_FILE)).ok()?;
    toml::from_str(&text).ok()
}

fn open_lock_file(data: &Path) -> std::io::Result<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(data.join(LOCK_FILE))
}

fn would_block(e: &fs::TryLockError) -> bool {
    matches!(e, fs::TryLockError::WouldBlock)
}

/// Takes an operating-system lock on `<data>/lock` for `mode` (PRJ-005):
/// exclusive mode holds an exclusive lock, default mode a shared lock, read-only only checks
/// that nobody holds the project exclusively. Locks are released by the OS when the file is
/// closed, also after a crash, so stale locks cannot occur.
fn take_lock(data: &Path, mode: OpenMode, env: &dyn Environment) -> Result<Option<LockGuard>> {
    let file = open_lock_file(data)?;
    let attempt = match mode {
        OpenMode::Exclusive => FileLock::exclusive(file),
        OpenMode::Default | OpenMode::ReadOnly => FileLock::shared(file),
    };
    let file = match attempt {
        Ok(lock) => lock,
        Err(e) if would_block(&e) => return Err(ProjectError::Locked(read_lock_info(data))),
        Err(fs::TryLockError::Error(e)) => return Err(ProjectError::Io(e)),
        Err(_) => unreachable!("TryLockError has two variants"),
    };
    if mode == OpenMode::ReadOnly {
        return Ok(None); // probe only; dropping `file` releases the shared lock
    }
    let info_path = (mode == OpenMode::Exclusive).then(|| data.join(LOCK_INFO_FILE));
    if let Some(p) = &info_path {
        let info = LockInfo {
            user: env.user(),
            host: env.host(),
            pid: env.pid(),
            mode,
        };
        fs::write(p, toml::to_string(&info).expect("lock info serializes"))?;
    }
    Ok(Some(LockGuard {
        _file: file,
        info_path,
    }))
}

/// Opens an existing project in the given mode.
pub fn open(path: &Path, mode: OpenMode, env: &dyn Environment) -> Result<OpenProject> {
    let file = read_project_file(path)?;
    match (file.state, mode) {
        (ProjectState::Archived, _) => return Err(ProjectError::NotOpenable(file.state)),
        (
            ProjectState::Completed | ProjectState::FiledOff,
            OpenMode::Default | OpenMode::Exclusive,
        ) => {
            return Err(ProjectError::NotOpenable(file.state));
        }
        _ => {}
    }
    let data = data_dir_named(path, &file);
    let db_path = data.join(DB_FILE);
    if !db_path.exists() {
        return Err(ProjectError::NotFound(db_path));
    }
    let lock = take_lock(&data, mode, env)?;
    let read_only = mode == OpenMode::ReadOnly;
    let db = ProjectDb::open(&db_path, read_only)?;
    let doc = db.load()?;
    let root = doc
        .of_class(class::PROJECT)
        .next()
        .map(|o| o.id)
        .ok_or_else(|| ProjectError::BadProjectFile("no project object in database".into()))?;
    let mut session = Session::new(doc, PropertyRegistry::standard()).with_sink(Box::new(db));
    session.read_only = read_only;
    Ok(OpenProject {
        path: path.to_path_buf(),
        file,
        mode,
        session,
        root,
        _lock: lock,
        presence: None,
    })
}

/// Moves the project file and its data directory to the system trash (PRJ-001).
pub fn delete(path: &Path, env: &dyn Environment) -> Result<()> {
    let file = read_project_file(path)?;
    let data = data_dir_named(path, &file);
    ensure_closed(&data)?;
    env.trash(path)?;
    if data.exists() {
        env.trash(&data)?;
    }
    Ok(())
}

/// Who has a project open (PRJ-038): one entry per session, written when the session
/// announces itself and removed when it closes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presence {
    pub sign_in: String,
    pub name: String,
    pub phone: String,
    pub email: String,
    pub computer: String,
    pub mode: OpenMode,
}

/// Folder of the presence entries inside the data folder.
const USERS_DIR: &str = "users";

/// Holds an exclusive lock on the `.lock` file next to this session's presence entry and
/// removes both on close. An entry whose lock nobody holds belongs to a session that ended
/// without closing (a crash), so readers can tell stale entries apart on any platform and
/// network share. The entry itself stays unlocked: on Windows a locked file cannot be read.
struct PresenceGuard {
    _lock: FileLock,
    entry: PathBuf,
}

fn presence_lock_path(entry: &Path) -> PathBuf {
    entry.with_extension("lock")
}

impl Drop for PresenceGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.entry);
        let _ = fs::remove_file(presence_lock_path(&self.entry));
    }
}

impl OpenProject {
    /// The id of this session's presence entry, which is its lease in multi-user editing
    /// (ADR-0095), once it announced itself.
    pub fn lease_id(&self) -> Option<String> {
        self.presence
            .as_ref()
            .and_then(|p| p.entry.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
    }

    /// The folder of the presence entries.
    pub fn users_dir(&self) -> PathBuf {
        data_dir_of(&self.path).join(USERS_DIR)
    }

    /// Adds this session to the project's user list (PRJ-038); replaces an earlier entry.
    pub fn announce(&mut self, who: &Presence) -> Result<()> {
        self.presence = None;
        let dir = data_dir_of(&self.path).join(USERS_DIR);
        fs::create_dir_all(&dir)?;
        let safe: String = who
            .computer
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let entry = dir.join(format!("{safe}-{}.toml", std::process::id()));
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(presence_lock_path(&entry))?;
        let lock = FileLock::exclusive(lock).map_err(|e| match e {
            fs::TryLockError::Error(e) => ProjectError::Io(e),
            fs::TryLockError::WouldBlock => ProjectError::Locked(None),
        })?;
        let text = toml::to_string(who).map_err(|e| ProjectError::BadProjectFile(e.to_string()))?;
        fs::write(&entry, text)?;
        self.presence = Some(PresenceGuard { _lock: lock, entry });
        Ok(())
    }
}

/// The sessions that have the project at `path` open, sorted by sign-in name and computer.
/// Entries left by sessions that ended without closing are removed.
pub fn present_users(path: &Path) -> Result<Vec<Presence>> {
    let dir = data_dir_of(path).join(USERS_DIR);
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Ok(out);
    };
    for entry in entries {
        let p = entry?.path();
        if p.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        // A lock nobody holds (or none at all) means the session is gone.
        let lock = presence_lock_path(&p);
        let stem = p.file_stem().unwrap_or_default().to_string_lossy();
        if !crate::multi_user::lease_alive(&dir, &stem) {
            let _ = fs::remove_file(&p);
            let _ = fs::remove_file(&lock);
            continue;
        }
        if let Ok(text) = fs::read_to_string(&p)
            && let Ok(who) = toml::from_str::<Presence>(&text)
        {
            out.push(who);
        }
    }
    out.sort_by(|a, b| (&a.sign_in, &a.computer).cmp(&(&b.sign_in, &b.computer)));
    Ok(out)
}

/// Renames a closed project: `<dir>/<old>.ssch` and its data folder become `<dir>/<new>.ssch`
/// and `<new>.sschdata` (PRJ-022). Refused while anyone has the project open. Returns the new
/// project file.
pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    relocate(path, dir, new_name)
}

/// Moves a closed project, file and data folder, into `target_dir` (PRJ-018). Refused while
/// anyone has it open or when the target holds a project of the same name. Returns the new
/// project file.
pub fn move_to(path: &Path, target_dir: &Path) -> Result<PathBuf> {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    relocate(path, target_dir, &name)
}

/// Fails with [`ProjectError::Locked`] while anyone has the project with data folder `data`
/// open (we must get its exclusive lock).
fn ensure_closed(data: &Path) -> Result<()> {
    lock_closed(data).map(drop)
}

/// Takes the exclusive lock of a closed project's data folder `data` and returns it (none
/// when the folder does not exist); [`ProjectError::Locked`] while anyone has it open.
fn lock_closed(data: &Path) -> Result<Option<FileLock>> {
    if !data.exists() {
        return Ok(None);
    }
    match FileLock::exclusive(open_lock_file(data)?) {
        Ok(lock) => Ok(Some(lock)),
        Err(e) if would_block(&e) => Err(ProjectError::Locked(read_lock_info(data))),
        Err(fs::TryLockError::Error(e)) => Err(ProjectError::Io(e)),
        Err(_) => unreachable!("TryLockError has two variants"),
    }
}

/// Keeps the project at `path` closed for as long as the returned guard lives (backup and
/// restore, PRJ-047): nobody can open it meanwhile. Refused while anyone has it open, also
/// write-protected (which takes no lock but announces itself).
pub(crate) fn hold_closed(path: &Path) -> Result<Option<FileLock>> {
    let file = read_project_file(path)?;
    let guard = lock_closed(&data_dir_named(path, &file))?;
    if !present_users(path)?.is_empty() {
        return Err(ProjectError::Locked(None));
    }
    Ok(guard)
}

/// Makes room for a new project `name` in `dir`: one that is there is moved to the trash
/// with `overwrite`, never while anyone has it open, and refused otherwise.
pub fn make_room(dir: &Path, name: &str, overwrite: bool, env: &dyn Environment) -> Result<()> {
    validate_name(name)?;
    let path = dir.join(format!("{name}.{PROJECT_EXT}"));
    let data = data_dir_of(&path);
    if !path.exists() && !data.exists() {
        return Ok(());
    }
    if !overwrite {
        return Err(ProjectError::Exists(path));
    }
    if path.exists() {
        // Checked before anything is touched; released before the folder moves (a folder
        // with an open file in it cannot move on every platform).
        drop(hold_closed(&path)?);
        env.trash(&path)?;
    }
    if data.exists() {
        env.trash(&data)?;
    }
    Ok(())
}

/// Puts a closed project at `<dir>/<new_name>.ssch` with its data folder next to it.
fn relocate(path: &Path, dir: &Path, new_name: &str) -> Result<PathBuf> {
    validate_name(new_name)?;
    let mut file = read_project_file(path)?;
    let new_path = dir.join(format!("{new_name}.{PROJECT_EXT}"));
    let new_data = data_dir_of(&new_path);
    if new_path.exists() || new_data.exists() {
        return Err(ProjectError::Exists(new_path));
    }
    let data = data_dir_named(path, &file);
    ensure_closed(&data)?;
    if data.exists() {
        fs::rename(&data, &new_data)?;
    }
    file.data_dir = format!("{new_name}.{DATA_DIR_EXT}");
    let text =
        toml::to_string_pretty(&file).map_err(|e| ProjectError::BadProjectFile(e.to_string()))?;
    fs::File::create_new(&new_path)?.write_all(text.as_bytes())?;
    fs::remove_file(path)?;
    Ok(new_path)
}

/// Project properties shown in the Open view's preview (PRJ-009), read without opening the
/// project for editing.
pub fn preview(path: &Path) -> Result<seized_core::object::PropertyBag> {
    let file = read_project_file(path)?;
    let db_path = data_dir_named(path, &file).join(DB_FILE);
    let db = ProjectDb::open(&db_path, true)?;
    Ok(db.first_object_props(class::PROJECT)?.unwrap_or_default())
}

/// Name stored in the project object (falls back to the file stem).
pub fn project_name(p: &OpenProject) -> String {
    p.session
        .doc
        .get(p.root)
        .map(|o| o.text("project_name").to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| p.name())
}

#[cfg(test)]
mod tests {
    #[test]
    fn present_users_lists_open_sessions_and_drops_stale_ones() {
        // PRJ-038 acceptance (one process stands in for both users): A opens exclusively and
        // B sees A with mode exclusive.
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "anna".into(),
            host: "pc1".into(),
        };
        let mut p = create(tmp.path(), "P", &env).unwrap();
        let path = p.path.clone();
        assert!(present_users(&path).unwrap().is_empty());
        let anna = Presence {
            sign_in: "anna".into(),
            name: "Anna A.".into(),
            computer: "pc1".into(),
            mode: OpenMode::Exclusive,
            ..Default::default()
        };
        p.announce(&anna).unwrap();
        assert_eq!(present_users(&path).unwrap(), std::slice::from_ref(&anna));
        // An entry nobody holds (left by a crash) disappears when the list is read.
        let stale = data_dir_of(&path).join(USERS_DIR).join("ghost-1.toml");
        fs::write(&stale, toml::to_string(&anna).unwrap()).unwrap();
        assert_eq!(present_users(&path).unwrap().len(), 1);
        assert!(!stale.exists());
        drop(p);
        assert!(
            present_users(&path).unwrap().is_empty(),
            "closing removes the entry"
        );
    }

    #[test]
    fn rename_moves_file_and_data_folder_and_refuses_open_projects() {
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "u".into(),
            host: "h".into(),
        };
        let p = create(tmp.path(), "Old", &env).unwrap();
        let path = p.path.clone();
        assert!(
            matches!(rename(&path, "New"), Err(ProjectError::Locked(_))),
            "open"
        );
        drop(p);
        assert!(rename(&path, "bad/name").is_err());
        let new = rename(&path, "New").unwrap();
        assert_eq!(new, tmp.path().join("New.ssch"));
        assert!(!path.exists() && !tmp.path().join("Old.sschdata").exists());
        let reopened = open(&new, OpenMode::Default, &env).unwrap();
        assert_eq!(reopened.file.data_dir, "New.sschdata");
        drop(reopened);
        create(tmp.path(), "Other", &env).unwrap();
        assert!(matches!(
            rename(&new, "Other"),
            Err(ProjectError::Exists(_))
        ));
    }
    use super::*;
    use std::cell::RefCell;

    struct FakeEnv {
        user: &'static str,
        trashed: RefCell<Vec<PathBuf>>,
    }

    impl FakeEnv {
        fn new(user: &'static str) -> Self {
            Self {
                user,
                trashed: RefCell::new(Vec::new()),
            }
        }
    }

    impl Environment for FakeEnv {
        fn user(&self) -> String {
            self.user.into()
        }
        fn host(&self) -> String {
            "ws1".into()
        }
        fn pid(&self) -> u32 {
            42
        }
        fn now(&self) -> i64 {
            1_800_000_000
        }
        fn trash(&self, path: &Path) -> std::io::Result<()> {
            self.trashed.borrow_mut().push(path.to_path_buf());
            if path.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            }
        }
    }

    #[test]
    fn create_makes_file_and_data_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let env = FakeEnv::new("alice");
        let p = create(tmp.path(), "Demo", &env).unwrap();
        assert!(tmp.path().join("Demo.ssch").is_file());
        assert!(tmp.path().join("Demo.sschdata/project.db").is_file());
        assert!(tmp.path().join("Demo.sschdata/masterdata").is_dir());
        assert_eq!(project_name(&p), "Demo");
        let root = p.session.doc.get(p.root).unwrap();
        assert_eq!(
            root.get("creation_date"),
            Some(&Value::DateTime(1_800_000_000))
        );
        assert!(!p.session.history.can_undo(), "creation is not undoable");
        assert!(matches!(
            create(tmp.path(), "Demo", &env),
            Err(ProjectError::Exists(_))
        ));
    }

    #[test]
    fn invalid_names_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let env = FakeEnv::new("alice");
        for n in ["", " x", "a/b", "a:b", ".."] {
            assert!(
                matches!(
                    create(tmp.path(), n, &env),
                    Err(ProjectError::InvalidName(_))
                ),
                "{n:?}"
            );
        }
        assert!(create(tmp.path(), "Ünïcode Prøject 测试", &env).is_ok());
    }

    #[test]
    fn a_new_project_keeps_the_delivered_symbol_libraries() {
        // DEV-017: new projects receive the delivered libraries, as copies stored with the
        // project (ADR-0018): the starter symbols and the special library (CON-002).
        use seized_core::project_symbols;
        let tmp = tempfile::tempdir().unwrap();
        let env = FakeEnv::new("alice");
        let path = create(tmp.path(), "P", &env).unwrap().path.clone();
        let p = open(&path, OpenMode::Default, &env).unwrap();
        let libs = project_symbols::libraries(&p.session.doc);
        let delivered = [
            seized_core::symbol_starter::library(),
            seized_core::symbol_starter::single_line_library(),
            seized_core::connection_symbol::library(),
        ];
        assert_eq!(libs.len(), delivered.len());
        for (l, lib) in libs.iter().zip(delivered) {
            assert_eq!(l.name, lib.name);
            let copies = project_symbols::symbols(&p.session.doc, l.id).unwrap();
            assert_eq!(copies, lib.symbols.into_values().collect::<Vec<_>>());
        }
    }

    #[test]
    fn exclusive_blocks_other_users() {
        let tmp = tempfile::tempdir().unwrap();
        let alice = FakeEnv::new("alice");
        let bob = FakeEnv::new("bob");
        let path = create(tmp.path(), "P", &alice).unwrap().path.clone();

        let ex = open(&path, OpenMode::Exclusive, &alice).unwrap();
        assert!(matches!(
            open(&path, OpenMode::Default, &bob),
            Err(ProjectError::Locked(_))
        ));
        assert!(matches!(
            open(&path, OpenMode::ReadOnly, &bob),
            Err(ProjectError::Locked(_))
        ));
        drop(ex);
        let shared = open(&path, OpenMode::Default, &bob).unwrap();
        assert!(matches!(
            open(&path, OpenMode::Exclusive, &alice),
            Err(ProjectError::Locked(_))
        ));
        let ro = open(&path, OpenMode::ReadOnly, &alice).unwrap();
        assert!(ro.is_read_only() && ro.session.read_only);
        drop(shared);
    }

    #[test]
    fn same_user_cannot_open_twice_exclusively() {
        // PRJ-005 acceptance: a second session is refused, even for the same user and host.
        let tmp = tempfile::tempdir().unwrap();
        let alice = FakeEnv::new("alice");
        let path = create(tmp.path(), "P", &alice).unwrap().path.clone();
        let first = open(&path, OpenMode::Exclusive, &alice).unwrap();
        match open(&path, OpenMode::Exclusive, &alice) {
            Err(ProjectError::Locked(Some(info))) => assert_eq!(info.user, "alice"),
            other => panic!("expected exclusive lock refusal, got {:?}", other.err()),
        }
        assert!(matches!(
            open(&path, OpenMode::Default, &alice),
            Err(ProjectError::Locked(_))
        ));
        assert!(matches!(
            open(&path, OpenMode::ReadOnly, &alice),
            Err(ProjectError::Locked(_))
        ));
        assert!(matches!(
            delete(&path, &alice),
            Err(ProjectError::Locked(_))
        ));
        drop(first);
        // Closing releases the OS lock; no stale state remains.
        let again = open(&path, OpenMode::Exclusive, &alice).unwrap();
        drop(again);
        assert!(!data_dir_of(&path).join(LOCK_INFO_FILE).exists());
    }

    #[test]
    fn two_default_sessions_share_but_block_exclusive() {
        let tmp = tempfile::tempdir().unwrap();
        let env = FakeEnv::new("alice");
        let path = create(tmp.path(), "P", &env).unwrap().path.clone();
        let a = open(&path, OpenMode::Default, &env).unwrap();
        let b = open(&path, OpenMode::Default, &env).unwrap();
        assert!(matches!(
            open(&path, OpenMode::Exclusive, &env),
            Err(ProjectError::Locked(None))
        ));
        drop((a, b));
        assert!(open(&path, OpenMode::Exclusive, &env).is_ok());
    }

    #[test]
    fn data_survives_reopen() {
        let tmp = tempfile::tempdir().unwrap();
        let env = FakeEnv::new("alice");
        let mut p = create(tmp.path(), "P", &env).unwrap();
        let root = p.root;
        p.session
            .commit(
                "Job",
                vec![Change::set(root, "job_number", Value::Text("J-17".into()))],
            )
            .unwrap();
        let path = p.path.clone();
        drop(p);
        let p = open(&path, OpenMode::Default, &env).unwrap();
        assert_eq!(
            p.session.doc.get(p.root).unwrap().text("job_number"),
            "J-17"
        );
    }

    #[test]
    fn delete_moves_both_to_trash_unless_open() {
        let tmp = tempfile::tempdir().unwrap();
        let alice = FakeEnv::new("alice");
        let bob = FakeEnv::new("bob");
        let p = create(tmp.path(), "Gone", &alice).unwrap();
        let path = p.path.clone();
        assert!(matches!(delete(&path, &bob), Err(ProjectError::Locked(_))));
        drop(p);
        delete(&path, &bob).unwrap();
        assert_eq!(bob.trashed.borrow().len(), 2);
        assert!(!path.exists() && !data_dir_of(&path).exists());
    }

    #[test]
    fn a_completed_project_file_opens_only_read_only() {
        // PRJ-002, ADR-0090: the state completing writes keeps the project from being
        // changed; a revision project opens as usual.
        let tmp = tempfile::tempdir().unwrap();
        let env = FakeEnv::new("alice");
        let path = create(tmp.path(), "C", &env).unwrap().path.clone();
        set_state(&path, ProjectState::Completed).unwrap();
        assert_eq!(
            read_project_file(&path).unwrap().state,
            ProjectState::Completed
        );
        assert!(matches!(
            open(&path, OpenMode::Default, &env),
            Err(ProjectError::NotOpenable(_))
        ));
        assert!(open(&path, OpenMode::ReadOnly, &env).is_ok());
        set_state(&path, ProjectState::Revision).unwrap();
        assert!(open(&path, OpenMode::Default, &env).is_ok());
    }

    #[test]
    fn archived_projects_cannot_be_opened() {
        let tmp = tempfile::tempdir().unwrap();
        let env = FakeEnv::new("alice");
        let path = create(tmp.path(), "A", &env).unwrap().path.clone();
        let mut f = read_project_file(&path).unwrap();
        f.state = ProjectState::Archived;
        fs::write(&path, toml::to_string(&f).unwrap()).unwrap();
        assert!(matches!(
            open(&path, OpenMode::ReadOnly, &env),
            Err(ProjectError::NotOpenable(_))
        ));
    }
}
