//! Library queries and search (T10.15; spec HLIB-036, HLIB-037): stored queries of AND
//! conditions with a types filter, the comparisons with their case rules and like patterns,
//! ranged values matching scalar conditions, linked-parts conditions and Where used; the
//! quick search over the identifying texts; the part number search.

use serde::{Deserialize, Serialize};

use crate::harness_library::{self as hl, ItemType};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::{DisplayFormat, Value, ValueType};

/// The stored queries of a library, as JSON (HLIB-036).
pub const QUERIES_KEY: &str = "parts_db.harness_queries";

/// The comparisons (HLIB-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Equals,
    NotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Contains,
    Like,
    NotLike,
    ExactlyEquals,
}

impl Op {
    pub const ALL: [Op; 10] = [
        Op::Equals,
        Op::NotEquals,
        Op::Less,
        Op::LessOrEqual,
        Op::Greater,
        Op::GreaterOrEqual,
        Op::Contains,
        Op::Like,
        Op::NotLike,
        Op::ExactlyEquals,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Op::Equals => "equals",
            Op::NotEquals => "not equals",
            Op::Less => "<",
            Op::LessOrEqual => "<=",
            Op::Greater => ">",
            Op::GreaterOrEqual => ">=",
            Op::Contains => "contains",
            Op::Like => "like",
            Op::NotLike => "not like",
            Op::ExactlyEquals => "exactly equals",
        }
    }

    /// The comparisons a property of type `t` takes (HLIB-036: operators depend on the
    /// property): order only for numbers, patterns only for texts.
    pub fn for_type(t: ValueType) -> &'static [Op] {
        match t {
            ValueType::Bool => &[Op::Equals, Op::NotEquals],
            ValueType::Int | ValueType::Dec | ValueType::Quantity(_) | ValueType::Coord => &[
                Op::Equals,
                Op::NotEquals,
                Op::Less,
                Op::LessOrEqual,
                Op::Greater,
                Op::GreaterOrEqual,
            ],
            _ => &[
                Op::Equals,
                Op::NotEquals,
                Op::Contains,
                Op::Like,
                Op::NotLike,
                Op::ExactlyEquals,
            ],
        }
    }

    fn numeric(self) -> bool {
        matches!(
            self,
            Op::Less | Op::LessOrEqual | Op::Greater | Op::GreaterOrEqual
        )
    }
}

/// One condition: a property, a comparison, a value; `linked` makes it a linked-parts
/// condition (HLIB-036: the part's accessories, wire terminals and crimp applicators).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub key: String,
    pub op: Op,
    pub value: String,
    #[serde(default)]
    pub linked: bool,
}

impl Default for Condition {
    /// A new row: the part number contains.
    fn default() -> Self {
        Condition {
            key: parts::NUMBER_KEY.into(),
            op: Op::Contains,
            value: String::new(),
            linked: false,
        }
    }
}

/// A stored query (HLIB-036).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Query {
    pub name: String,
    /// The types filter; all types when empty.
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
}

/// The properties held as a range by some items: the scalar key and its bounds (HLIB-036:
/// an outside diameter condition matches ranged and scalar items).
pub const RANGES: &[(&str, &str, &str)] = &[(
    pn::OUTSIDE_DIAMETER_KEY,
    "part.outside_diameter_min",
    "part.outside_diameter_max",
)];

/// The part number lists that link a part to others (HLIB-036's linked parts); accessories
/// are links of their own (T10.17).
pub const LINK_KEYS: &[&str] = &[
    "part.harness_wire_terminals",
    "part.harness_cavity_plugs",
    "part.harness_cavity_seals",
    crate::harness_cable::APPLICATORS_KEY,
];

