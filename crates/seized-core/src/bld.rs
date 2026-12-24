//! The rule-based project generator's library (T12.1, ADR-0210; spec BLD-002…005): a library
//! of typicals and configurators with its settings, one editing version, and immutable
//! numbered versions that are published to the generator's users or not.
//!
//! The library is plain data: the store keeps it (`seized_store::bld_store`), the generator's
//! areas edit it. Roles decide what is seen: Designers see the editing version and every
//! numbered one, Users only the published versions (BLD-002, BLD-005).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::identifier::{Block, PAGE_BLOCKS};

/// The right to author libraries (BLD-002: the Designer role).
pub const DESIGN_RIGHT: &str = "generator.design";
/// The right to generate from published libraries (BLD-002: the User role).
pub const USE_RIGHT: &str = "generator.use";

/// A generator role (BLD-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Authors libraries; tests editing and unpublished versions.
    Designer,
    /// Generates from published versions.
    User,
}

impl Role {
    /// The role rights `may` grant: Designer over User; none without either.
    pub fn of(may: impl Fn(&str) -> bool) -> Option<Role> {
        if may(DESIGN_RIGHT) {
            Some(Role::Designer)
        } else if may(USE_RIGHT) {
            Some(Role::User)
        } else {
            None
        }
    }
}

/// The library's measuring unit (BLD-004).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Metric,
    Inch,
}

/// The languages a new library starts with (BLD-004).
pub const DEFAULT_LANGUAGES: [&str; 3] = ["de", "en", "nl"];

/// A library's settings (BLD-004).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub unit: Unit,
    /// The structure identifiers (page-structure blocks, by key) offered when macros get
    /// structure values; empty offers every one.
    #[serde(default)]
    pub structure: Vec<String>,
    /// US ladder-style documentation; window macros may get ladder numbers.
    #[serde(default)]
    pub ladder_logic: bool,
    /// The languages display names are translated into.
    pub languages: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            unit: Unit::Metric,
            structure: Vec::new(),
            ladder_logic: false,
            languages: DEFAULT_LANGUAGES.iter().map(|l| (*l).to_string()).collect(),
        }
    }
}

impl Settings {
    /// The structure identifiers offered for macros.
    pub fn blocks(&self) -> Vec<Block> {
        PAGE_BLOCKS
            .into_iter()
            .filter(|b| self.structure.is_empty() || self.structure.iter().any(|k| k == b.key()))
            .collect()
    }
}

/// What a typical bundles (BLD-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypicalKind {
    Macro,
    LayoutSpace,
    Script,
    Group,
    Configurator,
}

/// A named object of a library: a typical, a group or a configurator, with its technical
/// name (used in exchange files) and per-language display names (BLD-008).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Typical {
    pub kind: TypicalKind,
    pub name: String,
    /// Display names by language code.
    #[serde(default)]
    pub display: BTreeMap<String, String>,
    /// Its configuration variables, in order (BLD-019).
    #[serde(default)]
    pub variables: Vec<crate::bld_vars::Variable>,
    /// A Macro Typical's macros, in order (BLD-009).
    #[serde(default)]
    pub macros: Vec<crate::bld_typicals::MacroElement>,
    /// A group's or configurator's elements, in order (BLD-016, BLD-018).
    #[serde(default)]
    pub elements: Vec<crate::bld_typicals::Element>,
    /// A Layout Space Typical's layout (BLD-014).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::bld_layout::Layout>,
    /// A Script Typical's script (BLD-015).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<crate::bld_layout::Script>,
}

impl Typical {
    /// An empty typical, group or configurator.
    pub fn new(kind: TypicalKind, name: &str) -> Typical {
        Typical {
            kind,
            name: name.to_string(),
            display: BTreeMap::new(),
            variables: Vec::new(),
            macros: Vec::new(),
            elements: Vec::new(),
            layout: None,
            script: None,
        }
    }
}

/// What a library version holds: its typicals, groups and configurators (later tasks add
/// their content).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Content {
    #[serde(default)]
    pub typicals: Vec<Typical>,
}

/// An immutable snapshot of a library (BLD-005).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub number: u32,
    pub published: bool,
    pub settings: Settings,
    pub content: Content,
}

/// A library (BLD-003): its settings and editing version, and its numbered versions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    /// What the library covers, shown to its users when they pick a version.
    #[serde(default)]
    pub description: String,
    pub settings: Settings,
    /// The editing version: the only one that changes.
    pub editing: Content,
    #[serde(default)]
    pub versions: Vec<Version>,
}

