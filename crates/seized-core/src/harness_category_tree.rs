//! The levels of the harness library's category tree (spec HDOC-062, HLIB-065): the types,
//! which are the library's own categories, and properties of the parts, in the user's order.

use crate::harness_library::{self as hl, Category};
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::settings::Settings;

/// The levels in use from the top, their keys separated by commas.
pub const SETTING: &str = "user.harness.library.category_tree";
/// The page of the settings dialog the levels are arranged on.
pub const PAGE: &str = "Harness library/Category tree";
pub const DEFAULT: &str = "type,manufacturer";

/// What a level of the tree divides the parts by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The categories; always in use.
    Type,
    Manufacturer,
    Supplier,
    Status,
}

impl Level {
    pub const ALL: [Level; 4] = [
        Level::Type,
        Level::Manufacturer,
        Level::Supplier,
        Level::Status,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Level::Type => "type",
            Level::Manufacturer => "manufacturer",
            Level::Supplier => "supplier",
            Level::Status => "status",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Level::Type => "Type",
            Level::Manufacturer => "Manufacturer",
            Level::Supplier => "Supplier",
            Level::Status => "Status",
        }
    }

    /// What part `o` is filed under on this level; empty: nowhere.
    fn of(self, o: &Object) -> String {
        match self {
            Level::Type => o.text(hl::CATEGORY_KEY).to_string(),
            Level::Manufacturer => o.text(parts::MANUFACTURER_KEY).to_string(),
            Level::Supplier => o.text(parts::SUPPLIER_KEY).to_string(),
            Level::Status => crate::harness_part::status(o).label().to_string(),
        }
    }
}

/// The levels `text` names, each once; Type cannot be missing and comes first then.
pub fn parse(text: &str) -> Vec<Level> {
    let mut out: Vec<Level> = Vec::new();
    for l in text
        .split(',')
        .filter_map(|k| Level::ALL.into_iter().find(|l| l.key() == k.trim()))
    {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    if !out.contains(&Level::Type) {
        out.insert(0, Level::Type);
    }
    out
}

pub fn levels(s: &Settings) -> Vec<Level> {
    parse(&s.text(SETTING))
}

pub fn to_text(levels: &[Level]) -> String {
    let keys: Vec<&str> = levels.iter().map(|l| l.key()).collect();
    keys.join(",")
}

/// The way from the top of the tree to a node: each level's value. Type's is a category's
/// key.
pub type Place = Vec<(Level, String)>;

/// A node of the tree, before the nodes below it.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub place: Place,
    pub depth: usize,
    pub name: String,
    /// The category the node is, for its commands.
    pub category: Option<Category>,
    /// Other nodes lie below.
    pub parent: bool,
}

impl Node {
    /// Tells the node apart: a category at the top has its own key.
    pub fn key(&self) -> String {
        key(&self.place)
    }
}

/// The key of the node at `place`.
pub fn key(place: &[(Level, String)]) -> String {
    match place {
        [(Level::Type, category)] => category.clone(),
        _ => place
            .iter()
            .map(|(l, v)| format!("{}={v}", l.key()))
            .collect::<Vec<_>>()
            .join("\u{1f}"),
    }
}

fn library_parts(doc: &Document) -> impl Iterator<Item = &Object> {
    doc.of_class(parts::CLASS)
}

/// The parts filed at `place`, by part number. A category holds its own parts only, not
/// those of the categories below it.
pub fn parts_at(doc: &Document, place: &[(Level, String)]) -> Vec<ObjectId> {
    let mut out: Vec<&Object> = library_parts(doc)
        .filter(|o| place.iter().all(|(l, v)| l.of(o) == *v))
        .collect();
    out.sort_by(|a, b| a.text(parts::NUMBER_KEY).cmp(b.text(parts::NUMBER_KEY)));
    out.into_iter().map(|o| o.id).collect()
}

/// Whether part `o` lies at `place` or below it.
pub fn holds(place: &[(Level, String)], o: &Object) -> bool {
    place.iter().all(|(l, v)| {
        let mine = l.of(o);
        mine == *v
            || *l == Level::Type
                && mine
                    .strip_prefix(v.as_str())
                    .is_some_and(|r| r.starts_with('/'))
    })
}

/// The nodes seen where those of the keys `closed` are closed.
pub fn open_nodes<'n>(
    closed: &std::collections::BTreeSet<String>,
    nodes: &'n [Node],
) -> Vec<&'n Node> {
    let mut hidden_below = usize::MAX;
    nodes
        .iter()
        .filter(|n| {
            if n.depth > hidden_below {
                return false;
            }
            hidden_below = if closed.contains(&n.key()) {
                n.depth
            } else {
                usize::MAX
            };
            true
        })
        .collect()
}

