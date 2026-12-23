//! Project management database (T1.24; spec PRJ-016, PRJ-017, PRJ-021).
//!
//! The directories loaded into project management and the projects found below them, with a
//! copy of each project's properties so the dialog can show and filter them without opening
//! every project. They lie in an SQLite file (default `Projects.db`) or in an SQL Server
//! database several users share (ADR-0260).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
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

/// A directory loaded into project management.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directory {
    pub path: PathBuf,
    /// Its subdirectories are searched too.
    pub below: bool,
}

/// A change of the lists.
pub(crate) enum Edit {
    PutDirectory {
        path: String,
        below: bool,
    },
    /// Forgets a directory and every project found below it.
    RemoveDirectory(String),
    PutProject {
        path: String,
        directory: String,
        properties: String,
    },
    RemoveProject(String),
    ClearProjects,
}

/// Where the lists lie.
pub(crate) trait Lists {
    /// The loaded directories, sorted by path.
    fn directories(&self) -> Result<Vec<Directory>>;
    /// Every project's path, directory and properties (JSON), sorted by path.
    fn projects(&self) -> Result<Vec<[String; 3]>>;
    /// Makes `edits`, all or none.
    fn apply(&mut self, edits: &[Edit]) -> Result<()>;
}

/// The lists in an SQLite file.
struct FileLists(Connection);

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

