//! The ECLASS dictionary (ADR-0273; spec PART-039): the classes and properties an import scheme
//! is chosen from. ECLASS licenses its dictionary, so none is delivered: the user reads their
//! own files (`seized_io::eclass`) and the program keeps what it needs of them.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::value::{Lang, MlText};

/// The segments application classes are offered from (PART-039): fluid power, information
/// technology, electrical engineering and automation, and pneumatics and piping.
pub const SEGMENTS: [&str; 4] = ["19", "23", "27", "37"];

/// An application class: what an article is classified as.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Class {
    pub name: MlText,
    /// Its properties' codes, in the dictionary's order.
    pub properties: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Property {
    pub name: MlText,
    pub definition: MlText,
    /// The block a reference property leads to (Advanced only).
    pub block: Option<String>,
}

/// The classes by their eight digits, the properties and the blocks' properties by code.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Dictionary {
    pub classes: BTreeMap<String, Class>,
    pub properties: BTreeMap<String, Property>,
    pub blocks: BTreeMap<String, Vec<String>>,
}

/// The code inside an ECLASS identifier: `AAB123` of `0173-1#02-AAB123#005`; a bare code
/// stays.
pub fn code(irdi: &str) -> &str {
    let middle = irdi.split('#').nth(1).unwrap_or(irdi).trim();
    middle.rsplit('-').next().unwrap_or(middle)
}

/// The eight digits of a class number however it is written (`27-37-10-01`), none without.
pub fn class_digits(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    (digits.len() == 8 && digits.chars().all(|c| c.is_ascii_digit())).then_some(digits)
}

/// `t` in `lang`, else in English, else in any language.
pub fn text<'a>(t: &'a MlText, lang: &Lang) -> &'a str {
    t.get(lang, &Lang::new("en")).unwrap_or_default()
}

/// A class element of a dictionary file as read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawClass {
    pub code: String,
    /// The class number, on classification classes only.
    pub number: String,
    pub name: MlText,
    pub properties: Vec<String>,
    pub parent: Option<String>,
    /// The classification classes an application class belongs to.
    pub case_of: Vec<String>,
}

