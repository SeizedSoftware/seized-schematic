//! Wire terminations and the wiring manager's rows (T8.9; spec RTE-004, RTE-006,
//! PART-028~): the planned termination of each routed connection end from its connection
//! point pattern, the termination part chosen by cross-section and allocated to that end,
//! the cross-section check, and the routing status of every routing-relevant connection.

use std::collections::{BTreeMap, BTreeSet};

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
use crate::termination3d as td;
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
/// That message's check rule and arguments (ADR-0241), to show it in the program's language.
pub const MESSAGE_NUMBER_KEY: &str = "routing3d_message_number";
pub const MESSAGE_ARGS_KEY: &str = "routing3d_message_args";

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
        Accessory = 3 => "Accessory",
    }
);

use crate::format::Choice;

pub(crate) fn number(o: &Object, key: &str) -> Option<f64> {
    match o.get(key)? {
        Value::Dec(x) | Value::Coord(x) => Some(*x),
        Value::Int(i) => Some(*i as f64),
        Value::Text(t) => t.replace(',', ".").trim().parse().ok(),
        Value::Quantity(q) => Some(q.base),
        _ => None,
    }
}

/// A connection's cross-section in mm² (CON-031's value): converted from its own unit, a
/// diameter as the circle's area. A value without a unit of its own is taken as mm².
pub fn cross_section(k: &Object) -> Option<f64> {
    use cd::CrossSectionUnit as U;
    let text = k.text(cd::CROSS_SECTION_KEY).trim();
    let unit = k
        .get(cd::CROSS_SECTION_UNIT_KEY)
        .and_then(Value::as_int)
        .map_or(U::AsInProject, U::from_code);
    if unit == U::Awg {
        return crate::harness_pins::parse_awg(text).map(|n| crate::harness_pins::awg(n).1);
    }
    let v: f64 = match text.replace(',', ".").parse() {
        Ok(v) => v,
        // "AWG 14" and "2.5 mm²" typed whole.
        Err(_) => return crate::wirefab_machine::parse_cross_section(text),
    };
    let circle = |d: f64| std::f64::consts::PI * d * d / 4.0;
    Some(match unit {
        U::Mm => circle(v),
        U::Inch => circle(v * 25.4),
        U::Um => circle(v / 1000.0),
        U::Um2 => v / 1.0e6,
        // A thousand circular mils: the circle of 1 mil has π/4 · 0.0254² mm².
        U::Kcmil | U::Mcm => 1000.0 * v * circle(0.0254),
        _ => v,
    })
}

/// The allocation of part reference `r`.
pub fn allocated(r: &Object) -> Allocation {
    r.get(ALLOCATION_KEY)
        .and_then(Value::as_int)
        .map_or(Allocation::Part, Allocation::from_code)
}

/// The project's copy of the part that is connection `k`'s wire itself: its first one not
/// allocated to an end.
pub fn wire_part<'d>(doc: &'d Document, k: &Object) -> Option<&'d Object> {
    let r = pr::references(doc, k.id)
        .into_iter()
        .find(|r| allocated(r) == Allocation::Part)?;
    pr::stored(doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY))
}

/// The number of the part pressed onto `end` of connection `k` (RTE-004); empty for none.
pub fn pressed_on(doc: &Document, k: ObjectId, end: End) -> String {
    let parts = pr::references(doc, k);
    let part = parts.iter().find(|r| allocated(r) == end.allocation());
    part.map_or(String::new(), |r| r.text(pr::NUMBER_KEY).to_string())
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

    pub(crate) fn allocation(self) -> Allocation {
        match self {
            End::Source => Allocation::Source,
            End::Target => Allocation::Target,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            End::Source => "source",
            End::Target => "target",
        }
    }
}

/// What terminating needs besides the document: the legacy procedure (RTE-005), the parts
/// to choose from by technical data and the wires at each connection point.
pub struct Terminations<'a> {
    pub legacy: &'a crate::wirefab_machine::Legacy,
    pub parts: &'a [td::TerminationPart],
    pub wires: &'a td::WiresAtPoints,
}

