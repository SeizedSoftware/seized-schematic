//! The project generator's library store (T12.1, ADR-0210; spec BLD-003, BLD-005): a SQLite
//! file of its own holding libraries, each with its settings and editing version in one row and
//! its numbered versions in rows of their own, written once (only the published flag changes).

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use seized_core::bld::{Content, Library, Settings, Version};

use crate::{Result, StoreError};

/// What marks a SQLite file as a generator library store.
const FORMAT: &str = "seized-generator-libraries";
const VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS library (
    name TEXT PRIMARY KEY,
    description TEXT NOT NULL DEFAULT '',
    settings TEXT NOT NULL,
    editing TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS version (
    library TEXT NOT NULL REFERENCES library(name) ON DELETE CASCADE ON UPDATE CASCADE,
    number INTEGER NOT NULL,
    published INTEGER NOT NULL,
    settings TEXT NOT NULL,
    content TEXT NOT NULL,
    PRIMARY KEY (library, number)
);
";

fn json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| StoreError::Corrupt(e.to_string()))
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| StoreError::Corrupt(e.to_string()))
}

/// What marks a library file (BLD-006).
const FILE_FORMAT: &str = "seized-generator-library";

/// What a library file holds.
#[derive(serde::Serialize, serde::Deserialize)]
struct LibraryFile {
    format: String,
    version: i64,
    library: Library,
}

/// Library `lib` as a library file.
pub(crate) fn library_text(lib: &Library) -> Result<String> {
    json(&LibraryFile {
        format: FILE_FORMAT.into(),
        version: VERSION,
        library: lib.clone(),
    })
}

/// The library in library file `text`.
pub(crate) fn read_library(text: &str) -> Result<Library> {
    let file: LibraryFile = parse(text)?;
    if file.format != FILE_FORMAT {
        return Err(StoreError::Corrupt(
            "This is no generator library file".into(),
        ));
    }
    if file.version > VERSION {
        return Err(StoreError::TooNew {
            found: file.version,
            supported: VERSION,
        });
    }
    Ok(file.library)
}

/// What a library file carries (BLD-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    /// The editing state, no versions.
    Editing,
    AllVersions,
    /// One version, also as the editing state.
    Version(u32),
}

/// An open library store.
pub struct LibraryStore {
    conn: Connection,
}

