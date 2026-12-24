//! Harness libraries on disk (T10.1, ADR-0153; spec HLIB-005 … HLIB-007): a library is a parts
//! database reached through a connection file in the per-version connections directory; a file
//! library may carry a password, kept as a salted hash on its root.

use std::path::{Path, PathBuf};

use seized_core::command::Change;
use seized_core::harness_library::PASSWORD_KEY;
use seized_core::value::Value;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::file_lock::FileLock;
use crate::parts_store::PartsDb;
use crate::sql_server::{Login, Server};

/// The extension of connection files.
pub const CONNECTION_EXTENSION: &str = "toml";

/// Where a library lies (HLIB-005: a file-system or a database library).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "snake_case")]
pub enum Location {
    /// A parts database file.
    File { path: PathBuf },
    /// An SQL Server database (ADR-0105). No password is ever written here.
    SqlServer {
        server: String,
        database: String,
        #[serde(default)]
        windows_authentication: bool,
        #[serde(default)]
        user: String,
    },
}

/// A connection file's contents (ADR-0153).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    /// The library's name: the editor's title and the workspace's active library (HLIB-006).
    pub name: String,
    #[serde(flatten)]
    pub location: Location,
}

impl Connection {
    /// The SQL Server of a database library, with `password` for a server login.
    pub fn server(&self, password: &str) -> Option<Server> {
        match &self.location {
            Location::File { .. } => None,
            Location::SqlServer {
                server,
                database,
                windows_authentication,
                user,
            } => Some(Server {
                server: server.clone(),
                catalog: database.clone(),
                login: if *windows_authentication {
                    Login::Integrated
                } else {
                    Login::Server
                },
                user: user.clone(),
                password: password.to_string(),
                connection_string: String::new(),
            }),
        }
    }
}

/// The per-version connections directory below configuration directory `config` (HLIB-005).
pub fn connections_dir(config: &Path) -> PathBuf {
    config
        .join("harness")
        .join("connections")
        .join(env!("CARGO_PKG_VERSION_MAJOR"))
}

/// Reads connection file `path`.
pub fn read_connection(path: &Path) -> Result<Connection, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{} is not a connection file: {e}", path.display()))
}

/// The connection files in `dir`, by name; unreadable ones are left out.
pub fn connections(dir: &Path) -> Vec<(PathBuf, Connection)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, Connection)> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == CONNECTION_EXTENSION))
        .filter_map(|p| read_connection(&p).ok().map(|c| (p, c)))
        .collect();
    out.sort_by_key(|c| c.1.name.to_lowercase());
    out
}

/// A file name for `name`: its characters that are not safe in file names replaced.
pub fn file_stem(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.trim_matches(['.', ' ']).is_empty() {
        "library".into()
    } else {
        s
    }
}

/// Writes connection `c` into `dir` (created when missing) under a free name; returns its
/// path.
pub fn write_connection(dir: &Path, c: &Connection) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let stem = file_stem(&c.name);
    let mut path = dir.join(format!("{stem}.{CONNECTION_EXTENSION}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).{CONNECTION_EXTENSION}"));
        n += 1;
    }
    let text = toml::to_string(c).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// The connection to library file `file` in `dir`, written when there is none yet (HLIB-005:
/// created on the first local open).
pub fn ensure_connection(dir: &Path, file: &Path, name: &str) -> Result<PathBuf, String> {
    let wanted = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    for (path, c) in connections(dir) {
        if let Location::File { path: p } = &c.location
            && std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()) == wanted
        {
            return Ok(path);
        }
    }
    write_connection(
        dir,
        &Connection {
            name: name.to_string(),
            location: Location::File { path: wanted },
        },
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(salt: &str, password: &str) -> String {
    let mut h = Sha256::new();
    h.update(salt.as_bytes());
    h.update([0]);
    h.update(password.as_bytes());
    hex(&h.finalize())
}

/// The stored form of `password`: a random salt and the salted SHA-256, `salt$hash`.
pub fn hash_password(password: &str) -> String {
    let salt = uuid::Uuid::new_v4().simple().to_string();
    format!("{salt}${}", digest(&salt, password))
}

/// Whether `password` matches stored form `stored`.
pub fn password_matches(stored: &str, password: &str) -> bool {
    stored
        .split_once('$')
        .is_some_and(|(salt, hash)| digest(salt, password) == hash)
}

/// The password hash stored on library `db`, empty for none.
pub fn stored_password(db: &PartsDb) -> String {
    db.session
        .doc
        .get(db.root)
        .map(|o| o.text(PASSWORD_KEY).to_string())
        .unwrap_or_default()
}

/// Sets library `db`'s password, none for an empty one (HLIB-006).
pub fn set_password(db: &mut PartsDb, password: &str) -> Result<(), String> {
    let value = if password.is_empty() {
        Value::Text(String::new())
    } else {
        Value::Text(hash_password(password))
    };
    let set = Change::set(db.root, PASSWORD_KEY, value);
    db.session
        .commit("Library password", vec![set])
        .map(drop)
        .map_err(|e| e.to_string())
}

/// What opening a library needs from the user (HLIB-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// The library has a password and none (or a wrong one) was given.
    Password,
    /// The library was written by an older version (HLIB-002): opening it upgrades it, one
    /// way, after a backup to `backup`.
    Upgrade { backup: PathBuf },
}