/// The changes giving connection `k`'s end `end` the termination of pattern point `p`
/// (RTE-004), and the faults found: the wire not fitting the point, a crimp or cable lug
/// without a part. A defined termination wins over termination parts the connection already
/// has at that end; an undefined one leaves the end alone (the legacy procedure, RTE-005).
pub fn terminate(
    doc: &Document,
    k: &Object,
    (end, e): (End, connection::End),
    p: &Object,
    t: &Terminations<'_>,
) -> (Vec<Change>, Vec<td::Fault>) {
    let mut changes = Vec::new();
    let mut faults = td::faults(doc, k, end, p, t.wires.at(e));
    let cs = cross_section(k);
    let number = p
        .get(POINT_TERMINATION_KEY)
        .and_then(Value::as_int)
        .unwrap_or(0);
    // A type the company added (NEWS-025) goes by its own text.
    let own = t.legacy.own_types.iter().find(|(n, _)| *n == number);
    let kind = Termination::from_code(number);
    if own.is_none() && kind == Termination::Undefined && p.text(POINT_PART_KEY).trim().is_empty() {
        // RTE-005: the legacy procedure, by the point's connection category.
        if let Some(legacy) = t.legacy.termination(p)
            && k.text(end.key()) != legacy
        {
            changes.push(Change::set(k.id, end.key(), Value::Text(legacy.into())));
        }
        return (changes, faults);
    }
    let name = own.map_or(kind.name(), |(_, text)| text);
    changes.push(Change::set(k.id, end.key(), Value::Text(name.into())));
    // The pattern wins: this end's termination parts are replaced.
    let references = pr::references(doc, k.id);
    for r in &references {
        if allocated(r) == end.allocation() {
            changes.push(Change::Remove(r.id));
        }
    }
    let named = termination_part(p, cs).map(|n| (n, String::new()));
    let part = match kind {
        // The pattern's own part number wins over a choice by technical data.
        Termination::Crimp | Termination::CableLug => named.or_else(|| {
            let contact = td::Contact::of_device(doc, e.function);
            td::choose(t.parts, kind, p, cs?, contact)
                .map(|x| (x.number.clone(), x.variant.clone()))
        }),
        _ => return (changes, faults),
    };
    let Some((part, variant)) = part else {
        faults.push(td::Fault::no_part(end, p, cs));
        return (changes, faults);
    };
    let mut row = pr::Row::new(&part, &variant);
    row.data
        .insert(ALLOCATION_KEY.into(), Value::Int(end.allocation().code()));
    // After the wire's own parts and, at the target, the source's termination.
    let place = references.len() as i64 + end.allocation().code();
    row.data.insert(pr::POSITION_KEY.into(), Value::Int(place));
    match pr::new_references(k.id, &[row]) {
        Ok(c) => changes.extend(c),
        Err(_) => faults.push(td::Fault::no_part(end, p, cs)),
    }
    (changes, faults)
}

/// The ends of connection `k` with the pattern points their placements have for them.
pub fn pattern_points<'d>(
    doc: &'d Document,
    k: &Object,
    c: &Completion,
) -> Vec<(End, connection::End, std::borrow::Cow<'d, Object>)> {
    let r = connection::ConnectionRef(k);
    [(End::Source, r.source()), (End::Target, r.target())]
        .into_iter()
        .filter_map(|(end, e)| {
            let e = e?;
            let (item, _) = route3d::placement_of(doc, e.function, c)?;
            let designation = routing::designation(doc.get(e.function)?, e.point);
            let p = r3::point_objects(doc, item, c)
                .into_iter()
                .find(|p| p.text(pd::POINT_DESIGNATION_KEY) == designation)?;
            Some((end, e, p))
        })
        .collect()
}

/// What pattern point `p` hands to end `end` of connection `k` besides its termination
/// (RTE-002): the connection dimension and whether a dual sleeve is prescribed.
fn end_data(k: &Object, end: End, p: &Object) -> Vec<Change> {
    let (dimension, sleeve) = match end {
        End::Source => (
            crate::fluid_check::SOURCE_KEY,
            "dual_sleeve_prescribed_at_targets_at_the_source",
        ),
        End::Target => (
            crate::fluid_check::TARGET_KEY,
            "dual_sleeve_prescribed_at_targets_at_the_target",
        ),
    };
    let size = match p.get("cpp_point.connection_dimension") {
        Some(Value::Dec(d)) if *d > 0.0 => Some(Value::Text(d.to_string())),
        Some(Value::Text(t)) if !t.trim().is_empty() => Some(Value::Text(t.trim().into())),
        _ => None,
    };
    let prescribed = p
        .get(crate::wirefab_machine::POINT_DUAL_SLEEVE_KEY)
        .filter(|v| **v == Value::Bool(true))
        .cloned();
    [(dimension, size), (sleeve, prescribed)]
        .into_iter()
        .filter_map(|(key, v)| Some((key, v?)))
        .filter(|(key, v)| k.get(key) != Some(v))
        .map(|(key, v)| Change::set(k.id, key, v))
        .collect()
}

