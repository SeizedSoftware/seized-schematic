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

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection::{self, Administration, ConnectionRef, End, Options};
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function, Representation};
use crate::identifier::Block;
use crate::interconnect::{self, DevicePoint, Listed, TerminalSides};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// On a definition point: its pairs, JSON.
pub const PAIRS_KEY: &str = "multi_line_connections";
/// On a generated connection: the definition point defining it.
pub const DEFINED_AT_KEY: &str = "multi_line_defined_at";

/// What a multi-line connection takes of the cable its single-line connection is in.
const CABLE_KEYS: [&str; 7] = [
    Block::FunctionalAssignment.key(),
    Block::FunctionDesignation.key(),
    Block::InstallationSite.key(),
    Block::LocationDesignation.key(),
    Block::UserDefined.key(),
    Block::Device.key(),
    connection::CABLE_CONNECTION_KEY,
];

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

/// Whether `k` is a single-line connection: it says so, or says nothing and joins a
/// single-line function.
pub(crate) fn is_single_line(doc: &Document, k: ConnectionRef<'_>) -> bool {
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

/// The points one side of a single-line connection offers for pairs (FLU-013): those of the
/// unplaced multi-line functions of the device at `e`; of a terminal strip only the side
/// the connection meets.
fn side_points(doc: &Document, c: &Completion, e: Option<End>, listed: Listed) -> Vec<DevicePoint> {
    let Some(e) = e else { return Vec::new() };
    let mut functions: Vec<&Object> = function::device_of(doc, e.function, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|o| {
            let f = Function(o);
            !f.is_placed(doc) && f.representation() == Representation::MultiLine
        })
        .collect();
    functions.sort_by(|a, b| {
        match crate::terminal::is_terminal(a) && crate::terminal::is_terminal(b) {
            true => crate::terminal::compare(a, b),
            false => std::cmp::Ordering::Equal,
        }
        .then(a.id.cmp(&b.id))
    });
    let met = doc
        .get(e.function)
        .filter(|o| crate::terminal::is_terminal(o))
        .and_then(|o| {
            let sides = crate::terminal::internal_sides(doc, o);
            // A terminal none of whose points is internal does not say which side is met.
            sides
                .contains(&true)
                .then(|| sides.get(e.point - 1).copied())
                .flatten()
        });
    let sides = match met {
        Some(true) => TerminalSides::Internal,
        Some(false) => TerminalSides::External,
        None => listed.sides,
    };
    interconnect::points_of(doc, c, &functions, Listed { sides, ..listed })
}

/// The pairs of definition point `o` that apply to connection `k` (FLU-012): their
/// functions are of the devices the connection joins. A point moved or copied to another
/// connection keeps its other pairs stored, without effect there.
pub fn applicable(doc: &Document, c: &Completion, o: &Object, k: ConnectionRef<'_>) -> Vec<Pair> {
    let all = pairs(o);
    if all.is_empty() {
        return all;
    }
    let device = |e: Option<End>| {
        e.map(|e| function::device_of(doc, e.function, c))
            .unwrap_or_default()
    };
    let (source, target) = (device(k.source()), device(k.target()));
    all.into_iter()
        .filter(|p| {
            p.ends().is_some_and(|(a, b)| {
                (source.contains(&a.function) && target.contains(&b.function))
                    || (source.contains(&b.function) && target.contains(&a.function))
            })
        })
        .collect()
}

/// Copied objects: the pairs of `o` point at the copies of their functions, where those were
/// copied too (FLU-012: copying the point together with its components keeps all its data).
pub fn remap_pairs(o: &mut Object, map: &HashMap<ObjectId, ObjectId>) {
    let mut all = pairs(o);
    if all.is_empty() {
        return;
    }
    for p in &mut all {
        for e in [&mut p.source, &mut p.target] {
            if let Some(new) = ObjectId::parse(&e.0).and_then(|id| map.get(&id)) {
                e.0 = new.to_string();
            }
        }
    }
    o.props.insert_raw(
        PAIRS_KEY,
        0,
        Value::Text(serde_json::to_string(&all).expect("pairs serialize")),
    );
}

/// The changes writing `values` of the multi-line connection `k` to the pair that defines
/// it (FLU-012: the data are stored at the point): its designation and colour.
pub fn set_data(
    doc: &Document,
    k: &Object,
    values: &[(&str, Option<Value>)],
) -> Result<Vec<Change>, String> {
    let point = ObjectId::parse(k.text(DEFINED_AT_KEY))
        .and_then(|p| doc.get(p))
        .ok_or("The connection definition point is gone")?;
    let r = ConnectionRef(k);
    let ends = [r.source(), r.target()];
    let mut all = pairs(point);
    let pair = all
        .iter_mut()
        .find(|p| {
            p.ends()
                .is_some_and(|(a, b)| ends.contains(&Some(a)) && ends.contains(&Some(b)))
        })
        .ok_or("The connection is no longer defined at its point")?;
    for (key, v) in values.iter().filter(|(key, v)| k.get(key) != v.as_ref()) {
        let text = v
            .as_ref()
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string();
        match *key {
            cd::DESIGNATION_KEY => pair.designation = text,
            cd::COLOR_KEY => pair.color = text,
            _ => {
                return Err(
                    "A connection defined on a single-line one takes only its designation and colour"
                        .into(),
                );
            }
        }
    }
    Ok(vec![set_pairs(point.id, &all)])
}

/// Where a pair contradicts a connection made otherwise at its points (FLU-012: conflict
/// rule): the definition point, the pair's designation and the other connection. Such a
/// connection joins one of the points to somewhere else, or both with another designation
/// or colour.
pub fn conflicts(doc: &Document, c: &Completion) -> Vec<(ObjectId, ObjectId)> {
    let mut at: HashMap<End, Vec<ConnectionRef<'_>>> = HashMap::new();
    let (points, _) = defining_points(doc);
    if points.is_empty() {
        return Vec::new();
    }
    for k in connection::connections(doc) {
        if k.administration() != Administration::MultiLine {
            for e in [k.source(), k.target()].into_iter().flatten() {
                at.entry(e).or_default().push(k);
            }
        }
    }
    let mut out = Vec::new();
    for o in points.iter().filter_map(|p| doc.get(*p)) {
        let Some(line) = single_line_connection(doc, o.id) else {
            continue;
        };
        for p in applicable(doc, c, o, line) {
            let Some((a, b)) = p.ends() else { continue };
            for k in [a, b].iter().filter_map(|e| at.get(e)).flatten() {
                let same = [k.source(), k.target()].contains(&Some(a))
                    && [k.source(), k.target()].contains(&Some(b));
                let agrees = same
                    && k.0.text(cd::DESIGNATION_KEY) == p.designation
                    && k.0.text(cd::COLOR_KEY) == p.color;
                if !agrees && !out.contains(&(o.id, k.0.id)) {
                    out.push((o.id, k.0.id));
                }
            }
        }
    }
    out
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

/// What a multi-line connection takes over of its single-line connection's cable.
type CableData = Vec<(&'static str, Value)>;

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
    let c = Completion::default();
    let mut wanted: Vec<(ObjectId, End, End, Pair, CableData)> = Vec::new();
    for p in points.iter().filter_map(|id| doc.get(*id)) {
        let Some(line) = single_line_connection(doc, p.id) else {
            continue;
        };
        // FLU-013: the cable is the single-line connection's.
        let cable: CableData = CABLE_KEYS
            .iter()
            .filter_map(|k| Some((*k, line.0.get(k)?.clone())))
            .collect();
        for pair in applicable(doc, &c, p, line) {
            let Some((a, b)) = pair.ends() else { continue };
            // A point takes one multi-line connection: a pair copied onto a further line
            // between the same devices has no effect.
            let taken = wanted
                .iter()
                .any(|(_, x, y, ..)| [x, y].contains(&&a) || [x, y].contains(&&b));
            if !taken {
                wanted.push((p.id, a, b, pair, cable.clone()));
            }
        }
    }
    let mut out = Vec::new();
    let mut kept: Vec<usize> = Vec::new();
    for k in &generated {
        let at = k.0.text(DEFINED_AT_KEY);
        let found = wanted.iter().position(|(p, a, b, ..)| {
            p.to_string() == at
                && [k.source(), k.target()].contains(&Some(*a))
                && [k.source(), k.target()].contains(&Some(*b))
        });
        match found {
            Some(w) if !kept.contains(&w) => {
                kept.push(w);
                let pair = &wanted[w].3;
                let mut set = |key: &str, value: Option<Value>| {
                    if k.0.get(key) != value.as_ref() {
                        out.push(Change::SetProp {
                            id: k.0.id,
                            key: key.into(),
                            slot: 0,
                            value,
                        });
                    }
                };
                for (key, v) in [
                    (cd::DESIGNATION_KEY, &pair.designation),
                    (cd::COLOR_KEY, &pair.color),
                ] {
                    let value = (!v.is_empty()).then(|| Value::Text(v.clone()));
                    set(key, value);
                }
                for key in CABLE_KEYS {
                    let own = wanted[w].4.iter().find(|(x, _)| *x == key);
                    set(key, own.map(|(_, v)| v.clone()));
                }
            }
            _ => out.push(Change::Remove(k.0.id)),
        }
    }
    for (w, (p, a, b, pair, cable)) in wanted.iter().enumerate() {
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
                cd::DESIGNATION_KEY,
                0,
                Value::Text(pair.designation.clone()),
            );
        }
        if !pair.color.is_empty() {
            o.props
                .insert_raw(cd::COLOR_KEY, 0, Value::Text(pair.color.clone()));
        }
        for (key, v) in cable {
            o.props.insert_raw(key, 0, v.clone());
        }
        out.push(Change::Insert(o));
    }
    out
}

/// The single-line-point mode's sides (FLU-013): per side of the single-line connection
/// under `point`, the points it offers. None when the point lies on no single-line
/// connection.
pub fn offered(
    doc: &Document,
    c: &Completion,
    point: ObjectId,
    listed: Listed,
) -> Option<(Vec<DevicePoint>, Vec<DevicePoint>)> {
    let k = single_line_connection(doc, point)?;
    Some((
        side_points(doc, c, k.source(), listed),
        side_points(doc, c, k.target(), listed),
    ))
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
    let (l, r) = offered(doc, c, point, Listed::ALL)
        .ok_or("The definition point lies on no single-line connection")?;
    let free = |side: &[DevicePoint], e: &End| side.iter().any(|p| p.end == *e && p.is_free());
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