/// Whether `text` matches like-pattern `pattern` (HLIB-036): `*` any run, `?` one
/// character, `[a-c]` a set, `[!aqt]` a negated set; case ignored.
pub fn like(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    fn set(p: &[char], c: char) -> Option<(bool, usize)> {
        // p starts after '['; returns (matches, length of the set including ']').
        let (neg, start) = if p.first() == Some(&'!') {
            (true, 1)
        } else {
            (false, 0)
        };
        let end = p[start..].iter().position(|x| *x == ']')? + start;
        let body = &p[start..end];
        let mut hit = false;
        let mut k = 0;
        while k < body.len() {
            if k + 2 < body.len() && body[k + 1] == '-' {
                hit |= body[k] <= c && c <= body[k + 2];
                k += 3;
            } else {
                hit |= body[k] == c;
                k += 1;
            }
        }
        Some((hit != neg, end + 1))
    }
    fn go(t: &[char], p: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => (0..=t.len()).any(|k| go(&t[k..], &p[1..])),
            Some('?') => !t.is_empty() && go(&t[1..], &p[1..]),
            Some('[') => match (t.first(), set(&p[1..], *t.first().unwrap_or(&'\0'))) {
                (Some(_), Some((true, n))) => go(&t[1..], &p[1 + n..]),
                (Some(_), Some((false, _))) | (None, _) => false,
                (Some(c), None) => *c == '[' && go(&t[1..], &p[1..]),
            },
            Some(c) => t.first() == Some(c) && go(&t[1..], &p[1..]),
        }
    }
    go(&t, &p)
}

fn number(s: &str) -> Option<f64> {
    s.trim()
        .replace(',', ".")
        .split_whitespace()
        .next()
        .and_then(|x| x.parse().ok())
}

fn value_number(v: &Value) -> Option<f64> {
    v.as_quantity()
        .map(|q| q.base)
        .or_else(|| v.as_dec())
        .or_else(|| v.as_int().map(|i| i as f64))
}

/// Whether text `have` meets `op value`.
fn compare(have: &str, op: Op, want: &str) -> bool {
    match op {
        Op::Equals => {
            have.trim().eq_ignore_ascii_case(want.trim())
                || matches!((number(have), number(want)), (Some(a), Some(b)) if (a - b).abs() < 1e-9)
        }
        Op::NotEquals => !compare(have, Op::Equals, want),
        Op::ExactlyEquals => have.trim() == want.trim(),
        Op::Contains => have.to_lowercase().contains(&want.trim().to_lowercase()),
        Op::Like => like(have.trim(), want.trim()),
        Op::NotLike => !like(have.trim(), want.trim()),
        Op::Less | Op::LessOrEqual | Op::Greater | Op::GreaterOrEqual => {
            match (number(have), number(want)) {
                (Some(a), Some(b)) => num_cmp(a, op, b),
                _ => false,
            }
        }
    }
}

fn num_cmp(a: f64, op: Op, b: f64) -> bool {
    match op {
        Op::Less => a < b,
        Op::LessOrEqual => a <= b + 1e-9,
        Op::Greater => a > b,
        Op::GreaterOrEqual => a + 1e-9 >= b,
        _ => false,
    }
}

/// Whether part `o` meets condition `c` on its own properties.
fn meets(o: &Object, c: &Condition, fmt: &DisplayFormat) -> bool {
    // A ranged item meets a numeric condition when some value of its range does.
    if let Some((_, lo, hi)) = RANGES.iter().find(|(k, _, _)| *k == c.key)
        && let (Some(a), Some(b)) = (
            o.get(lo).and_then(value_number),
            o.get(hi).and_then(value_number),
        )
        && let Some(v) = number(&c.value)
    {
        return match c.op {
            Op::Less => a < v,
            Op::LessOrEqual => a <= v + 1e-9,
            Op::Greater => b > v,
            Op::GreaterOrEqual => b + 1e-9 >= v,
            Op::Equals => a <= v + 1e-9 && v <= b + 1e-9,
            Op::NotEquals => !(a <= v + 1e-9 && v <= b + 1e-9),
            _ => false,
        };
    }
    let have = match o.get(&c.key) {
        Some(v) if c.op.numeric() => {
            value_number(v).map_or_else(|| v.display(fmt), |n| n.to_string())
        }
        Some(v) => v.display(fmt),
        None => String::new(),
    };
    compare(&have, c.op, &c.value)
}

/// The part numbers part `o` links to (HLIB-036): its lists and its accessories.
pub fn linked_numbers(doc: &Document, o: &Object) -> Vec<String> {
    let mut out: Vec<String> = LINK_KEYS
        .iter()
        .flat_map(|k| {
            o.text(k)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .collect();
    out.extend(crate::harness_part_extras::accessory_numbers(doc, o.id));
    out
}

fn by_number<'a>(doc: &'a Document, n: &str) -> Option<&'a Object> {
    doc.of_class(parts::CLASS)
        .find(|p| parts::Part(p).number() == n)
}