/// Which version a generator run uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Editing,
    Numbered(u32),
}

impl Library {
    /// A new library named `name` with an empty editing version (BLD-003).
    pub fn new(name: &str) -> Result<Library, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Name the library".into());
        }
        Ok(Library {
            name: name.to_string(),
            description: String::new(),
            settings: Settings::default(),
            editing: Content::default(),
            versions: Vec::new(),
        })
    }

    /// Renames the library.
    pub fn rename(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Name the library".into());
        }
        self.name = name.to_string();
        Ok(())
    }

    /// Whether `typed` confirms deleting the library: its exact name (BLD-003).
    pub fn confirms_delete(&self, typed: &str) -> Result<(), String> {
        if typed == self.name {
            Ok(())
        } else {
            Err(format!(
                "Type the library's name, {}, to delete it with all its versions",
                self.name
            ))
        }
    }

    /// Changes the settings (BLD-004): a language removed takes its display names with it.
    pub fn set_settings(&mut self, settings: Settings) -> Result<(), String> {
        if settings.languages.is_empty() {
            return Err("A library needs at least one language".into());
        }
        for t in &mut self.editing.typicals {
            t.display.retain(|l, _| settings.languages.contains(l));
            for v in &mut t.variables {
                v.display.retain(|l, _| settings.languages.contains(l));
            }
        }
        self.settings = settings;
        Ok(())
    }

    /// Publishes the editing version as a new numbered version (BLD-005); its number.
    pub fn publish(&mut self) -> u32 {
        let number = self.versions.iter().map(|v| v.number).max().unwrap_or(0) + 1;
        self.versions.push(Version {
            number,
            published: true,
            settings: self.settings.clone(),
            content: self.editing.clone(),
        });
        number
    }

    fn version_mut(&mut self, number: u32) -> Result<&mut Version, String> {
        self.versions
            .iter_mut()
            .find(|v| v.number == number)
            .ok_or_else(|| format!("{} has no version {number}", self.name))
    }

    /// Withdraws or restores a version's publication (BLD-005); the version stays.
    pub fn set_published(&mut self, number: u32, published: bool) -> Result<(), String> {
        self.version_mut(number)?.published = published;
        Ok(())
    }

    /// Deletes an unpublished version (BLD-003); a published one is refused.
    pub fn delete_version(&mut self, number: u32) -> Result<(), String> {
        if self.version_mut(number)?.published {
            return Err(format!(
                "Version {number} is published: unpublish it before deleting it"
            ));
        }
        self.versions.retain(|v| v.number != number);
        Ok(())
    }

    /// The versions role `role` may pick, newest numbered first (BLD-002, BLD-005): a
    /// Designer also the editing version and unpublished ones, a User the published ones.
    pub fn visible(&self, role: Role) -> Vec<Pick> {
        let mut out = Vec::new();
        if role == Role::Designer {
            out.push(Pick::Editing);
        }
        let mut numbered: Vec<&Version> = self
            .versions
            .iter()
            .filter(|v| role == Role::Designer || v.published)
            .collect();
        numbered.sort_by_key(|v| std::cmp::Reverse(v.number));
        out.extend(numbered.into_iter().map(|v| Pick::Numbered(v.number)));
        out
    }

    /// The settings and content of `pick`, if role `role` may see it.
    pub fn open(&self, pick: Pick, role: Role) -> Result<(&Settings, &Content), String> {
        if !self.visible(role).contains(&pick) {
            return Err(format!(
                "{}: that version is not available to you",
                self.name
            ));
        }
        Ok(match pick {
            Pick::Editing => (&self.settings, &self.editing),
            Pick::Numbered(n) => {
                let v = self
                    .versions
                    .iter()
                    .find(|v| v.number == n)
                    .ok_or("The version is gone")?;
                (&v.settings, &v.content)
            }
        })
    }

    /// Whether the library is seen by Users at all: once a version is published.
    pub fn visible_to_users(&self) -> bool {
        self.versions.iter().any(|v| v.published)
    }
}

/// Moves the rows at `picked` of a typical's list (variables, macros, elements) to position
/// `to` (from 1), in their order (BLD-009, BLD-016, BLD-019).
pub fn move_rows<T>(rows: &mut Vec<T>, picked: &[usize], to: usize) -> Result<(), String> {
    if to == 0 || to > rows.len() {
        return Err(format!("Give a position from 1 to {}", rows.len()));
    }
    let (mut taken, mut rest) = (Vec::new(), Vec::new());
    for (k, x) in rows.drain(..).enumerate() {
        if picked.contains(&k) {
            taken.push(x);
        } else {
            rest.push(x);
        }
    }
    let at = (to - 1).min(rest.len());
    rest.splice(at..at, taken);
    *rows = rest;
    Ok(())
}

