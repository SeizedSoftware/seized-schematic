//! Project management database (T1.24; spec PRJ-016, PRJ-017, PRJ-021).
//!
//! An embedded SQLite file (default `Projects.db`) listing the directories loaded into
//! project management and the projects found below them, with a copy of each project's
//! properties so the dialog can show and filter them without opening every project. SQL
//! server databases come with Phase 12.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use seized_core::value::Value;

use crate::project_file::{self, PROJECT_EXT};
use crate::{Result, StoreError};

/// File name of a new project management database.
pub const DEFAULT_FILE: &str = "Projects.db";

/// A project known to project management.
#[derive(Debug, Clone, PartialEq)]
pub struct ManagedProject {
    pub path: PathBuf,
    /// The loaded directory the project was found under.
    pub directory: PathBuf,
    /// Project properties when last read (slot 0 of each property).
    pub properties: BTreeMap<String, Value>,
}

impl ManagedProject {
    /// The project's name: its file name without extension.
    pub fn name(&self) -> String {
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

pub struct Management {
    conn: Connection,
}

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS directories (
        path TEXT PRIMARY KEY,
        below INTEGER NOT NULL DEFAULT 1
    );
    CREATE TABLE IF NOT EXISTS projects (
        path TEXT PRIMARY KEY,
        directory TEXT NOT NULL,
        properties TEXT NOT NULL
    );
";

impl Management {
    /// Creates a new database (fails if the file exists).
    pub fn create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Err(StoreError::Corrupt(format!(
                "{} already exists",
                path.display()
            )));
        }
        Self::open(path)
    }

