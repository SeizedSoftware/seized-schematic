//! Defined working sections (ADR-0098; spec PRJ-076…078, PDAT-040): page filter schemes
//! a project lists, with their editors and, once filed off, the subproject they went to.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::filter::{Filter, Row};
use crate::object::ObjectId;

/// The project setting holding the sections (TOML).
pub const SETTING: &str = "project.working_sections";
/// The project setting turning sections on (PRJ-076: the dialog appears on open).
pub const ACTIVE_SETTING: &str = "project.working_sections_active";
/// The project setting of the prefix of external cross-references (PRJ-079).
pub const XREF_PREFIX_SETTING: &str = "project.working_sections_xref_prefix";

/// The filter property that names a trade (PRJ-077): pages of the general trade pass a
/// filter on it whatever it asks.
pub const TRADE_KEY: &str = "trade";

/// One defined working section (PRJ-077, PRJ-079).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// The page filter scheme describing it.
    pub scheme: String,
    #[serde(default)]
    pub description: String,
    /// The users who chose it or were assigned to it, upper-case sign-in names.
    #[serde(default)]
    pub editors: Vec<String>,
    /// The subproject it is filed off to (its number), 0 when none.
    #[serde(default)]
    pub subproject: u32,
    /// Where the subproject goes; empty: the project's folder.
    #[serde(default)]
    pub directory: String,
    /// The subproject's objects are change-protected so it can only be extended.
    #[serde(default)]
    pub only_extend: bool,
}

impl Section {
    pub fn new(scheme: &str) -> Section {
        Section {
            scheme: scheme.into(),
            ..Section::default()
        }
    }

    /// Whether `user` (any case) edits it.
    pub fn edited_by(&self, user: &str) -> bool {
        let user = user.to_uppercase();
        self.editors.contains(&user)
    }

    /// `user` added to or removed from its editors.
    pub fn set_editor(&mut self, user: &str, on: bool) {
        let user = user.trim().to_uppercase();
        self.editors.retain(|e| *e != user);
        if on && !user.is_empty() {
            self.editors.push(user);
            self.editors.sort();
        }
    }
}

/// The sections of a project, in their order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sections {
    #[serde(default, rename = "section")]
    pub sections: Vec<Section>,
}

impl Sections {
    pub fn from_text(text: &str) -> Sections {
        toml::from_str(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// The section of scheme `name`.
    pub fn get(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.scheme == name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Section> {
        self.sections.iter_mut().find(|s| s.scheme == name)
    }

    /// The next free subproject number (PRJ-079: consecutive; a later section gets the next).
    pub fn next_number(&self, used: &[u32]) -> u32 {
        (1..)
            .find(|n| !used.contains(n) && !self.sections.iter().any(|s| s.subproject == *n))
            .expect("a free number")
    }
}

/// `filter` as it tests a page of trade `general`: the trade criteria left out (PRJ-077).
pub fn for_page(filter: &Filter, general: bool) -> Filter {
    if !general {
        return filter.clone();
    }
    let mut f = filter.clone();
    for row in &mut f.rows {
        if let Row::Criterion(c) = row
            && c.key == TRADE_KEY
        {
            c.active = false;
        }
    }
    f
}

/// Whether section `i` of `pages` (each section's pages) overlaps another: shares a page.
pub fn overlaps(pages: &[BTreeSet<ObjectId>], i: usize) -> bool {
    pages
        .iter()
        .enumerate()
        .any(|(j, p)| j != i && !p.is_disjoint(&pages[i]))
}

/// A subproject's file name (PRJ-079): the project's name, `#` and the zero-padded number.
pub fn subproject_name(project: &str, number: u32) -> String {
    format!("{project}#{number:03}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::Criterion;

    #[test]
    fn sections_survive_their_text_and_number_consecutively() {
        let mut s = Sections::default();
        s.sections.push(Section::new("=A"));
        let mut b = Section::new("=B");
        b.set_editor("anna", true);
        b.subproject = 1;
        s.sections.push(b);
        let back = Sections::from_text(&s.to_text());
        assert_eq!(back, s);
        assert!(back.get("=B").unwrap().edited_by("Anna"));
        assert_eq!(back.next_number(&[]), 2);
        assert_eq!(back.next_number(&[2]), 3);
        assert_eq!(subproject_name("P", 3), "P#003");
    }

    #[test]
    fn general_pages_pass_trade_criteria_and_overlap_is_a_shared_page() {
        let c: Criterion = toml::from_str("key = \"trade\"\nvalue = \"Hydraulics\"\n").unwrap();
        let f = Filter {
            rows: vec![Row::Criterion(c)],
        };
        assert!(matches!(
            &f.rows[0],
            Row::Criterion(Criterion { active: true, .. })
        ));
        let g = for_page(&f, true);
        assert!(matches!(&g.rows[0], Row::Criterion(c) if !c.active));
        assert_eq!(for_page(&f, false), f);
        let (a, b, c) = (ObjectId::new(), ObjectId::new(), ObjectId::new());
        let sets = vec![
            BTreeSet::from([a, b]),
            BTreeSet::from([b]),
            BTreeSet::from([c]),
        ];
        assert!(overlaps(&sets, 0) && overlaps(&sets, 1) && !overlaps(&sets, 2));
    }
}
