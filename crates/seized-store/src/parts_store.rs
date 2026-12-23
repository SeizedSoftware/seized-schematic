//! The central parts database file (T5.1, ADR-0064; spec PART-001, PART-002): a SQLite file in
//! the schema of a project database, its objects a `parts_database` root with the part variants
//! and address records under it. Opened as a [`Session`] whose commits write through, as a
//! project is.

use std::path::Path;

use seized_core::command::{Change, Session};
use seized_core::object::ObjectId;
use seized_core::parts;
use seized_core::props::PropertyRegistry;

use crate::{ProjectDb, Result, StoreError};

/// The file extension of parts databases.
pub const EXTENSION: &str = "spdb";

/// An open parts database: its session and its root.
pub struct PartsDb {
    pub session: Session,
    pub root: ObjectId,
}

impl PartsDb {
    /// Creates parts database `path` named `name` (PART-002: create a new native database).
    pub fn create(path: &Path, name: &str) -> Result<PartsDb> {
        let mut db = ProjectDb::create(path)?;
        let root = parts::new_database(name);
        let id = root.id;
        db.write(&[Change::Insert(root)])?;
        let doc = db.load()?;
        Ok(PartsDb {
            session: Session::new(doc, PropertyRegistry::standard())
                .with_sink(Box::new(db))
                .with_rules(Box::new(parts::Stamped::system())),
            root: id,
        })
    }

    /// Opens parts database `path`; refused when the file is a database of something else.
    pub fn open(path: &Path, read_only: bool) -> Result<PartsDb> {
        let mut p = Self::from_db(path, ProjectDb::open(path, read_only)?)?;
        p.session.read_only = read_only;
        Ok(p)
    }

    fn from_db(path: &Path, db: ProjectDb) -> Result<PartsDb> {
        let doc = db.load()?;
        let root = doc
            .of_class(parts::DATABASE_CLASS)
            .find(|o| o.parent.is_none())
            .map(|o| o.id)
            .ok_or_else(|| {
                StoreError::Corrupt(format!("{} is not a parts database", path.display()))
            })?;
        Ok(PartsDb {
            session: Session::new(doc, PropertyRegistry::standard())
                .with_sink(Box::new(db))
                .with_rules(Box::new(parts::Stamped::system())),
            root,
        })
    }

    /// The file beside parts database `path` that says its editor is open (NEWS-002): left
    /// behind by an abnormal end.
    pub fn editing_marker(path: &Path) -> std::path::PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(".editing");
        std::path::PathBuf::from(name)
    }

    /// Whether parts database `path` is of an older format (NEWS-001): opening it for editing
    /// asks to upgrade it first.
    pub fn needs_upgrade(path: &Path) -> Result<bool> {
        Ok(ProjectDb::schema_version_at(path)? < crate::SCHEMA_VERSION)
    }

    /// Opens parts database `path` for viewing only, as it is, whatever its format (NEWS-001:
    /// "No" to the upgrade): parts can be selected from it, not edited.
    pub fn open_for_viewing(path: &Path) -> Result<PartsDb> {
        let db = ProjectDb::open_outdated(path)?;
        let mut p = Self::from_db(path, db)?;
        p.session.read_only = true;
        Ok(p)
    }

    /// Upgrades parts database `path` to this format (NEWS-001: "Yes"), keeping the old file
    /// beside it as `<file>.v<n>.bak`. Returns the back-up's path.
    pub fn upgrade(path: &Path) -> Result<std::path::PathBuf> {
        let version = ProjectDb::schema_version_at(path)?;
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".v{version}.bak"));
        let backup = std::path::PathBuf::from(name);
        std::fs::copy(path, &backup).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        drop(ProjectDb::open(path, false)?);
        Ok(backup)
    }

    /// Optimize database (PART-005) on file `path`: fresh statistics for the `(key)` index the
    /// filters use, and a compacted file. Runs on a connection of its own; the open session
    /// is idle meanwhile.
    pub fn optimize(path: &Path) -> Result<()> {
        ProjectDb::open(path, false)?.optimize()
    }

    /// Writes what parts database `path` holds in its write-ahead log into the file itself, so
    /// the file alone is the database (ADR-0149: the local copy of a cloud database is compared
    /// and uploaded by its file). Safe while a session has it open.
    pub fn checkpoint(path: &Path) -> Result<()> {
        let conn = rusqlite::Connection::open(path)?;
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// The database's name, as the parts editor's title shows it (PART-001).
    pub fn name(&self) -> String {
        self.session
            .doc
            .get(self.root)
            .map(|o| o.text("parts_db.database_name").to_string())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::value::Value;

    #[test]
    fn a_parts_database_keeps_its_parts_across_opening() {
        // PART-001, PART-002 acceptance: create a native database, store parts, open it again
        // (and another one): the parts and the name come back.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(format!("Company.{EXTENSION}"));
        let mut db = PartsDb::create(&path, "Company").unwrap();
        let (id, c) = parts::new_part(&db.session.doc, db.root, "SIE.3RT2015", "1").unwrap();
        db.session.commit("part", vec![c]).unwrap();
        db.session
            .commit(
                "type",
                vec![Change::set(
                    id,
                    "part.type_number",
                    Value::Text("3RT2015-1BB41".into()),
                )],
            )
            .unwrap();
        drop(db);
        let again = PartsDb::open(&path, false).unwrap();
        assert_eq!(again.name(), "Company");
        let p = parts::find(&again.session.doc, "SIE.3RT2015", "1").unwrap();
        assert_eq!(p.text("part.type_number"), "3RT2015-1BB41");
        assert!(PartsDb::create(&path, "Again").is_err(), "no overwriting");
        // A project database is not a parts database.
        let other = tmp.path().join("project.db");
        drop(ProjectDb::create(&other).unwrap());
        assert!(PartsDb::open(&other, true).is_err());
    }

    #[test]
    fn an_older_parts_database_is_viewed_as_it_is_or_upgraded_with_a_back_up() {
        // NEWS-001: "No" reads it without changing it; "Yes" upgrades it and keeps the old
        // file.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(format!("Old.{EXTENSION}"));
        let mut db = PartsDb::create(&path, "Old").unwrap();
        let (_, c) = parts::new_part(&db.session.doc, db.root, "A", "").unwrap();
        db.session.commit("part", vec![c]).unwrap();
        drop(db);
        // The format before multi-user editing.
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "DROP TABLE journal; DROP TABLE locks; DROP TABLE leases; PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        assert!(PartsDb::needs_upgrade(&path).unwrap());
        let viewed = PartsDb::open_for_viewing(&path).unwrap();
        assert!(viewed.session.read_only);
        assert!(
            parts::find(&viewed.session.doc, "A", "").is_some(),
            "selectable"
        );
        drop(viewed);
        assert!(
            PartsDb::needs_upgrade(&path).unwrap(),
            "viewing changed nothing"
        );
        let backup = PartsDb::upgrade(&path).unwrap();
        assert!(backup.is_file());
        assert!(!PartsDb::needs_upgrade(&path).unwrap());
        let mut db = PartsDb::open(&path, false).unwrap();
        let (_, c) = parts::new_part(&db.session.doc, db.root, "B", "").unwrap();
        db.session.commit("editable", vec![c]).unwrap();
    }
}
