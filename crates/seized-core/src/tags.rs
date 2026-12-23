//! Tags (T3.16; spec DEV-007, DEV-008): keywords users attach to objects to find them
//! again. A tag is any string; an object can have many tags and a tag many objects. Tags
//! are company data. The objects are symbols, as `library:number`, and parts
//! ([`part_key`]).

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The company setting holding the tags (DEV-007: company data).
pub const SETTING: &str = "company.insert_center.tags";

/// One tag and the objects it is attached to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,
    /// Unix seconds.
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub creator: String,
    /// The objects by their keys: [`symbol_key`] or [`part_key`].
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub symbols: BTreeSet<String>,
}

impl Tag {
    pub fn new(name: &str, created: i64, creator: &str) -> Tag {
        Tag {
            name: name.to_string(),
            created,
            creator: creator.to_string(),
            symbols: BTreeSet::new(),
        }
    }

    /// How many objects carry it.
    pub fn count(&self) -> usize {
        self.symbols.len()
    }
}

/// The key of symbol `number` of `library`.
pub fn symbol_key(library: &str, number: u32) -> String {
    format!("{library}:{number}")
}

/// The library and number of a symbol key; the library may hold colons.
pub fn parse_symbol_key(key: &str) -> Option<(&str, u32)> {
    let (library, number) = key.rsplit_once(':')?;
    Some((library, number.parse().ok()?))
}

/// The key of the variant `variant` of part `number`. Its end tells it from a symbol key,
/// which ends with a digit.
pub fn part_key(number: &str, variant: &str) -> String {
    format!("part|{number}|{variant}|")
}

/// The number and variant of a part key; the number may hold bars.
pub fn parse_part_key(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix("part|")?
        .strip_suffix('|')?
        .rsplit_once('|')
}

/// All tags, by name.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Tags {
    #[serde(default, rename = "tag")]
    tags: Vec<Tag>,
}

impl Tags {
    /// Tags from a list; of tags named alike, the last counts.
    pub fn from_tags(list: Vec<Tag>) -> Tags {
        let mut out = Tags::default();
        for t in list {
            out.tags.retain(|x| x.name != t.name);
            out.insert(t);
        }
        out
    }

    pub fn from_toml(text: &str) -> Tags {
        let mut t: Tags = toml::from_str(text).unwrap_or_default();
        t.tags.sort_by(|a, b| a.name.cmp(&b.name));
        t
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("tags serialise")
    }

    pub fn all(&self) -> &[Tag] {
        &self.tags
    }

    pub fn get(&self, name: &str) -> Option<&Tag> {
        self.tags.iter().find(|t| t.name == name)
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut Tag> {
        self.tags.iter_mut().find(|t| t.name == name)
    }

    fn insert(&mut self, tag: Tag) {
        self.tags.push(tag);
        self.tags.sort_by(|a, b| a.name.cmp(&b.name));
    }

    /// The names of the tags the object of `key` carries.
    pub fn of_object(&self, key: &str) -> Vec<&str> {
        self.tags
            .iter()
            .filter(|t| t.symbols.contains(key))
            .map(|t| t.name.as_str())
            .collect()
    }

    /// A new tag without objects (DEV-008: New).
    pub fn create(&mut self, name: &str, now: i64, creator: &str) -> Result<(), String> {
        let name = checked_name(name)?;
        if self.get(name).is_some() {
            return Err(format!("A tag {name} exists already"));
        }
        self.insert(Tag::new(name, now, creator));
        Ok(())
    }

    /// Attaches tag `name` to the object of `key`, making the tag if needed (DEV-007).
    pub fn assign(&mut self, name: &str, key: &str, now: i64, creator: &str) -> Result<(), String> {
        let name = checked_name(name)?;
        if self.get(name).is_none() {
            self.insert(Tag::new(name, now, creator));
        }
        self.get_mut(name)
            .expect("made above")
            .symbols
            .insert(key.to_string());
        Ok(())
    }

    /// Detaches tag `name` from the object of `key`; with `prune`, a tag left without objects goes
    /// (DEV-007: in the insert center).
    pub fn unassign(&mut self, name: &str, key: &str, prune: bool) {
        if let Some(t) = self.get_mut(name) {
            t.symbols.remove(key);
        }
        if prune {
            self.tags.retain(|t| t.name != name || t.count() > 0);
        }
    }

    /// Deletes tags `names` with their assignments, not their objects (DEV-008).
    pub fn delete(&mut self, names: &[String]) {
        self.tags.retain(|t| !names.contains(&t.name));
    }

    /// Renames tag `old` to `new`, keeping its assignments.
    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), String> {
        let new = checked_name(new)?;
        if old == new {
            return Ok(());
        }
        if self.get(new).is_some() {
            return Err(format!("A tag {new} exists already"));
        }
        let t = self
            .get_mut(old)
            .ok_or_else(|| format!("There is no tag {old}"))?;
        t.name = new.to_string();
        self.tags.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    }

