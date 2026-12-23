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
use crate::value::Value;

/// A connection point a side of the dialog lists (FLU-013).
#[derive(Debug, Clone, PartialEq)]
pub struct DevicePoint {
    pub end: End,
    /// The displayed DT of its function.
    pub function: String,
    pub designation: String,
    /// It has a connection already: it cannot take another.
    pub connected: bool,
}

/// The connection points the device of full DT `dt` offers (FLU-013): every point of each
/// of its functions, the main function first, each with whether it is connected.
pub fn device_points(doc: &Document, c: &Completion, dt: &str) -> Vec<DevicePoint> {
    let connected: Vec<End> = connection::connections(doc)
        .flat_map(|k| [k.source(), k.target()])
        .flatten()
        .collect();
    let mut functions: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| {
            let f = Function(o);
            f.is_logical() && f.point_count() > 0 && f.device_tag(&c.syntax) == dt
        })
        .collect();
    functions.sort_by_key(|o| (!Function(o).is_main(), o.id));
    let mut out = Vec::new();
    for o in functions {
        let shown = crate::device_tag::shown(doc, o, c);
        for (k, designation) in crate::xref::designations(o).into_iter().enumerate() {
            let end = End {
                function: o.id,
                point: k + 1,
            };
            out.push(DevicePoint {
                end,
                function: shown.clone(),
                designation,
                connected: connected.contains(&end),
            });
        }
    }
    out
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

/// The number of connections cable `dt` can still take: its "number of connections" less
/// those it has; none when it does not say how many it has.
fn free_conductors(doc: &Document, c: &Completion, dt: &str) -> Option<usize> {
    let cable = crate::cable::cables(doc, c)
        .into_iter()
        .find(|x| x.dt == dt)?;
    let main = doc.get(cable.main(doc)?)?;
    let total = match main.get(crate::cable::CONNECTIONS_KEY)? {
        Value::Int(n) => usize::try_from(*n).ok()?,
        Value::Text(t) => t.trim().parse().ok()?,
        _ => return None,
    };
    Some(total.saturating_sub(cable.connections.len()))
}

/// Generate connections (FLU-013): the points of `left` connected to those of `right` in
/// order, as many as the smaller side has, and with cable `cable` (its DT blocks) no more
/// than the cable has conductors free. Each is an unplaced connection (CON-033); with a
/// cable it carries the cable's DT and is a cable connection, the cable created unplaced
/// when the project has none of that DT. A point connected already is refused.
pub fn generate(
    doc: &Document,
    c: &Completion,
    left: &[End],
    right: &[End],
    cable: Option<&[(Block, String)]>,
    options: &Options,
) -> Result<Generated, String> {
    let connected: Vec<End> = connection::connections(doc)
        .flat_map(|k| [k.source(), k.target()])
        .flatten()
        .collect();
    if let Some(e) = left.iter().chain(right).find(|e| connected.contains(e)) {
        let o = doc.get(e.function).ok_or("No such function")?;
        return Err(format!(
            "Connection point {} of {} has a connection already",
            crate::xref::designations(o)
                .get(e.point - 1)
                .cloned()
                .unwrap_or_default(),
            crate::device_tag::shown(doc, o, c)
        ));
    }
    let cable = cable.filter(|t| t.iter().any(|(b, v)| *b == Block::Device && !v.is_empty()));
    let mut n = left.len().min(right.len());
    let mut out = Generated::default();
    if let Some(tag) = cable {
        let dt = crate::device_tag::full(tag, &c.syntax);
        match free_conductors(doc, c, &dt) {
            Some(free) => n = n.min(free),
            None if crate::cable::cables(doc, c).iter().any(|x| x.dt == dt) => {}
            None => {
                let root = doc
                    .of_class(crate::props::class::PROJECT)
                    .next()
                    .ok_or("No project")?
                    .id;
                let key = crate::cable::definition_key(false).ok_or("No cable definition")?;
                let (id, changes) = function::create(doc, root, &key, tag, c)?;
                out.cable = Some(id);
                out.changes.extend(changes);
            }
        }
    }
    if n == 0 {
        return Err("Select connection points on both sides".into());
    }
    for (a, b) in left.iter().zip(right).take(n) {
        let mut o = crate::unplaced::new_object(doc, Some(*a), Some(*b), None, options)?;
        if let Some(tag) = cable {
            for (block, v) in tag {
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
        let left: Vec<End> = device_points(&s.doc, &c, "-K1")
            .iter()
            .map(|p| p.end)
            .collect();
        let right: Vec<End> = device_points(&s.doc, &c, "-M1")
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
        let points = device_points(&s.doc, &c, "-K1");
        assert_eq!(
            points.iter().map(|p| p.connected).collect::<Vec<_>>(),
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
        let left: Vec<End> = device_points(&s.doc, &c, "-K1")
            .iter()
            .map(|p| p.end)
            .collect();
        let right: Vec<End> = device_points(&s.doc, &c, "-M1")
            .iter()
            .map(|p| p.end)
            .collect();
        let w1 = [(Block::Device, "W1".to_string())];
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