impl Lists for FileLists {
    fn directories(&self) -> Result<Vec<Directory>> {
        let mut stmt = self
            .0
            .prepare("SELECT path, below FROM directories ORDER BY path")?;
        let rows = stmt.query_map([], |r| {
            Ok(Directory {
                path: r.get::<_, String>(0)?.into(),
                below: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn projects(&self) -> Result<Vec<[String; 3]>> {
        let mut stmt = self
            .0
            .prepare("SELECT path, directory, properties FROM projects ORDER BY path")?;
        let rows = stmt.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn apply(&mut self, edits: &[Edit]) -> Result<()> {
        let tx = self.0.transaction()?;
        for e in edits {
            match e {
                Edit::PutDirectory { path, below } => tx.execute(
                    "INSERT OR REPLACE INTO directories (path, below) VALUES (?1, ?2)",
                    params![path, below],
                )?,
                Edit::RemoveDirectory(path) => {
                    tx.execute("DELETE FROM projects WHERE directory = ?1", [path])?;
                    tx.execute("DELETE FROM directories WHERE path = ?1", [path])?
                }
                Edit::PutProject {
                    path,
                    directory,
                    properties,
                } => tx.execute(
                    "INSERT OR REPLACE INTO projects (path, directory, properties) VALUES (?1, ?2, ?3)",
                    params![path, directory, properties],
                )?,
                Edit::RemoveProject(path) => {
                    tx.execute("DELETE FROM projects WHERE path = ?1", [path])?
                }
                Edit::ClearProjects => tx.execute("DELETE FROM projects", [])?,
            };
        }
        Ok(tx.commit()?)
    }
}

/// A project management database.
pub struct Management {
    lists: Box<dyn Lists>,
}

impl Management {
    /// Creates a new database file (fails if it exists).
    pub fn create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Err(StoreError::Failed(format!(
                "{} already exists",
                path.display()
            )));
        }
        Self::open(path)
    }

    /// Opens a database file, creating its tables if needed.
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
        Ok(Self {
            lists: Box::new(FileLists(conn)),
        })
    }

    /// The database on `server` (PRJ-016). Nothing is connected yet: each operation is a
    /// connection of its own, as the parts database's are (ADR-0105).
    pub fn on_server(server: &crate::sql_server::Server) -> Self {
        Self {
            lists: Box::new(crate::sql_server::ServerLists(server.clone())),
        }
    }

    /// Loaded directories, sorted.
    pub fn directories(&self) -> Result<Vec<PathBuf>> {
        Ok(self
            .lists
            .directories()?
            .into_iter()
            .map(|d| d.path)
            .collect())
    }

    /// The entries of `projects` found in `dir`.
    fn found(dir: &Path, below: bool, projects: &[PathBuf]) -> Vec<Edit> {
        let directory = Edit::PutDirectory {
            path: key(dir),
            below,
        };
        std::iter::once(directory)
            .chain(projects.iter().map(|p| project_entry(p, dir)))
            .collect()
    }

    /// Loads a directory (PRJ-017): with `below` every project below it, at any depth, else
    /// only those in it. Refused when that is none. Returns how many projects were found.
    pub fn load_directory(&mut self, dir: &Path, below: bool) -> Result<usize> {
        let found = find_projects(dir, below)?;
        if found.is_empty() {
            return Err(StoreError::Failed(format!(
                "{} contains no project",
                dir.display()
            )));
        }
        self.lists.apply(&Self::found(dir, below, &found))?;
        Ok(found.len())
    }

    /// Re-reads every loaded directory (PRJ-021 "Update data"): new projects appear, deleted
    /// ones go, properties are refreshed. The directories are read before anything is
    /// changed, so that others sharing the database never see it empty.
    pub fn update(&mut self) -> Result<()> {
        let mut edits = vec![Edit::ClearProjects];
        for d in self.lists.directories()? {
            let found = find_projects(&d.path, d.below)?;
            if found.is_empty() {
                edits.push(Edit::RemoveDirectory(key(&d.path)));
            } else {
                edits.extend(Self::found(&d.path, d.below, &found));
            }
        }
        self.lists.apply(&edits)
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
        self.lists.apply(&[project_entry(path, &dir)])
    }

    /// Forgets projects (PRJ-017 "Remove from project management"; files stay).
    pub fn remove_projects(&mut self, paths: &[PathBuf]) -> Result<()> {
        let edits: Vec<Edit> = paths.iter().map(|p| Edit::RemoveProject(key(p))).collect();
        self.lists.apply(&edits)
    }

    /// Forgets a loaded directory and every project found below it.
    pub fn remove_directory(&mut self, dir: &Path) -> Result<()> {
        self.lists.apply(&[Edit::RemoveDirectory(key(dir))])
    }

    /// Every managed project, sorted by path.
    pub fn projects(&self) -> Result<Vec<ManagedProject>> {
        let rows = self.lists.projects()?;
        Ok(rows
            .into_iter()
            .map(|[path, directory, props]| ManagedProject {
                path: path.into(),
                directory: directory.into(),
                properties: serde_json::from_str(&props).unwrap_or_default(),
            })
            .collect())
    }

    /// One project, if managed.
    pub fn project(&self, path: &Path) -> Result<Option<ManagedProject>> {
        let path = PathBuf::from(key(path));
        Ok(self.projects()?.into_iter().find(|p| p.path == path))
    }

    /// Load project information (PRJ-021): the projects a project list (as "Output project
    /// list" writes it) names join project management with the properties read from their
    /// files, under the directory the list gives them; listed projects missing on disk are
    /// left out. Returns how many were loaded.
    pub fn load_project_list_xml(&mut self, xml: &str) -> Result<usize> {
        let doc = roxmltree::Document::parse(xml)
            .map_err(|e| StoreError::Failed(format!("not a project list: {e}")))?;
        if doc.root_element().tag_name().name() != "projects" {
            return Err(StoreError::Failed("not a project list".into()));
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
        let mut known = self.directories()?;
        let mut edits = Vec::new();
        for (path, dir) in &listed {
            // A directory loaded already keeps whether its subdirectories are searched.
            if !known.contains(dir) {
                known.push(dir.clone());
                edits.push(Edit::PutDirectory {
                    path: key(dir),
                    below: true,
                });
            }
            edits.push(project_entry(path, dir));
        }
        self.lists.apply(&edits)?;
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

fn project_entry(path: &Path, directory: &Path) -> Edit {
    Edit::PutProject {
        path: key(path),
        directory: key(directory),
        properties: properties_json(path),
    }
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
        plants(tmp.path());
        let m = Management::create(&tmp.path().join(DEFAULT_FILE)).unwrap();
        directories_are_managed(m, tmp.path());
    }

    /// PRJ-016 against a real server: `SEIZED_TEST_SQL_SERVER` names it as a connection
    /// string with user and password; the test creates its database and leaves it there.
    #[test]
    fn directories_are_managed_on_a_server() {
        use crate::sql_server::{Kind, Login, Server};
        let Ok(connection_string) = std::env::var("SEIZED_TEST_SQL_SERVER") else {
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        plants(tmp.path());
        let server = Server {
            catalog: format!("Projects_{}", std::process::id()),
            login: Login::Server,
            connection_string,
            ..Server::default()
        };
        server.create(Kind::Management, "").unwrap();
        directories_are_managed(Management::on_server(&server), tmp.path());
        let parts = Server {
            catalog: "master".into(),
            ..server
        };
        assert!(Management::on_server(&parts).projects().is_err());
    }

    /// Three projects in nested folders below `plants` in `dir`.
    fn plants(dir: &Path) {
        let root = dir.join("plants");
        for sub in ["north", "south/old"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        drop(create(&root.join("north"), "N1", &env()).unwrap());
        drop(create(&root.join("south/old"), "S1", &env()).unwrap());
        drop(create(&root, "Top", &env()).unwrap());
    }

    fn directories_are_managed(mut m: Management, dir: &Path) {
        let root = dir.join("plants");
        assert!(
            m.load_directory(&dir.join("plants/north/N1.sschdata"), true)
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
        let mut other = Management::create(&dir.join("other.db")).unwrap();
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
