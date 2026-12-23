//! Interconnect devices (T7.7; spec FLU-013, CON-033): unplaced connections generated
//! between the connection points of two devices, pairwise in the order chosen, optionally
//! as conductors of a cable.
//!
//! Free mode works on any devices, placed or not. A cable named by its DT joins the
//! connections through that DT, as a cable definition line's definition points pass it
//! (ADR-0057); a cable that does not exist yet is created as an unplaced cable function.

use crate::command::Change;
use crate::connection::{self, End, Options};
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::PointKind;
use crate::value::{Lang, Value};
use std::collections::HashMap;

crate::format::choice_enum!(
    /// Which sides of terminal strips a side of the dialog lists (FLU-013).
    TerminalSides {
        Both = 0 => "Both",
        Internal = 1 => "Internal",
        External = 2 => "External",
    }
);

/// What a side of the dialog lists of its device (FLU-013).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Listed {
    pub sides: TerminalSides,
    /// The points for saddle jumpers too: a terminal then has a row for each.
    pub saddle_jumpers: bool,
}

impl Listed {
    /// Every point.
    pub const ALL: Listed = Listed {
        sides: TerminalSides::Both,
        saddle_jumpers: true,
    };
}

/// A connection point a side of the dialog lists (FLU-013).
#[derive(Debug, Clone, PartialEq)]
pub struct DevicePoint {
    pub end: End,
    /// The displayed DT of its function.
    pub function: String,
    pub designation: String,
    /// Its connection point type (FUN-007).
    pub kind: PointKind,
    /// The connection it has, if any: it cannot take another.
    pub connection: Option<ObjectId>,
}

impl DevicePoint {
    pub fn is_free(&self) -> bool {
        self.connection.is_none()
    }
}

/// The connection at each connected function point.
fn connected(doc: &Document) -> HashMap<End, ObjectId> {
    let mut out = HashMap::new();
    for k in connection::connections(doc) {
        for e in [k.source(), k.target()].into_iter().flatten() {
            out.entry(e).or_insert(k.0.id);
        }
    }
    out
}

/// The connection points of `functions`, in order, as far as `listed` shows them.
pub(crate) fn points_of(
    doc: &Document,
    c: &Completion,
    functions: &[&Object],
    listed: Listed,
) -> Vec<DevicePoint> {
    let connected = connected(doc);
    let mut out = Vec::new();
    for o in functions {
        let shown = crate::device_tag::shown(doc, o, c);
        let logic = Function(o).logic();
        // A terminal none of whose points is internal, as an unplaced one is without a
        // connection point logic saying so, has no sides to tell apart: it is listed.
        let internal = Some(crate::terminal::internal_sides(doc, o))
            .filter(|sides| crate::terminal::is_terminal(o) && sides.contains(&true))
            .unwrap_or_default();
        for (k, designation) in crate::xref::designations(o).into_iter().enumerate() {
            let kind = logic.get(k).map(|l| l.kind).unwrap_or_default();
            let on_side = match (listed.sides, internal.get(k)) {
                (TerminalSides::Both, _) | (_, None) => true,
                (TerminalSides::Internal, Some(i)) => *i,
                (TerminalSides::External, Some(i)) => !*i,
            };
            if !on_side || (kind == PointKind::SaddleJumper && !listed.saddle_jumpers) {
                continue;
            }
            let end = End {
                function: o.id,
                point: k + 1,
            };
            out.push(DevicePoint {
                end,
                function: shown.clone(),
                designation,
                kind,
                connection: connected.get(&end).copied(),
            });
        }
    }
    out
}

/// The connection points the device of full DT `dt` offers (FLU-013), as far as `listed`
/// shows them: those of each of its functions, the main function first, terminals in strip
/// order.
pub fn device_points(doc: &Document, c: &Completion, dt: &str, listed: Listed) -> Vec<DevicePoint> {
    let mut functions: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| {
            let f = Function(o);
            f.is_logical() && f.point_count() > 0 && f.device_tag(&c.syntax) == dt
        })
        .collect();
    functions.sort_by(|a, b| {
        let first = |o: &Object| (crate::terminal::is_terminal(o), !Function(o).is_main());
        match (first(a), first(b)) {
            ((true, _), (true, _)) => crate::terminal::compare(a, b),
            (x, y) => x.cmp(&y),
        }
        .then(a.id.cmp(&b.id))
    });
    points_of(doc, c, &functions, listed)
}