    /// Opens a database, creating its tables if needed.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        // Databases made before directories could be loaded without their subdirectories.
        let below: bool = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('directories') WHERE name = 'below'",
            [],
            |r| r.get(0),
        )?;
        if !below {
            conn.execute(
                "ALTER TABLE directories ADD COLUMN below INTEGER NOT NULL DEFAULT 1",
                [],
            )?;
        }
        Ok(Self { conn })
    }

    /// Loaded directories, sorted.
    pub fn directories(&self) -> Result<Vec<PathBuf>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM directories ORDER BY path")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows
            .collect::<std::result::Result<Vec<_>, _>>()?
            .into_iter()
            .map(PathBuf::from)
            .collect())
    }

    /// Loads a directory (PRJ-017): with `below` every project below it, at any depth, else
    /// only those in it. Refused when that is none. Returns how many projects were found.
    pub fn load_directory(&mut self, dir: &Path, below: bool) -> Result<usize> {
        let found = find_projects(dir, below)?;
        if found.is_empty() {
            return Err(StoreError::Corrupt(format!(
                "{} contains no project",
                dir.display()
            )));
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO directories (path, below) VALUES (?1, ?2)",
            params![key(dir), below],
        )?;
        for p in &found {
            tx.execute(
                "INSERT OR REPLACE INTO projects (path, directory, properties) VALUES (?1, ?2, ?3)",
                params![key(p), key(dir), properties_json(p)],
            )?;
        }
        tx.commit()?;
        Ok(found.len())
    }

    /// Re-reads every loaded directory (PRJ-021 "Update data"): new projects appear, deleted
    /// ones go, properties are refreshed.
    pub fn update(&mut self) -> Result<()> {
        let dirs = self.directories()?;
        self.conn.execute("DELETE FROM projects", [])?;
        for d in dirs {
            let below = self.conn.query_row(
                "SELECT below FROM directories WHERE path = ?1",
                params![d.to_string_lossy()],
                |r| r.get(0),
            )?;
            if d.is_dir() && !find_projects(&d, below)?.is_empty() {
                self.load_directory(&d, below)?;
            } else {
                self.conn
                    .execute("DELETE FROM directories WHERE path = ?1", params![key(&d)])?;
            }
        }
        Ok(())
    }

    /// Adds one project (created, copied or moved by project management) under the loaded
    /// directory that contains it; does nothing when none does.
    pub fn add_project(&mut self, path: &Path) -> Result<()> {
        let Some(dir) = self
            .directories()?
            .into_iter()
            .filter(|d| path.starts_with(d))
            .max_by_key(|d| d.as_os_str().len())
        else {
            return Ok(());
        };
        self.conn.execute(
            "INSERT OR REPLACE INTO projects (path, directory, properties) VALUES (?1, ?2, ?3)",
            params![key(path), key(&dir), properties_json(path)],
        )?;
        Ok(())
    }

    /// Forgets projects (PRJ-017 "Remove from project management"; files stay).
    pub fn remove_projects(&mut self, paths: &[PathBuf]) -> Result<()> {
        for p in paths {
            self.conn
                .execute("DELETE FROM projects WHERE path = ?1", params![key(p)])?;
        }
        Ok(())
    }

    /// Forgets a loaded directory and every project found below it.
    pub fn remove_directory(&mut self, dir: &Path) -> Result<()> {
        self.conn.execute(
            "DELETE FROM projects WHERE directory = ?1",
            params![key(dir)],
        )?;
        self.conn
            .execute("DELETE FROM directories WHERE path = ?1", params![key(dir)])?;
        Ok(())
    }

    /// Every managed project, sorted by path.
    pub fn projects(&self) -> Result<Vec<ManagedProject>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, directory, properties FROM projects ORDER BY path")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (path, directory, props) = row?;
            out.push(ManagedProject {
                path: path.into(),
                directory: directory.into(),
                properties: serde_json::from_str(&props).unwrap_or_default(),
            });
        }
        Ok(out)
    }

    /// One project, if managed.
    pub fn project(&self, path: &Path) -> Result<Option<ManagedProject>> {
        let row = self
            .conn
            .query_row(
                "SELECT directory, properties FROM projects WHERE path = ?1",
                params![key(path)],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        Ok(row.map(|(directory, props)| ManagedProject {
            path: path.to_path_buf(),
            directory: directory.into(),
            properties: serde_json::from_str(&props).unwrap_or_default(),
        }))
    }

    /// Load project information (PRJ-021): the projects a project list (as "Output project
    /// list" writes it) names join project management with the properties read from their
    /// files, under the directory the list gives them; listed projects missing on disk are
    /// left out. Returns how many were loaded.
    pub fn load_project_list_xml(&mut self, xml: &str) -> Result<usize> {
        let doc = roxmltree::Document::parse(xml)
            .map_err(|e| StoreError::Corrupt(format!("not a project list: {e}")))?;
        if doc.root_element().tag_name().name() != "projects" {
            return Err(StoreError::Corrupt("not a project list".into()));
        }
        let listed: Vec<(PathBuf, PathBuf)> = doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("project"))
            .filter_map(|n| {
                let path = PathBuf::from(n.attribute("path")?);
                let dir = n
                    .attribute("directory")
                    .map(PathBuf::from)
                    .or_else(|| path.parent().map(Path::to_path_buf))?;
                Some((path, dir))
            })
            .filter(|(p, _)| p.is_file())
            .collect();
        let tx = self.conn.transaction()?;
        for (path, dir) in &listed {
            tx.execute(
                "INSERT OR IGNORE INTO directories (path) VALUES (?1)",
                params![key(dir)],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO projects (path, directory, properties) VALUES (?1, ?2, ?3)",
                params![key(path), key(dir), properties_json(path)],
            )?;
        }
        tx.commit()?;
        Ok(listed.len())
    }

    /// The list of all managed projects as XML (PRJ-021 "Output project list").
    pub fn project_list_xml(&self) -> Result<String> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<projects>\n");
        for p in self.projects()? {
            out.push_str(&format!(
                "  <project name=\"{}\" path=\"{}\" directory=\"{}\">\n",
                xml_escape(&p.name()),
                xml_escape(&p.path.to_string_lossy()),
                xml_escape(&p.directory.to_string_lossy())
            ));
            for (k, v) in &p.properties {
                let text = match v {
                    Value::Text(t) => t.clone(),
                    Value::MlText(m) => m.0.values().next().cloned().unwrap_or_default(),
                    other => serde_json::to_string(other).unwrap_or_default(),
                };
                out.push_str(&format!(
                    "    <property key=\"{}\">{}</property>\n",
                    xml_escape(k),
                    xml_escape(&text)
                ));
            }
            out.push_str("  </project>\n");
        }
        out.push_str("</projects>\n");
        Ok(out)
    }
}

