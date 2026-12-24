//! Route control and fill capacity (T8.18, ADR-0134; spec RTE-022, RTE-026, CON-014):
//! routing connections inserted between two points, the filling of ducts and paths, and the
//! checks on inserted connections and mechanical feedthroughs.

use crate::command::Change;
use crate::connection::{self, End};
use crate::device_tag::Completion;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::routing3d as r3;
use crate::value::Value;

/// On a connection: inserted in the layout space, with no counterpart in the schematic
/// (RTE-022).
pub const INSERTED_KEY: &str = "routing3d_inserted";
/// The fill capacity limit and the alert value, percent (RTE-026).
pub const FILL_LIMIT_SETTING: &str = "project.routing3d.fill_limit";
pub const FILL_ALERT_SETTING: &str = "project.routing3d.fill_alert";

/// Routing connection (RTE-022): a new unplaced connection from `a` to `b`, flagged as
/// inserted in 3D. Route it to give it its track.
pub fn insert_connection(
    doc: &Document,
    a: End,
    b: End,
    options: &crate::connection::Options,
) -> Result<Object, String> {
    let mut o = crate::unplaced::new_object(doc, Some(a), Some(b), None, options)?;
    o.props.insert_raw(INSERTED_KEY, 0, Value::Bool(true));
    Ok(o)
}

/// The function and point number that connection point `p` of placement `item` is (RTE-022),
/// with the change naming the point. A device placed without one in the schematic is its own
/// function, and gets the point as its next.
pub fn end_at(
    doc: &Document,
    item: &Object,
    p: &r3::Point,
    c: &Completion,
) -> Result<(End, Option<Change>), String> {
    let key = Function(item).device_key(c);
    if key.is_empty() {
        return Err("Give the item a device tag first".into());
    }
    let named = |f: &Object| {
        let count = Function(f).point_count().max(1);
        (1..=count).find(|n| crate::routing::designation(f, *n) == p.designation)
    };
    let drawn = doc
        .of_class(crate::function::CLASS)
        .filter(|f| Function(f).device_key(c) == key)
        .find_map(|f| Some((f.id, named(f)?)));
    if let Some((function, point)) = drawn {
        return Ok((End { function, point }, None));
    }
    let slot = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let free = (1..)
        .find(|n| {
            let taken = item.props.get(crate::symbol::POINT_DESIGNATION, slot(*n));
            taken.is_none()
        })
        .unwrap_or(1);
    Ok((
        End {
            function: item.id,
            point: free,
        },
        Some(Change::SetProp {
            id: item.id,
            key: crate::symbol::POINT_DESIGNATION.into(),
            slot: slot(free),
            value: Some(Value::Text(p.designation.clone())),
        }),
    ))
}

/// How full a duct or path is (RTE-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillState {
    Green,
    Yellow,
    Red,
}

/// The filling of one duct or manual path.
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub source: ObjectId,
    /// Available cross-section, mm²; 0 when unknown.
    pub available: f64,
    /// The wires' cross-section, mm².
    pub used: f64,
    /// Percent of the available cross-section; none when that is unknown.
    pub percent: Option<f64>,
    pub state: Option<FillState>,
    /// Routed connections through it without an outside diameter.
    pub unknown: usize,
}

/// The state of `percent` against `limit` and `alert` (RTE-026).
pub fn state(percent: f64, limit: f64, alert: f64) -> FillState {
    if percent >= limit {
        FillState::Red
    } else if percent >= alert {
        FillState::Yellow
    } else {
        FillState::Green
    }
}

fn dec(o: &Object, k: &str) -> f64 {
    match o.get(k) {
        Some(Value::Dec(x)) | Some(Value::Coord(x)) => *x,
        _ => 0.0,
    }
}

