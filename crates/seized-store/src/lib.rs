//! Seized persistence: the SQLite project database (T1.5, ADR-0001).
//!
//! The database is a generic object store: one row per object, one row per property
//! value (JSON-encoded [`Value`]). Every committed change list is written in a single
//! SQLite transaction via the [`ChangeSink`] implementation.

pub mod backup;
pub mod basic_project;
pub mod bld_package;
pub mod bld_store;
pub mod config_model_store;
pub mod data_source;
pub mod definitions_store;
pub mod device_list_xml;
pub mod dictionary_exchange;
pub mod dictionary_server;
pub mod dictionary_store;
pub mod documents;
pub mod favorites_xml;
pub mod file_lock;
pub mod forms_store;
pub mod harness_bookmarks;
pub mod harness_files;
pub mod harness_library;
pub mod images;
pub mod java_source;
pub mod library_sync;
pub mod macro_collection;
pub mod macro_file;
pub mod management;
pub mod master_data_backup;
pub mod master_data_store;
pub mod models;
pub mod multi_user;
pub mod orders;
pub mod os_directory;
pub mod outline_file;
pub mod parts_store;
pub mod parts_xml;
pub mod plot_frames_store;
pub mod pool;
pub mod preplanning_macro;
pub mod project_data;
pub mod project_file;
pub mod project_xml;
pub mod referenced;
pub mod report_template_xml;
pub mod rights_store;
pub mod scheme_store;
pub mod seat_log;
pub mod seat_report;
pub mod segment_xml;
pub mod settings_store;
pub mod settings_xml;
pub mod sql_server;
pub mod symbol_store;
pub mod system_log;
pub mod tag_xml;
pub mod user_property_xml;

use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use seized_core::command::{Change, ChangeSink, SinkError, Unit};
use seized_core::object::{Document, Object, ObjectId, PropertyBag};
use seized_core::value::Value;

/// Current schema version (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = 2;

/// Forward-only migrations; index `i` upgrades from version `i` to `i + 1`.
const MIGRATIONS: &[&str] = &[
    // 0 -> 1: initial schema
    "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
     CREATE TABLE objects (
         id     BLOB PRIMARY KEY,
         class  TEXT NOT NULL,
         parent BLOB
     );
     CREATE INDEX objects_class  ON objects(class);
     CREATE INDEX objects_parent ON objects(parent);
     CREATE TABLE props (
         object_id BLOB    NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
         key       TEXT    NOT NULL,
         slot      INTEGER NOT NULL,
         value     TEXT    NOT NULL,
         PRIMARY KEY (object_id, key, slot)
     ) WITHOUT ROWID;
     CREATE INDEX props_key ON props(key);
     CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    // 1 -> 2: multi-user editing (ADR-0095)
    "CREATE TABLE leases (
         id       TEXT PRIMARY KEY,
         sign_in  TEXT NOT NULL,
         name     TEXT NOT NULL,
         phone    TEXT NOT NULL,
         email    TEXT NOT NULL,
         computer TEXT NOT NULL
     );
     CREATE TABLE locks (
         object_id BLOB PRIMARY KEY,
         lease     TEXT NOT NULL
     ) WITHOUT ROWID;
     CREATE TABLE journal (
         seq       INTEGER PRIMARY KEY AUTOINCREMENT,
         lease     TEXT NOT NULL,
         object_id BLOB NOT NULL
     );
     CREATE INDEX journal_object ON journal(object_id, seq);",
];

/// The reverses of [`MIGRATIONS`]: index `i` lowers a database from version `i + 1` to `i`
/// (CLD-032, ADR-0148). Only a migration whose reverse loses no project content has one; the
/// oldest format a project can be lowered to is the one above the first missing entry.
const DOWNGRADES: &[Option<&str>] = &[
    // 1 -> 0 would be no database at all.
    None,
    // 2 -> 1: the multi-user tables hold leases, locks and the change journal of open
    // sessions (ADR-0095), no project content.
    Some("DROP TABLE IF EXISTS journal; DROP TABLE IF EXISTS locks; DROP TABLE IF EXISTS leases;"),
];

