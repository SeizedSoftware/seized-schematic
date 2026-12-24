//! Comparing nailboards (T10.83; spec HDOC-039): the objects of two nailboards' sources,
//! matched by kind and name, or by what they are where the name changed, and the chosen properties that differ, or the objects only one
//! of them has.
//!
//! The comparison is set up on the first nailboard (the second nailboard, the object kinds
//! and the properties) and kept there, so Update compares again after either changed. The
//! results are worked out when asked, never stored: they would be stale after the next edit.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_nailboard as nb;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_project as hpj;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The first nailboard's comparison setup, as JSON ([`Setup`]).
pub const SETUP_KEY: &str = "harness_nailboard.compare";

/// The object kinds compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Part,
    Wire,
    Cable,
    Bundle,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Part, Kind::Wire, Kind::Cable, Kind::Bundle];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Part => "Parts",
            Kind::Wire => "Wires",
            Kind::Cable => "Cables",
            Kind::Bundle => "Bundles",
        }
    }

    fn of(o: &Object) -> Option<Kind> {
        if o.class == hd::PLACEMENT_CLASS {
            return Some(Kind::Part);
        }
        if o.class != hd::PATH_CLASS {
            return None;
        }
        match o.text(hd::PATH_KIND_KEY) {
            "wire" => Some(Kind::Wire),
            "cable" => Some(Kind::Cable),
            "bundle" => Some(Kind::Bundle),
            _ => None,
        }
    }
}

/// The properties compared: key and caption.
pub const PROPERTIES: &[(&str, &str)] = &[
    ("part_number", "Part number"),
    ("variant", "Variant"),
    ("type", "Type"),
    ("harness", "Wire harness"),
    ("length", "Length"),
    ("from", "Source"),
    ("to", "Target"),
    (FREE, "Free properties"),
];

/// Every free property of the two objects, a result each.
const FREE: &str = "free";

/// The property row of an object that has another name on the second nailboard.
pub const RENAMED: &str = "Name";

/// The property row of an object one nailboard lacks.
pub const PRESENT: &str = "Present";

/// A comparison's setup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub other: ObjectId,
    pub kinds: Vec<Kind>,
    pub properties: Vec<String>,
}

impl Setup {
    /// Comparing with `other`: every kind and property.
    pub fn new(other: ObjectId) -> Self {
        Setup {
            other,
            kinds: Kind::ALL.to_vec(),
            properties: PROPERTIES.iter().map(|(k, _)| (*k).to_string()).collect(),
        }
    }
}

/// Nailboard `o`'s comparison setup, if it has one.
pub fn setup(o: &Object) -> Option<Setup> {
    serde_json::from_str(o.get(SETUP_KEY)?.as_text()?).ok()
}

/// The change keeping `s` on nailboard `id`; refused without a kind or a property.
pub fn store(id: ObjectId, s: &Setup) -> Result<Change, String> {
    if s.kinds.is_empty() {
        return Err("Choose the object kinds to compare".into());
    }
    if s.properties.is_empty() {
        return Err("Choose the properties to compare".into());
    }
    if s.other == id {
        return Err("Choose another nailboard".into());
    }
    Ok(Change::set(
        id,
        SETUP_KEY,
        Value::Text(serde_json::to_string(s).expect("a setup serializes")),
    ))
}

/// One result: an object's property whose value differs, or [`PRESENT`] for an object only
/// one nailboard has.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub kind: Kind,
    pub name: String,
    pub property: String,
    pub first: String,
    pub second: String,
    pub first_object: Option<ObjectId>,
    pub second_object: Option<ObjectId>,
}

fn name_of(doc: &Document, id: ObjectId) -> String {
    doc.get(id)
        .map(|o| o.text(hd::NAME_KEY).to_string())
        .unwrap_or_default()
}

fn end_text(doc: &Document, o: &Object, side: EndSide) -> String {
    match hpa::end(o, side) {
        End::Pin { placement, pin } => crate::harness_prefs::device_pin(
            &name_of(doc, placement),
            &doc.get(pin)
                .map(|p| p.text(crate::harness_pins::DESIGNATION_KEY).to_string())
                .unwrap_or_default(),
        ),
        End::Aux(a) => name_of(doc, a),
        End::Free(_) => String::new(),
    }
}

