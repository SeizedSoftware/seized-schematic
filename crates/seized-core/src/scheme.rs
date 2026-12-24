//! Schemes: named presets of a settings group (T0.7, ADR-0005; spec UI-041).
//!
//! Every configurable dialog (filters, export settings, numbering formats, …) stores its
//! values as named schemes. Shipped schemes are read-only; users copy them to make their own.
//! Schemes may be stored project-specifically so every user of the project sees them.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::value::Value;

/// Where a scheme comes from (decides where it is saved and whether it may change).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchemeOrigin {
    /// Installed with Seized Schematic or by the company: read-only.
    Shipped,
    /// Personal scheme of the user.
    User,
    /// Stored in the project; visible to every user of that project.
    Project,
    /// A cloud master data scheme's local mirror (MD-004): write-protected so the mirror keeps
    /// the cloud's structure; never saved, made again from the mirror at start.
    Cloud,
}

impl SchemeOrigin {
    /// Whether schemes of this origin may not be changed or deleted.
    pub fn read_only(self) -> bool {
        matches!(self, SchemeOrigin::Shipped | SchemeOrigin::Cloud)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub origin: SchemeOrigin,
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemeError {
    Exists(String),
    Missing(String),
    ReadOnly(String),
    InvalidName(String),
    Import(String),
}

impl fmt::Display for SchemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SchemeError::Exists(n) => write!(f, "a scheme named '{n}' already exists"),
            SchemeError::Missing(n) => write!(f, "there is no scheme named '{n}'"),
            SchemeError::ReadOnly(n) => write!(f, "scheme '{n}' is shipped and cannot be changed"),
            SchemeError::InvalidName(n) => write!(f, "'{n}' is not a valid scheme name"),
            SchemeError::Import(e) => write!(f, "cannot import: {e}"),
        }
    }
}

impl std::error::Error for SchemeError {}

/// The name every group's built-in scheme has.
pub const DEFAULT_SCHEME: &str = "Default";

/// All schemes of one group, e.g. `filter.pages`.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemeSet {
    pub group: String,
    schemes: BTreeMap<String, Scheme>,
    /// The scheme a refused import would have replaced, until the user decided (NEWS-009).
    pub undecided: Option<String>,
    /// What dialogs call the shipped `Default` scheme, when it has a name of its own
    /// (RTE-034: the manufacturer's).
    pub default_label: Option<&'static str>,
}

/// What an import does with a scheme whose name the set already has (NEWS-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameName {
    /// Import nothing and say which it is.
    Refuse,
    Overwrite,
    /// The set keeps its own; the file's other schemes come in.
    Keep,
}

#[derive(Serialize, Deserialize)]
struct ExportFile {
    group: String,
    scheme: Vec<Scheme>,
}

fn check_name(name: &str) -> Result<String, SchemeError> {
    let n = name.trim();
    if n.is_empty() || n.chars().any(|c| c.is_control() || matches!(c, '/' | '\\')) {
        return Err(SchemeError::InvalidName(name.into()));
    }
    Ok(n.to_string())
}

impl SchemeSet {
    /// A set containing the shipped `Default` scheme with the given values.
    pub fn new(group: &str, defaults: BTreeMap<String, Value>) -> Self {
        let mut schemes = BTreeMap::new();
        schemes.insert(
            DEFAULT_SCHEME.to_string(),
            Scheme {
                name: DEFAULT_SCHEME.into(),
                description: String::new(),
                origin: SchemeOrigin::Shipped,
                values: defaults,
            },
        );
        Self {
            group: group.into(),
            schemes,
            undecided: None,
            default_label: None,
        }
    }