/// An opened library (HLIB-008): read-only when another user had it first.
pub struct Opened {
    pub db: PartsDb,
    pub read_only: bool,
    /// Holds a file library for its first user while open.
    pub guard: Option<FileLock>,
}

/// The file a file library's first user holds (HLIB-008: first come, first served).
pub fn guard_file(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".rw-lock");
    PathBuf::from(name)
}

/// The backup written before a library is upgraded (HLIB-002).
pub fn backup_file(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".before-upgrade");
    PathBuf::from(name)
}

/// Claims file library `path` for writing (HLIB-008): the held guard, or none when another
/// user has it.
pub fn claim(path: &Path) -> Result<Option<FileLock>, String> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(guard_file(path))
        .map_err(|e| e.to_string())?;
    Ok(FileLock::exclusive(file).ok())
}

/// Whether library `db` is shared (HLIB-008).
pub fn is_shared(db: &PartsDb) -> bool {
    db.session
        .doc
        .get(db.root)
        .and_then(|r| r.get(seized_core::harness_library_exchange::SHARED_KEY))
        .and_then(seized_core::value::Value::as_bool)
        == Some(true)
}

/// Joins shared file library `file`, open as `db`, for user `name` (HLIB-008): parts are locked
/// one by one while the returned presence file is held. None where there is nothing to join: a
/// library on a server, or one opened as a copy.
pub fn join(db: &mut PartsDb, file: &Path, name: &str) -> Result<Option<FileLock>, String> {
    let mut users = file.as_os_str().to_owned();
    users.push(".users");
    let users = PathBuf::from(users);
    let failed = |e: std::io::Error| format!("{}: {e}", users.display());
    let Some(store) = db.session.sink_mut::<crate::ProjectDb>() else {
        return Ok(None);
    };
    std::fs::create_dir_all(&users).map_err(failed)?;
    let lease = uuid::Uuid::new_v4().to_string();
    let presence = std::fs::File::create(users.join(format!("{lease}.lock"))).map_err(failed)?;
    let presence = FileLock::exclusive(presence).map_err(|e| failed(e.into()))?;
    let who = seized_core::command::Holder {
        sign_in: lease.clone(),
        name: name.to_string(),
        ..Default::default()
    };
    store
        .join(&lease, &who, &users)
        .map_err(|e| e.to_string())?;
    Ok(Some(presence))
}

/// The format checks of HLIB-002 on an open library: a newer one is refused; an older one
/// asks first and, with `upgrade`, is backed up and stamped.
fn check_format(db: &mut PartsDb, path: &Path, upgrade: bool) -> Result<Option<Gate>, String> {
    use seized_core::harness_library_exchange as lx;
    match lx::check_format(lx::format_of(&db.session.doc)) {
        lx::FormatCheck::Current => Ok(None),
        lx::FormatCheck::TooNew => Err(format!(
            "{} was written by a newer version and cannot be opened by this one",
            path.display()
        )),
        lx::FormatCheck::Upgrade if !upgrade => Ok(Some(Gate::Upgrade {
            backup: backup_file(path),
        })),
        lx::FormatCheck::Upgrade => {
            let backup = backup_file(path);
            if backup.exists() {
                std::fs::remove_file(&backup).map_err(|e| format!("{}: {e}", backup.display()))?;
            }
            db.session
                .sink_mut::<crate::ProjectDb>()
                .ok_or("The library cannot be backed up")?
                .copy_to(&backup)
                .map_err(|e| format!("{}: {e}", backup.display()))?;
            let changes = lx::upgrade(&db.session.doc)?;
            db.session
                .commit_system("Upgrade library", changes)
                .map_err(|e| e.to_string())?;
            Ok(None)
        }
    }
}

