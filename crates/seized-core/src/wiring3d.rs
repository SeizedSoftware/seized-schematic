//! Wire terminations and the wiring manager's rows (T8.9; spec RTE-004, RTE-006,
//! PART-028~): the planned termination of each routed connection end from its connection
//! point pattern, the termination part chosen by cross-section and allocated to that end,
//! the cross-section check, and the routing status of every routing-relevant connection.

use crate::command::Change;
use crate::connection::{self, ConnectionRepresentation};
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::object::{Document, Object, ObjectId};
use crate::part_data as pd;
use crate::part_reference as pr;
use crate::route3d;
use crate::routing;
use crate::routing3d as r3;
use crate::value::Value;

/// The pattern point's termination, its part number(s) and cross-section range (PRPA-026).
pub const POINT_TERMINATION_KEY: &str = "cpp_point.wire_termination_processing";
pub const POINT_PART_KEY: &str = "cpp_point.wire_termination_processing_part_number";
pub const POINT_MIN_KEY: &str = "cpp_point.min_cross_section";
pub const POINT_MAX_KEY: &str = "cpp_point.max_cross_section";
/// The connection's termination at each end (PRPB-009).
pub const SOURCE_TERMINATION_KEY: &str = "wire_termination_processing_source";
pub const TARGET_TERMINATION_KEY: &str = "wire_termination_processing_target";
/// How a part reference is allocated (PRPA-018).
pub const ALLOCATION_KEY: &str = "part_ref.part_allocation";
/// The first message routing raised for a connection (RTE-006: shown on its row).
pub const MESSAGE_KEY: &str = "routing3d_message";

crate::format::choice_enum!(
    /// Wire termination processing (RTE-004).
    Termination {
        Undefined = 0 => "Undefined",
        Crimp = 1 => "Crimp",
        Stripped = 2 => "Stripped",
        Soldered = 3 => "Soldered",
        CableLug = 4 => "Cable lug",
        Twisted = 5 => "Twisted",
    }
);

crate::format::choice_enum!(
    /// What a part reference is for (RTE-004: termination parts at either end).
    Allocation {
        Part = 0 => "Part",
        Source = 1 => "Part (source)",
        Target = 2 => "Part (target)",
    }
);

use crate::format::Choice;

fn number(o: &Object, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Dec(x) | Value::Coord(x) => Some(*x),
        Value::Int(i) => Some(*i as f64),
        Value::Text(t) => t.replace(',', ".").trim().parse().ok(),
        Value::Quantity(q) => Some(q.base),
        _ => None,
    }
}

/// A connection's cross-section in mm² (CON-031's value).
pub fn cross_section(k: &Object) -> Option<f64> {
    k.text(cd::CROSS_SECTION_KEY)
        .replace(',', ".")
        .trim()
        .parse()
        .ok()
}

/// The termination part of pattern point `p` for cross-section `cs` (RTE-004): its part
/// number, or from a `cross-section=part;…` list the one for `cs`.
pub fn termination_part(p: &Object, cs: Option<f64>) -> Option<String> {
    let text = p.text(POINT_PART_KEY).trim();
    if text.is_empty() {
        return None;
    }
    if !text.contains('=') {
        return Some(text.to_string());
    }
    let cs = cs?;
    text.split(';').find_map(|entry| {
        let (c, part) = entry.split_once('=')?;
        let c: f64 = c.replace(',', ".").trim().parse().ok()?;
        ((c - cs).abs() < 1e-6).then(|| part.trim().to_string())
    })
}

/// Which end of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Source,
    Target,
}

impl End {
    fn key(self) -> &'static str {
        match self {
            End::Source => SOURCE_TERMINATION_KEY,
            End::Target => TARGET_TERMINATION_KEY,
        }
    }

    fn allocation(self) -> Allocation {
        match self {
            End::Source => Allocation::Source,
            End::Target => Allocation::Target,
        }
    }

    fn label(self) -> &'static str {
        match self {
            End::Source => "source",
            End::Target => "target",
        }
    }
}

/// The changes giving connection `k`'s end `end` the termination of pattern point `p`
/// (RTE-004), and the messages raised: a cross-section outside the point's range, a crimp
/// without a part for the cross-section. A defined termination wins over termination parts
/// the connection already has at that end; an undefined one leaves the end alone (the
/// legacy procedure, RTE-005).
pub fn terminate(
    doc: &Document,
    k: &Object,
    end: End,
    p: &Object,
    legacy: &crate::wirefab_machine::Legacy,
) -> (Vec<Change>, Vec<String>) {
    let mut changes = Vec::new();
    let mut messages = Vec::new();
    let cs = cross_section(k);
    if let Some(cs) = cs {
        let (min, max) = (number(p, POINT_MIN_KEY), number(p, POINT_MAX_KEY));
        if min.is_some_and(|m| cs < m) || max.is_some_and(|m| cs > m) {
            messages.push(format!(
                "The cross-section {cs} mm² does not fit the {} connection point {} ({}…{} mm²)",
                end.label(),
                p.text(pd::POINT_DESIGNATION_KEY),
                min.map_or_else(|| "-".into(), |m| m.to_string()),
                max.map_or_else(|| "-".into(), |m| m.to_string()),
            ));
        }
    }
    let number = p
        .get(POINT_TERMINATION_KEY)
        .and_then(Value::as_int)
        .unwrap_or(0);
    // A type the company added (NEWS-025) goes by its own text.
    let own = legacy.own_types.iter().find(|(n, _)| *n == number);
    let t = Termination::from_code(number);
    if own.is_none() && t == Termination::Undefined && p.text(POINT_PART_KEY).trim().is_empty() {
        // RTE-005: the legacy procedure, by the point's connection category.
        if let Some(legacy) = legacy.termination(p)
            && k.text(end.key()) != legacy
        {
            changes.push(Change::set(k.id, end.key(), Value::Text(legacy.into())));
        }
        return (changes, messages);
    }
    let name = own.map_or(t.name(), |(_, text)| text);
    changes.push(Change::set(k.id, end.key(), Value::Text(name.into())));
    // The pattern wins: this end's termination parts are replaced.
    for r in pr::references(doc, k.id) {
        if r.get(ALLOCATION_KEY).and_then(Value::as_int) == Some(end.allocation().code()) {
            changes.push(Change::Remove(r.id));
        }
    }
    if t == Termination::Crimp {
        match termination_part(p, cs) {
            Some(part) => {
                let mut row = pr::Row::new(&part, "");
                row.data
                    .insert(ALLOCATION_KEY.into(), Value::Int(end.allocation().code()));
                match pr::new_references(k.id, &[row]) {
                    Ok(c) => changes.extend(c),
                    Err(e) => messages.push(e),
                }
            }
            None => messages.push(format!(
                "No termination part for {} mm² at the {} connection point {}",
                cs.map_or_else(|| "?".into(), |c| c.to_string()),
                end.label(),
                p.text(pd::POINT_DESIGNATION_KEY),
            )),
        }
    }
    (changes, messages)
}