/// Object `o`'s value of property `key`.
fn value(doc: &Document, o: &Object, key: &str) -> String {
    let path = o.class == hd::PATH_CLASS;
    match key {
        "part_number" if path => o.text(hpa::PART_KEY).to_string(),
        "part_number" => o.text(hd::PART_KEY).to_string(),
        "variant" if path => o.text(hpa::VARIANT_KEY).to_string(),
        "variant" => o.text(hd::VARIANT_KEY).to_string(),
        "type" if path => o.text(hd::PATH_KIND_KEY).to_string(),
        "type" => hd::item_type(o)
            .map(|t| t.label().to_string())
            .unwrap_or_default(),
        "harness" => crate::harness_groups::harness_of(doc, o)
            .map(|h| name_of(doc, h))
            .unwrap_or_default(),
        "length" if path => format!(
            "{:.1}",
            crate::harness_reports::rounded(doc, crate::harness_routing::length(doc, o))
        ),
        "from" if path => end_text(doc, o, EndSide::A),
        "to" if path => end_text(doc, o, EndSide::B),
        _ => String::new(),
    }
}

/// The free properties `x` or `y` has, by name, with the value in each.
fn free_values(x: &Object, y: &Object) -> Vec<(String, String, String)> {
    let list = |o: &Object| crate::harness_part_extras::free_list(o.text(hpj::FREE_KEY));
    let mut all: BTreeMap<String, [String; 2]> = BTreeMap::new();
    for (k, o) in [x, y].into_iter().enumerate() {
        for f in list(o) {
            all.entry(f.name).or_default()[k] = format!("{} {}", f.value, f.unit).trim().into();
        }
    }
    all.into_iter().map(|(n, [p, q])| (n, p, q)).collect()
}

/// Nailboard `o`'s objects of `kinds`, by kind and then name.
fn objects<'d>(doc: &'d Document, o: &Object, kinds: &[Kind]) -> Vec<(Kind, &'d Object)> {
    let mut v: Vec<(Kind, &Object)> = nb::objects(doc, o)
        .into_iter()
        .filter_map(|x| Kind::of(x).filter(|k| kinds.contains(k)).map(|k| (k, x)))
        .collect();
    v.sort_by_key(|(k, x)| (*k, crate::harness_reports::natural(x.text(hd::NAME_KEY))));
    v
}

/// What a renamed object is known by: for a part its part number, type and variant, and with
/// `placed` its place too; for a wire, cable or bundle its kind and the parts it joins, as
/// `same` pairs them. None for an object that says too little of itself.
fn mark(doc: &Document, o: &Object, placed: bool, same: &Pairs) -> Option<String> {
    let of = |key| value(doc, o, key);
    if o.class == hd::PLACEMENT_CLASS {
        let number = of("part_number");
        if number.is_empty() && !placed {
            return None;
        }
        let at = placed.then(|| hd::position(o).map(|v| (v * 1000.0).round() as i64));
        return Some(format!(
            "{number}\n{}\n{}\n{at:?}",
            of("type"),
            of("variant")
        ));
    }
    let end = |side| match hpa::end(o, side) {
        End::Pin { placement, pin } => {
            let pin = doc.get(pin)?.text(crate::harness_pins::DESIGNATION_KEY);
            Some(format!("{:?}.{pin}", same.first(placement)))
        }
        End::Aux(a) => Some(format!("{:?}", same.first(a))),
        End::Free(_) => None,
    };
    let (a, b) = (end(EndSide::A)?, end(EndSide::B)?);
    Some(format!("{}\n{a}\n{b}", of("part_number")))
}

/// The objects of the two nailboards that are the same one: second to first.
#[derive(Default)]
struct Pairs(HashMap<ObjectId, ObjectId>);

impl Pairs {
    /// The object of the first nailboard `id` is, itself for one of the first.
    fn first(&self, id: ObjectId) -> ObjectId {
        self.0.get(&id).copied().unwrap_or(id)
    }

    /// Pairs the objects of `a` and `b` without a partner whose `key` is the same, the n-th
    /// with the n-th; with `sure`, only where a key stands for one object on each side.
    fn add<K: PartialEq>(
        &mut self,
        a: &[(Kind, &Object)],
        b: &[(Kind, &Object)],
        sure: bool,
        key: impl Fn(&Object, &Pairs) -> Option<K>,
    ) {
        let taken: HashSet<ObjectId> = self.0.values().copied().collect();
        let left = |v: &[(Kind, &Object)], gone: &dyn Fn(ObjectId) -> bool| {
            v.iter()
                .filter(|(_, o)| !gone(o.id))
                .filter_map(|(kind, o)| Some(((*kind, key(o, self)?), o.id)))
                .collect::<Vec<_>>()
        };
        let a = left(a, &|id| taken.contains(&id));
        let mut b = left(b, &|id| self.0.contains_key(&id));
        let count =
            |v: &[((Kind, K), ObjectId)], k: &(Kind, K)| v.iter().filter(|(x, _)| x == k).count();
        let a: Vec<_> = a
            .iter()
            .filter(|(k, _)| !sure || (count(&a, k) == 1 && count(&b, k) == 1))
            .collect();
        for (k, first) in a {
            if let Some(at) = b.iter().position(|(x, _)| x == k) {
                self.0.insert(b.remove(at).1, *first);
            }
        }
    }