/// The older formats a project of the current one can be lowered to, newest first.
pub fn older_formats() -> Vec<i64> {
    (1..SCHEMA_VERSION)
        .rev()
        .take_while(|&v| DOWNGRADES[v as usize].is_some())
        .collect()
}

/// Lowers the project database (or backup) at `path`, of the current format, to format
/// `target` in place (CLD-032). Refused when `target` is not in [`older_formats`].
pub fn downgrade(path: &Path, target: i64) -> Result<()> {
    if !older_formats().contains(&target) {
        return Err(StoreError::Corrupt(format!(
            "a project cannot be lowered to format {target}"
        )));
    }
    let mut conn = Connection::open(path)?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version != SCHEMA_VERSION {
        return Err(StoreError::Corrupt(format!(
            "the project is of format {version}, not {SCHEMA_VERSION}"
        )));
    }
    let tx = conn.transaction()?;
    for v in (target..SCHEMA_VERSION).rev() {
        if let Some(sql) = DOWNGRADES[v as usize] {
            tx.execute_batch(sql)?;
        }
        tx.pragma_update(None, "user_version", v)?;
    }
    tx.commit()?;
    // Leaves no write-ahead log beside a file that travels alone.
    conn.pragma_update(None, "journal_mode", "DELETE")?;
    Ok(())
}

#[derive(Debug)]
pub enum StoreError {
    Sql(rusqlite::Error),
    Corrupt(String),
    TooNew {
        found: i64,
        supported: i64,
    },
    /// What a server answered, or why nothing was done: said as it is.
    Failed(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Sql(e) => write!(f, "database error: {e}"),
            StoreError::Corrupt(e) => write!(f, "damaged project data: {e}"),
            StoreError::Failed(e) => f.write_str(e),
            StoreError::TooNew { found, supported } => write!(
                f,
                "the project was saved by a newer Seized Schematic (schema {found}, this version supports {supported})"
            ),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Sql(e)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// An open project database.
pub struct ProjectDb {
    conn: Connection,
    read_only: bool,
    /// Set once the session joined the project with others (ADR-0095).
    shared: Option<multi_user::Shared>,
}

impl ProjectDb {
    /// Creates a new, empty database (fails if the file exists).
    pub fn create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Err(StoreError::Corrupt(format!(
                "{} already exists",
                path.display()
            )));
        }
        let conn = Connection::open(path)?;
        Self::init(conn, false, false)
    }