/// The function text of the device of full DT `dt` (FLU-013: read-only beside its field):
/// that of its main function.
pub fn function_text(doc: &Document, c: &Completion, dt: &str, lang: &Lang) -> String {
    doc.of_class(function::CLASS)
        .filter(|o| {
            let f = Function(o);
            f.is_logical() && f.is_main() && f.device_tag(&c.syntax) == dt
        })
        .find_map(|o| match o.get(function::FUNCTION_TEXT_KEY)? {
            Value::MlText(m) => m.get(lang, lang).map(str::to_string),
            Value::Text(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// The full DTs of the devices with connection points: what the dialog's device fields
/// offer.
pub fn devices(doc: &Document, c: &Completion) -> Vec<String> {
    let mut v: Vec<String> = doc
        .of_class(function::CLASS)
        .filter(|o| {
            let f = Function(o);
            f.is_logical() && f.point_count() > 0 && !crate::cable::is_cable(o)
        })
        .map(|o| Function(o).device_tag(&c.syntax))
        .filter(|dt| !dt.is_empty())
        .collect();
    v.sort_by(|a, b| crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b)));
    v.dedup();
    v
}

/// What Generate connections made.
#[derive(Debug, Clone, Default)]
pub struct Generated {
    pub connections: Vec<ObjectId>,
    /// The cable created for them, if its DT named none.
    pub cable: Option<ObjectId>,
    pub changes: Vec<Change>,
}

/// What a cable has left for new connections (FLU-013: the dialog's statistics).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Free {
    /// Conductors for connections, protective ones among them.
    pub connections: usize,
    pub protective: usize,
    pub shields: usize,
}

/// What the cable of DT `dt` has left: the conductors of its part (the project's copy) less
/// those its connections take; without one, its "number of connections" less those it has.
/// None when neither says how many there are: such a cable is unlimited.
pub fn free(doc: &Document, c: &Completion, dt: &str) -> Option<Free> {
    let cable = crate::cable::cables(doc, c)
        .into_iter()
        .find(|x| x.dt == dt)?;
    let main = doc.get(cable.main(doc)?)?;
    let stored = crate::part_reference::rows(doc, main.id)
        .into_iter()
        .find_map(|r| crate::part_reference::stored(doc, &r.number, &r.variant));
    if let Some(part) = stored {
        return Some(of_part(doc, part.id, &cable.connections));
    }
    let (total, protective) = match main.get(crate::cable::CONNECTIONS_KEY)? {
        Value::Int(n) => (u32::try_from(*n).ok()?, 0),
        Value::Text(t) => crate::cable_parts::connections_of(t)?,
        _ => return None,
    };
    let taken = cable
        .connections
        .iter()
        .filter_map(|k| doc.get(*k))
        .filter(|k| crate::cable_parts::protective(crate::potential::potential_type(k)))
        .count();
    Some(Free {
        connections: (total as usize).saturating_sub(cable.connections.len()),
        protective: (protective as usize).saturating_sub(taken),
        shields: 0,
    })
}

/// What cable part `part` of `doc` has left beside `connections` of the project.
pub fn of_part(doc: &Document, part: ObjectId, connections: &[ObjectId]) -> Free {
    let templates = crate::cable_parts::conductors(doc, part);
    let taken: Vec<ObjectId> = crate::cable_parts::pairs(doc, connections, &templates)
        .into_iter()
        .filter_map(|(_, t)| t)
        .collect();
    let mut out = Free::default();
    for t in templates.iter().filter(|t| !taken.contains(&t.id)) {
        match crate::cable_parts::potential_of(t.get(crate::cable_parts::POTENTIAL_KEY)) {
            crate::point_logic::Potential::SH => out.shields += 1,
            p => {
                out.connections += 1;
                out.protective += usize::from(crate::cable_parts::protective(p));
            }
        }
    }
    // A connection that fits no conductor takes one all the same.
    let unpaired = connections.len().saturating_sub(taken.len());
    out.connections = out.connections.saturating_sub(unpaired);
    out
}

/// The insulated wire termination definition fitting a device whose main function is `o`
/// (FLU-013: add insulation).
fn insulated_end(o: Option<&Object>) -> &'static str {
    use crate::function_definitions::ReportRole as R;
    let role = o.and_then(|o| Function(o).definition()).map(|d| d.report);
    let fluid = o.is_some_and(|o| crate::trade::of(o).is_fluid());
    match role {
        Some(R::Terminal | R::TerminalStrip) => "terminal strip",
        Some(R::Pin | R::Plug) => "plug (male / female pin)",
        Some(R::PlcBox | R::PlcPoint) => "PLC card",
        Some(R::Busbar | R::BusbarConnectionPoint) => "busbar",
        Some(R::DeviceBox) => "device box",
        _ if fluid => "general fluid device",
        _ => "general device",
    }
}