/// The tree of a library with categories `cats`, by `levels`. At the top every category
/// shows, below another level only those the parts there need.
pub fn nodes(doc: &Document, cats: &[Category], levels: &[Level]) -> Vec<Node> {
    let all: Vec<&Object> = library_parts(doc).collect();
    let mut out = Vec::new();
    below(&mut out, cats, levels, &all, &Vec::new(), 0);
    out
}

fn below(
    out: &mut Vec<Node>,
    cats: &[Category],
    levels: &[Level],
    parts: &[&Object],
    place: &Place,
    depth: usize,
) {
    let Some((&level, rest)) = levels.split_first() else {
        return;
    };
    let at = |v: &str| {
        let mut p = place.clone();
        p.push((level, v.to_string()));
        p
    };
    if level == Level::Type {
        for c in cats {
            let key = c.key();
            let under = format!("{key}/");
            let needed = |o: &&Object| {
                let k = o.text(hl::CATEGORY_KEY);
                k == key || k.starts_with(&under)
            };
            if !place.is_empty() && !parts.iter().any(needed) {
                continue;
            }
            let here = out.len();
            let depth = depth + c.path.len() - 1;
            out.push(Node {
                place: at(&key),
                depth,
                name: c.name().to_string(),
                category: Some(c.clone()),
                parent: cats
                    .iter()
                    .any(|x| x.path.len() > c.path.len() && x.path.starts_with(&c.path)),
            });
            let own: Vec<&Object> = parts
                .iter()
                .copied()
                .filter(|o| o.text(hl::CATEGORY_KEY) == key)
                .collect();
            below(out, cats, rest, &own, &at(&key), depth + 1);
            out[here].parent |= out.len() > here + 1;
        }
        return;
    }
    let mut values: Vec<String> = parts.iter().map(|o| level.of(o)).collect();
    values.sort();
    values.dedup();
    for v in values.into_iter().filter(|v| !v.is_empty()) {
        let own: Vec<&Object> = parts.iter().copied().filter(|o| level.of(o) == v).collect();
        let here = out.len();
        out.push(Node {
            place: at(&v),
            depth,
            name: v.clone(),
            category: None,
            parent: false,
        });
        below(out, cats, rest, &own, &at(&v), depth + 1);
        out[here].parent = out.len() > here + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_library::ItemType;
    use crate::value::Value;

    #[test]
    fn manufacturer_above_type_reorders_the_tree_and_type_stays() {
        // HDOC-062 AC.
        let mut doc = Document::new();
        for (n, cat, maker) in [
            ("C-1", "Connectors", "Acme"),
            ("C-2", "Connectors", "Bolt"),
            ("W-1", "Wires", "Acme"),
            ("W-2", "Wires", ""),
        ] {
            let mut o = Object::new(parts::CLASS);
            for (k, v) in [
                (parts::NUMBER_KEY, n),
                (hl::CATEGORY_KEY, cat),
                (parts::MANUFACTURER_KEY, maker),
            ] {
                o.props.insert_raw(k, 0, Value::Text(v.into()));
            }
            doc.insert(o);
        }
        let cat = |n: &str, item_type| Category {
            path: vec![n.into()],
            item_type,
        };
        let cats = [
            cat("Connectors", ItemType::Connector),
            cat("Splices", ItemType::Splice),
            cat("Wires", ItemType::Wire),
        ];
        let shown = |levels: &str| -> Vec<String> {
            nodes(&doc, &cats, &parse(levels))
                .iter()
                .map(|n| format!("{}{}", "-".repeat(n.depth), n.name))
                .collect()
        };
        assert_eq!(
            shown(DEFAULT),
            ["Connectors", "-Acme", "-Bolt", "Splices", "Wires", "-Acme"]
        );
        assert_eq!(
            shown("manufacturer,type"),
            ["Acme", "-Connectors", "-Wires", "Bolt", "-Connectors"]
        );
        assert_eq!(parse("supplier"), [Level::Type, Level::Supplier]);
        let place = vec![
            (Level::Manufacturer, "Acme".to_string()),
            (Level::Type, "Wires".to_string()),
        ];
        let found = parts_at(&doc, &place);
        assert_eq!(found.len(), 1);
        assert_eq!(doc.get(found[0]).unwrap().text(parts::NUMBER_KEY), "W-1");
    }
}