    /// Which object of `b` is which of `a`: two nailboards of one 3D document show the very
    /// same objects; else the name says it (the n-th of a name with the n-th); and what is
    /// left was renamed if only one object on each side is like it.
    fn of(doc: &Document, a: &[(Kind, &Object)], b: &[(Kind, &Object)]) -> Pairs {
        let mut p = Pairs::default();
        p.add(a, b, false, |o, _| Some(o.id));
        p.add(a, b, false, |o, _| Some(o.text(hd::NAME_KEY).to_string()));
        // The place first: of several like parts it tells which is which.
        for placed in [true, false] {
            p.add(a, b, true, |o, _| {
                (o.class == hd::PLACEMENT_CLASS)
                    .then(|| mark(doc, o, placed, &Pairs::default()))
                    .flatten()
            });
        }
        // The parts are paired by now, which the ends of wires go by.
        p.add(a, b, true, |o, p| {
            (o.class == hd::PATH_CLASS)
                .then(|| mark(doc, o, false, p))
                .flatten()
        });
        p
    }
}

/// Compares nailboard `first` with its setup's second nailboard (HDOC-039): the objects
/// matched as [`Pairs::of`] says, a changed name, each chosen property that differs, and the
/// objects only one has.
pub fn compare(doc: &Document, first: &Object) -> Result<Vec<Difference>, String> {
    let s = setup(first).ok_or("The nailboard is not compared with another")?;
    let second = doc
        .get(s.other)
        .ok_or("The nailboard compared with is gone")?;
    let a = objects(doc, first, &s.kinds);
    let b = objects(doc, second, &s.kinds);
    let props: Vec<(&'static str, &'static str)> = PROPERTIES
        .iter()
        .copied()
        .filter(|(k, _)| s.properties.iter().any(|p| p == k))
        .collect();
    let pairs = Pairs::of(doc, &a, &b);
    let second_of: HashMap<ObjectId, &Object> = b
        .iter()
        .filter_map(|(_, y)| Some((*pairs.0.get(&y.id)?, *y)))
        .collect();
    let mut out = Vec::new();
    let present =
        |kind, name: &str, first: Option<ObjectId>, second: Option<ObjectId>| Difference {
            kind,
            name: name.to_string(),
            property: PRESENT.to_string(),
            first: if first.is_some() { "Yes" } else { "No" }.to_string(),
            second: if second.is_some() { "Yes" } else { "No" }.to_string(),
            first_object: first,
            second_object: second,
        };
    for (kind, x) in a {
        let name = x.text(hd::NAME_KEY);
        let Some(y) = second_of.get(&x.id).copied() else {
            out.push(present(kind, name, Some(x.id), None));
            continue;
        };
        let names = [x, y].map(|o| o.text(hd::NAME_KEY).to_string());
        let renamed = std::iter::once((RENAMED.to_string(), names[0].clone(), names[1].clone()));
        let values = props.iter().flat_map(|(key, caption)| {
            if *key == FREE {
                return free_values(x, y);
            }
            vec![(caption.to_string(), value(doc, x, key), value(doc, y, key))]
        });
        out.extend(renamed.chain(values).filter(|(_, p, q)| p != q).map(
            |(property, first, second)| Difference {
                kind,
                name: name.to_string(),
                property,
                first,
                second,
                first_object: Some(x.id),
                second_object: Some(y.id),
            },
        ));
    }
    out.extend(
        b.into_iter()
            .filter(|(_, y)| !pairs.0.contains_key(&y.id))
            .map(|(kind, y)| present(kind, y.text(hd::NAME_KEY), None, Some(y.id))),
    );
    Ok(out)
}