/// Creates file library `file` named `name`, with `password` when not empty, and its
/// connection in `dir` (HLIB-006). Returns the open library and the connection's path.
pub fn create_file_library(
    file: &Path,
    name: &str,
    password: &str,
    dir: &Path,
) -> Result<(PartsDb, PathBuf), String> {
    if file.exists() {
        return Err(format!("{} exists already", file.display()));
    }
    let mut db = PartsDb::create(file, name).map_err(|e| e.to_string())?;
    if !password.is_empty() {
        set_password(&mut db, password)?;
    }
    let conn = write_connection(
        dir,
        &Connection {
            name: name.to_string(),
            location: Location::File {
                path: std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf()),
            },
        },
    )?;
    Ok((db, conn))
}

/// Opens the library of connection `c` (HLIB-007). A file library with a password opens only
/// with that password, or when `remembered` is the stored hash itself ("remember password",
/// ADR-0153); a database library logs in with `password`.
pub fn open_library(
    c: &Connection,
    password: &str,
    remembered: &str,
    upgrade: bool,
) -> Result<Result<Opened, Gate>, String> {
    match &c.location {
        Location::File { path } => {
            let mut db =
                PartsDb::open(path, false).map_err(|e| format!("{}: {e}", path.display()))?;
            let stored = stored_password(&db);
            if !(stored.is_empty() || stored == remembered || password_matches(&stored, password)) {
                return Ok(Err(Gate::Password));
            }
            if let Some(g) = check_format(&mut db, path, upgrade)? {
                return Ok(Err(g));
            }
            if is_shared(&db) {
                return Ok(Ok(Opened {
                    db,
                    read_only: false,
                    guard: None,
                }));
            }
            // HLIB-008: the first user writes; the others read until it closes.
            if let Some(file) = claim(path)? {
                Ok(Ok(Opened {
                    db,
                    read_only: false,
                    guard: Some(file),
                }))
            } else {
                drop(db);
                let db =
                    PartsDb::open(path, true).map_err(|e| format!("{}: {e}", path.display()))?;
                Ok(Ok(Opened {
                    db,
                    read_only: true,
                    guard: None,
                }))
            }
        }
        Location::SqlServer { .. } => {
            let server = c.server(password).expect("a database location");
            crate::sql_server::open_parts(&server).map(|(db, _)| {
                Ok(Opened {
                    read_only: db.session.read_only,
                    db,
                    guard: None,
                })
            })
        }
    }
}

/// What importing a file gave (HLIB-013): the counts and the rejected rows with reasons.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub counts: seized_core::harness_import::Counts,
    pub rejected: Vec<(usize, String)>,
}

