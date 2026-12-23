//! Multi-line connections defined on single-line connections (T7.7; spec FLU-012, FLU-013
//! single-line-point mode).
//!
//! A connection definition point on a single-line connection can carry the multi-line
//! connections the single-line one stands for: pairs of connection points of the unplaced
//! multi-line functions of its source and target devices, each with its own designation and
//! colour. The connection update keeps one connection of type of administration
//! "Multi-line (automatic)" per pair, named after the point that defines it; it removes them
//! with the pair or the point. Only the graphically first definition point with pairs on a
//! single-line connection counts; check message 005008 reports the others.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection::{self, Administration, ConnectionRef, End, Options};
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// On a definition point: its pairs, JSON.
pub const PAIRS_KEY: &str = "multi_line_connections";
/// On a generated connection: the definition point defining it.
pub const DEFINED_AT_KEY: &str = "multi_line_defined_at";

/// One multi-line connection a definition point defines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub source: (String, usize),
    pub target: (String, usize),
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub designation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
}

impl Pair {
    pub fn new(source: End, target: End) -> Pair {
        Pair {
            source: (source.function.to_string(), source.point),
            target: (target.function.to_string(), target.point),
            designation: String::new(),
            color: String::new(),
        }
    }

    fn end(e: &(String, usize)) -> Option<End> {
        Some(End {
            function: ObjectId::parse(&e.0)?,
            point: e.1,
        })
    }

    pub fn ends(&self) -> Option<(End, End)> {
        Some((Pair::end(&self.source)?, Pair::end(&self.target)?))
    }
}

/// The pairs definition point `o` carries.
pub fn pairs(o: &Object) -> Vec<Pair> {
    serde_json::from_str(o.text(PAIRS_KEY)).unwrap_or_default()
}

/// The change giving definition point `point` the pairs `pairs`; none removes them.
pub fn set_pairs(point: ObjectId, pairs: &[Pair]) -> Change {
    Change::SetProp {
        id: point,
        key: PAIRS_KEY.into(),
        slot: 0,
        value: (!pairs.is_empty())
            .then(|| Value::Text(serde_json::to_string(pairs).expect("pairs serialize"))),
    }
}

/// The single-line connection definition point `point` lies on: a placed connection that
/// was resolved from it and is single-line.
pub fn single_line_connection<'a>(doc: &'a Document, point: ObjectId) -> Option<ConnectionRef<'a>> {
    connection::connections(doc).find(|k| {
        k.administration() == Administration::Placed
            && connection::stored_definition_points(k.0).contains(&point)
            && is_single_line(doc, *k)
    })
}

fn is_single_line(doc: &Document, k: ConnectionRef<'_>) -> bool {
    match k.representation() {
        connection::ConnectionRepresentation::SingleLine => true,
        connection::ConnectionRepresentation::NotDefined => [k.source(), k.target()]
            .into_iter()
            .flatten()
            .filter_map(|e| doc.get(e.function))
            .any(|f| Function(f).representation() == Representation::SingleLine),
        _ => false,
    }
}

/// What the single-line-point mode offers (FLU-013): per side of the single-line connection
/// under `point`, the connection points of its device's unplaced multi-line functions.
/// None when the point lies on no single-line connection.
pub fn candidates(doc: &Document, c: &Completion, point: ObjectId) -> Option<(Vec<End>, Vec<End>)> {
    let k = single_line_connection(doc, point)?;
    let side = |e: Option<End>| -> Vec<End> {
        let Some(e) = e else { return Vec::new() };
        let mut v: Vec<&Object> = function::device_of(doc, e.function, c)
            .into_iter()
            .filter_map(|id| doc.get(id))
            .filter(|o| {
                let f = Function(o);
                !f.is_placed(doc) && f.representation() == Representation::MultiLine
            })
            .collect();
        v.sort_by_key(|o| o.id);
        v.into_iter()
            .flat_map(|o| {
                (1..=Function(o).point_count()).map(move |p| End {
                    function: o.id,
                    point: p,
                })
            })
            .collect()
    };
    Some((side(k.source()), side(k.target())))
}

/// The definition points whose pairs count (FLU-012): on each single-line connection, the
/// graphically first with pairs; and the others, which check message 005008 reports, each
/// with its connection.
pub fn defining_points(doc: &Document) -> (Vec<ObjectId>, Vec<(ObjectId, ObjectId)>) {
    let mut counted = Vec::new();
    let mut ignored = Vec::new();
    for k in connection::connections(doc) {
        if k.administration() != Administration::Placed {
            continue;
        }
        let with: Vec<ObjectId> = connection::stored_definition_points(k.0)
            .into_iter()
            .filter(|p| doc.get(*p).is_some_and(|o| !pairs(o).is_empty()))
            .collect();
        if with.is_empty() || !is_single_line(doc, k) {
            continue;
        }
        if !counted.contains(&with[0]) {
            counted.push(with[0]);
        }
        ignored.extend(with[1..].iter().map(|p| (*p, k.0.id)));
    }
    (counted, ignored)
}