/// The fill of the ducts and manual paths of `space` (RTE-026, ADR-0134).
pub fn fill(doc: &Document, space: ObjectId, tolerance: f64, limit: f64, alert: f64) -> Vec<Fill> {
    use crate::mechanics3d as m3;
    let net = r3::network(doc, space, tolerance);
    // Available cross-sections: a duct's profile; a manual path's own, else a duct's it
    // shares a node with.
    let mut available: std::collections::BTreeMap<ObjectId, f64> = Default::default();
    for item in crate::placement3d::items_in(doc, space) {
        if m3::length_kind(item) == Some(m3::LengthKind::WireDuct) {
            available.insert(
                item.id,
                dec(item, m3::PROFILE_WIDTH_KEY) * dec(item, m3::PROFILE_HEIGHT_KEY),
            );
        }
    }
    let manual = r3::manual_paths(doc, space);
    for p in &manual {
        let own = doc
            .get(p.source)
            .map(|o| dec(o, r3::PATH_SECTION_KEY))
            .unwrap_or(0.0);
        let value = if own > 0.0 {
            own
        } else {
            let nodes: Vec<usize> = net
                .edges
                .iter()
                .filter(|e| e.source == p.source)
                .flat_map(|e| [e.a, e.b])
                .collect();
            net.edges
                .iter()
                .filter(|e| nodes.contains(&e.a) || nodes.contains(&e.b))
                .filter_map(|e| available.get(&e.source).copied())
                .fold(0.0, f64::max)
        };
        available.insert(p.source, value);
    }
    let routed: Vec<&Object> = doc
        .of_class(crate::routing::CLASS)
        .filter(|r| r.text(crate::route3d::SPACE_KEY) == space.to_string())
        .collect();
    available
        .into_iter()
        .map(|(source, available)| {
            let mut used = 0.0;
            let mut unknown = 0;
            for r in &routed {
                if !r
                    .text(crate::topology::TRACK_IDS_KEY)
                    .split_whitespace()
                    .any(|t| t == source.to_string())
                {
                    continue;
                }
                let k =
                    ObjectId::parse(r.text(crate::routing::ROUTED_KEY)).and_then(|u| doc.get(u));
                match k.and_then(|k| crate::route3d::wire_diameter(doc, k)) {
                    Some(d) => used += std::f64::consts::PI * d * d / 4.0,
                    None => unknown += 1,
                }
            }
            let percent = (available > 0.0).then(|| 100.0 * used / available);
            Fill {
                source,
                available,
                used,
                percent,
                state: percent.map(|p| state(p, limit, alert)),
                unknown,
            }
        })
        .collect()
}

/// Check rule 24004 (RTE-022): connections inserted in a layout space that are still not
/// placed in the schematic.
pub fn inserted_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<crate::check::Issue> {
    ctx.doc
        .of_class(crate::connection::CLASS)
        .filter(|k| matches!(k.get(INSERTED_KEY), Some(Value::Bool(true))))
        .filter(|k| crate::unplaced::is_unplaced(k) && ctx.in_scope(k))
        .map(|k| {
            let c = crate::connection::ConnectionRef(k);
            let end = |e: Option<End>| {
                e.and_then(|e| ctx.doc.get(e.function))
                    .map(|f| {
                        crate::device_tag::full(
                            &crate::device_tag::blocks_of(f),
                            &ctx.completion.syntax,
                        )
                    })
                    .unwrap_or_default()
            };
            crate::check::Issue::new(
                k.id,
                crate::check::numbers::ROUTING_WITHOUT_SCHEMATIC,
                [end(c.source()), end(c.target())],
            )
        })
        .collect()
}

/// Check rule 24005 (CON-014): mechanical feedthrough points whose number of targets is
/// not 1 or whose transfer target is not a feedthrough point of the same function naming
/// them back.
pub fn feedthrough_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<crate::check::Issue> {
    use crate::point_logic::PointKind;
    let mut out = Vec::new();
    for f in ctx
        .doc
        .of_class(crate::function::CLASS)
        .filter(|o| ctx.in_scope(o))
    {
        let function = Function(f);
        let logic = function.logic();
        let valid = function.feedthroughs();
        for (i, p) in logic.iter().enumerate() {
            if p.kind != PointKind::MechanicalFeedthrough {
                continue;
            }
            let k = i + 1;
            let designation = crate::routing::designation(f, k);
            let ok = valid.iter().any(|(a, b)| *a == k || *b == k);
            if !ok {
                let dt = crate::device_tag::full(
                    &crate::device_tag::blocks_of(f),
                    &ctx.completion.syntax,
                );
                let name = if designation.is_empty() {
                    k.to_string()
                } else {
                    designation
                };
                out.push(crate::check::Issue::new(
                    f.id,
                    crate::check::numbers::FEEDTHROUGH_COUNTERPART,
                    [dt, name],
                ));
            }
        }
    }
    out
}