/// The terminations of routed connection `k` at both ends, from its placements' points
/// (RTE-004), and the faults found.
pub fn terminate_routed(
    doc: &Document,
    k: &Object,
    t: &Terminations<'_>,
    c: &Completion,
) -> (Vec<Change>, Vec<td::Fault>) {
    let mut changes = Vec::new();
    let mut faults = Vec::new();
    for (end, e, p) in pattern_points(doc, k, c) {
        let (c, f) = terminate(doc, k, (end, e), &p, t);
        changes.extend(c);
        faults.extend(f);
        changes.extend(end_data(k, end, &p));
    }
    (changes, faults)
}

/// A connection's status in the wiring manager (RTE-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    NotRouted,
    Routed,
    /// Routed, and handed to a machine as it is now (RTE-034).
    Exported,
    NonRoutable,
    Protected,
    /// Routed, but the chosen machine's scheme refuses it (RTE-033).
    NonExportable,
}

impl Status {
    pub const ALL: [Status; 6] = [
        Status::NotRouted,
        Status::Routed,
        Status::Exported,
        Status::NonRoutable,
        Status::Protected,
        Status::NonExportable,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Status::NotRouted => "Not routed",
            Status::Routed => "Routed",
            Status::Exported => "Exported",
            Status::NonRoutable => "Non-routable",
            Status::Protected => "Protected",
            Status::NonExportable => "Non-exportable",
        }
    }
}

/// A row's message: what routing found, or why the machine refuses the wire.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// A check rule's, with its arguments.
    Rule(u32, Vec<String>),
    /// Of the wire fabrication export.
    Export(String),
}

/// One row of the wiring manager (RTE-006).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub connection: ObjectId,
    pub space: Option<ObjectId>,
    /// The function definition's key.
    pub definition: String,
    pub designation: String,
    pub source: String,
    pub target: String,
    pub color: String,
    /// With its unit.
    pub cross_section: String,
    /// Millimetres.
    pub length: Option<f64>,
    pub message: Option<Message>,
    pub status: Status,
}

/// The message routing left on routing connection `r`.
fn message_of(r: &Object) -> Option<Message> {
    let number = r.get(MESSAGE_NUMBER_KEY).and_then(Value::as_int)?;
    let number = u32::try_from(number).ok().filter(|n| *n > 0)?;
    let args = r.text(MESSAGE_ARGS_KEY);
    let args = if args.is_empty() {
        Vec::new()
    } else {
        args.split('\t').map(str::to_string).collect()
    };
    Some(Message::Rule(number, args))
}

/// The routing-relevant connections (RTE-006): eligible definitions, `only` those when
/// given, with their status; `exports` says which routed ones a machine has or refuses.
pub fn rows(
    doc: &Document,
    only: Option<&BTreeSet<ObjectId>>,
    exports: &crate::wirefab::States,
    c: &Completion,
) -> Vec<Row> {
    let placed = Placements::of(doc, c);
    let routes: BTreeMap<ObjectId, &Object> = doc
        .of_class(routing::CLASS)
        .filter(|r| !routing::is_topology(r))
        .filter_map(|r| Some((routing::routed_connection(r)?, r)))
        .collect();
    let mut out = Vec::new();
    for k in connection::connections(doc) {
        let id = k.0.id;
        if only.is_some_and(|o| !o.contains(&id))
            || !routing::routable(&k)
            || crate::net_chain::superseded(k.0)
        {
            continue;
        }
        let ends =
            [k.source(), k.target()].map(|e| e.and_then(|e| placed.space_of(doc, e.function, c)));
        let routed = routes.get(&id).copied();
        let protected = |x: Option<&Object>| {
            x.is_some_and(|x| matches!(x.get(routing::PROTECTED_KEY), Some(Value::Bool(true))))
        };
        let refused = exports.refused.get(&id);
        let status = if protected(Some(k.0)) || protected(routed) {
            Status::Protected
        } else if k.representation() == ConnectionRepresentation::SingleLine
            || ends[0].is_none()
            || ends[0] != ends[1]
        {
            Status::NonRoutable
        } else if !routed.is_some_and(route3d::is_routed) {
            Status::NotRouted
        } else if exports.exported.contains(&id) {
            Status::Exported
        } else if refused.is_some() {
            Status::NonExportable
        } else {
            Status::Routed
        };
        let tag = |e: Option<connection::End>| {
            e.and_then(|e| {
                let f = doc.get(e.function)?;
                let dt = crate::device_tag::shown(doc, f, c);
                Some(match routing::designation(f, e.point) {
                    p if p.is_empty() => dt,
                    p => format!("{dt}:{p}"),
                })
            })
            .unwrap_or_default()
        };
        out.push(Row {
            connection: id,
            space: ends[0].or(ends[1]),
            definition: k.0.text(connection::DEFINITION_KEY).to_string(),
            designation: k.0.text(cd::DESIGNATION_KEY).to_string(),
            source: tag(k.source()),
            target: tag(k.target()),
            color: k.0.text(cd::COLOR_KEY).to_string(),
            cross_section: cd::cross_section_text(k.0),
            length: routed
                .filter(|r| route3d::is_routed(r))
                .and_then(|r| number(r, routing::LENGTH_KEY)),
            message: routed
                .and_then(message_of)
                .or_else(|| refused.map(|why| Message::Export(why.clone()))),
            status,
        });
    }
    out
}