    /// A new tag `new` with every assignment of `name` (DEV-008: Copy).
    pub fn copy(&mut self, name: &str, new: &str, now: i64, creator: &str) -> Result<(), String> {
        let source = self
            .get(name)
            .cloned()
            .ok_or_else(|| format!("There is no tag {name}"))?;
        self.create(new, now, creator)?;
        self.get_mut(checked_name(new)?)
            .expect("made above")
            .symbols = source.symbols;
        Ok(())
    }

    /// Merges tags `names` into `into` (one of them, or a new name): it holds every
    /// assignment of them all, the others go (DEV-008 acceptance).
    pub fn merge(
        &mut self,
        names: &[String],
        into: &str,
        now: i64,
        creator: &str,
    ) -> Result<(), String> {
        if names.len() < 2 {
            return Err("Choose two tags or more to merge".into());
        }
        let into = checked_name(into)?;
        if self.get(into).is_some() && !names.iter().any(|n| n == into) {
            return Err(format!("A tag {into} exists already"));
        }
        let union: BTreeSet<String> = self
            .tags
            .iter()
            .filter(|t| names.contains(&t.name))
            .flat_map(|t| t.symbols.iter().cloned())
            .collect();
        self.tags
            .retain(|t| t.name == into || !names.contains(&t.name));
        if self.get(into).is_none() {
            self.insert(Tag::new(into, now, creator));
        }
        self.get_mut(into).expect("kept or made").symbols = union;
        Ok(())
    }

    /// Takes over `other`'s tags (DEV-008: Import): a tag of the same name is overwritten
    /// with its assignments, date and creator.
    pub fn import(&mut self, other: Tags) {
        for t in other.tags {
            self.tags.retain(|x| x.name != t.name);
            self.insert(t);
        }
    }

    /// The tags whose names match `find` (DEV-008): case-insensitive, `*` and `?`, `|` for
    /// alternatives; a pattern matches anywhere in a name. Empty: all.
    pub fn find(&self, find: &str) -> Vec<&Tag> {
        let patterns: Vec<String> = find
            .split('|')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| format!("*{p}*"))
            .collect();
        self.tags
            .iter()
            .filter(|t| {
                patterns.is_empty() || patterns.iter().any(|p| crate::filter::wildcard(p, &t.name))
            })
            .collect()
    }
}