/// A mechanical feedthrough placed in a layout space (CON-014): the routing path between
/// the two points of its item's connection point pattern.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Passage {
    /// The placement led through, which the routing track names.
    pub(crate) item: ObjectId,
    pub(crate) points: [crate::route3d::EndPoint; 2],
}

/// Why a mechanical feedthrough cannot be passed in layout space (CON-014).
enum Blocked {
    /// Its device is not placed in the layout space of the connection's ends.
    NotPlaced,
    /// The item's connection point pattern lacks the point with this designation.
    NoPoint(String),
}

fn passage(
    doc: &Document,
    f: connection::Feedthrough,
    space: ObjectId,
    c: &Completion,
) -> Result<Passage, Blocked> {
    let (item, _) = crate::route3d::placement_of(doc, f.function, c)
        .filter(|(_, s)| *s == space)
        .ok_or(Blocked::NotPlaced)?;
    let function = doc.get(f.function).ok_or(Blocked::NotPlaced)?;
    let point = |p: usize| {
        let designation = crate::routing::designation(function, p);
        let end = crate::route3d::end_point(doc, item, &designation, c);
        match end.routing {
            Some(_) => Ok(end),
            None => Err(Blocked::NoPoint(designation)),
        }
    };
    Ok(Passage {
        item: item.id,
        points: [point(f.points.0)?, point(f.points.1)?],
    })
}

/// The mechanical feedthroughs connection `k` is led through in layout space `space`
/// (CON-014), in order; those that cannot be are left out and reported by the check run.
pub(crate) fn passages(
    doc: &Document,
    k: &Object,
    space: ObjectId,
    c: &Completion,
) -> Vec<Passage> {
    connection::feedthroughs(k)
        .into_iter()
        .filter_map(|f| passage(doc, f, space, c).ok())
        .collect()
}

/// The layout space both ends of connection `k` are placed in.
fn space_of(doc: &Document, k: &Object, c: &Completion) -> Option<ObjectId> {
    let k = connection::ConnectionRef::of(k)?;
    let (_, s) = crate::route3d::placement_of(doc, k.source()?.function, c)?;
    let (_, t) = crate::route3d::placement_of(doc, k.target()?.function, c)?;
    (s == t).then_some(s)
}

/// The devices whose mechanical feedthroughs connection `k` is led through in its layout
/// space (CON-014).
pub(crate) fn passed_devices(doc: &Document, k: &Object, c: &Completion) -> Vec<String> {
    let Some(space) = space_of(doc, k, c) else {
        return Vec::new();
    };
    passages(doc, k, space, c)
        .iter()
        .filter_map(|p| doc.get(p.item))
        .map(|o| crate::devices3d::label(doc, o))
        .collect()
}

