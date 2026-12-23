//! Finding objects in harness 3D documents (T10.38; spec HPRJ-027, HPRJ-031): the tree view
//! filter keeps the categories with an object whose name holds the text; the global search
//! takes the objects of the chosen categories whose chosen field holds a value, sorted by
//! category, name or part number.

use crate::harness_doc::{self as hd, Category, TreeGroup};
use crate::object::{Document, Object, ObjectId};

fn holds(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.trim().to_lowercase())
}

/// The tree view filter (HPRJ-027): the rows whose name or REFDES holds `text` (any case),
/// and only the categories left with rows. An empty filter keeps everything.
pub fn filter_tree(doc: &Document, groups: Vec<TreeGroup>, text: &str) -> Vec<TreeGroup> {
    if text.trim().is_empty() {
        return groups;
    }
    groups
        .into_iter()
        .filter_map(|mut g| {
            g.rows.retain(|id| {
                doc.get(*id)
                    .is_some_and(|o| holds(o.text(hd::NAME_KEY), text))
            });
            (!g.rows.is_empty()).then_some(g)
        })
        .collect()
}

/// The field the global search's second condition looks at (HPRJ-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    PartNumber,
    /// Any text property: user-defined, free and foreign-system properties among them.
    AnyProperty,
}

impl Field {
    pub const ALL: [Field; 3] = [Field::Name, Field::PartNumber, Field::AnyProperty];

    pub fn label(self) -> &'static str {
        match self {
            Field::Name => "Name",
            Field::PartNumber => "Part number",
            Field::AnyProperty => "Any property",
        }
    }

    fn matches(self, o: &Object, value: &str) -> bool {
        match self {
            Field::Name => holds(o.text(hd::NAME_KEY), value),
            Field::PartNumber => {
                holds(o.text(hd::PART_KEY), value)
                    || holds(o.text(crate::harness_paths::PART_KEY), value)
            }
            Field::AnyProperty => o
                .props
                .iter()
                .any(|(_, _, v)| v.as_text().is_some_and(|t| holds(t, value))),
        }
    }
}

/// How the results are sorted (HPRJ-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    Category,
    Name,
    PartNumber,
}

/// The global search (HPRJ-031): the objects of `document` in `categories` (all when empty)
/// whose `field` holds `value` (every one when the value is empty), sorted by `order`.
pub fn search(
    doc: &Document,
    document: ObjectId,
    categories: &[Category],
    field: Field,
    value: &str,
    order: Order,
) -> Vec<ObjectId> {
    let mut found: Vec<&Object> = hd::tree(doc, document)
        .into_iter()
        .filter(|g| categories.is_empty() || categories.contains(&g.category))
        .flat_map(|g| g.rows)
        .filter_map(|id| doc.get(id))
        .filter(|o| value.trim().is_empty() || field.matches(o, value))
        .collect();
    let number = |o: &Object| {
        let n = o.text(hd::PART_KEY);
        if n.is_empty() {
            o.text(crate::harness_paths::PART_KEY).to_string()
        } else {
            n.to_string()
        }
    };
    match order {
        Order::Category => {
            found.sort_by_key(|o| (hd::category(o), o.text(hd::NAME_KEY).to_string()))
        }
        Order::Name => found.sort_by_key(|o| o.text(hd::NAME_KEY).to_lowercase()),
        Order::PartNumber => found.sort_by_key(|o| number(o)),
    }
    found.into_iter().map(|o| o.id).collect()
}
