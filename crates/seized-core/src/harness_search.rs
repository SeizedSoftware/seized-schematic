//! Finding objects in harness documents, 3D and 2D (T10.38, T14.23; spec HPRJ-031): the global
//! search takes the objects of the chosen category whose chosen field holds a value, sorted by
//! category, name or part number.

use crate::harness_doc as hd;
use crate::harness_paths as hpa;
use crate::object::{Document, Object, ObjectId};

fn holds(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.trim().to_lowercase())
}

/// An object that can be found.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// What is selected for it: itself in a 3D document, its elements on a drawing.
    pub ids: Vec<ObjectId>,
    /// The object that has its values.
    pub object: ObjectId,
    pub category: &'static str,
    pub name: String,
    pub number: String,
}

impl Hit {
    fn new(ids: Vec<ObjectId>, o: &Object, category: &'static str, name: String) -> Hit {
        let number = [hd::PART_KEY, hpa::PART_KEY].map(|k| o.text(k));
        Hit {
            ids,
            object: o.id,
            category,
            name,
            number: number.concat(),
        }
    }
}

/// The objects of 3D document `document`, in the order of its tree.
pub fn of_document(doc: &Document, document: ObjectId) -> Vec<Hit> {
    let groups = hd::tree(doc, document).into_iter();
    groups
        .flat_map(|g| g.rows.into_iter().map(move |id| (g.category, id)))
        .filter_map(|(c, id)| {
            let o = doc.get(id)?;
            let name = o.text(hd::NAME_KEY).to_string();
            Some(Hit::new(vec![id], o, c.label(), name))
        })
        .collect()
}

/// The objects of drawing `board`, in the order of its tree (HDOC-004).
pub fn of_drawing(doc: &Document, board: &Object) -> Vec<Hit> {
    let groups = crate::harness_board::tree(doc, board).into_iter();
    groups
        .flat_map(|g| g.rows.into_iter().map(move |r| (g.label, r)))
        .filter_map(|(label, r)| {
            let id = r.source.or_else(|| r.elements.first().copied())?;
            Some(Hit::new(r.elements, doc.get(id)?, label, r.label))
        })
        .collect()
}

/// The field the global search's second condition looks at (HPRJ-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    /// The part's number, and the numbers others have for it.
    PartNumber,
    /// Names and values of the properties: user-defined, free and foreign-system ones among
    /// them.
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

    fn matches(self, doc: &Document, hit: &Hit, value: &str) -> bool {
        let Some(o) = doc.get(hit.object) else {
            return false;
        };
        match self {
            Field::Name => holds(&hit.name, value),
            Field::PartNumber => {
                let external = || {
                    let part = hd::stored_part(doc, o);
                    part.map(|p| crate::harness_part::external_numbers(doc, p.id))
                        .unwrap_or_default()
                };
                holds(&hit.number, value) || external().iter().any(|n| holds(&n.number, value))
            }
            Field::AnyProperty => {
                let named = |key: &str| {
                    crate::user_properties::find(doc, key).is_some_and(|p| {
                        let shown = p.displayed.0.values().any(|t| holds(t, value));
                        shown || holds(&p.name, value)
                    })
                };
                holds(&hit.name, value)
                    || o.props
                        .iter()
                        .any(|(k, _, v)| v.as_text().is_some_and(|t| holds(t, value)) || named(k))
                    || crate::harness_platform::values(o)
                        .keys()
                        .any(|k| holds(crate::harness_platform::name(k), value))
            }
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

/// The global search (HPRJ-031): those of `all` in `category` (any without one) whose `field`
/// holds `value` (every one when the value is empty).
pub fn search(
    doc: &Document,
    all: Vec<Hit>,
    category: Option<&str>,
    field: Field,
    value: &str,
) -> Vec<Hit> {
    all.into_iter()
        .filter(|h| category.is_none_or(|c| c == h.category))
        .filter(|h| value.trim().is_empty() || field.matches(doc, h, value))
        .collect()
}

/// `hits` by `order`, backwards when `down`.
pub fn sort(hits: &mut [Hit], order: Order, down: bool) {
    hits.sort_by_cached_key(|h| {
        let (name, number) = (h.name.to_lowercase(), h.number.to_lowercase());
        match order {
            Order::Category => [h.category.to_string(), name, number],
            Order::Name => [name, number, String::new()],
            Order::PartNumber => [number, name, String::new()],
        }
    });
    if down {
        hits.reverse();
    }
}