/// Whether part `o` meets condition `c`, itself or by a part it links to.
pub fn met(doc: &Document, o: &Object, c: &Condition, fmt: &DisplayFormat) -> bool {
    if c.linked {
        linked_numbers(doc, o)
            .iter()
            .filter_map(|n| by_number(doc, n))
            .any(|l| meets(l, c, fmt))
    } else {
        meets(o, c, fmt)
    }
}

/// The parts of library `doc` answering query `q` (HLIB-036), by part number.
pub fn run(doc: &Document, q: &Query, fmt: &DisplayFormat) -> Vec<ObjectId> {
    let mut out: Vec<&Object> = doc
        .of_class(parts::CLASS)
        .filter(|o| {
            let Some(t) = hl::item_type(o) else {
                return false;
            };
            if !q.types.is_empty() && !q.types.iter().any(|k| k == t.key()) {
                return false;
            }
            q.conditions.iter().all(|c| met(doc, o, c, fmt))
        })
        .collect();
    out.sort_by(|a, b| parts::Part(a).number().cmp(parts::Part(b).number()));
    out.into_iter().map(|o| o.id).collect()
}

/// Where used (HLIB-036): the parts linking to part `id`.
pub fn where_used(doc: &Document, id: ObjectId) -> Vec<ObjectId> {
    let Some(n) = doc.get(id).map(|o| parts::Part(o).number().to_string()) else {
        return Vec::new();
    };
    doc.of_class(parts::CLASS)
        .filter(|o| linked_numbers(doc, o).contains(&n))
        .map(|o| o.id)
        .collect()
}

/// The texts the quick search matches (HLIB-037): part number, the three designations,
/// description, family, the ERP number, and free properties' names and values.
fn quick_texts(doc: &Document, o: &Object, fmt: &DisplayFormat) -> Vec<String> {
    let mut out: Vec<String> = [
        parts::NUMBER_KEY,
        "part.harness_designation_1",
        "part.harness_designation_2",
        "part.harness_designation_3",
        "part.description",
        "part.family",
        parts::ERP_KEY,
    ]
    .iter()
    .filter_map(|k| o.get(k).map(|v| v.display(fmt)))
    .collect();
    out.extend(
        crate::harness_part::external_numbers(doc, o.id)
            .into_iter()
            .map(|n| n.number),
    );
    out.extend(crate::harness_part_extras::free_texts(o));
    out
}

/// The quick search (HLIB-037): the parts with `text` in one of their identifying texts.
pub fn quick_search(doc: &Document, text: &str, fmt: &DisplayFormat) -> Vec<ObjectId> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return Vec::new();
    }
    doc.of_class(parts::CLASS)
        .filter(|o| hl::item_type(o).is_some())
        .filter(|o| {
            quick_texts(doc, o, fmt)
                .iter()
                .any(|x| x.to_lowercase().contains(&t))
        })
        .map(|o| o.id)
        .collect()
}

/// The part number search (HLIB-037).
pub fn number_search(doc: &Document, text: &str) -> Vec<ObjectId> {
    let t = text.trim().to_lowercase();
    doc.of_class(parts::CLASS)
        .filter(|o| !t.is_empty() && parts::Part(o).number().to_lowercase().contains(&t))
        .map(|o| o.id)
        .collect()
}

/// The parts tagged `tag` among `ids` (HLIB-037's tag filter).
pub fn with_tag(doc: &Document, ids: &[ObjectId], tag: &str) -> Vec<ObjectId> {
    ids.iter()
        .copied()
        .filter(|id| {
            doc.get(*id).is_some_and(|o| {
                o.text(crate::harness_navigator::TAGS_KEY)
                    .lines()
                    .any(|l| l.trim().eq_ignore_ascii_case(tag.trim()))
            })
        })
        .collect()
}