impl Dictionary {
    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }

    /// Adds `other`, another file of the same release: a segment, a language, or the
    /// relations of a CSV release.
    pub fn merge(&mut self, other: Dictionary) {
        fn add(to: &mut MlText, from: MlText) {
            for (l, t) in from.0 {
                to.set(l, t);
            }
        }
        fn append(to: &mut Vec<String>, from: Vec<String>) {
            for p in from {
                if !to.contains(&p) {
                    to.push(p);
                }
            }
        }
        for (k, c) in other.classes {
            let to = self.classes.entry(k).or_default();
            add(&mut to.name, c.name);
            append(&mut to.properties, c.properties);
        }
        for (k, p) in other.properties {
            let to = self.properties.entry(k).or_default();
            add(&mut to.name, p.name);
            add(&mut to.definition, p.definition);
            to.block = p.block.or(to.block.take());
        }
        for (k, b) in other.blocks {
            append(self.blocks.entry(k).or_default(), b);
        }
    }

    /// The dictionary of the elements of an XML file. An application class describes the
    /// classification class it is a case of, with its own properties and those of the classes
    /// above it; the other classes are blocks and aspects.
    pub fn from_elements(raw: Vec<RawClass>, properties: BTreeMap<String, Property>) -> Self {
        let by_code: BTreeMap<&str, &RawClass> = raw.iter().map(|c| (c.code.as_str(), c)).collect();
        let all_properties = |c: &RawClass| -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            let mut seen = BTreeSet::new();
            let mut at = Some(c);
            while let Some(c) = at.filter(|c| seen.insert(c.code.as_str())) {
                for p in &c.properties {
                    if !out.contains(p) {
                        out.push(p.clone());
                    }
                }
                at = c.parent.as_deref().and_then(|p| by_code.get(p)).copied();
            }
            out
        };
        let mut d = Dictionary {
            properties,
            ..Default::default()
        };
        for c in &raw {
            if let Some(n) = class_digits(&c.number) {
                d.classes.entry(n).or_default().name = c.name.clone();
            }
        }
        for c in raw.iter().filter(|c| c.number.is_empty()) {
            let of: Vec<String> = c
                .case_of
                .iter()
                .filter_map(|k| class_digits(&by_code.get(k.as_str())?.number))
                .collect();
            for n in &of {
                let class = d.classes.entry(n.clone()).or_default();
                for p in all_properties(c) {
                    if !class.properties.contains(&p) {
                        class.properties.push(p);
                    }
                }
            }
            if of.is_empty() {
                d.blocks.insert(c.code.clone(), all_properties(c));
            }
        }
        d
    }

    /// The application classes to choose from: those of [`SEGMENTS`] on the lowest level whose
    /// number or name holds `find`.
    pub fn application_classes(&self, find: &str) -> Vec<(&str, &Class)> {
        let find = find.trim().to_lowercase();
        self.classes
            .iter()
            .filter(|(n, _)| SEGMENTS.iter().any(|s| n.starts_with(s)) && !n.ends_with("00"))
            .filter(|(n, c)| {
                n.contains(&find) || c.name.0.values().any(|t| t.to_lowercase().contains(&find))
            })
            .map(|(n, c)| (n.as_str(), c))
            .collect()
    }

    /// The properties of classes `classes`, each once.
    pub fn properties_of<'a>(&self, classes: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in classes {
            for p in self.classes.get(c).map_or(&[][..], |c| &c.properties) {
                if !out.contains(p) {
                    out.push(p.clone());
                }
            }
        }
        out
    }

    /// The properties inside `property`'s block, none for a plain one.
    pub fn inside(&self, property: &str) -> &[String] {
        self.properties
            .get(property)
            .and_then(|p| p.block.as_ref())
            .and_then(|b| self.blocks.get(b))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether `property`'s code, name or definition holds `find`.
    pub fn matches(&self, property: &str, find: &str) -> bool {
        let find = find.trim().to_lowercase();
        property.to_lowercase().contains(&find)
            || self.properties.get(property).is_some_and(|p| {
                [&p.name, &p.definition]
                    .iter()
                    .any(|t| t.0.values().any(|t| t.to_lowercase().contains(&find)))
            })
    }

    /// The paths (`AAA001/AAB123`) of the properties below `roots` that match `find`, blocks
    /// opened (Advanced). A block that holds itself is opened once.
    pub fn find(&self, roots: &[String], find: &str) -> Vec<String> {
        fn walk(
            d: &Dictionary,
            path: &mut Vec<String>,
            at: &str,
            find: &str,
            out: &mut Vec<String>,
        ) {
            // Enough to choose from; more is a reason to type more.
            const MOST: usize = 500;
            if out.len() >= MOST || path.iter().any(|p| p == at) {
                return;
            }
            path.push(at.to_string());
            if d.matches(at, find) {
                out.push(path.join("/"));
            }
            for p in d.inside(at) {
                walk(d, path, p, find, out);
            }
            path.pop();
        }
        let mut out = Vec::new();
        for r in roots {
            walk(self, &mut Vec::new(), r, find, &mut out);
        }
        out
    }

    /// The properties a scheme no longer needs once class `gone` leaves `classes` (PART-039:
    /// Delete removes a class and its characteristics).
    pub fn only_of(&self, gone: &str, classes: &[&str]) -> Vec<String> {
        let kept = self.properties_of(classes.iter().copied().filter(|c| *c != gone));
        let mut own = self.properties_of([gone]);
        own.retain(|p| !kept.contains(p));
        own
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn en(t: &str) -> MlText {
        MlText::single(Lang::new("en"), t)
    }

    /// Two classes: a contactor and a relay, both with a rated voltage; the contactor also
    /// has a connection block holding a designation and, through itself, the block again.
    pub fn dictionary() -> Dictionary {
        let class = |code: &str, number: &str, name: &str| RawClass {
            code: code.into(),
            number: number.into(),
            name: en(name),
            ..Default::default()
        };
        let raw = vec![
            class("CC1", "27-37-10-00", "Contactors (group)"),
            class("CC2", "27-37-10-01", "Contactor"),
            class("CC3", "27-37-16-01", "Relay"),
            class("CC4", "21-01-01-01", "Hammer"),
            RawClass {
                properties: vec!["P0".into()],
                ..class("BASE", "", "")
            },
            RawClass {
                properties: vec!["P1".into(), "P2".into()],
                parent: Some("BASE".into()),
                case_of: vec!["CC2".into()],
                ..class("AC2", "", "")
            },
            RawClass {
                properties: vec!["P1".into()],
                case_of: vec!["CC3".into()],
                ..class("AC3", "", "")
            },
            RawClass {
                properties: vec!["P3".into(), "P2".into()],
                ..class("BLOCK", "", "Connection")
            },
        ];
        let property = |name: &str, block: Option<&str>| Property {
            name: en(name),
            definition: en(&format!("What {name} means")),
            block: block.map(str::to_string),
        };
        Dictionary::from_elements(
            raw,
            BTreeMap::from([
                ("P0".into(), property("Colour", None)),
                ("P1".into(), property("Rated voltage", None)),
                ("P2".into(), property("Connection", Some("BLOCK"))),
                ("P3".into(), property("Connection identifier", None)),
            ]),
        )
    }

    #[test]
    fn classes_of_the_offered_segments_carry_their_properties() {
        let d = dictionary();
        let numbers =
            |find: &str| -> Vec<&str> { d.application_classes(find).iter().map(|c| c.0).collect() };
        assert_eq!(numbers(""), ["27371001", "27371601"], "no group, no hammer");
        assert_eq!(numbers("RELAY"), ["27371601"]);
        assert_eq!(numbers("273710"), ["27371001"]);
        assert_eq!(d.classes["27371001"].properties, ["P1", "P2", "P0"]);
        assert_eq!(d.properties_of(["27371601", "27371001"]).len(), 3);
        assert_eq!(
            d.only_of("27371001", &["27371001", "27371601"]),
            ["P2", "P0"]
        );
    }

    #[test]
    fn find_opens_blocks_and_a_block_in_itself_ends() {
        let d = dictionary();
        let roots = d.properties_of(["27371001"]);
        assert_eq!(d.find(&roots, "identifier"), ["P2/P3"]);
        assert_eq!(d.find(&roots, "means").len(), 4);
        assert_eq!(d.inside("P1"), [""; 0]);
    }

    #[test]
    fn files_of_a_release_add_up_and_codes_come_out_of_identifiers() {
        let mut d = dictionary();
        let mut german = Dictionary::default();
        german.classes.insert(
            "27371001".into(),
            Class {
                name: MlText::single(Lang::new("de"), "Schütz"),
                properties: vec!["P9".into(), "P1".into()],
            },
        );
        d.merge(german);
        let c = &d.classes["27371001"];
        assert_eq!(text(&c.name, &Lang::new("de")), "Schütz");
        assert_eq!(text(&c.name, &Lang::new("fr")), "Contactor");
        assert_eq!(c.properties, ["P1", "P2", "P0", "P9"]);
        assert_eq!(code("0173-1#02-AAB123#005"), "AAB123");
        assert_eq!(code("AAB123"), "AAB123");
        assert_eq!(class_digits("27-37-10-01").as_deref(), Some("27371001"));
        assert_eq!(class_digits("2737"), None);
    }
}
