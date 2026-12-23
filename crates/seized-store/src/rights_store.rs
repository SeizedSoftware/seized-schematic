//! The rights database (T7.41, ADR-0117; spec PART-041, NEWS-021): a separate SQLite file
//! holding the rights model as obscured JSON, needed for the program to start.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use seized_core::rights::{Database, Group, Mode, Principal};

/// The database's file name in the station configuration folder.
pub const FILE_NAME: &str = "rights.srdb";
/// The format written: 2. Format 1 had the local sign-in mode (NEWS-021).
const FORMAT: i64 = 2;
const LEGACY_FORMAT: i64 = 1;

/// The key stream the content is obscured by (PART-041: not human readable). This hides
/// the content from casual reading only; the operating system's permissions protect it.
const KEY: &[u8] = b"Seized Schematic rights database";

fn obscure(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ KEY[i % KEY.len()] ^ (i as u8).wrapping_mul(31))
        .collect()
}

fn write(path: &Path, format: i64, json: &str) -> Result<(), String> {
    let conn = Connection::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS rights (id INTEGER PRIMARY KEY CHECK (id = 1), \
         format INTEGER NOT NULL, payload BLOB NOT NULL);",
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO rights (id, format, payload) VALUES (1, ?1, ?2) \
         ON CONFLICT(id) DO UPDATE SET format = ?1, payload = ?2",
        params![format, obscure(json.as_bytes())],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Whether the file at `path` is write-protected (PART-041: the dialog says so and saving
/// is refused).
pub fn is_write_protected(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly())
}

/// Creates the database at `path` (installation, ADR-0117).
pub fn create(path: &Path, db: &Database) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    save(path, db)
}

/// Saves `db`; refused when the file is write-protected (PART-041).
pub fn save(path: &Path, db: &Database) -> Result<(), String> {
    if is_write_protected(path) {
        return Err(format!(
            "The rights database {} is write-protected: the changes are discarded",
            path.display()
        ));
    }
    let json = serde_json::to_string(db).expect("the rights model serialises");
    write(path, FORMAT, &json)
}

/// The stored format and content.
fn read(path: &Path) -> Result<(i64, String), String> {
    if !path.is_file() {
        return Err(format!("The rights database {} is missing", path.display()));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let row: Option<(i64, Vec<u8>)> = conn
        .query_row("SELECT format, payload FROM rights WHERE id = 1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .map_err(|e| format!("{}: not a rights database ({e})", path.display()))?;
    let (format, payload) =
        row.ok_or_else(|| format!("{}: the rights database is empty", path.display()))?;
    let json = String::from_utf8(obscure(&payload))
        .map_err(|_| format!("{}: the rights database is damaged", path.display()))?;
    Ok((format, json))
}

/// Loads the database the program runs with (PART-041): missing or unreadable is an error,
/// and so is an older format, which is imported instead.
pub fn load(path: &Path) -> Result<Database, String> {
    let (format, json) = read(path)?;
    if format != FORMAT {
        return Err(format!(
            "{}: the rights database has format {format}; import it",
            path.display()
        ));
    }
    serde_json::from_str(&json).map_err(|e| format!("{}: {e}", path.display()))
}

/// The format-1 database (NEWS-021): a local sign-in mode with local users and passwords.
#[derive(serde::Deserialize, serde::Serialize)]
struct Legacy {
    mode: String,
    #[serde(default)]
    users: Vec<serde_json::Value>,
    #[serde(default)]
    groups: Vec<Group>,
}

/// Imports the database at `path`, of this or the previous format (PART-041, NEWS-021): the
/// local sign-in mode becomes "without rights management" and its local users go; groups
/// stay, and directory users of the other modes too.
pub fn import(path: &Path) -> Result<Database, String> {
    let (format, json) = read(path)?;
    match format {
        FORMAT => serde_json::from_str(&json).map_err(|e| format!("{}: {e}", path.display())),
        LEGACY_FORMAT => {
            let l: Legacy =
                serde_json::from_str(&json).map_err(|e| format!("{}: {e}", path.display()))?;
            let mode = match l.mode.as_str() {
                "windows" | "os_user" => Mode::OsUser,
                "cloud" => Mode::Cloud,
                _ => Mode::Without,
            };
            let principals = if l.mode == "local" {
                Vec::new()
            } else {
                l.users
                    .into_iter()
                    .filter_map(|u| serde_json::from_value::<Principal>(u).ok())
                    .collect()
            };
            Ok(Database {
                mode,
                principals,
                windows: false,
                groups: l.groups,
            })
        }
        f => Err(format!(
            "{}: rights database format {f} is not supported",
            path.display()
        )),
    }
}

/// Writes a format-1 database with local sign-in, as the previous version did; for tests
/// of the import.
pub fn write_legacy_local(path: &Path, groups: Vec<Group>) -> Result<(), String> {
    let l = Legacy {
        mode: "local".into(),
        users: vec![serde_json::json!({"name": "admin", "password": "secret"})],
        groups,
    };
    write(
        path,
        LEGACY_FORMAT,
        &serde_json::to_string(&l).expect("serialises"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::rights;

    #[test]
    fn the_database_round_trips_obscured() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("station").join(FILE_NAME);
        let mut db = rights::default_database(&[]);
        db.mode = Mode::OsUser;
        create(&path, &db).unwrap();
        assert_eq!(load(&path).unwrap(), db);
        // Not human readable: the group names are not in the file.
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.windows(14).any(|w| w == b"Administrators"));
    }

    #[test]
    fn a_missing_or_foreign_database_does_not_load() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(FILE_NAME);
        assert!(load(&path).unwrap_err().contains("missing"));
        std::fs::write(&path, b"not a database").unwrap();
        assert!(load(&path).is_err());
    }

    #[test]
    fn a_write_protected_database_loads_but_is_not_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(FILE_NAME);
        let db = rights::default_database(&[]);
        create(&path, &db).unwrap();
        let mut p = std::fs::metadata(&path).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&path, p).unwrap();
        assert!(is_write_protected(&path));
        assert_eq!(load(&path).unwrap(), db);
        assert!(save(&path, &db).unwrap_err().contains("write-protected"));
    }

    #[test]
    fn a_legacy_database_with_local_sign_in_imports_without_rights_management() {
        // NEWS-021 AC.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("old.srdb");
        let groups = rights::default_database(&[]).groups;
        write_legacy_local(&path, groups.clone()).unwrap();
        assert!(
            load(&path).is_err(),
            "an older format is imported, not loaded"
        );
        let db = import(&path).unwrap();
        assert_eq!(db.mode, Mode::Without);
        assert!(db.principals.is_empty(), "local users are dropped");
        assert_eq!(db.groups, groups);
    }
}