    /// Opens an existing database, migrating it if needed (not when read-only).
    pub fn open(path: &Path, read_only: bool) -> Result<Self> {
        let flags = if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX
        };
        let conn = Connection::open_with_flags(path, flags)?;
        Self::init(conn, read_only, false)
    }

    /// Opens a database of an older or newer schema read-only, as it is, to read its objects
    /// (NEWS-001: a parts database viewed without upgrading it). Every schema since the first
    /// holds the object and property tables the loader reads, and later ones keep them
    /// (ADR-0271); a newer one that does not fails to load.
    pub fn open_as_is(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Self::init(conn, true, true)
    }

    /// Opens a package (a basic project or back-up) of this or an older schema without
    /// upgrading it: the archive of a project not upgraded yet keeps its schema (NEWS-022),
    /// and its files are the package's own table. One of a newer schema is refused.
    pub(crate) fn open_package(path: &Path, read_only: bool) -> Result<Self> {
        let found = Self::schema_version_at(path)?;
        if found > SCHEMA_VERSION {
            return Err(StoreError::TooNew {
                found,
                supported: SCHEMA_VERSION,
            });
        }
        if read_only {
            return Self::open_as_is(path);
        }
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(Self {
            conn,
            read_only: false,
            shared: None,
        })
    }

    /// An in-memory database (tests, scratch projects).
    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, false, false)
    }

    fn init(mut conn: Connection, read_only: bool, as_is: bool) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        if !read_only {
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION && !as_is {
            return Err(StoreError::TooNew {
                found: version,
                supported: SCHEMA_VERSION,
            });
        }
        if as_is && version < 1 {
            return Err(StoreError::Corrupt("not a database of this program".into()));
        }
        if version < SCHEMA_VERSION && !as_is {
            if read_only {
                return Err(StoreError::Corrupt(
                    "project needs an upgrade; open it writable once".into(),
                ));
            }
            let tx = conn.transaction()?;
            for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
                tx.execute_batch(sql)?;
                tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            }
            tx.commit()?;
        }
        Ok(Self {
            conn,
            read_only,
            shared: None,
        })
    }

    /// The schema version of the database at `path`, read without opening it for use (no
    /// migration runs): below [`SCHEMA_VERSION`] it needs an upgrade (AUTO-025).
    pub fn schema_version_at(path: &Path) -> Result<i64> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// A number that changes when another connection writes to the database (ADR-0286): what
    /// was read before is out of date then.
    pub fn data_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    /// Loads every object into a fresh document, all as of one moment.
    pub fn load(&self) -> Result<Document> {
        // Otherwise another connection could write between the objects and their properties.
        let _moment = self.conn.unchecked_transaction()?;
        let mut doc = Document::new();
        let mut objs = self.conn.prepare("SELECT id, class, parent FROM objects")?;
        let rows = objs.query_map([], |r| {
            Ok((
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<Vec<u8>>>(2)?,
            ))
        })?;
        for row in rows {
            let (id, class, parent) = row?;
            doc.insert(Object {
                id: id_from(&id)?,
                class,
                parent: parent.as_deref().map(id_from).transpose()?,
                props: PropertyBag::default(),
            });
        }
        let mut props = self
            .conn
            .prepare("SELECT object_id, key, slot, value FROM props")?;
        let rows = props.query_map([], |r| {
            Ok((
                r.get::<_, Vec<u8>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for row in rows {
            let (oid, key, slot, json) = row?;
            let id = id_from(&oid)?;
            let value: Value = serde_json::from_str(&json)
                .map_err(|e| StoreError::Corrupt(format!("property {key} of {id}: {e}")))?;
            let slot = u16::try_from(slot)
                .map_err(|_| StoreError::Corrupt(format!("bad slot {slot} for {key}")))?;
            doc.get_mut(id)
                .ok_or_else(|| StoreError::Corrupt(format!("property of missing object {id}")))?
                .props
                .insert_raw(&key, slot, value);
        }
        Ok(doc)
    }

    /// Writes a committed change list in one transaction.
    pub fn write(&mut self, changes: &[Change]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for c in changes {
            write_change(&tx, c)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&mut self, key: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(v) => self.conn.execute(
                "INSERT INTO settings(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, v],
            )?,
            None => self
                .conn
                .execute("DELETE FROM settings WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    /// Properties of the first object of `class` (e.g. the project object) without loading
    /// the whole document; used for previews.
    pub fn first_object_props(&self, class: &str) -> Result<Option<PropertyBag>> {
        let id: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT id FROM objects WHERE class = ?1 LIMIT 1",
                [class],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = id else { return Ok(None) };
        let mut bag = PropertyBag::default();
        let mut stmt = self
            .conn
            .prepare("SELECT key, slot, value FROM props WHERE object_id = ?1")?;
        let rows = stmt.query_map([&id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (key, slot, json) = row?;
            if let (Ok(v), Ok(slot)) = (serde_json::from_str::<Value>(&json), u16::try_from(slot)) {
                bag.insert_raw(&key, slot, v);
            }
        }
        Ok(Some(bag))
    }

    /// Rebuilds and compacts the database file (PRJ-012 "reorganize").
    /// All stored project-layer settings as (key, value text) pairs.
    pub fn settings_rows(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM settings ORDER BY key")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Writes a consistent copy of the whole database to `target` (which must not exist).
    pub fn copy_to(&self, target: &Path) -> Result<()> {
        let target = target
            .to_str()
            .ok_or_else(|| StoreError::Corrupt(format!("unusable path {}", target.display())))?;
        self.conn.execute("VACUUM INTO ?1", params![target])?;
        Ok(())
    }

    /// Files carried inside a basic project (data-folder files keyed by relative path).
    pub fn basic_files(&self) -> Result<Vec<(String, Vec<u8>)>> {
        if !self.has_basic_files()? {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .conn
            .prepare("SELECT path, data FROM basic_files ORDER BY path")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The paths of [`ProjectDb::basic_files`], for files too large to read together.
    pub fn basic_paths(&self) -> Result<Vec<String>> {
        if !self.has_basic_files()? {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM basic_files ORDER BY path")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One file carried inside a basic project, if present.
    pub fn basic_file(&self, path: &str) -> Result<Option<Vec<u8>>> {
        if !self.has_basic_files()? {
            return Ok(None);
        }
        Ok(self
            .conn
            .query_row(
                "SELECT data FROM basic_files WHERE path = ?1",
                params![path],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn has_basic_files(&self) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'basic_files')",
            [],
            |r| r.get(0),
        )?)
    }

    /// Removes embedded file `path`, if there is one.
    pub fn remove_basic_file(&mut self, path: &str) -> Result<()> {
        if self.has_basic_files()? {
            self.conn
                .execute("DELETE FROM basic_files WHERE path = ?1", params![path])?;
        }
        Ok(())
    }

    /// Adds a file to a basic project (see [`ProjectDb::basic_files`]).
    pub fn add_basic_file(&mut self, path: &str, data: &[u8]) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS basic_files (path TEXT PRIMARY KEY, data BLOB NOT NULL)",
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO basic_files (path, data) VALUES (?1, ?2)",
            params![path, data],
        )?;
        Ok(())
    }

    /// Removes objects whose parent no longer exists, and their descendants (PRJ-012
    /// advanced reorganization). Returns how many were removed.
    pub fn remove_orphans(&mut self) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut removed = 0;
        loop {
            // Properties go with their objects (ON DELETE CASCADE).
            let n = tx.execute(
                "DELETE FROM objects WHERE parent IS NOT NULL
                 AND parent NOT IN (SELECT id FROM objects)",
                [],
            )?;
            if n == 0 {
                break;
            }
            removed += n;
        }
        tx.commit()?;
        Ok(removed)
    }

    /// What SQLite's integrity check finds wrong (empty when the database is sound).
    pub fn integrity_problems(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("PRAGMA integrity_check")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|r| r != "ok")
            .collect())
    }

    /// Refreshes the query planner's statistics, then compacts the file (PART-005: Optimize
    /// database).
    pub fn optimize(&mut self) -> Result<()> {
        self.conn.execute_batch("ANALYZE; PRAGMA optimize;")?;
        self.vacuum()
    }

    /// Compacts the file. In WAL mode VACUUM writes the compacted pages to the log; the
    /// checkpoint moves them into the file and truncates both (HLIB-011: the file shrinks).
    pub fn vacuum(&mut self) -> Result<()> {
        self.conn
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}

fn id_from(bytes: &[u8]) -> Result<ObjectId> {
    let arr: [u8; 16] = bytes
        .try_into()
        .map_err(|_| StoreError::Corrupt("object id is not 16 bytes".into()))?;
    Ok(ObjectId(seized_core::uuid::Uuid::from_bytes(arr)))
}

fn idb(id: ObjectId) -> Vec<u8> {
    id.0.as_bytes().to_vec()
}

fn json(v: &Value) -> Result<String> {
    serde_json::to_string(v).map_err(|e| StoreError::Corrupt(e.to_string()))
}

fn write_change(tx: &Transaction<'_>, c: &Change) -> Result<()> {
    match c {
        Change::Insert(obj) => {
            tx.execute(
                "INSERT INTO objects(id, class, parent) VALUES (?1, ?2, ?3)",
                params![idb(obj.id), obj.class, obj.parent.map(idb)],
            )?;
            let mut ins = tx.prepare_cached(
                "INSERT INTO props(object_id, key, slot, value) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (key, slot, value) in obj.props.iter() {
                ins.execute(params![idb(obj.id), key, slot, json(value)?])?;
            }
        }
        Change::Remove(id) => {
            tx.execute("DELETE FROM objects WHERE id = ?1", [idb(*id)])?;
        }
        Change::SetProp {
            id,
            key,
            slot,
            value,
        } => match value {
            Some(v) => {
                tx.execute(
                    "INSERT INTO props(object_id, key, slot, value) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(object_id, key, slot) DO UPDATE SET value = excluded.value",
                    params![idb(*id), key, slot, json(v)?],
                )?;
            }
            None => {
                tx.execute(
                    "DELETE FROM props WHERE object_id = ?1 AND key = ?2 AND slot = ?3",
                    params![idb(*id), key, slot],
                )?;
            }
        },
        Change::SetParent { id, parent } => {
            tx.execute(
                "UPDATE objects SET parent = ?2 WHERE id = ?1",
                params![idb(*id), parent.map(idb)],
            )?;
        }
    }
    Ok(())
}

impl ChangeSink for ProjectDb {
    fn persist(&mut self, unit: &Unit<'_>) -> std::result::Result<(), SinkError> {
        if self.read_only {
            return Err(SinkError::Storage("project is open read-only".into()));
        }
        if self.shared.is_some() {
            return self.persist_shared(unit);
        }
        self.write(unit.applied)
            .map_err(|e| SinkError::Storage(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::command::Session;
    use seized_core::props::{PropertyRegistry, class};
    use seized_core::units::{Quantity, UnitGroup};
    use seized_core::value::{Lang, MlText};

    fn sample_page(parent: ObjectId, name: &str) -> Object {
        let mut p = Object::new(class::PAGE);
        p.parent = Some(parent);
        p.props.insert_raw("page_name", 0, Value::Text(name.into()));
        p.props.insert_raw(
            "page_description",
            0,
            Value::MlText(MlText::single(Lang::new("en"), "Motor M1")),
        );
        p.props.insert_raw(
            "grid",
            0,
            Value::Quantity(Quantity::in_base(UnitGroup::Length, 4.0)),
        );
        p.props.insert_raw(
            "supplementary_field",
            7,
            Value::MlText(MlText::single(Lang::new("de"), "x")),
        );
        p
    }

    fn session_on(path: &Path) -> Session {
        Session::new(Document::new(), PropertyRegistry::builtin())
            .with_sink(Box::new(ProjectDb::create(path).unwrap()))
    }

    #[test]
    fn a_project_is_lowered_to_an_older_format_and_raised_again() {
        // CLD-032: the copy for an older version has the older format; opened again it is
        // migrated up with nothing of its content lost.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("p.db");
        let page = Object::new(class::PROJECT);
        let id = page.id;
        ProjectDb::create(&path)
            .unwrap()
            .write(&[Change::Insert(page)])
            .unwrap();
        assert_eq!(older_formats(), vec![1]);
        downgrade(&path, 1).unwrap();
        assert_eq!(ProjectDb::schema_version_at(&path).unwrap(), 1);
        assert!(downgrade(&path, 1).is_err(), "only from the current format");
        let db = ProjectDb::open(&path, false).unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
        assert!(db.load().unwrap().get(id).is_some());
        assert!(downgrade(&path, 0).is_err());
    }

    #[test]
    fn save_load_round_trip_through_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.db");
        let mut s = session_on(&path);
        let proj = Object::new(class::PROJECT);
        let pid = proj.id;
        s.commit("Create project", vec![Change::Insert(proj)])
            .unwrap();
        let p1 = sample_page(pid, "1");
        let p1_id = p1.id;
        s.commit(
            "Create page",
            vec![Change::Insert(p1), Change::Insert(sample_page(pid, "2"))],
        )
        .unwrap();
        s.commit(
            "Rename",
            vec![Change::set(p1_id, "page_name", Value::Text("1.a".into()))],
        )
        .unwrap();
        // Page content (ADR-0007): geometry is one stored value.
        let (_, line) = seized_core::graphics::new_element(
            p1_id,
            seized_geom::Shape::polyline(
                vec![seized_geom::pt(0.0, 0.0), seized_geom::pt(10.0, 5.5)],
                true,
            ),
        );
        s.commit("Draw", vec![line]).unwrap();
        let expected = s.doc.clone();
        drop(s);

        let db = ProjectDb::open(&path, true).unwrap();
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
        let loaded = db.load().unwrap();
        assert_eq!(loaded, expected);
        assert_eq!(loaded.get(p1_id).unwrap().text("page_name"), "1.a");
    }

    #[test]
    fn undo_is_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.db");
        let mut s = session_on(&path);
        let proj = Object::new(class::PROJECT);
        let pid = proj.id;
        s.commit("Create", vec![Change::Insert(proj)]).unwrap();
        let page = sample_page(pid, "1");
        let page_id = page.id;
        s.commit("Add", vec![Change::Insert(page)]).unwrap();
        s.commit("Delete", vec![Change::Remove(page_id)]).unwrap();
        s.undo().unwrap(); // page restored with all properties
        drop(s);
        let doc = ProjectDb::open(&path, true).unwrap().load().unwrap();
        let page = doc.get(page_id).expect("restored page persisted");
        assert_eq!(page.props.len(), 4);
    }

    #[test]
    fn read_only_refuses_writes_and_settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.db");
        let mut db = ProjectDb::create(&path).unwrap();
        db.set_setting("page.subpage_mode", Some("lower")).unwrap();
        assert_eq!(
            db.setting("page.subpage_mode").unwrap().as_deref(),
            Some("lower")
        );
        db.set_setting("page.subpage_mode", None).unwrap();
        assert_eq!(db.setting("page.subpage_mode").unwrap(), None);
        drop(db);
        let mut ro = ProjectDb::open(&path, true).unwrap();
        let doc = Document::new();
        let unit = seized_core::command::Unit {
            doc: &doc,
            applied: &[],
            inverse: &[],
            kind: seized_core::command::UnitKind::Edit,
        };
        assert!(ro.persist(&unit).is_err());
    }

    #[test]
    fn rejects_newer_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.db");
        drop(ProjectDb::create(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        assert!(matches!(
            ProjectDb::open(&path, false),
            Err(StoreError::TooNew { found: 99, .. })
        ));
    }

    #[test]
    fn a_database_is_read_as_it_was_at_one_moment() {
        // Another connection adds and removes objects with properties meanwhile.
        use std::sync::atomic::{AtomicBool, Ordering};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("p.db");
        let mut writer = ProjectDb::create(&path).unwrap();
        let reader = ProjectDb::open(&path, false).unwrap();
        let done = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let mut o = Object::new("function");
                    for k in 0..20 {
                        o.props.insert_raw("text", k, Value::Int(1));
                    }
                    let id = o.id;
                    writer.write(&[Change::Insert(o)]).unwrap();
                    writer.write(&[Change::Remove(id)]).unwrap();
                }
            });
            let read: Vec<_> = (0..2000).map(|_| reader.load()).collect();
            done.store(true, Ordering::Relaxed);
            for doc in read {
                let doc = doc.unwrap();
                assert!(doc.iter().all(|o| o.props.iter().count() == 20));
            }
        });
    }
}