/// Check rules 24011 to 24013 (CON-014): the mechanical feedthroughs multi-line connections
/// pass in the schematic but cannot be led through in the layout space of their ends.
pub fn passage_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<crate::check::Issue> {
    use crate::check::{Issue, numbers};
    let (doc, c) = (ctx.doc, ctx.completion);
    let tolerance = ctx.settings.dec(crate::routing3d::TOLERANCE_SETTING);
    let mut networks = std::collections::BTreeMap::new();
    let mut out = Vec::new();
    for k in connection::connections(doc).filter(crate::route3d::routable) {
        let through = connection::feedthroughs(k.0);
        if through.is_empty() || !ctx.in_scope(k.0) {
            continue;
        }
        let Some(space) = space_of(doc, k.0, c) else {
            continue;
        };
        for f in through {
            let name = || {
                doc.get(f.function).map_or_else(String::new, |o| {
                    crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax)
                })
            };
            match passage(doc, f, space, c) {
                Err(Blocked::NotPlaced) => out.push(Issue::new(
                    f.function,
                    numbers::FEEDTHROUGH_NOT_PLACED,
                    [name()],
                )),
                Err(Blocked::NoPoint(p)) => out.push(Issue::new(
                    f.function,
                    numbers::FEEDTHROUGH_PATTERN,
                    [name(), p],
                )),
                Ok(p) => {
                    let net = networks
                        .entry(space)
                        .or_insert_with(|| crate::routing3d::network(doc, space, tolerance));
                    let enters = |e: &crate::route3d::EndPoint| {
                        crate::network_entry3d::nearest(net, e.position, None, None).is_some()
                    };
                    if !p.points.iter().all(enters) {
                        out.push(Issue::new(f.function, numbers::FEEDTHROUGH_ENTRY, [name()]));
                    }
                }
            }
        }
    }
    out.dedup_by(|a, b| a == b);
    out
}

/// The change flagging connection `id` to enter the network at `path` from its source, or
/// with `target` from its target (RTE-023); none clears it.
pub fn set_entry(id: ObjectId, target: bool, path: Option<ObjectId>) -> Change {
    let key = if target {
        crate::route3d::ENTRY_TARGET_KEY
    } else {
        crate::route3d::ENTRY_KEY
    };
    Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: path.map(|p| Value::Text(p.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::{PropertyRegistry, class};

    #[test]
    fn a_feedthrough_point_without_counterpart_is_flagged() {
        // CON-014 AC.
        use crate::point_logic::PointKind;
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let (id, mut ch) = crate::function::create(
            &s.doc,
            root_id,
            COIL,
            &[(Block::Device, "T1".into())],
            &crate::device_tag::Completion::default(),
        )
        .unwrap();
        if let Some(Change::Insert(o)) = ch.first_mut() {
            for (k, d) in [(1u16, "P1"), (2, "P2")] {
                o.props
                    .insert_raw(crate::symbol::POINT_DESIGNATION, k, Value::Text(d.into()));
            }
        }
        s.commit_system("f", ch).unwrap();
        let set_logic = |s: &mut Session, k: usize, transfer: &str| {
            let o = s.doc.get(id).unwrap();
            let mut logic = Function(o).logic();
            assert_eq!(logic.len(), 2);
            logic[k].kind = PointKind::MechanicalFeedthrough;
            logic[k].targets = 1;
            logic[k].transfer_to = transfer.into();
            let ch = crate::function::logic_changes(Function(o), &logic);
            s.commit_system("logic", ch).unwrap();
        };
        let (completion, settings) = (
            crate::device_tag::Completion::default(),
            crate::settings::Settings::default(),
        );
        let issues = |s: &Session| {
            feedthrough_issues(&crate::check::CheckContext {
                doc: &s.doc,
                completion: &completion,
                settings: &settings,
                pages: None,
                objects: None,
            })
            .len()
        };
        // P1 names P2 (FUN-008 syntax: quoted, as it has digits), which is no feedthrough: P1
        // is flagged.
        set_logic(&mut s, 0, "\"P2\"");
        assert_eq!(issues(&s), 1);
        // P2 a feedthrough naming P1 back: both fine.
        set_logic(&mut s, 1, "\"P1\"");
        assert_eq!(issues(&s), 0);
        // P2 naming nothing: both flagged (P1's counterpart no longer names it).
        set_logic(&mut s, 1, "");
        assert_eq!(issues(&s), 2);
    }

    #[test]
    fn fill_states_follow_the_limit_and_the_alert() {
        // RTE-026 AC: limit 80 %: 75 % yellow, 85 % red.
        assert_eq!(state(75.0, 80.0, 70.0), FillState::Yellow);
        assert_eq!(state(85.0, 80.0, 70.0), FillState::Red);
        assert_eq!(state(50.0, 80.0, 70.0), FillState::Green);
        assert_eq!(
            state(80.0, 80.0, 70.0),
            FillState::Red,
            "at the limit is full"
        );
    }
}