/// Every project file below `dir`, at any depth, sorted. Data folders are not searched.
pub fn find_projects(dir: &Path, below: bool) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if below
                    && path
                        .extension()
                        .is_none_or(|e| e != project_file::DATA_DIR_EXT)
                {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|e| e == PROJECT_EXT) {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// `path` as the database stores it: without doubled or `.` parts and with the system's
/// separator, so that every spelling of a path names the same project. On Windows a path may
/// come with either separator.
fn key(path: &Path) -> String {
    let path: PathBuf = path.components().collect();
    path.to_string_lossy().into_owned()
}

/// The project's properties as JSON (empty when they cannot be read).
fn properties_json(path: &Path) -> String {
    let map: BTreeMap<String, Value> = project_file::preview(path)
        .map(|bag| {
            bag.iter()
                .filter(|(_, slot, _)| *slot == 0)
                .map(|(k, _, v)| (k.to_string(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    serde_json::to_string(&map).expect("values serialize")
}

/// `text` safe inside XML text and attribute values. Line breaks and tabs become character
/// references: a parser normalizes them to spaces in attribute values otherwise.
pub(crate) fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
        .replace('\t', "&#9;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::{FixedEnv, create};

    fn env() -> FixedEnv {
        FixedEnv {
            user: "u".into(),
            host: "h".into(),
        }
    }

    #[test]
    fn loading_a_directory_finds_nested_projects() {
        // PRJ-017 acceptance: a folder with nested projects; the tree mirrors the folders.
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("plants");
        for sub in ["north", "south/old"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        drop(create(&root.join("north"), "N1", &env()).unwrap());
        drop(create(&root.join("south/old"), "S1", &env()).unwrap());
        drop(create(&root, "Top", &env()).unwrap());
        let mut m = Management::create(&tmp.path().join(DEFAULT_FILE)).unwrap();
        assert!(
            m.load_directory(&tmp.path().join("plants/north/N1.sschdata"), true)
                .is_err(),
            "no project inside"
        );
        assert_eq!(m.load_directory(&root, true).unwrap(), 3);
        let names: Vec<String> = m
            .projects()
            .unwrap()
            .iter()
            .map(ManagedProject::name)
            .collect();
        assert_eq!(names, ["Top", "N1", "S1"], "by path");
        let p = m.project(&root.join("Top.ssch")).unwrap().unwrap();
        assert_eq!(p.directory, root);
        assert_eq!(
            p.properties.get("project_name"),
            Some(&Value::Text("Top".into())),
            "properties read without opening"
        );
        let xml = m.project_list_xml().unwrap();
        assert_eq!(xml.matches("<project ").count(), 3, "PRJ-021 list");
        assert!(xml.contains("name=\"S1\""));
        // PRJ-021: Load project information reads the list back into another management,
        // leaving out a listed project that is gone.
        let mut other = Management::create(&tmp.path().join("other.db")).unwrap();
        let gone = xml.replacen("Top.ssch", "Gone.ssch", 1);
        assert_eq!(other.load_project_list_xml(&gone).unwrap(), 2);
        assert_eq!(other.projects().unwrap().len(), 2);
        assert_eq!(other.directories().unwrap(), std::slice::from_ref(&root));
        assert!(other.load_project_list_xml("<other/>").is_err());
        // Another spelling of the path names the same project (Windows takes "/" too).
        m.add_project(&root.join("./Top.ssch")).unwrap();
        assert_eq!(m.projects().unwrap().len(), 3);
        m.remove_projects(&[root.join("./Top.ssch")]).unwrap();
        assert_eq!(m.projects().unwrap().len(), 2);
        assert!(root.join("Top.ssch").exists(), "files stay");
        m.update().unwrap();
        assert_eq!(m.projects().unwrap().len(), 3, "update finds it again");
        // Without subdirectories only the one in it; an update keeps to that.
        m.remove_directory(&root).unwrap();
        assert_eq!(m.load_directory(&root, false).unwrap(), 1);
        m.update().unwrap();
        assert_eq!(m.projects().unwrap().len(), 1);
        m.remove_directory(&root).unwrap();
        assert!(m.projects().unwrap().is_empty());
        assert!(m.directories().unwrap().is_empty());
    }
}