/// Duplicates the rows at `picked`, after the last.
pub fn duplicate_rows<T: Clone>(rows: &mut Vec<T>, picked: &[usize]) {
    let copies: Vec<T> = picked
        .iter()
        .filter_map(|k| rows.get(*k).cloned())
        .collect();
    rows.extend(copies);
}

/// Deletes the rows at `picked`.
pub fn delete_rows<T>(rows: &mut Vec<T>, picked: &[usize]) {
    let mut k = 0;
    rows.retain(|_| {
        k += 1;
        !picked.contains(&(k - 1))
    });
}

/// Refuses an authoring operation to a role other than Designer (BLD-002).
pub fn require_designer(role: Option<Role>) -> Result<(), String> {
    match role {
        Some(Role::Designer) => Ok(()),
        _ => Err("Authoring libraries needs the Designer role".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Library {
        let mut l = Library::new("Pumps").unwrap();
        l.editing.typicals.push(Typical {
            display: [("de", "Pumpe"), ("en", "Pump"), ("nl", "Pomp")]
                .iter()
                .map(|(l, t)| ((*l).to_string(), (*t).to_string()))
                .collect(),
            ..Typical::new(TypicalKind::Macro, "Pump")
        });
        l
    }

    #[test]
    fn deleting_needs_the_exact_name_and_published_versions_stay() {
        // BLD-003 AC.
        let mut l = lib();
        assert!(l.confirms_delete("pumps").is_err());
        assert!(l.confirms_delete("").is_err());
        assert!(l.confirms_delete("Pumps").is_ok());
        let v1 = l.publish();
        let v2 = l.publish();
        assert_eq!((v1, v2), (1, 2));
        assert!(l.delete_version(1).unwrap_err().contains("published"));
        l.set_published(2, false).unwrap();
        l.delete_version(2).unwrap();
        assert_eq!(l.versions.len(), 1);
        // Numbers are not reused.
        assert_eq!(l.publish(), 2);
    }

    #[test]
    fn users_see_published_versions_designers_all() {
        // BLD-002 AC, BLD-005 AC.
        let mut l = lib();
        assert!(!l.visible_to_users());
        l.publish();
        l.publish();
        assert_eq!(
            l.visible(Role::Designer),
            [Pick::Editing, Pick::Numbered(2), Pick::Numbered(1)]
        );
        assert_eq!(
            l.visible(Role::User),
            [Pick::Numbered(2), Pick::Numbered(1)]
        );
        l.set_published(2, false).unwrap();
        assert_eq!(l.visible(Role::User), [Pick::Numbered(1)]);
        assert!(l.visible(Role::Designer).contains(&Pick::Numbered(2)));
        assert!(l.open(Pick::Numbered(2), Role::User).is_err());
        assert!(l.open(Pick::Editing, Role::User).is_err());
        assert!(l.open(Pick::Numbered(1), Role::User).is_ok());
        // A version is a snapshot: later edits leave it alone.
        l.editing.typicals.clear();
        assert_eq!(
            l.open(Pick::Numbered(1), Role::User)
                .unwrap()
                .1
                .typicals
                .len(),
            1
        );
    }

    #[test]
    fn a_removed_language_leaves_every_translation() {
        // BLD-004 AC.
        let mut l = lib();
        assert_eq!(l.settings.languages, ["de", "en", "nl"]);
        let mut s = l.settings.clone();
        s.languages.retain(|x| x != "nl");
        s.unit = Unit::Inch;
        l.set_settings(s).unwrap();
        let names: Vec<&str> = l.editing.typicals[0]
            .display
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(names, ["de", "en"]);
        assert_eq!(l.settings.unit, Unit::Inch);
        let mut none = l.settings.clone();
        none.languages.clear();
        assert!(l.set_settings(none).is_err());
    }

    #[test]
    fn roles_come_from_the_rights() {
        // BLD-002.
        assert_eq!(
            Role::of(|r| r == DESIGN_RIGHT || r == USE_RIGHT),
            Some(Role::Designer)
        );
        assert_eq!(Role::of(|r| r == USE_RIGHT), Some(Role::User));
        assert_eq!(Role::of(|_| false), None);
        assert!(require_designer(Some(Role::User)).is_err());
        assert!(require_designer(None).is_err());
        assert!(require_designer(Some(Role::Designer)).is_ok());
    }
}