/// Imports data file `data` (with header file `header` when given) into open library `db`
/// under `settings` (HLIB-013): one commit, refused as a whole when a part breaks the
/// library's checks.
pub fn import_file(
    db: &mut PartsDb,
    data: &Path,
    header: Option<&Path>,
    settings: &seized_core::harness_import::Settings,
) -> Result<Imported, String> {
    use seized_core::harness_import as hi;
    let read_text =
        |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let file = hi::parse(&read_text(data)?)?;
    let head = match header {
        Some(h) => Some(hi::parse(&read_text(h)?)?),
        None => None,
    };
    let read = hi::read(&file, head.as_ref(), settings)?;
    let (changes, counts) = hi::apply(&db.session.doc, db.root, &read, settings.existing)?;
    if !changes.is_empty() {
        db.session
            .commit("Import external data", changes)
            .map_err(|e| e.to_string())?;
    }
    Ok(Imported {
        counts,
        rejected: read.rejected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creating_a_library_writes_its_connection_and_the_password_gates_opening() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = connections_dir(&tmp.path().join("config"));
        let file = tmp.path().join("Harness.spdb");
        let (db, conn) = create_file_library(&file, "Harness/Main", "s3cret", &dir).unwrap();
        drop(db);
        // HLIB-005 AC: a connection file appears in the connections directory.
        assert!(conn.starts_with(&dir));
        let listed = connections(&dir);
        assert_eq!(listed.len(), 1);
        let c = &listed[0].1;
        assert_eq!(c.name, "Harness/Main");
        // HLIB-006 AC: reopened with and without the password.
        assert!(matches!(
            open_library(c, "", "", false),
            Ok(Err(Gate::Password))
        ));
        assert!(matches!(
            open_library(c, "wrong", "", false),
            Ok(Err(Gate::Password))
        ));
        let opened = open_library(c, "s3cret", "", false).unwrap().ok().unwrap();
        let stored = stored_password(&opened.db);
        assert!(!stored.contains("s3cret"));
        drop(opened);
        // Remembered: the stored hash itself opens it.
        assert!(open_library(c, "", &stored, false).unwrap().is_ok());
        // Creating over an existing file is refused.
        assert!(create_file_library(&file, "Again", "", &dir).is_err());
    }

    #[test]
    fn opening_a_file_the_first_time_writes_one_connection() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("connections");
        let file = tmp.path().join("Parts.spdb");
        drop(PartsDb::create(&file, "Parts").unwrap());
        let a = ensure_connection(&dir, &file, "Parts").unwrap();
        let b = ensure_connection(&dir, &file, "Parts").unwrap();
        assert_eq!(a, b);
        assert_eq!(connections(&dir).len(), 1);
        // A library of the same name elsewhere gets a free file name.
        let other = tmp.path().join("sub");
        std::fs::create_dir_all(&other).unwrap();
        let file2 = other.join("Parts.spdb");
        drop(PartsDb::create(&file2, "Parts").unwrap());
        let c = ensure_connection(&dir, &file2, "Parts").unwrap();
        assert_ne!(c, a);
        assert_eq!(connections(&dir).len(), 2);
    }

    #[test]
    fn a_database_connection_keeps_no_password() {
        let c = Connection {
            name: "Plant".into(),
            location: Location::SqlServer {
                server: r"db01\PARTS,1450".into(),
                database: "Harness".into(),
                windows_authentication: false,
                user: "ada".into(),
            },
        };
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("provider = \"sql_server\""));
        assert_eq!(toml::from_str::<Connection>(&text).unwrap(), c);
        let s = c.server("pw").unwrap();
        assert_eq!(s.login, Login::Server);
        assert_eq!(s.password, "pw");
        assert!(!password_matches("nosalt", "x"));
    }

    #[test]
    fn first_come_writes_newer_formats_are_refused_older_ones_upgraded() {
        use seized_core::harness_library_exchange as lx;
        let tmp = tempfile::tempdir().unwrap();
        let dir = connections_dir(&tmp.path().join("config"));
        let file = tmp.path().join("Lib.spdb");
        let (db, conn) = create_file_library(&file, "Lib", "", &dir).unwrap();
        drop(db);
        let c = read_connection(&conn).unwrap();
        // T10.16 AC (HLIB-008): the first user writes, the second reads until it closes.
        let first = open_library(&c, "", "", false).unwrap().ok().unwrap();
        assert!(!first.read_only);
        let second = open_library(&c, "", "", false).unwrap().ok().unwrap();
        assert!(second.read_only);
        drop((first, second));
        let again = open_library(&c, "", "", false).unwrap().ok().unwrap();
        assert!(!again.read_only);
        drop(again);
        // T10.16 AC: a library flagged as written by a newer version is refused.
        let stamp = |v: i64| {
            let mut db = PartsDb::open(&file, false).unwrap();
            let root = db.root;
            db.session
                .commit_system(
                    "stamp",
                    vec![seized_core::command::Change::set(
                        root,
                        lx::FORMAT_KEY,
                        seized_core::value::Value::Int(v),
                    )],
                )
                .unwrap();
        };
        stamp(i64::from(lx::FORMAT) + 1);
        assert!(open_library(&c, "", "", false).is_err());
        // An older one asks to upgrade; upgrading backs it up and stamps it.
        stamp(i64::from(lx::FORMAT) - 1);
        assert!(matches!(
            open_library(&c, "", "", false),
            Ok(Err(Gate::Upgrade { .. }))
        ));
        let up = open_library(&c, "", "", true).unwrap().ok().unwrap();
        assert_eq!(lx::format_of(&up.db.session.doc), lx::FORMAT);
        assert!(backup_file(&file).is_file());
    }
}