/// Add insulation (FLU-013): an insulated wire end at the device of DT blocks `tag`, an
/// unplaced function with the one point the wire ends at, to be connected like any other.
pub fn add_insulated_end(
    doc: &Document,
    c: &Completion,
    tag: &[(Block, String)],
) -> Result<(End, Vec<Change>), String> {
    if !tag
        .iter()
        .any(|(b, v)| *b == Block::Device && !v.is_empty())
    {
        return Err("Enter the device the insulated wire ends at".into());
    }
    let root = root(doc)?;
    let dt = crate::device_tag::full(tag, &c.syntax);
    let main = doc
        .of_class(function::CLASS)
        .find(|o| Function(o).is_main() && Function(o).device_tag(&c.syntax) == dt);
    let name = format!("Insulated wire termination, {}", insulated_end(main));
    let key = &crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| !d.deprecated && d.name() == name)
        .ok_or("No insulated wire termination definition")?
        .key;
    let (id, changes) = function::create(doc, root, key, tag, c)?;
    let end = End {
        function: id,
        point: 1,
    };
    Ok((end, changes))
}

fn root(doc: &Document) -> Result<ObjectId, String> {
    Ok(doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?
        .id)
}

/// An unplaced wire jumper between two free points (FLU-013: generate wire jumper).
pub fn wire_jumper(
    doc: &Document,
    c: &Completion,
    a: End,
    b: End,
    options: &Options,
) -> Result<Change, String> {
    refuse_connected(doc, c, [a, b])?;
    let key = crate::jumper::definition(crate::jumper::WIRE);
    crate::unplaced::new_object(doc, Some(a), Some(b), Some(&key), options).map(Change::Insert)
}

/// Refuses points that have a connection already.
fn refuse_connected(
    doc: &Document,
    c: &Completion,
    ends: impl IntoIterator<Item = End>,
) -> Result<(), String> {
    let connected = connected(doc);
    let Some(e) = ends.into_iter().find(|e| connected.contains_key(e)) else {
        return Ok(());
    };
    let o = doc.get(e.function).ok_or("No such function")?;
    Err(format!(
        "Connection point {} of {} has a connection already",
        crate::xref::designations(o)
            .get(e.point - 1)
            .cloned()
            .unwrap_or_default(),
        crate::device_tag::shown(doc, o, c)
    ))
}

/// A cable for generated connections: its DT blocks and, for one the project does not have
/// yet, how many conductors the part chosen for it offers (none: unlimited).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CableChoice {
    pub tag: Vec<(Block, String)>,
    pub conductors: Option<usize>,
}