/// The terminations of routed connection `k` at both ends, from its placements' points
/// (RTE-004), with the first message recorded on its routing connection.
pub fn terminate_routed(
    doc: &Document,
    k: &Object,
    legacy: &crate::wirefab_machine::Legacy,
    c: &Completion,
) -> (Vec<Change>, Vec<String>) {
    let mut changes = Vec::new();
    let mut messages = Vec::new();
    let r = connection::ConnectionRef(k);
    for (end, e) in [(End::Source, r.source()), (End::Target, r.target())] {
        let Some(e) = e else {
            continue;
        };
        let Some((item, _)) = route3d::placement_of(doc, e.function, c) else {
            continue;
        };
        let Some(f) = doc.get(e.function) else {
            continue;
        };
        let designation = routing::designation(f, e.point);
        if let Some(p) = r3::point_objects(doc, item, c)
            .into_iter()
            .find(|p| p.text(pd::POINT_DESIGNATION_KEY) == designation)
        {
            let (c, m) = terminate(doc, k, end, &p, legacy);
            changes.extend(c);
            messages.extend(m);
        }
    }
    (changes, messages)
}

/// A connection's routing status in the wiring manager (RTE-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    NotRouted,
    Routed,
    NonRoutable,
    Protected,
}

impl Status {
    pub const ALL: [Status; 4] = [
        Status::NotRouted,
        Status::Routed,
        Status::NonRoutable,
        Status::Protected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Status::NotRouted => "Not routed",
            Status::Routed => "Routed",
            Status::NonRoutable => "Non-routable",
            Status::Protected => "Protected",
        }
    }
}

/// One row of the wiring manager (RTE-006).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub connection: ObjectId,
    pub space: Option<ObjectId>,
    pub source: String,
    pub target: String,
    pub color: String,
    pub cross_section: String,
    pub length: Option<f64>,
    pub message: String,
    pub status: Status,
}

/// The routing-relevant connections (RTE-006): eligible definitions with at least one end
/// placed in a layout space (`only` limits it to one), with their status.
pub fn rows(doc: &Document, only: Option<ObjectId>, c: &Completion) -> Vec<Row> {
    let mut out = Vec::new();
    for k in connection::connections(doc) {
        if !routing::routable(&k) {
            continue;
        }
        let ends = [k.source(), k.target()]
            .map(|e| e.and_then(|e| route3d::placement_of(doc, e.function, c).map(|(_, s)| s)));
        let space = ends[0].or(ends[1]);
        if space.is_none() || only.is_some_and(|o| space != Some(o)) {
            continue;
        }
        let routed = routing::routing_connection_of(doc, k.0.id)
            .filter(|r| !r.text(route3d::SPACE_KEY).is_empty());
        let protected = |x: Option<&Object>| {
            x.is_some_and(|x| matches!(x.get(routing::PROTECTED_KEY), Some(Value::Bool(true))))
        };
        let status = if protected(Some(k.0)) || protected(routed) {
            Status::Protected
        } else if k.representation() == ConnectionRepresentation::SingleLine
            || ends[0].is_none()
            || ends[1].is_none()
            || ends[0] != ends[1]
        {
            Status::NonRoutable
        } else if routed.is_some_and(route3d::is_routed) {
            Status::Routed
        } else {
            Status::NotRouted
        };
        let tag = |e: Option<connection::End>| {
            e.and_then(|e| doc.get(e.function))
                .map(|f| crate::device_tag::shown(doc, f, c))
                .unwrap_or_default()
        };
        out.push(Row {
            connection: k.0.id,
            space,
            source: tag(k.source()),
            target: tag(k.target()),
            color: k.0.text(cd::COLOR_KEY).to_string(),
            cross_section: cd::cross_section_text(k.0),
            length: routed.and_then(|r| number(r, routing::LENGTH_KEY)),
            message: routed
                .map(|r| r.text(MESSAGE_KEY).to_string())
                .unwrap_or_default(),
            status,
        });
    }
    out
}

/// The wiring manager's counters (RTE-006): rows per status.
pub fn counts(rows: &[Row]) -> Vec<(Status, usize)> {
    Status::ALL
        .into_iter()
        .map(|s| (s, rows.iter().filter(|r| r.status == s).count()))
        .collect()
}