/// The changes bringing the "Multi-line (automatic)" connections in line with the pairs of
/// the defining points (FLU-012): one per pair, with its designation and colour; those of
/// pairs, points or connections gone are removed.
pub fn sync(doc: &Document, options: &Options) -> Vec<Change> {
    let generated: Vec<ConnectionRef<'_>> = connection::connections(doc)
        .filter(|k| k.administration() == Administration::MultiLine)
        .collect();
    let has_pairs = doc
        .of_class(crate::definition_point::CLASS)
        .any(|o| !o.text(PAIRS_KEY).is_empty());
    if generated.is_empty() && !has_pairs {
        return Vec::new();
    }
    let (points, _) = defining_points(doc);
    let mut wanted: Vec<(ObjectId, End, End, Pair)> = Vec::new();
    for p in points.iter().filter_map(|id| doc.get(*id)) {
        for pair in pairs(p) {
            let Some((a, b)) = pair.ends() else { continue };
            if doc.get(a.function).is_some() && doc.get(b.function).is_some() {
                wanted.push((p.id, a, b, pair));
            }
        }
    }
    let mut out = Vec::new();
    let mut kept: Vec<usize> = Vec::new();
    for k in &generated {
        let at = k.0.text(DEFINED_AT_KEY);
        let found = wanted.iter().position(|(p, a, b, _)| {
            p.to_string() == at
                && [k.source(), k.target()].contains(&Some(*a))
                && [k.source(), k.target()].contains(&Some(*b))
        });
        match found {
            Some(w) if !kept.contains(&w) => {
                kept.push(w);
                let pair = &wanted[w].3;
                for (key, v) in [
                    (crate::connection_data::DESIGNATION_KEY, &pair.designation),
                    (crate::connection_data::COLOR_KEY, &pair.color),
                ] {
                    let value = (!v.is_empty()).then(|| Value::Text(v.clone()));
                    if k.0.get(key) != value.as_ref() {
                        out.push(Change::SetProp {
                            id: k.0.id,
                            key: key.into(),
                            slot: 0,
                            value,
                        });
                    }
                }
            }
            _ => out.push(Change::Remove(k.0.id)),
        }
    }
    for (w, (p, a, b, pair)) in wanted.iter().enumerate() {
        if kept.contains(&w) {
            continue;
        }
        let Ok(mut o) = crate::unplaced::new_object(doc, Some(*a), Some(*b), None, options) else {
            continue;
        };
        o.props.insert_raw(
            connection::ADMINISTRATION_KEY,
            0,
            Value::Int(Administration::MultiLine.code()),
        );
        o.props
            .insert_raw(DEFINED_AT_KEY, 0, Value::Text(p.to_string()));
        if !pair.designation.is_empty() {
            o.props.insert_raw(
                crate::connection_data::DESIGNATION_KEY,
                0,
                Value::Text(pair.designation.clone()),
            );
        }
        if !pair.color.is_empty() {
            o.props.insert_raw(
                crate::connection_data::COLOR_KEY,
                0,
                Value::Text(pair.color.clone()),
            );
        }
        out.push(Change::Insert(o));
    }
    out
}

/// The single-line-point mode's sides (FLU-013): [`candidates`] as the dialog lists them,
/// a point in a pair of `point` already marked connected.
pub fn offered(
    doc: &Document,
    c: &Completion,
    point: ObjectId,
) -> Option<(
    Vec<crate::interconnect::DevicePoint>,
    Vec<crate::interconnect::DevicePoint>,
)> {
    let (left, right) = candidates(doc, c, point)?;
    let used: Vec<End> = doc
        .get(point)
        .map(pairs)
        .unwrap_or_default()
        .iter()
        .filter_map(Pair::ends)
        .flat_map(|(a, b)| [a, b])
        .collect();
    let list = |ends: Vec<End>| {
        ends.into_iter()
            .filter_map(|e| {
                let f = doc.get(e.function)?;
                Some(crate::interconnect::DevicePoint {
                    end: e,
                    function: crate::device_tag::shown(doc, f, c),
                    designation: crate::xref::designations(f)
                        .get(e.point - 1)
                        .cloned()
                        .unwrap_or_default(),
                    connected: used.contains(&e),
                })
            })
            .collect()
    };
    Some((list(left), list(right)))
}

/// Generate connections in single-line-point mode (FLU-012, FLU-013): the points of `left`
/// and `right` paired in order, as many as the smaller side has, added to the pairs of
/// definition point `point`. The connection update makes them connections. Points must be
/// offered and not paired yet.
pub fn add_pairs(
    doc: &Document,
    c: &Completion,
    point: ObjectId,
    left: &[End],
    right: &[End],
) -> Result<(usize, Change), String> {
    let (l, r) =
        offered(doc, c, point).ok_or("The definition point lies on no single-line connection")?;
    let free = |side: &[crate::interconnect::DevicePoint], e: &End| {
        side.iter().any(|p| p.end == *e && !p.connected)
    };
    if !left.iter().all(|e| free(&l, e)) || !right.iter().all(|e| free(&r, e)) {
        return Err(
            "Only free connection points of the devices' unplaced multi-line functions are connected"
                .into(),
        );
    }
    let n = left.len().min(right.len());
    if n == 0 {
        return Err("Select connection points on both sides".into());
    }
    let mut all = doc.get(point).map(pairs).unwrap_or_default();
    all.extend(left.iter().zip(right).map(|(a, b)| Pair::new(*a, *b)));
    Ok((n, set_pairs(point, &all)))
}