/// Export (HDOC-039): the results as CSV, with the two nailboards' names as headers.
pub fn to_csv(first: &str, second: &str, diffs: &[Difference]) -> String {
    let mut rows = vec![vec![
        "Kind".to_string(),
        "Name".to_string(),
        "Property".to_string(),
        first.to_string(),
        second.to_string(),
    ]];
    rows.extend(diffs.iter().map(|d| {
        vec![
            d.kind.label().to_string(),
            d.name.clone(),
            d.property.clone(),
            d.first.clone(),
            d.second.clone(),
        ]
    }));
    crate::csv::write(&rows, ',')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    #[test]
    fn a_changed_wire_length_shows_in_the_comparison() {
        // HDOC-039 AC: change a wire length, compare again, and see the row.
        let (mut doc, r) = crate::harness_reports::tests::slice();
        let src = crate::harness_reports::sources(doc.get(r).unwrap())[0];
        // The workspace copied: the second nailboard draws the copy.
        let (copy, cs) = hpj::copy_subtree(&doc, src.document, "Copy");
        apply_raw(&mut doc, cs);
        let harness_copy = doc
            .children(copy)
            .find(|o| o.class == doc.get(src.harness).unwrap().class)
            .unwrap()
            .id;
        let board = |doc: &mut Document, d: ObjectId, h: ObjectId| {
            let mut o = Object::new(hpj::DOCUMENT_CLASS);
            o.props
                .insert_raw(nb::SOURCES_KEY, 0, Value::Text(format!("{} {}", d.0, h.0)));
            let id = o.id;
            doc.insert(o);
            id
        };
        let first = board(&mut doc, src.document, src.harness);
        let second = board(&mut doc, copy, harness_copy);
        assert!(
            compare(&doc, doc.get(first).unwrap()).is_err(),
            "not set up"
        );
        assert!(store(first, &Setup::new(first)).is_err());
        let c = store(first, &Setup::new(second)).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(compare(&doc, doc.get(first).unwrap()).unwrap(), []);
        // X2 of the copy moves away: its wires lengthen.
        let x2 = doc
            .children(copy)
            .find(|o| o.text(hd::NAME_KEY) == "X2")
            .unwrap()
            .id;
        let cs =
            crate::harness_manipulate::move_objects(&doc, copy, &[x2], [0.0, 100.0, 0.0], false)
                .unwrap();
        apply_raw(&mut doc, cs);
        let diffs = compare(&doc, doc.get(first).unwrap()).unwrap();
        assert!(
            diffs
                .iter()
                .any(|d| d.kind == Kind::Wire && d.property == "Length" && d.first != d.second),
            "{diffs:?}"
        );
        // Renamed, though it also moved: the only connector left like it.
        let rename = Change::set(x2, hd::NAME_KEY, Value::Text("X9".into()));
        apply_raw(&mut doc, vec![rename]);
        let diffs = compare(&doc, doc.get(first).unwrap()).unwrap();
        let names: Vec<_> = diffs.iter().filter(|d| d.property == RENAMED).collect();
        assert_eq!(names.len(), 1, "{diffs:?}");
        assert_eq!(
            (&*names[0].name, &*names[0].first, &*names[0].second),
            ("X2", "X2", "X9")
        );
        assert!(diffs.iter().all(|d| d.property != PRESENT), "{diffs:?}");
        // A wire renamed too is known by the pins it joins, X9's being X2's.
        let wire = doc
            .children(copy)
            .find(|o| Kind::of(o) == Some(Kind::Wire))
            .map(|o| (o.id, o.text(hd::NAME_KEY).to_string()))
            .unwrap();
        let rename = Change::set(wire.0, hd::NAME_KEY, Value::Text("W99".into()));
        apply_raw(&mut doc, vec![rename]);
        let diffs = compare(&doc, doc.get(first).unwrap()).unwrap();
        assert!(
            diffs.iter().any(|d| d.name == wire.1
                && d.property == RENAMED
                && d.second_object == Some(wire.0)),
            "{diffs:?}"
        );
        // Another part in its place is no new name: one gone, one new.
        let other = Change::set(x2, hd::PART_KEY, Value::Text("OTHER".into()));
        apply_raw(&mut doc, vec![other]);
        let diffs = compare(&doc, doc.get(first).unwrap()).unwrap();
        let only = |name, first| {
            diffs
                .iter()
                .any(|d| d.name == name && d.property == PRESENT && d.first == first)
        };
        assert!(only("X2", "Yes") && only("X9", "No"), "{diffs:?}");
        // Wires now end at X9 in the copy.
        assert!(
            diffs
                .iter()
                .any(|d| d.property == "Target" && d.second.starts_with("X9"))
        );
        let csv = to_csv("A", "B", &diffs);
        assert!(csv.starts_with("Kind,Name,Property,A,B\n"));
    }
}