impl LibraryStore {
    /// Opens store `path`, creating it when it does not exist.
    pub fn open(path: &Path) -> Result<LibraryStore> {
        let fresh = !path.exists();
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        if fresh {
            conn.execute_batch(SCHEMA)?;
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('format', ?1), ('version', ?2)",
                params![FORMAT, VERSION.to_string()],
            )?;
        }
        let format: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'format'", [], |r| {
                r.get(0)
            })
            .optional()
            .unwrap_or(None);
        if format.as_deref() != Some(FORMAT) {
            return Err(StoreError::Corrupt(format!(
                "{} is no generator library store",
                path.display()
            )));
        }
        let version: i64 = conn
            .query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| {
                r.get::<_, String>(0)
            })?
            .parse()
            .unwrap_or(0);
        if version > VERSION {
            return Err(StoreError::TooNew {
                found: version,
                supported: VERSION,
            });
        }
        Ok(LibraryStore { conn })
    }

    /// The libraries' names, sorted.
    pub fn names(&self) -> Result<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT name FROM library ORDER BY name")?;
        let names = st
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;
        Ok(names)
    }

    /// Creates library `name` (BLD-003); refused when one of that name exists.
    pub fn create(&self, name: &str) -> Result<Library> {
        let lib = Library::new(name).map_err(StoreError::Corrupt)?;
        if self.load(&lib.name)?.is_some() {
            return Err(StoreError::Corrupt(format!(
                "A library named {} exists",
                lib.name
            )));
        }
        self.conn.execute(
            "INSERT INTO library (name, description, settings, editing) VALUES (?1, ?2, ?3, ?4)",
            params![
                lib.name,
                lib.description,
                json(&lib.settings)?,
                json(&lib.editing)?
            ],
        )?;
        Ok(lib)
    }

    /// Library `name` with all its versions.
    pub fn load(&self, name: &str) -> Result<Option<Library>> {
        let row: Option<(String, String, String, String)> = self
            .conn
            .query_row(
                "SELECT name, description, settings, editing FROM library WHERE name = ?1",
                params![name],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((name, description, settings, editing)) = row else {
            return Ok(None);
        };
        let mut st = self.conn.prepare(
            "SELECT number, published, settings, content FROM version WHERE library = ?1 ORDER BY number",
        )?;
        let rows = st
            .query_map(params![name], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut versions = Vec::new();
        for (number, published, s, c) in rows {
            versions.push(Version {
                number: u32::try_from(number).map_err(|e| StoreError::Corrupt(e.to_string()))?,
                published,
                settings: parse::<Settings>(&s)?,
                content: parse::<Content>(&c)?,
            });
        }
        Ok(Some(Library {
            name,
            description,
            settings: parse(&settings)?,
            editing: parse(&editing)?,
            versions,
        }))
    }

    /// Writes library `lib` back under `previous`, its name before any rename: its settings,
    /// editing version and the published flags; versions new since it was loaded are added,
    /// versions it no longer holds are deleted. A version's content is never rewritten.
    pub fn save(&mut self, previous: &str, lib: &Library) -> Result<()> {
        let tx = self.conn.transaction()?;
        let n = tx.execute(
            "UPDATE library SET name = ?1, description = ?2, settings = ?3, editing = ?4 WHERE name = ?5",
            params![
                lib.name,
                lib.description,
                json(&lib.settings)?,
                json(&lib.editing)?,
                previous
            ],
        )?;
        if n == 0 {
            return Err(StoreError::Corrupt(format!(
                "There is no library {previous}"
            )));
        }
        let kept: Vec<i64> = lib.versions.iter().map(|v| i64::from(v.number)).collect();
        let stored: Vec<i64> = {
            let mut st = tx.prepare("SELECT number FROM version WHERE library = ?1")?;
            st.query_map(params![lib.name], |r| r.get(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };
        for n in &stored {
            if !kept.contains(n) {
                tx.execute(
                    "DELETE FROM version WHERE library = ?1 AND number = ?2",
                    params![lib.name, n],
                )?;
            }
        }
        for v in &lib.versions {
            if stored.contains(&i64::from(v.number)) {
                tx.execute(
                    "UPDATE version SET published = ?3 WHERE library = ?1 AND number = ?2",
                    params![lib.name, v.number, v.published],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO version (library, number, published, settings, content) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![lib.name, v.number, v.published, json(&v.settings)?, json(&v.content)?],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Library `name` as a library file (BLD-006): without versions (the editing state), with
    /// all of them, or with one version only (also its editing state).
    pub fn export(&self, name: &str, what: Export) -> Result<String> {
        let mut lib = self
            .load(name)?
            .ok_or_else(|| StoreError::Corrupt(format!("There is no library {name}")))?;
        match what {
            Export::Editing => lib.versions.clear(),
            Export::AllVersions => {}
            Export::Version(n) => {
                let v = lib
                    .versions
                    .iter()
                    .find(|v| v.number == n)
                    .cloned()
                    .ok_or_else(|| StoreError::Corrupt(format!("{name} has no version {n}")))?;
                lib.settings = v.settings.clone();
                lib.editing = v.content.clone();
                lib.versions = vec![v];
            }
        }
        library_text(&lib)
    }

    /// Creates the library library file `text` holds, with its versions (BLD-006); refused
    /// when the store has one of that name. The library imported.
    pub fn import(&mut self, text: &str) -> Result<Library> {
        let lib = read_library(text)?;
        self.add(&lib)?;
        Ok(lib)
    }

    /// Adds library `lib` with its versions; refused when the store has one of that name.
    pub fn add(&mut self, lib: &Library) -> Result<()> {
        self.create(&lib.name)?;
        self.save(&lib.name, lib)
    }

    /// The diagnostic report of library `name` (BLD-007), for a library that does not open:
    /// each of its stored parts, and what is wrong with any that cannot be read.
    pub fn report(&self, name: &str) -> Result<String> {
        let row: Option<(String, String, String)> = self
            .conn
            .query_row(
                "SELECT description, settings, editing FROM library WHERE name = ?1",
                params![name],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((description, settings, editing)) = row else {
            return Err(StoreError::Corrupt(format!("There is no library {name}")));
        };
        let check = |what: &str, r: std::result::Result<(), String>| match r {
            Ok(()) => format!("{what}: ok\n"),
            Err(e) => format!("{what}: DAMAGED: {e}\n"),
        };
        let reads = |text: &str, settings: bool| -> std::result::Result<(), String> {
            if settings {
                serde_json::from_str::<Settings>(text).map(drop)
            } else {
                serde_json::from_str::<Content>(text).map(drop)
            }
            .map_err(|e| e.to_string())
        };
        let mut out = format!(
            "Generator library report\nLibrary: {name}\nDescription: {description}\nStore format version: {VERSION}\n"
        );
        out.push_str(&check("Settings", reads(&settings, true)));
        out.push_str(&check("Editing version", reads(&editing, false)));
        let mut st = self.conn.prepare(
            "SELECT number, published, settings, content FROM version WHERE library = ?1 ORDER BY number",
        )?;
        let rows = st
            .query_map(params![name], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (n, published, s, c) in rows {
            let state = if published {
                "published"
            } else {
                "unpublished"
            };
            out.push_str(&check(
                &format!("Version {n} ({state}), settings"),
                reads(&s, true),
            ));
            out.push_str(&check(
                &format!("Version {n} ({state}), content"),
                reads(&c, false),
            ));
        }
        Ok(out)
    }

    /// Deletes library `name` with all its versions once `typed` is its exact name (BLD-003).
    pub fn delete(&self, name: &str, typed: &str) -> Result<()> {
        let lib = self
            .load(name)?
            .ok_or_else(|| StoreError::Corrupt(format!("There is no library {name}")))?;
        lib.confirms_delete(typed).map_err(StoreError::Corrupt)?;
        self.conn
            .execute("DELETE FROM library WHERE name = ?1", params![name])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::bld::{Pick, Role, Typical, TypicalKind};

    #[test]
    fn a_library_file_with_versions_reproduces_every_version() {
        // BLD-006 AC: exported with versions, imported into an empty store.
        let dir = tempfile::tempdir().unwrap();
        let mut s = LibraryStore::open(&dir.path().join("a.sbld")).unwrap();
        let mut lib = s.create("Pumps").unwrap();
        lib.description = "Pump skids".into();
        lib.publish();
        lib.editing
            .typicals
            .push(Typical::new(TypicalKind::Macro, "P1"));
        lib.publish();
        lib.set_published(1, false).unwrap();
        s.save("Pumps", &lib).unwrap();
        let lib = s.load("Pumps").unwrap().unwrap();
        let all = s.export("Pumps", Export::AllVersions).unwrap();
        let mut empty = LibraryStore::open(&dir.path().join("b.sbld")).unwrap();
        empty.import(&all).unwrap();
        assert_eq!(empty.load("Pumps").unwrap().unwrap(), lib);
        assert!(empty.import(&all).is_err(), "the name is taken");
        // Without versions; one version.
        let mut other = LibraryStore::open(&dir.path().join("c.sbld")).unwrap();
        other
            .import(&s.export("Pumps", Export::Editing).unwrap())
            .unwrap();
        assert!(other.load("Pumps").unwrap().unwrap().versions.is_empty());
        let one = s.export("Pumps", Export::Version(1)).unwrap();
        s.delete("Pumps", "Pumps").unwrap();
        s.import(&one).unwrap();
        let back = s.load("Pumps").unwrap().unwrap();
        assert_eq!(back.versions.len(), 1);
        assert!(back.editing.typicals.is_empty(), "version 1 had no typical");
        assert!(s.export("Pumps", Export::Version(9)).is_err());
        assert!(s.import("{}").is_err());
    }

    #[test]
    fn the_report_names_what_is_damaged() {
        // BLD-007: a library that does not open.
        let dir = tempfile::tempdir().unwrap();
        let mut s = LibraryStore::open(&dir.path().join("a.sbld")).unwrap();
        let mut lib = s.create("Pumps").unwrap();
        lib.publish();
        s.save("Pumps", &lib).unwrap();
        s.conn
            .execute(
                "UPDATE version SET content = '{\"typicals\": 3}' WHERE number = 1",
                [],
            )
            .unwrap();
        assert!(s.load("Pumps").is_err());
        let r = s.report("Pumps").unwrap();
        assert!(r.contains("Editing version: ok"), "{r}");
        assert!(r.contains("Version 1 (published), content: DAMAGED"), "{r}");
        assert!(s.report("None").is_err());
    }

    #[test]
    fn libraries_and_their_versions_survive_the_store() {
        // BLD-003, BLD-005: created, published, renamed, unpublished, deleted, reopened.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("generator.sbld");
        let mut s = LibraryStore::open(&path).unwrap();
        let mut lib = s.create("Pumps").unwrap();
        assert!(s.create("Pumps").is_err(), "names are unique");
        lib.editing
            .typicals
            .push(Typical::new(TypicalKind::Macro, "Pump"));
        lib.publish();
        s.save("Pumps", &lib).unwrap();
        // Editing after publishing changes the editing version only.
        lib.editing.typicals.clear();
        lib.publish();
        lib.set_published(1, false).unwrap();
        lib.rename("Pump stations").unwrap();
        s.save("Pumps", &lib).unwrap();
        drop(s);
        let mut s = LibraryStore::open(&path).unwrap();
        assert_eq!(s.names().unwrap(), ["Pump stations"]);
        let mut back = s.load("Pump stations").unwrap().unwrap();
        assert_eq!(back, lib);
        assert_eq!(back.visible(Role::User), [Pick::Numbered(2)]);
        assert_eq!(
            back.open(Pick::Numbered(1), Role::Designer)
                .unwrap()
                .1
                .typicals
                .len(),
            1
        );
        // An unpublished version deleted is gone from the file.
        back.delete_version(1).unwrap();
        s.save("Pump stations", &back).unwrap();
        assert_eq!(s.load("Pump stations").unwrap().unwrap().versions.len(), 1);
        // Deleting the library needs its exact name.
        assert!(s.delete("Pump stations", "pump stations").is_err());
        s.delete("Pump stations", "Pump stations").unwrap();
        assert!(s.names().unwrap().is_empty());
    }

    #[test]
    fn another_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("other.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE meta (key TEXT, value TEXT);")
            .unwrap();
        assert!(LibraryStore::open(&path).is_err());
    }
}