/// Every tag of the library.
pub fn tags(doc: &Document) -> Vec<String> {
    let mut v: Vec<String> = doc
        .of_class(parts::CLASS)
        .flat_map(|o| {
            o.text(crate::harness_navigator::TAGS_KEY)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// The library's stored queries.
pub fn stored(doc: &Document) -> Vec<Query> {
    doc.of_class(parts::DATABASE_CLASS)
        .next()
        .map(|r| r.text(QUERIES_KEY))
        .filter(|t| !t.is_empty())
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default()
}

fn store(doc: &Document, all: &[Query]) -> Result<crate::command::Change, String> {
    let root = doc
        .of_class(parts::DATABASE_CLASS)
        .next()
        .ok_or("No library")?;
    Ok(crate::command::Change::set(
        root.id,
        QUERIES_KEY,
        Value::Text(serde_json::to_string(all).expect("queries serialize")),
    ))
}

/// Update/save (HLIB-036): stores `q` under its name, replacing a query of that name; a
/// changed name stores a second query.
pub fn save(doc: &Document, q: &Query) -> Result<crate::command::Change, String> {
    if q.name.trim().is_empty() {
        return Err("The query needs a name".into());
    }
    let mut all = stored(doc);
    match all.iter_mut().find(|x| x.name == q.name.trim()) {
        Some(x) => *x = q.clone(),
        None => all.push(Query {
            name: q.name.trim().to_string(),
            ..q.clone()
        }),
    }
    store(doc, &all)
}

/// Delete (HLIB-036): the stored query goes; the caller keeps its conditions.
pub fn delete(doc: &Document, name: &str) -> Result<crate::command::Change, String> {
    let mut all = stored(doc);
    all.retain(|q| q.name != name);
    store(doc, &all)
}

/// The types a query may filter by.
pub fn types() -> &'static [ItemType] {
    ItemType::ALL
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::harness_part as hp;
    use crate::props::PropertyRegistry;
    use crate::value::Lang;

    fn library() -> (Session, ObjectId) {
        let mut doc = Document::new();
        let mut root = parts::new_database("Lib");
        let mut cats = Vec::new();
        for (n, t) in [
            ("Wires", ItemType::Wire),
            ("Terminals", ItemType::WireTerminal),
            ("Connectors", ItemType::Connector),
        ] {
            cats = hl::add_category(&cats, &[], n, t).unwrap();
        }
        root.props.insert_raw(
            hl::CATEGORIES_KEY,
            0,
            Value::Text(hl::categories_text(&cats)),
        );
        let id = root.id;
        doc.insert(root);
        let s = Session::new(doc, PropertyRegistry::standard());
        (s, id)
    }

    fn item(s: &mut Session, root: ObjectId, t: ItemType, n: &str, cat: &str) -> ObjectId {
        let data = hp::NewItem {
            number: n.into(),
            category: cat.into(),
            ..hp::NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, t, &data).unwrap();
        let Change::Insert(mut o) = c else {
            unreachable!()
        };
        o.props.insert_raw(
            "part.harness_designation_1",
            0,
            Value::Text(format!("{n}-designation")),
        );
        s.commit_system("new", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn fmt() -> DisplayFormat {
        DisplayFormat::new(Lang::new("en"), Lang::new("en"))
    }

    #[test]
    fn like_patterns() {
        for (t, p, want) in [
            ("A123B", "*123*", true),
            ("abc", "???", true),
            ("abcd", "???", false),
            ("banana", "[a-c]*", true),
            ("melon", "[a-c]*", false),
            ("melon", "[!aqt]*", true),
            ("apple", "[!aqt]*", false),
            ("FES-1", "FES*", true),
            ("fes-1", "FES*", true),
        ] {
            assert_eq!(like(t, p), want, "{t} like {p}");
        }
    }

    #[test]
    fn ranged_and_scalar_diameters_and_linked_parts() {
        let (mut s, root) = library();
        let w = item(&mut s, root, ItemType::Wire, "W-1", "Wires");
        let w2 = item(&mut s, root, ItemType::Wire, "W-3", "Wires");
        let t = item(&mut s, root, ItemType::WireTerminal, "T-1", "Terminals");
        let t2 = item(&mut s, root, ItemType::WireTerminal, "T-9", "Terminals");
        let c = item(&mut s, root, ItemType::Connector, "C-1", "Connectors");
        let set = |id, k: &str, v: f64| {
            Change::set(
                id,
                k,
                Value::Quantity(crate::units::Quantity::in_base(
                    crate::units::UnitGroup::Length,
                    v,
                )),
            )
        };
        s.commit_system(
            "values",
            vec![
                set(w, pn::OUTSIDE_DIAMETER_KEY, 1.8),
                set(w2, pn::OUTSIDE_DIAMETER_KEY, 3.0),
                set(t, "part.outside_diameter_min", 1.5),
                set(t, "part.outside_diameter_max", 2.5),
                set(t2, "part.outside_diameter_min", 4.0),
                set(t2, "part.outside_diameter_max", 6.0),
                Change::set(c, "part.harness_wire_terminals", Value::Text("T-1".into())),
            ],
        )
        .unwrap();
        // T10.15 AC: outside diameter <= 2 finds both the ranged and the scalar item.
        let q = Query {
            name: "thin".into(),
            types: Vec::new(),
            conditions: vec![Condition {
                key: pn::OUTSIDE_DIAMETER_KEY.into(),
                op: Op::LessOrEqual,
                value: "2".into(),
                linked: false,
            }],
        };
        let mut got = run(&s.doc, &q, &fmt());
        got.sort();
        let mut want = vec![w, t];
        want.sort();
        assert_eq!(got, want);
        // The types filter.
        let q2 = Query {
            types: vec![ItemType::Wire.key().into()],
            ..q.clone()
        };
        assert_eq!(run(&s.doc, &q2, &fmt()), vec![w]);
        // A linked-parts condition and Where used.
        let linked = Query {
            name: "with thin terminals".into(),
            types: Vec::new(),
            conditions: vec![Condition {
                key: pn::OUTSIDE_DIAMETER_KEY.into(),
                op: Op::LessOrEqual,
                value: "2".into(),
                linked: true,
            }],
        };
        assert_eq!(run(&s.doc, &linked, &fmt()), vec![c]);
        assert_eq!(where_used(&s.doc, t), vec![c]);
        // Stored queries: a changed name stores a second one; delete removes one.
        let ch = save(&s.doc, &q).unwrap();
        s.commit_system("q", vec![ch]).unwrap();
        let renamed = Query {
            name: "thinner".into(),
            ..q.clone()
        };
        let ch = save(&s.doc, &renamed).unwrap();
        s.commit_system("q", vec![ch]).unwrap();
        assert_eq!(stored(&s.doc).len(), 2);
        let ch = save(&s.doc, &renamed).unwrap();
        s.commit_system("q", vec![ch]).unwrap();
        assert_eq!(stored(&s.doc).len(), 2);
        let ch = delete(&s.doc, "thin").unwrap();
        s.commit_system("q", vec![ch]).unwrap();
        assert_eq!(stored(&s.doc)[0].name, "thinner");
        // The quick search finds a designation substring; the part number search.
        assert_eq!(quick_search(&s.doc, "t-9-desig", &fmt()), vec![t2]);
        assert_eq!(number_search(&s.doc, "w-").len(), 2);
    }

    #[test]
    fn comparisons_follow_their_case_rules() {
        assert!(compare("Black", Op::Equals, "black"));
        assert!(!compare("Black", Op::ExactlyEquals, "black"));
        assert!(compare("Black", Op::ExactlyEquals, "Black"));
        assert!(compare("Black", Op::NotEquals, "red"));
        assert!(compare("Blackish", Op::Contains, "ACK"));
        assert!(compare("FES-2", Op::NotLike, "XY*"));
        assert!(compare("2.5", Op::Greater, "2"));
        assert!(!compare("abc", Op::Greater, "2"));
    }

    #[test]
    fn operators_follow_the_property_type() {
        // HLIB-036: order only for numbers.
        assert!(Op::for_type(ValueType::Dec).contains(&Op::Less));
        assert!(!Op::for_type(ValueType::Dec).contains(&Op::Like));
        assert!(!Op::for_type(ValueType::Text).contains(&Op::Less));
        assert_eq!(Op::for_type(ValueType::Bool), [Op::Equals, Op::NotEquals]);
    }
}