/// The layout space each placed device is in, by its device key: what
/// [`route3d::placement_of`] finds, for many devices at once.
struct Placements(BTreeMap<String, ObjectId>);

impl Placements {
    fn of(doc: &Document, c: &Completion) -> Placements {
        let mut out = BTreeMap::new();
        for o in doc
            .of_class(crate::function::CLASS)
            .filter(|o| crate::placement3d::is_item(o))
        {
            let key = crate::function::Function(o).device_key(c);
            if !key.is_empty()
                && let Some(space) = crate::placement3d::layout_space_of(doc, o)
            {
                out.entry(key).or_insert(space);
            }
        }
        Placements(out)
    }

    fn space_of(&self, doc: &Document, f: ObjectId, c: &Completion) -> Option<ObjectId> {
        let key = crate::function::Function(doc.get(f)?).device_key(c);
        self.0.get(&key).copied()
    }
}

/// The connections `selection` stands for in the wiring manager (RTE-006): connections
/// themselves; for devices, 3D items (those mounted on them included), cables, pages and
/// layout spaces the connections of what is in them. `None`: the whole project.
pub fn of_selection(
    doc: &Document,
    selection: &[ObjectId],
    c: &Completion,
) -> Option<BTreeSet<ObjectId>> {
    let mut out = BTreeSet::new();
    let mut spaces = BTreeSet::new();
    let mut devices = BTreeSet::new();
    let mut pages = BTreeSet::new();
    let below = |id: ObjectId, devices: &mut BTreeSet<String>| {
        let mut open = vec![id];
        while let Some(id) = open.pop() {
            if let Some(o) = doc.get(id)
                && o.class == crate::function::CLASS
            {
                let key = crate::function::Function(o).device_key(c);
                if !key.is_empty() {
                    devices.insert(key);
                }
            }
            open.extend(doc.children(id).map(|o| o.id));
        }
    };
    for id in selection {
        let Some(o) = doc.get(*id) else { continue };
        if o.class == crate::props::class::PROJECT {
            return None;
        } else if o.class == connection::CLASS {
            out.insert(o.id);
        } else if o.class == routing::CLASS {
            out.extend(routing::routed_connection(o));
        } else if o.class == crate::layout_space::CLASS {
            spaces.insert(o.id);
        } else if o.class == crate::props::class::PAGE {
            pages.insert(o.id);
        } else if crate::cable::is_cable(o) {
            out.extend(
                crate::cable::cable_of(doc, o.id, c)
                    .into_iter()
                    .flat_map(|x| x.connections),
            );
        } else {
            below(o.id, &mut devices);
        }
    }
    let placed = (!spaces.is_empty()).then(|| Placements::of(doc, c));
    for k in connection::connections(doc) {
        let ends = [k.source(), k.target()];
        let on = |e: &connection::End| {
            let f = doc.get(e.function);
            f.is_some_and(|f| {
                (!devices.is_empty()
                    && devices.contains(&crate::function::Function(f).device_key(c)))
                    || f.parent.is_some_and(|p| pages.contains(&p))
            }) || placed
                .as_ref()
                .and_then(|p| p.space_of(doc, e.function, c))
                .is_some_and(|s| spaces.contains(&s))
        };
        if ends.iter().flatten().any(on) {
            out.insert(k.0.id);
        }
    }
    Some(out)
}

/// The wiring manager's counters (RTE-006): rows per status.
pub fn counts(rows: &[Row]) -> Vec<(Status, usize)> {
    Status::ALL
        .into_iter()
        .map(|s| (s, rows.iter().filter(|r| r.status == s).count()))
        .collect()
}
