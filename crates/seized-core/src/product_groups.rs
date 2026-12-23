//! The product classification of parts (T5.1; spec FDEF-100…103, PART-011): the generic product
//! group (the discipline), the product group and the subgroup, with the combinations allowed
//! (generated from the spec by `tools/gen_product_groups.py` into `defs/product_groups.toml`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

/// The "not classified yet" key of every level: it permits any value below it.
pub const UNDEFINED: &str = "undefined";

#[derive(Debug, Deserialize)]
struct Allowed {
    generic: String,
    group: String,
    subgroups: Vec<String>,
}

/// The three lists and the allowed combinations.
#[derive(Debug, Deserialize)]
pub struct Classification {
    /// Key → display value, per level.
    pub generic: BTreeMap<String, String>,
    pub groups: BTreeMap<String, String>,
    pub subgroups: BTreeMap<String, String>,
    allowed: Vec<Allowed>,
}

/// The classification lists.
pub fn classification() -> &'static Classification {
    static C: OnceLock<Classification> = OnceLock::new();
    C.get_or_init(|| {
        toml::from_str(include_str!("../defs/product_groups.toml"))
            .expect("the product group lists read")
    })
}

impl Classification {
    /// The product groups of discipline `generic` (FDEF-103: the group choice filtered by the
    /// discipline); every group for `undefined`.
    pub fn groups_of(&self, generic: &str) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for a in self
            .allowed
            .iter()
            .filter(|a| generic == UNDEFINED || a.generic == generic)
        {
            if !out.contains(&a.group.as_str()) {
                out.push(&a.group);
            }
        }
        out
    }

    /// The subgroups allowed with `group` under `generic` (FDEF-103: the subgroup choice
    /// filtered by the group).
    pub fn subgroups_of(&self, generic: &str, group: &str) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for a in self
            .allowed
            .iter()
            .filter(|a| (generic == UNDEFINED || a.generic == generic) && a.group == group)
        {
            for s in &a.subgroups {
                if !out.contains(&s.as_str()) {
                    out.push(s);
                }
            }
        }
        out
    }

    /// Whether the triple is accepted (FDEF-103). `undefined` at the top permits any group and
    /// subgroup pair that some discipline allows; an empty value counts as `undefined`.
    pub fn accepts(&self, generic: &str, group: &str, subgroup: &str) -> bool {
        let or_undefined = |s: &str| if s.is_empty() { UNDEFINED } else { s }.to_string();
        let (generic, group, subgroup) = (
            or_undefined(generic),
            or_undefined(group),
            or_undefined(subgroup),
        );
        if !self.generic.contains_key(&generic) {
            return false;
        }
        if group == UNDEFINED && subgroup == UNDEFINED {
            return true;
        }
        self.subgroups_of(&generic, &group)
            .contains(&subgroup.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_have_the_sizes_the_spec_gives() {
        let c = classification();
        assert_eq!(c.generic.len(), 5);
        assert_eq!(c.groups.len(), 120);
        assert_eq!(c.subgroups.len(), 190);
        // Every key the combinations name is in its list.
        for a in &c.allowed {
            assert!(c.generic.contains_key(&a.generic), "{}", a.generic);
            assert!(c.groups.contains_key(&a.group), "{}", a.group);
            for s in &a.subgroups {
                assert!(c.subgroups.contains_key(s), "{s}");
            }
        }
    }

    #[test]
    fn combinations_are_filtered_and_checked() {
        // FDEF-103: the group choice follows the discipline, the subgroup the group.
        let c = classification();
        assert!(c.groups_of("electrical_engineering").contains(&"terminals"));
        assert!(!c.groups_of("mechanics").contains(&"relays_contactors"));
        assert_eq!(
            c.subgroups_of("electrical_engineering", "relays_contactors"),
            ["undefined", "general", "contactors", "auxiliary_block"]
        );
        assert!(c.accepts("electrical_engineering", "relays_contactors", "contactors"));
        assert!(!c.accepts("electrical_engineering", "relays_contactors", "terminal"));
        assert!(
            c.accepts("undefined", "terminals", "end_clamp"),
            "undefined permits any"
        );
        assert!(c.accepts("", "", ""));
        assert!(!c.accepts("cooking", "", ""));
    }
}