/// A tag name: anything but empty or surrounded by blanks.
fn checked_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Enter the tag's name".into());
    }
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(t: &Tags) -> Vec<&str> {
        t.all().iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn part_and_symbol_keys_do_not_read_as_each_other() {
        for (n, v) in [("SIE.3RT", "1"), ("A|B:7", ""), ("A", ":12")] {
            let key = part_key(n, v);
            assert_eq!(parse_part_key(&key), Some((n, v)));
            assert_eq!(parse_symbol_key(&key), None);
        }
        assert_eq!(parse_part_key(&symbol_key("part|A", 1)), None);
    }

    #[test]
    fn tags_are_assigned_renamed_copied_and_pruned() {
        // DEV-007: many tags per object and objects per tag; a tag left without objects in
        // the insert center goes.
        let mut t = Tags::default();
        let motor = symbol_key("IEC_Symbol", 19);
        let coil = symbol_key("IEC_Symbol", 1);
        t.assign("Motor", &motor, 1, "me").unwrap();
        t.assign("Drive & Co. #1", &motor, 1, "me").unwrap();
        t.assign("Motor", &coil, 1, "me").unwrap();
        assert_eq!(t.of_object(&motor), ["Drive & Co. #1", "Motor"]);
        assert_eq!(t.get("Motor").unwrap().count(), 2);
        assert!(t.assign(" ", &coil, 1, "me").is_err());
        t.unassign("Drive & Co. #1", &motor, true);
        assert_eq!(names(&t), ["Motor"], "pruned at zero");
        t.create("Empty", 2, "you").unwrap();
        assert!(t.create("Empty", 2, "you").is_err());
        t.unassign("Empty", &coil, false);
        assert!(t.get("Empty").is_some(), "kept without pruning");
        t.rename("Empty", "Spare").unwrap();
        assert!(t.rename("Spare", "Motor").is_err(), "taken");
        t.copy("Motor", "Drives", 3, "me").unwrap();
        assert_eq!(
            t.get("Drives").unwrap().symbols,
            t.get("Motor").unwrap().symbols
        );
        assert_eq!(Tags::from_toml(&t.to_toml()), t);
        assert_eq!(parse_symbol_key("A:B:7"), Some(("A:B", 7)));
    }

    #[test]
    fn merging_keeps_one_tag_with_every_object() {
        // DEV-008 acceptance: tags A and B merged into "A": one tag "A" holds the union.
        let mut t = Tags::default();
        t.assign("A", "L:1", 1, "me").unwrap();
        t.assign("B", "L:2", 1, "me").unwrap();
        t.assign("B", "L:1", 1, "me").unwrap();
        t.assign("C", "L:3", 1, "me").unwrap();
        t.merge(&["A".into(), "B".into()], "A", 2, "me").unwrap();
        assert_eq!(names(&t), ["A", "C"]);
        assert_eq!(t.get("A").unwrap().count(), 2);
        assert!(
            t.merge(&["A".into()], "A", 2, "me").is_err(),
            "two at least"
        );
        assert!(
            t.merge(&["A".into(), "C".into()], "Taken", 2, "me").is_ok(),
            "a new name"
        );
        assert_eq!(names(&t), ["Taken"]);
    }

    #[test]
    fn finding_tags_by_pattern() {
        // DEV-008: case-insensitive, * ? and | only.
        let mut t = Tags::default();
        for n in ["Motor", "Motor starter", "Pump", "Valve"] {
            t.create(n, 1, "me").unwrap();
        }
        let found = |q: &str| t.find(q).iter().map(|x| x.name.clone()).collect::<Vec<_>>();
        assert_eq!(found("motor"), ["Motor", "Motor starter"]);
        assert_eq!(found("pu?p | valve"), ["Pump", "Valve"]);
        assert_eq!(found("m*starter"), ["Motor starter"]);
        assert_eq!(found("").len(), 4);
    }

    #[test]
    fn importing_overwrites_tags_of_the_same_name() {
        let mut t = Tags::default();
        t.assign("Motor", "L:1", 1, "me").unwrap();
        t.assign("Pump", "L:2", 1, "me").unwrap();
        let mut other = Tags::default();
        other.assign("Motor", "L:9", 5, "you").unwrap();
        t.import(other);
        let motor = t.get("Motor").unwrap();
        assert_eq!(
            (motor.count(), motor.creator.as_str(), motor.created),
            (1, "you", 5)
        );
        assert!(t.get("Pump").is_some());
    }
}