    /// What dialogs call scheme `name`.
    pub fn label<'a>(&self, name: &'a str) -> &'a str {
        self.default_label
            .filter(|_| name == DEFAULT_SCHEME)
            .unwrap_or(name)
    }

    /// The name of the scheme called `label`, in any case; `Default` when empty.
    pub fn find(&self, label: &str) -> Option<&str> {
        let label = label.trim();
        if label.is_empty() {
            return Some(DEFAULT_SCHEME);
        }
        let exact = self.schemes.get(label).map(|s| s.name.as_str());
        exact.or_else(|| {
            self.names().find(|n| {
                n.eq_ignore_ascii_case(label) || self.label(n).eq_ignore_ascii_case(label)
            })
        })
    }

    pub fn get(&self, name: &str) -> Option<&Scheme> {
        self.schemes.get(name)
    }

    /// Adds a scheme the program brings along, read-only like the shipped `Default`.
    pub fn ship(&mut self, name: &str, description: &str, values: BTreeMap<String, Value>) {
        self.schemes.insert(
            name.to_string(),
            Scheme {
                name: name.into(),
                description: description.into(),
                origin: SchemeOrigin::Shipped,
                values,
            },
        );
    }

    /// Value `index` of setting `path` (relative to the group) in scheme `name` (API-027);
    /// indexed values are stored as settings store them, `path[n]`.
    pub fn value(&self, name: &str, path: &str, index: usize) -> Option<&Value> {
        self.get(name)?
            .values
            .get(&crate::settings::index_key(path, index))
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.schemes.keys().map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Scheme> {
        self.schemes.values()
    }

    /// Adds schemes loaded from a store, replacing same-named ones of lower precedence
    /// (project over user over shipped). Shipped `Default` is never replaced.
    pub fn merge(&mut self, loaded: impl IntoIterator<Item = Scheme>) {
        for s in loaded {
            if s.name == DEFAULT_SCHEME {
                continue;
            }
            self.schemes.insert(s.name.clone(), s);
        }
    }

    /// Creates a new scheme (UI-041 "New").
    pub fn create(
        &mut self,
        name: &str,
        description: &str,
        origin: SchemeOrigin,
        values: BTreeMap<String, Value>,
    ) -> Result<&Scheme, SchemeError> {
        let name = check_name(name)?;
        if origin.read_only() {
            return Err(SchemeError::ReadOnly(name));
        }
        if self.schemes.contains_key(&name) {
            return Err(SchemeError::Exists(name));
        }
        self.schemes.insert(
            name.clone(),
            Scheme {
                name: name.clone(),
                description: description.into(),
                origin,
                values,
            },
        );
        Ok(&self.schemes[&name])
    }

    /// Stores new values in an existing editable scheme (UI-041 "Save").
    pub fn save(&mut self, name: &str, values: BTreeMap<String, Value>) -> Result<(), SchemeError> {
        let s = self
            .schemes
            .get_mut(name)
            .ok_or_else(|| SchemeError::Missing(name.into()))?;
        if s.origin.read_only() {
            return Err(SchemeError::ReadOnly(name.into()));
        }
        s.values = values;
        Ok(())
    }

    /// Copies a scheme under a new name (UI-041 "Copy").
    pub fn copy(
        &mut self,
        from: &str,
        to: &str,
        description: &str,
        origin: SchemeOrigin,
    ) -> Result<&Scheme, SchemeError> {
        let values = self
            .schemes
            .get(from)
            .ok_or_else(|| SchemeError::Missing(from.into()))?
            .values
            .clone();
        self.create(to, description, origin, values)
    }

    /// Deletes an editable scheme (UI-041 "Delete").
    pub fn delete(&mut self, name: &str) -> Result<Scheme, SchemeError> {
        match self.schemes.get(name) {
            None => Err(SchemeError::Missing(name.into())),
            Some(s) if s.origin.read_only() => Err(SchemeError::ReadOnly(name.into())),
            Some(_) => Ok(self.schemes.remove(name).expect("present")),
        }
    }

    /// Forgets every scheme of `origin`, whose store is gone.
    pub fn remove_origin(&mut self, origin: SchemeOrigin) {
        self.schemes.retain(|_, s| s.origin != origin);
    }

    /// Suggested export file name: `<group>.<scheme>.toml`.
    pub fn export_file_name(&self, name: &str) -> String {
        format!("{}.{}.toml", self.group, name)
    }

    /// Serializes one or more schemes for export (UI-041 "Export").
    pub fn export(&self, names: &[&str]) -> Result<String, SchemeError> {
        let scheme = names
            .iter()
            .map(|n| {
                self.schemes
                    .get(*n)
                    .cloned()
                    .ok_or_else(|| SchemeError::Missing((*n).into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        toml::to_string_pretty(&ExportFile {
            group: self.group.clone(),
            scheme,
        })
        .map_err(|e| SchemeError::Import(e.to_string()))
    }

    /// Imports one or several schemes (UI-041 "Import"). Imported schemes get `origin`
    /// (user or project). Returns the imported names; `same` says what becomes of existing
    /// ones (shipped schemes are never overwritten).
    pub fn import(
        &mut self,
        text: &str,
        origin: SchemeOrigin,
        same: SameName,
    ) -> Result<Vec<String>, SchemeError> {
        let file: ExportFile =
            toml::from_str(text).map_err(|e| SchemeError::Import(e.to_string()))?;
        if file.group != self.group {
            return Err(SchemeError::Import(format!(
                "file holds '{}' schemes, expected '{}'",
                file.group, self.group
            )));
        }
        for s in &file.scheme {
            check_name(&s.name)?;
            match self.schemes.get(&s.name) {
                Some(_) if same == SameName::Keep => {}
                Some(e) if e.origin.read_only() => {
                    return Err(SchemeError::ReadOnly(s.name.clone()));
                }
                Some(_) if same == SameName::Refuse => {
                    return Err(SchemeError::Exists(s.name.clone()));
                }
                _ => {}
            }
        }
        let mut names = Vec::new();
        for mut s in file.scheme {
            if same == SameName::Keep && self.schemes.contains_key(&s.name) {
                continue;
            }
            s.origin = origin;
            names.push(s.name.clone());
            self.schemes.insert(s.name.clone(), s);
        }
        Ok(names)
    }

    /// Schemes of one origin (for saving them to their store).
    pub fn of_origin(&self, origin: SchemeOrigin) -> Vec<Scheme> {
        self.schemes
            .values()
            .filter(|s| s.origin == origin)
            .cloned()
            .collect()
    }

    /// Serializes the schemes of one origin (store file contents).
    pub fn to_store_toml(&self, origin: SchemeOrigin) -> String {
        Self::store_toml(&self.group, self.of_origin(origin))
    }

    /// Store file contents for `schemes` of `group` (also for writing a store without
    /// loading the whole set, as project data synchronization does).
    pub fn store_toml(group: &str, schemes: Vec<Scheme>) -> String {
        toml::to_string_pretty(&ExportFile {
            group: group.to_string(),
            scheme: schemes,
        })
        .expect("schemes serialize")
    }

    /// Parses store file contents, forcing the given origin.
    pub fn parse_store_toml(text: &str, origin: SchemeOrigin) -> Result<Vec<Scheme>, SchemeError> {
        let file: ExportFile =
            toml::from_str(text).map_err(|e| SchemeError::Import(e.to_string()))?;
        Ok(file
            .scheme
            .into_iter()
            .map(|mut s| {
                s.origin = origin;
                s
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> BTreeMap<String, Value> {
        BTreeMap::from([("color".to_string(), Value::Bool(true))])
    }

    #[test]
    fn a_schemes_values_are_read_by_path_and_index() {
        // API-027: a scheme's settings by relative path and index.
        let mut set = SchemeSet::new("demo", defaults());
        let values = BTreeMap::from([
            ("font".to_string(), Value::Text("Arial".into())),
            ("font[1]".to_string(), Value::Text("Courier".into())),
        ]);
        set.create("Mine", "", SchemeOrigin::User, values).unwrap();
        assert_eq!(
            set.value(DEFAULT_SCHEME, "color", 0),
            Some(&Value::Bool(true))
        );
        assert_eq!(
            set.value("Mine", "font", 1),
            Some(&Value::Text("Courier".into()))
        );
        assert_eq!(set.value("Mine", "font", 2), None);
        assert_eq!(set.value("Other", "font", 0), None);
    }

    #[test]
    fn default_is_shipped_and_read_only() {
        let mut s = SchemeSet::new("pdf_export", defaults());
        assert_eq!(s.get(DEFAULT_SCHEME).unwrap().origin, SchemeOrigin::Shipped);
        assert!(matches!(
            s.save(DEFAULT_SCHEME, BTreeMap::new()),
            Err(SchemeError::ReadOnly(_))
        ));
        assert!(matches!(
            s.delete(DEFAULT_SCHEME),
            Err(SchemeError::ReadOnly(_))
        ));
    }

    #[test]
    fn create_copy_save_delete() {
        let mut s = SchemeSet::new("pdf_export", defaults());
        s.copy(
            DEFAULT_SCHEME,
            "Mono",
            "black and white",
            SchemeOrigin::User,
        )
        .unwrap();
        s.save(
            "Mono",
            BTreeMap::from([("color".to_string(), Value::Bool(false))]),
        )
        .unwrap();
        assert_eq!(s.get("Mono").unwrap().values["color"], Value::Bool(false));
        assert_eq!(
            s.get(DEFAULT_SCHEME).unwrap().values["color"],
            Value::Bool(true)
        );
        assert!(matches!(
            s.create("Mono", "", SchemeOrigin::User, BTreeMap::new()),
            Err(SchemeError::Exists(_))
        ));
        assert!(matches!(
            s.create("  ", "", SchemeOrigin::User, BTreeMap::new()),
            Err(SchemeError::InvalidName(_))
        ));
        s.delete("Mono").unwrap();
        assert_eq!(s.names().collect::<Vec<_>>(), [DEFAULT_SCHEME]);
    }

    #[test]
    fn export_import_round_trip() {
        let mut a = SchemeSet::new("filter.pages", defaults());
        a.copy(DEFAULT_SCHEME, "A", "", SchemeOrigin::User).unwrap();
        a.copy(DEFAULT_SCHEME, "B", "", SchemeOrigin::User).unwrap();
        assert_eq!(a.export_file_name("A"), "filter.pages.A.toml");
        let text = a.export(&["A", "B"]).unwrap();

        let mut b = SchemeSet::new("filter.pages", defaults());
        assert_eq!(
            b.import(&text, SchemeOrigin::Project, SameName::Refuse)
                .unwrap(),
            ["A", "B"]
        );
        assert_eq!(b.get("A").unwrap().origin, SchemeOrigin::Project);
        assert!(matches!(
            b.import(&text, SchemeOrigin::User, SameName::Refuse),
            Err(SchemeError::Exists(_))
        ));
        assert!(
            b.import(&text, SchemeOrigin::User, SameName::Overwrite)
                .is_ok()
        );

        let mut wrong = SchemeSet::new("pdf_export", defaults());
        assert!(matches!(
            wrong.import(&text, SchemeOrigin::User, SameName::Refuse),
            Err(SchemeError::Import(_))
        ));
    }

    #[test]
    fn store_files_round_trip_by_origin() {
        let mut s = SchemeSet::new("g", defaults());
        s.copy(DEFAULT_SCHEME, "Mine", "", SchemeOrigin::User)
            .unwrap();
        s.copy(DEFAULT_SCHEME, "Ours", "", SchemeOrigin::Project)
            .unwrap();
        let user = s.to_store_toml(SchemeOrigin::User);
        let loaded = SchemeSet::parse_store_toml(&user, SchemeOrigin::User).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Mine");
        let mut fresh = SchemeSet::new("g", defaults());
        fresh.merge(loaded);
        assert!(fresh.get("Mine").is_some());
    }
}