/// Generate connections (FLU-013): the points of `left` connected to those of `right` in
/// order, as many as the smaller side has, and with cable `cable` no more than the cable
/// has conductors free. Each is an unplaced connection (CON-033); with a cable it carries
/// the cable's DT and is a cable connection, the cable created unplaced when the project
/// has none of that DT. A point connected already is refused.
pub fn generate(
    doc: &Document,
    c: &Completion,
    left: &[End],
    right: &[End],
    cable: Option<&CableChoice>,
    options: &Options,
) -> Result<Generated, String> {
    refuse_connected(doc, c, left.iter().chain(right).copied())?;
    let cable = cable.filter(|x| {
        x.tag
            .iter()
            .any(|(b, v)| *b == Block::Device && !v.is_empty())
    });
    let mut n = left.len().min(right.len());
    let mut out = Generated::default();
    if let Some(choice) = cable {
        let dt = crate::device_tag::full(&choice.tag, &c.syntax);
        if crate::cable::cables(doc, c).iter().any(|x| x.dt == dt) {
            if let Some(rest) = free(doc, c, &dt) {
                if rest.connections == 0 {
                    return Err(format!("Cable {dt} has no conductor free"));
                }
                n = n.min(rest.connections);
            }
        } else {
            n = n.min(choice.conductors.unwrap_or(n));
            let key = crate::cable::definition_key(false).ok_or("No cable definition")?;
            let (id, changes) = function::create(doc, root(doc)?, &key, &choice.tag, c)?;
            out.cable = Some(id);
            out.changes.extend(changes);
        }
    }
    if n == 0 {
        return Err("Select connection points on both sides".into());
    }
    for (a, b) in left.iter().zip(right).take(n) {
        let mut o = crate::unplaced::new_object(doc, Some(*a), Some(*b), None, options)?;
        if let Some(choice) = cable {
            for (block, v) in &choice.tag {
                if !v.is_empty() {
                    o.props.insert_raw(block.key(), 0, Value::Text(v.clone()));
                }
            }
            o.props
                .insert_raw(connection::CABLE_CONNECTION_KEY, 0, Value::Bool(true));
        }
        out.connections.push(o.id);
        out.changes.push(Change::Insert(o));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    /// A project with unplaced devices K1 (three points) and M1 (two points).
    fn project() -> (Session, Completion) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", vec![Change::Insert(root)])
            .unwrap();
        let c = Completion::default();
        // A definition with a variable point count, so each device takes the points asked.
        let key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == crate::function_definitions::ReportRole::Device
                    && d.point_count().is_none()
            })
            .unwrap()
            .key
            .clone();
        for (dt, points) in [("K1", 3), ("M1", 2)] {
            let (id, ch) =
                function::create(&s.doc, root_id, &key, &[(Block::Device, dt.into())], &c).unwrap();
            s.commit("f", ch).unwrap();
            let mut set = vec![Change::set(
                id,
                function::POINT_COUNT_KEY,
                Value::Int(points),
            )];
            for k in 1..=points {
                set.push(Change::SetProp {
                    id,
                    key: crate::symbol::POINT_DESIGNATION.into(),
                    slot: k as u16,
                    value: Some(Value::Text(k.to_string())),
                });
            }
            s.commit("p", set).unwrap();
        }
        (s, c)
    }

    #[test]
    fn three_left_and_two_right_give_two_connections() {
        // FLU-013 acceptance: the smaller number of connections is created, unplaced.
        let (mut s, c) = project();
        assert_eq!(devices(&s.doc, &c), ["-K1", "-M1"]);
        let left: Vec<End> = device_points(&s.doc, &c, "-K1", Listed::default())
            .iter()
            .map(|p| p.end)
            .collect();
        let right: Vec<End> = device_points(&s.doc, &c, "-M1", Listed::default())
            .iter()
            .map(|p| p.end)
            .collect();
        assert_eq!((left.len(), right.len()), (3, 2));
        let g = generate(&s.doc, &c, &left, &right, None, &Options::default()).unwrap();
        assert_eq!(g.connections.len(), 2);
        s.commit("g", g.changes).unwrap();
        let made: Vec<_> = connection::connections(&s.doc).collect();
        assert_eq!(made.len(), 2);
        assert!(made.iter().all(|k| crate::unplaced::is_unplaced(k.0)));
        // The connected points are marked and refused.
        let points = device_points(&s.doc, &c, "-K1", Listed::default());
        assert_eq!(
            points.iter().map(|p| !p.is_free()).collect::<Vec<_>>(),
            [true, true, false]
        );
        assert!(
            generate(
                &s.doc,
                &c,
                &left[..1],
                &right[..1],
                None,
                &Options::default()
            )
            .unwrap_err()
            .contains("has a connection already")
        );
    }

    #[test]
    fn a_new_cable_is_created_and_its_conductors_limit_the_connections() {
        // FLU-013: a new cable DT creates an unplaced cable, its connections cable
        // connections; a cable with one free conductor takes one connection only.
        let (mut s, c) = project();
        let left: Vec<End> = device_points(&s.doc, &c, "-K1", Listed::default())
            .iter()
            .map(|p| p.end)
            .collect();
        let right: Vec<End> = device_points(&s.doc, &c, "-M1", Listed::default())
            .iter()
            .map(|p| p.end)
            .collect();
        let w1 = CableChoice {
            tag: vec![(Block::Device, "W1".to_string())],
            conductors: None,
        };
        let g = generate(
            &s.doc,
            &c,
            &left[..1],
            &right[..1],
            Some(&w1),
            &Options::default(),
        )
        .unwrap();
        let cable = g.cable.unwrap();
        s.commit("g", g.changes).unwrap();
        let cables = crate::cable::cables(&s.doc, &c);
        assert_eq!(cables.len(), 1);
        assert_eq!(cables[0].connections.len(), 1);
        // Two conductors in all: one is free.
        s.commit(
            "n",
            vec![Change::set(
                cable,
                crate::cable::CONNECTIONS_KEY,
                Value::Text("2".into()),
            )],
        )
        .unwrap();
        let g = generate(
            &s.doc,
            &c,
            &left[1..],
            &right[1..],
            Some(&w1),
            &Options::default(),
        )
        .unwrap();
        assert_eq!(g.connections.len(), 1);
        assert!(g.cable.is_none());
    }
}
