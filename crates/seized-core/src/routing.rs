//! Routing (T7.18, ADR-0110; spec CAB-045…047, CAB-049, CAB-054, CAB-056, AUTO-042):
//! connections routed through the topology network as the shortest track between their
//! ends' topology functions, honouring connection filters, partial routing paths between
//! levels and manual track specifications; their lengths from the paths, the connection
//! point patterns and the project's extra length.
//!
//! The results are routing connections: objects of their own, one per routed multi-line
//! connection, recomputed by Route. The multi-line connection's own data stay its
//! definition points' (ADR-0037), so a connection update never erases a route.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::connection::{self, ConnectionRef};
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::object::{Document, Object, ObjectId};
use crate::topology as tp;
use crate::value::Value;

/// Routing connections (CAB-045): a routed multi-line connection's route and lengths.
pub const CLASS: &str = "routing_connection";
/// The multi-line connection it routes.
pub const ROUTED_KEY: &str = "routed_connection";
/// Its topology functions, by id.
pub const SOURCE_KEY: &str = connection::SOURCE_FUNCTION_KEY;
pub const TARGET_KEY: &str = connection::TARGET_FUNCTION_KEY;
/// Its length in whole mm (CAB-045).
pub const LENGTH_KEY: &str = cd::LENGTH_KEY;
/// How far it projects beyond the last routing point at each end (CAB-045, CAB-049).
pub const POINT_LENGTH_SOURCE_KEY: &str = "connection_connection_point_length_source";
pub const POINT_LENGTH_TARGET_KEY: &str = "connection_connection_point_length_target";
/// A manual track specification (CAB-056): the ids of paths the track must pass; filters
/// are then ignored.
pub const SPECIFICATION_KEY: &str = "topology_routing_track_specification";
/// Protected routing (CAB-045): left as it is by Route.
pub const PROTECTED_KEY: &str = "protected_routing";
/// A path's connection filter (CAB-054): the criterion values allowed, semicolon-separated.
pub const FILTER_KEY: &str = "topology_connection_filter";
/// A partial path's height difference and direction (CAB-047).
pub const HEIGHT_KEY: &str = "topology_height_difference";
pub const DIRECTION_KEY: &str = "topology_direction_for_height_difference";
/// A path's fill capacity in percent and cross-section in mm² (AUTO-042).
pub const FILL_KEY: &str = "topology_fill_capacity";
pub const PATH_CROSS_SECTION_KEY: &str = "topology_routing_path_cross_section";
/// The extra length a topology function adds at its connection points (CAB-049).
pub const FUNCTION_EXTRA_KEY: &str = "topology_connection_point_extra_length";
/// A cable's routed length and connection point lengths (CAB-049).
pub const CABLE_LENGTH_KEY: &str = "cable_conduit_length";
pub const CABLE_POINT_LENGTH_SOURCE_KEY: &str = "cables_connection_point_length_source";
pub const CABLE_POINT_LENGTH_TARGET_KEY: &str = "cables_connection_point_length_target";

/// Project settings (CAB-045, CAB-054): the global extra length in mm and the connection
/// property connection filters compare.
pub const EXTRA_SETTING: &str = "project.topology.global_extra_length";
pub const FILTER_PROPERTY_SETTING: &str = "project.topology.filter_property";

/// The partial routing path definition (CAB-047).
pub const PARTIAL_PATH: &str = "general/general_special_functions/topology_routing_track/topology_partial_routing_path/topology_partial_routing_path";

/// The connection definitions that are routed (CAB-045).
const ROUTED_DEFINITIONS: [&str; 7] = [
    "conductor_wire",
    "connection_general",
    "tube",
    "pipe",
    "non_electrical_connection",
    "optical_fiber",
    "process_engineering",
];

/// Whether `o` is a partial routing path.
pub fn is_partial(o: &Object) -> bool {
    o.class == function::CLASS && Function(o).definition_key() == PARTIAL_PATH
}

/// The changes placing a partial routing path on the routing point at `at` of `page`
/// (CAB-047): with `height` (signed, + upwards) on the main one of its DT's pair, none on
/// the auxiliary one.
pub fn new_partial_path(
    doc: &Document,
    page: ObjectId,
    at: seized_geom::Point,
    tag: &[(crate::identifier::Block, String)],
    height: Option<f64>,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let on_point = doc.children(page).any(|r| {
        tp::is_routing_point(r)
            && matches!(crate::graphics::shape_of(r), Some(seized_geom::Shape::Point { at: q }) if q.distance(at) < 1e-6)
    });
    if !on_point {
        return Err("A partial routing path is placed on a routing point".into());
    }
    let (id, mut changes) = tp::insert_topology(
        doc,
        page,
        PARTIAL_PATH,
        seized_geom::Shape::Point { at },
        tag,
        c,
    )?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("insert_topology inserts the function first");
    };
    // CAB-047: the one with the height is the pair's main function.
    o.props
        .insert_raw(function::MAIN_KEY, 0, Value::Bool(height.is_some()));
    if let Some(h) = height {
        o.props
            .insert_raw(HEIGHT_KEY, 0, Value::Text(format!("{h}")));
        o.props
            .insert_raw(DIRECTION_KEY, 0, Value::Int(if h >= 0.0 { 1 } else { 2 }));
    }
    Ok((id, changes))
}

/// Routing options from the project settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The global extra length (mm) every routed connection gets (CAB-049).
    pub extra: f64,
    /// The connection property filters compare (CAB-054).
    pub filter_property: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            extra: 0.0,
            filter_property: cd::COLOR_KEY.into(),
        }
    }
}

impl Options {
    pub fn from_settings(s: &crate::settings::Settings) -> Options {
        let property = s.text(FILTER_PROPERTY_SETTING);
        Options {
            extra: s.dec(EXTRA_SETTING).max(0.0),
            filter_property: if property.trim().is_empty() {
                cd::COLOR_KEY.into()
            } else {
                property.trim().to_string()
            },
        }
    }
}

fn number(o: &Object, key: &str) -> f64 {
    match o.get(key) {
        Some(Value::Dec(d) | Value::Coord(d)) => *d,
        Some(Value::Int(i)) => *i as f64,
        Some(Value::Text(t)) => t.replace(',', ".").trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// One edge of the network: a path (or a pair of partial paths) between two nodes.
#[derive(Debug, Clone, PartialEq)]
struct Edge {
    path: ObjectId,
    a: ObjectId,
    b: ObjectId,
    length: f64,
    /// The criterion values allowed; empty: every connection.
    filter: Vec<String>,
}

/// The network's edges (ADR-0110): every routing path between its ends, and every pair of
/// partial paths of one DT between the routing points they sit on, counted once at the
/// main one's height (CAB-047).
fn edges(doc: &Document, c: &Completion) -> Vec<Edge> {
    let filter = |o: &Object| -> Vec<String> {
        o.text(FILTER_KEY)
            .split(';')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .collect()
    };
    let mut out: Vec<Edge> = doc
        .of_class(function::CLASS)
        .filter(|o| tp::is_path(o) && !is_partial(o))
        .filter_map(|o| {
            let (a, b) = tp::ends(o)?;
            Some(Edge {
                path: o.id,
                a,
                b,
                length: tp::length(doc, o).unwrap_or(0.0),
                filter: filter(o),
            })
        })
        .collect();
    let mut partial: BTreeMap<String, Vec<&Object>> = BTreeMap::new();
    for o in doc.of_class(function::CLASS).filter(|o| is_partial(o)) {
        partial
            .entry(Function(o).device_key(c))
            .or_default()
            .push(o);
    }
    for (key, pair) in partial {
        let [x, y] = pair.as_slice() else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        // The routing point each sits on.
        let at = |o: &Object| {
            let p = o.parent?;
            let seized_geom::Shape::Point { at } = crate::graphics::shape_of(o)? else {
                return None;
            };
            doc.children(p)
                .filter(|r| tp::is_routing_point(r))
                .find(|r| {
                    matches!(crate::graphics::shape_of(r), Some(seized_geom::Shape::Point { at: q }) if q.distance(*at) < 1e-6)
                })
                .map(|r| r.id)
        };
        let (Some(a), Some(b)) = (at(x), at(y)) else {
            continue;
        };
        let main = if Function(x).is_main() { x } else { y };
        let height = number(main, HEIGHT_KEY).abs();
        let length = if height > 0.0 {
            height
        } else {
            tp::length(doc, main).unwrap_or(0.0)
        };
        out.push(Edge {
            path: main.id,
            a,
            b,
            length,
            filter: filter(main),
        });
    }
    out
}

/// The shortest track from `from` to `to` over the edges `allowed` lets pass: its edges
/// in order and its length. Dijkstra over the small network.
fn shortest(
    edges: &[Edge],
    from: ObjectId,
    to: ObjectId,
    allowed: &dyn Fn(&Edge) -> bool,
) -> Option<(Vec<ObjectId>, f64)> {
    if from == to {
        return Some((Vec::new(), 0.0));
    }
    let mut dist: BTreeMap<ObjectId, f64> = BTreeMap::from([(from, 0.0)]);
    let mut prev: BTreeMap<ObjectId, (ObjectId, usize)> = BTreeMap::new();
    let mut done: std::collections::BTreeSet<ObjectId> = Default::default();
    loop {
        let (node, d) = dist
            .iter()
            .filter(|(n, _)| !done.contains(n))
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map(|(n, d)| (*n, *d))?;
        if node == to {
            break;
        }
        done.insert(node);
        for (k, e) in edges.iter().enumerate().filter(|(_, e)| allowed(e)) {
            let next = if e.a == node {
                e.b
            } else if e.b == node {
                e.a
            } else {
                continue;
            };
            let nd = d + e.length;
            if dist.get(&next).is_none_or(|old| nd < *old) {
                dist.insert(next, nd);
                prev.insert(next, (node, k));
            }
        }
    }
    let mut track = Vec::new();
    let mut at = to;
    while at != from {
        let (p, k) = prev.get(&at)?;
        track.push(edges[*k].path);
        at = *p;
    }
    track.reverse();
    Some((track, dist[&to]))
}

/// The shortest track from `from` to `to` passing the paths of `via` in order (CAB-056):
/// each path entered from whichever end is nearer.
fn through(
    edges: &[Edge],
    from: ObjectId,
    to: ObjectId,
    via: &[ObjectId],
) -> Option<(Vec<ObjectId>, f64)> {
    let all = |_: &Edge| true;
    let mut track = Vec::new();
    let mut total = 0.0;
    let mut at = from;
    for p in via {
        let e = edges.iter().find(|e| e.path == *p)?;
        let options = [(e.a, e.b), (e.b, e.a)]
            .map(|(enter, leave)| shortest(edges, at, enter, &all).map(|(t, l)| (t, l, leave)));
        let (t, l, leave) = options
            .into_iter()
            .flatten()
            .min_by(|x, y| x.1.total_cmp(&y.1))?;
        track.extend(t);
        track.push(e.path);
        total += l + e.length;
        at = leave;
    }
    let (t, l) = shortest(edges, at, to, &all)?;
    track.extend(t);
    Some((track, total + l))
}

/// The topology function of function `f`'s device (CAB-043): its placed one, else an
/// unplaced one (CAB-055).
pub fn topology_function_of(doc: &Document, f: ObjectId, c: &Completion) -> Option<ObjectId> {
    let key = Function(doc.get(f)?).device_key(c);
    if key.is_empty() {
        return None;
    }
    // CAB-055: a placed one, else one generated unplaced at a structure routing point.
    let mine = || {
        doc.of_class(function::CLASS)
            .filter(|o| tp::is_topology_function(o) && Function(o).device_key(c) == key)
    };
    mine()
        .find(|o| Function(o).is_placed(doc))
        .or_else(|| mine().next())
        .map(|o| o.id)
}

/// The designation connection point `point` of function `f` routes by: a terminal's own
/// designation, else the point's designation.
pub(crate) fn designation(f: &Object, point: usize) -> String {
    if crate::terminal::is_terminal(f) {
        return crate::terminal::designation(f).to_string();
    }
    f.props
        .get(crate::symbol::POINT_DESIGNATION, point as u16)
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string()
}

/// The connection point length at topology function `t` for `designation` (CAB-049): the
/// pattern point's X + Y + Z (rectangular wiring) plus its additional length, plus the
/// function's own extra length.
pub fn point_length(doc: &Document, t: &Object, designation: &str, c: &Completion) -> f64 {
    let point = tp::pattern(doc, t, c)
        .into_iter()
        .find(|(p, s)| p.designation == designation && *s != tp::Status::PartOnly)
        .map(|(p, _)| p.x.abs() + p.y.abs() + p.z.abs() + p.extra)
        .unwrap_or(0.0);
    point + number(t, FUNCTION_EXTRA_KEY)
}

/// One connection's route (CAB-045, CAB-049).
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub connection: ObjectId,
    pub source: ObjectId,
    pub target: ObjectId,
    /// The paths passed, in order; empty when no track was found.
    pub track: Vec<ObjectId>,
    /// Whole mm.
    pub length: i64,
    pub point_source: f64,
    pub point_target: f64,
    /// The splicers passed, source to target, with their distances from the source
    /// (CAB-052).
    pub splicers: Vec<(String, f64)>,
}

/// What a Route run did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub routed: usize,
    /// Connections whose ends have topology functions but no track joins them.
    pub unrouted: usize,
    /// Left as they are: protected (CAB-045).
    pub protected: usize,
}

/// Whether connection `k` is one Route considers (CAB-045): of a routed definition.
/// Topology pages draw no connections (CAB-040), so every one is a schematic one.
pub(crate) fn routable(k: &ConnectionRef<'_>) -> bool {
    let definition = k.0.text(connection::DEFINITION_KEY);
    let name = definition.rsplit('/').next().unwrap_or("");
    definition.is_empty() || ROUTED_DEFINITIONS.contains(&name)
}

/// The routing connection of multi-line connection `id`, if Route made one.
pub fn routing_connection_of(doc: &Document, id: ObjectId) -> Option<&Object> {
    let text = id.to_string();
    doc.of_class(CLASS).find(|o| o.text(ROUTED_KEY) == text)
}

/// The route of multi-line connection `k`: none when an end lacks a topology function.
fn route_one(
    doc: &Document,
    edges: &[Edge],
    k: &ConnectionRef<'_>,
    o: &Options,
    c: &Completion,
) -> Option<Route> {
    let (s, t) = (k.source()?, k.target()?);
    let (ts, tt) = (
        topology_function_of(doc, s.function, c)?,
        topology_function_of(doc, t.function, c)?,
    );
    let spec: Vec<ObjectId> = routing_connection_of(doc, k.0.id)
        .map(|r| {
            r.text(SPECIFICATION_KEY)
                .split_whitespace()
                .filter_map(|t| t.parse().ok().map(ObjectId))
                .collect()
        })
        .unwrap_or_default();
    let value = k.0.text(&o.filter_property).trim().to_string();
    let allowed = |e: &Edge| e.filter.is_empty() || e.filter.contains(&value);
    let found = if spec.is_empty() {
        shortest(edges, ts, tt, &allowed)
    } else {
        // CAB-056: a manual specification wins over every filter.
        through(edges, ts, tt, &spec)
    };
    let fs = doc.get(s.function)?;
    let ft = doc.get(t.function)?;
    let point_source = point_length(doc, doc.get(ts)?, &designation(fs, s.point), c);
    let point_target = point_length(doc, doc.get(tt)?, &designation(ft, t.point), c);
    let (track, paths) = found.unwrap_or_default();
    let length = if track.is_empty() && ts != tt {
        0
    } else {
        (paths + point_source + point_target + o.extra).round() as i64
    };
    Some(Route {
        connection: k.0.id,
        source: ts,
        target: tt,
        track,
        length,
        point_source,
        point_target,
        splicers: Vec::new(),
    })
}

/// CAB-052: whether topology function `t` stands for a connection splicer: its device has
/// a function of the "Connection splicer / line connector" category.
fn is_splicer(doc: &Document, t: &Object, c: &Completion) -> bool {
    const CATEGORY: &str = "Connection splicer / line connector";
    let key = Function(t).device_key(c);
    !key.is_empty()
        && doc.of_class(function::CLASS).any(|f| {
            !tp::is_topology_function(f)
                && Function(f).device_key(c) == key
                && Function(f)
                    .definition()
                    .is_some_and(|d| d.path[2] == CATEGORY)
        })
}

/// The splicers a track from topology function `source` passes (CAB-052), source to
/// target: those attached by one path to a routing point of the track, each with its DT
/// and its distance from the source (the track up to the point plus the attaching path).
fn splicers_on(
    doc: &Document,
    edges: &[Edge],
    source: ObjectId,
    track: &[ObjectId],
    c: &Completion,
) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let (mut at, mut dist) = (source, 0.0);
    for p in track {
        let Some(e) = edges.iter().find(|e| e.path == *p) else {
            break;
        };
        at = if e.a == at { e.b } else { e.a };
        dist += e.length;
        if !doc.get(at).is_some_and(tp::is_routing_point) {
            continue;
        }
        for side in edges.iter().filter(|x| !track.contains(&x.path)) {
            let other = if side.a == at {
                side.b
            } else if side.b == at {
                side.a
            } else {
                continue;
            };
            if let Some(t) = doc.get(other).filter(|t| is_splicer(doc, t, c)) {
                out.push((crate::device_tag::shown(doc, t, c), dist + side.length));
            }
        }
    }
    out
}

/// A connection's splicers (CAB-052): whether it passes any.
pub const SPLICERS_EXIST_KEY: &str = "connection_splicers_exist";
/// The splicers passed, alphabetically, semicolon-separated.
pub const SPLICERS_KEY: &str = "connection_splicers_passed_through";
/// The splicers passed from source to target, one slot each from 1.
pub const SPLICERS_SORTED_KEY: &str = "topology_connection_splicers_passed_through_sorted";
/// The distance of each sorted splicer from the source, mm, in the same slots.
pub const SPLICER_DISTANCE_KEY: &str = "topology_distance_between_connection_splicers_and_source";

/// A part's delivery length, mm (CAB-050).
pub const DELIVERY_KEY: &str = "part.delivery_length";

/// What to order of one part (CAB-050).
#[derive(Debug, Clone, PartialEq)]
pub struct OrderLength {
    pub part: String,
    /// Mm, every routing path and routed connection of the part added up.
    pub total: f64,
    /// The part's delivery length, mm, if it has one.
    pub delivery: Option<f64>,
}

impl OrderLength {
    /// The delivery units to order (CAB-050): total ÷ delivery length, rounded up with
    /// a reserve of 0.4999.
    pub fn units(&self) -> Option<i64> {
        let d = self.delivery.filter(|d| *d > 0.0)?;
        Some((self.total / d + 0.4999).round() as i64)
    }

    /// The length to order, metres: the units' length.
    pub fn metres(&self) -> Option<f64> {
        Some(self.units()? as f64 * self.delivery? / 1000.0)
    }
}

/// The order lengths of the parts of routing paths and routed connections (CAB-050), by
/// part number.
pub fn order_lengths(doc: &Document) -> Vec<OrderLength> {
    let mut totals: BTreeMap<String, f64> = BTreeMap::new();
    for p in doc
        .of_class(function::CLASS)
        .filter(|o| tp::is_path(o) && !is_partial(o))
    {
        let length = tp::length(doc, p).unwrap_or(0.0);
        for r in crate::part_reference::rows(doc, p.id) {
            *totals.entry(r.number).or_default() += length;
        }
    }
    for r in doc.of_class(CLASS) {
        let Some(k) = r
            .text(ROUTED_KEY)
            .parse()
            .ok()
            .map(ObjectId)
            .and_then(|k| doc.get(k))
        else {
            continue;
        };
        let part = k.text(cd::PART_NUMBER_KEY).trim();
        if !part.is_empty() {
            *totals.entry(part.to_string()).or_default() +=
                r.get(LENGTH_KEY).and_then(Value::as_dec).unwrap_or(0.0);
        }
    }
    totals
        .into_iter()
        .filter(|(part, _)| !part.is_empty())
        .map(|(part, total)| {
            let delivery = crate::part_reference::stored(doc, &part, "")
                .and_then(|o| o.get(DELIVERY_KEY))
                .and_then(Value::as_dec);
            OrderLength {
                part,
                total,
                delivery,
            }
        })
        .collect()
}

/// The changes giving `r` its routing connection under `root`: the existing one updated,
/// else a new one.
fn write(doc: &Document, root: ObjectId, r: &Route, o: &Options) -> Vec<Change> {
    let mut values: Vec<(&str, Value)> = vec![
        (ROUTED_KEY, Value::Text(r.connection.to_string())),
        (SOURCE_KEY, Value::Text(r.source.to_string())),
        (TARGET_KEY, Value::Text(r.target.to_string())),
        (LENGTH_KEY, Value::Dec(r.length as f64)),
        (
            POINT_LENGTH_SOURCE_KEY,
            Value::Dec(r.point_source + o.extra / 4.0),
        ),
        (
            POINT_LENGTH_TARGET_KEY,
            Value::Dec(r.point_target + o.extra / 4.0),
        ),
    ];
    let ids = r
        .track
        .iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    values.push((tp::TRACK_IDS_KEY, Value::Text(ids)));
    // CAB-052: the splicers passed.
    let mut names: Vec<&str> = r.splicers.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_by(|a, b| crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b)));
    values.push((SPLICERS_EXIST_KEY, Value::Bool(!r.splicers.is_empty())));
    values.push((SPLICERS_KEY, Value::Text(names.join(";"))));
    // Slot k + 1 of the sorted splicers and their distances; stale slots cleared.
    let mut indexed: Vec<(&str, u16, Option<Value>)> = Vec::new();
    let old = routing_connection_of(doc, r.connection).map_or(0, |e| {
        e.props
            .iter()
            .filter(|(k, ..)| *k == SPLICERS_SORTED_KEY)
            .count()
    });
    for k in 0..old.max(r.splicers.len()) {
        let slot = u16::try_from(k + 1).unwrap_or(u16::MAX);
        let (name, dist) = match r.splicers.get(k) {
            Some((n, d)) => (
                Some(Value::Text(n.clone())),
                Some(Value::Text(format!("{}", d.round()))),
            ),
            None => (None, None),
        };
        indexed.push((SPLICERS_SORTED_KEY, slot, name));
        indexed.push((SPLICER_DISTANCE_KEY, slot, dist));
    }
    match routing_connection_of(doc, r.connection) {
        Some(existing) => values
            .into_iter()
            .filter(|(k, v)| existing.get(k) != Some(v))
            .map(|(k, v)| Change::set(existing.id, k, v))
            .chain(
                indexed
                    .into_iter()
                    .filter(|(k, slot, v)| existing.props.get(k, *slot) != v.as_ref())
                    .map(|(k, slot, v)| Change::SetProp {
                        id: existing.id,
                        key: k.into(),
                        slot,
                        value: v,
                    }),
            )
            .collect(),
        None => {
            let mut n = Object::new(CLASS);
            n.parent = Some(root);
            for (k, v) in values {
                n.props.insert_raw(k, 0, v);
            }
            for (k, slot, v) in indexed {
                if let Some(v) = v {
                    n.props.insert_raw(k, slot, v);
                }
            }
            vec![Change::Insert(n)]
        }
    }
}

/// Route (CAB-046): the connections of `only` (every one when none) whose ends have
/// topology functions routed through the network, their routing connections written;
/// protected ones left (CAB-045); then each cable's joint path and length (CAB-049).
pub fn route(
    doc: &Document,
    root: ObjectId,
    only: Option<&[ObjectId]>,
    o: &Options,
    c: &Completion,
) -> (Vec<Change>, Summary) {
    let edges = edges(doc, c);
    let mut out = Vec::new();
    let mut summary = Summary::default();
    let mut routes: BTreeMap<ObjectId, Route> = BTreeMap::new();
    for k in connection::connections(doc) {
        if only.is_some_and(|ids| !ids.contains(&k.0.id)) || !routable(&k) {
            continue;
        }
        let protected = |x: Option<&Object>| {
            x.is_some_and(|x| matches!(x.get(PROTECTED_KEY), Some(Value::Bool(true))))
        };
        if protected(Some(k.0)) || protected(routing_connection_of(doc, k.0.id)) {
            summary.protected += 1;
            continue;
        }
        let Some(mut r) = route_one(doc, &edges, &k, o, c) else {
            continue;
        };
        r.splicers = splicers_on(doc, &edges, r.source, &r.track, c);
        if r.track.is_empty() && r.source != r.target {
            summary.unrouted += 1;
        } else {
            summary.routed += 1;
        }
        out.extend(write(doc, root, &r, o));
        routes.insert(r.connection, r);
    }
    // CAB-049: a cable's joint path is the track most of its routed connections take; its
    // length that track's plus its longest connection point lengths.
    for cable in crate::cable::cables(doc, c) {
        let mine: Vec<&Route> = cable
            .connections
            .iter()
            .filter_map(|k| routes.get(k))
            .filter(|r| !r.track.is_empty())
            .collect();
        let Some(f) = cable.functions.first().copied() else {
            continue;
        };
        if mine.is_empty() {
            continue;
        }
        let mut counts: BTreeMap<&Vec<ObjectId>, usize> = BTreeMap::new();
        for r in &mine {
            *counts.entry(&r.track).or_default() += 1;
        }
        let Some((joint, _)) = counts.into_iter().max_by_key(|(_, n)| *n) else {
            continue;
        };
        let paths: f64 = joint
            .iter()
            .filter_map(|id| edges.iter().find(|e| e.path == *id))
            .map(|e| e.length)
            .sum();
        let max = |g: fn(&Route) -> f64| mine.iter().map(|r| g(r)).fold(0.0, f64::max);
        let (ps, pt) = (
            max(|r| r.point_source) + o.extra / 4.0,
            max(|r| r.point_target) + o.extra / 4.0,
        );
        out.push(tp::set_track(f, joint));
        out.push(Change::set(
            f,
            CABLE_LENGTH_KEY,
            Value::Dec((paths + ps + pt).round()),
        ));
        out.push(Change::set(
            f,
            CABLE_POINT_LENGTH_SOURCE_KEY,
            Value::Dec(ps),
        ));
        out.push(Change::set(
            f,
            CABLE_POINT_LENGTH_TARGET_KEY,
            Value::Dec(pt),
        ));
    }
    (out, summary)
}

/// The changes rerouting multi-line connections `ids` through path `path` (CAB-056): their
/// specifications become that path, so Route takes it whatever the filters.
pub fn reroute_through(doc: &Document, ids: &[ObjectId], path: ObjectId) -> Vec<Change> {
    ids.iter()
        .filter_map(|id| routing_connection_of(doc, *id))
        .map(|r| Change::set(r.id, SPECIFICATION_KEY, Value::Text(path.to_string())))
        .collect()
}

/// The routing connections passing path `path` (CAB-046's "Cables / connections").
pub fn through_path(doc: &Document, path: ObjectId) -> Vec<&Object> {
    doc.of_class(CLASS)
        .filter(|r| tp::track(r).contains(&path))
        .collect()
}

/// UpdateSegmentsFilling (AUTO-042): each manual routing path's fill capacity, the
/// cross-sections of the connections passing it against its own, in percent.
pub fn fill_capacities(doc: &Document) -> Vec<Change> {
    let mut out = Vec::new();
    for p in doc
        .of_class(function::CLASS)
        .filter(|o| tp::is_path(o) && !is_partial(o))
        .filter(|o| {
            !matches!(
                o.get("topology_automatically_generated_routing_path"),
                Some(Value::Bool(true))
            )
        })
    {
        let own = number(p, PATH_CROSS_SECTION_KEY);
        let used: f64 = through_path(doc, p.id)
            .iter()
            .filter_map(|r| r.text(ROUTED_KEY).parse().ok().map(ObjectId))
            .filter_map(|k| doc.get(k))
            .map(|k| number(k, cd::CROSS_SECTION_KEY))
            .sum();
        let text = if own > 0.0 {
            format!("{:.1}", used / own * 100.0)
        } else {
            String::new()
        };
        if p.text(FILL_KEY) != text {
            out.push(Change::set(p.id, FILL_KEY, Value::Text(text)));
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::Point;

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    /// A topology project for tests (also the topology reports').
    pub(crate) struct Net {
        pub(crate) s: Session,
        pub(crate) root: ObjectId,
        pub(crate) c: Completion,
    }

    pub(crate) fn tag(dt: &str) -> Vec<(Block, String)> {
        vec![(Block::Device, dt.into())]
    }

    pub(crate) fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    impl Net {
        pub(crate) fn new() -> Net {
            let root = Object::new(class::PROJECT);
            let id = root.id;
            let mut s = Session::new(Document::new(), PropertyRegistry::standard());
            s.commit_system("p", vec![Change::Insert(root)]).unwrap();
            Net {
                s,
                root: id,
                c: Completion::default(),
            }
        }

        pub(crate) fn page(&mut self) -> ObjectId {
            let mut page = Object::new(class::PAGE);
            page.parent = Some(self.root);
            page.props
                .insert_raw("page_type", 0, Value::Text("topology".into()));
            let id = page.id;
            self.s.commit("page", vec![Change::Insert(page)]).unwrap();
            id
        }

        pub(crate) fn commit(&mut self, ch: Vec<Change>) {
            self.s.commit("t", ch).unwrap();
        }

        /// A device `dt` (a coil with points A1, A2) and its topology function at `at`
        /// whose pattern places A1 at (x, 0, 0) with additional length `extra`.
        pub(crate) fn device(
            &mut self,
            page: ObjectId,
            dt: &str,
            at: Point,
            x: f64,
            extra: f64,
        ) -> ObjectId {
            let (f, mut ch) =
                function::create(&self.s.doc, self.root, COIL, &tag(dt), &self.c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                for (n, d) in ["A1", "A2"].iter().enumerate() {
                    o.props.insert_raw(
                        crate::symbol::POINT_DESIGNATION,
                        n as u16 + 1,
                        Value::Text((*d).into()),
                    );
                }
            }
            self.commit(ch);
            let (t, ch) = tp::new_topology_function(&self.s.doc, page, f, at, &self.c).unwrap();
            self.commit(ch);
            let pattern = [tp::PatternPoint {
                designation: "A1".into(),
                x,
                extra,
                ..Default::default()
            }];
            self.commit(vec![tp::set_local_pattern(t, Some(&pattern))]);
            f
        }

        pub(crate) fn point(&mut self, page: ObjectId, at: Point, dt: &str) -> ObjectId {
            let (id, ch) =
                tp::new_routing_point(&self.s.doc, page, at, false, &tag(dt), &self.c).unwrap();
            self.commit(ch);
            id
        }

        pub(crate) fn path(
            &mut self,
            page: ObjectId,
            a: Point,
            b: Point,
            dt: &str,
            length: f64,
        ) -> ObjectId {
            let (id, ch) = tp::new_path(&self.s.doc, page, &[a, b], &tag(dt), &self.c).unwrap();
            self.commit(ch);
            self.commit(vec![Change::set(id, tp::LENGTH_KEY, Value::Dec(length))]);
            id
        }

        /// A connection from `a`'s A1 to `b`'s A1 of colour `color`, DT `dt`.
        pub(crate) fn wire(&mut self, a: ObjectId, b: ObjectId, color: &str, dt: &str) -> ObjectId {
            let mut k = Object::new(connection::CLASS);
            k.parent = Some(self.root);
            for (key, v) in [
                (connection::SOURCE_FUNCTION_KEY, Value::Text(a.to_string())),
                (connection::SOURCE_POINT_KEY, Value::Int(1)),
                (connection::TARGET_FUNCTION_KEY, Value::Text(b.to_string())),
                (connection::TARGET_POINT_KEY, Value::Int(1)),
                (cd::COLOR_KEY, Value::Text(color.into())),
                (Block::Device.key(), Value::Text(dt.into())),
            ] {
                k.props.insert_raw(key, 0, v);
            }
            let id = k.id;
            self.commit(vec![Change::Insert(k)]);
            id
        }

        pub(crate) fn route(&mut self, o: &Options) -> Summary {
            let (ch, summary) = route(&self.s.doc, self.root, None, o, &self.c);
            self.commit(ch);
            summary
        }

        pub(crate) fn routed(&self, k: ObjectId) -> &Object {
            routing_connection_of(&self.s.doc, k).expect("a routing connection")
        }
    }

    #[test]
    fn a_connection_is_routed_with_its_length() {
        // CAB-049 acceptance: path 3000 mm, patterns 200 and 150 mm, extra 400 mm: 3750 mm.
        // CAB-045 acceptance: the track lists the passed paths' DTs; the length is whole mm.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 150.0, 50.0);
        let k2 = n.device(page, "K2", pt(200.0, 0.0), 100.0, 50.0);
        n.point(page, pt(100.0, 0.0), "RP1");
        n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 1000.0);
        n.path(page, pt(100.0, 0.0), pt(200.0, 0.0), "P2", 2000.0);
        let w = n.wire(k1, k2, "BK", "");
        let o = Options {
            extra: 400.0,
            ..Options::default()
        };
        assert_eq!(n.route(&o).routed, 1);
        let r = n.routed(w);
        assert_eq!(r.get(LENGTH_KEY), Some(&Value::Dec(3750.0)));
        assert_eq!(tp::track_text(&n.s.doc, r, &n.c), "-P1;-P2");
        assert_eq!(r.get(POINT_LENGTH_SOURCE_KEY), Some(&Value::Dec(300.0)));
        let id = r.id;
        // Route again: the same routing connection, updated.
        n.route(&o);
        assert_eq!(n.s.doc.of_class(CLASS).count(), 1);
        // Protected routing is left alone.
        n.commit(vec![Change::set(id, PROTECTED_KEY, Value::Bool(true))]);
        assert_eq!(n.route(&Options::default()).protected, 1);
        assert_eq!(n.routed(w).get(LENGTH_KEY), Some(&Value::Dec(3750.0)));
    }

    #[test]
    fn a_cable_between_floors_passes_the_vertical_path_once() {
        // CAB-047 acceptance: a cable between floors includes the vertical path once and its
        // length includes the height.
        let mut n = Net::new();
        let (f1, f2) = (n.page(), n.page());
        let k1 = n.device(f1, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(f2, "K2", pt(100.0, 0.0), 0.0, 0.0);
        n.point(f1, pt(100.0, 0.0), "RPa");
        n.point(f2, pt(0.0, 0.0), "RPb");
        let p1 = n.path(f1, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 1000.0);
        let p2 = n.path(f2, pt(0.0, 0.0), pt(100.0, 0.0), "P2", 500.0);
        let (up, ch) =
            new_partial_path(&n.s.doc, f1, pt(100.0, 0.0), &tag("V1"), Some(3000.0), &n.c).unwrap();
        n.commit(ch);
        let (_, ch) = new_partial_path(&n.s.doc, f2, pt(0.0, 0.0), &tag("V1"), None, &n.c).unwrap();
        n.commit(ch);
        assert!(new_partial_path(&n.s.doc, f2, pt(50.0, 50.0), &tag("V2"), None, &n.c).is_err());
        // Cable W1 with two wires.
        let (cable, ch) =
            crate::cable::new_line(&n.s.doc, f1, pt(0.0, 50.0), pt(50.0, 50.0), false, &n.c)
                .unwrap();
        n.commit(ch);
        n.commit(vec![Change::set(
            cable,
            Block::Device.key(),
            Value::Text("W1".into()),
        )]);
        let w1 = n.wire(k1, k2, "BK", "W1");
        n.wire(k1, k2, "BN", "W1");
        assert_eq!(n.route(&Options::default()).routed, 2);
        assert_eq!(tp::track(n.routed(w1)), [p1, up, p2]);
        let c = n.s.doc.get(cable).unwrap();
        assert_eq!(tp::track(c), [p1, up, p2], "the joint path");
        assert_eq!(c.get(CABLE_LENGTH_KEY), Some(&Value::Dec(4500.0)));
    }

    #[test]
    fn filters_are_bypassed_unless_specified() {
        // CAB-054 acceptance: a path allowing only "Blue" is bypassed by a red wire unless
        // that wire has a manual track specification. CAB-056 acceptance: of three wires,
        // only the one rerouted takes the other path, its specification filled.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(page, "K2", pt(100.0, 0.0), 0.0, 0.0);
        let short = n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "A", 100.0);
        n.point(page, pt(50.0, 50.0), "RP1");
        let b1 = n.path(page, pt(0.0, 0.0), pt(50.0, 50.0), "B1", 250.0);
        let b2 = n.path(page, pt(50.0, 50.0), pt(100.0, 0.0), "B2", 250.0);
        n.commit(vec![Change::set(
            short,
            FILTER_KEY,
            Value::Text("Blue".into()),
        )]);
        let red = n.wire(k1, k2, "Red", "");
        let blue = n.wire(k1, k2, "Blue", "");
        let blue2 = n.wire(k1, k2, "Blue", "");
        n.route(&Options::default());
        assert_eq!(tp::track(n.routed(red)), [b1, b2], "the filter bypassed");
        assert_eq!(tp::track(n.routed(blue)), [short]);
        // A specification wins over the filter.
        let ch = reroute_through(&n.s.doc, &[red], short);
        n.commit(ch);
        n.route(&Options::default());
        assert_eq!(tp::track(n.routed(red)), [short]);
        // Rerouting one blue wire through B1 leaves the other.
        let ch = reroute_through(&n.s.doc, &[blue], b1);
        n.commit(ch);
        n.route(&Options::default());
        assert_eq!(tp::track(n.routed(blue)), [b1, b2]);
        assert_eq!(tp::track(n.routed(blue2)), [short]);
        assert!(!n.routed(blue).text(SPECIFICATION_KEY).is_empty());
        assert!(n.routed(blue2).text(SPECIFICATION_KEY).is_empty());
        assert_eq!(through_path(&n.s.doc, b1).len(), 1);
        // Fill capacity: two wires of 1.5 mm² through a 10 mm² path.
        for k in [red, blue, blue2] {
            n.commit(vec![Change::set(
                k,
                cd::CROSS_SECTION_KEY,
                Value::Text("1.5".into()),
            )]);
        }
        n.commit(vec![Change::set(
            short,
            PATH_CROSS_SECTION_KEY,
            Value::Dec(10.0),
        )]);
        let ch = fill_capacities(&n.s.doc);
        n.commit(ch);
        assert_eq!(n.s.doc.get(short).unwrap().text(FILL_KEY), "30.0");
    }

    #[test]
    fn two_splicers_are_listed_source_to_target_with_distances() {
        // CAB-052 acceptance (T7.20): a connection passing two splicers lists them in
        // source-to-target order with their distances from the source.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(page, "K2", pt(300.0, 0.0), 0.0, 0.0);
        n.point(page, pt(100.0, 0.0), "RP1");
        n.point(page, pt(200.0, 0.0), "RP2");
        n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 1000.0);
        n.path(page, pt(100.0, 0.0), pt(200.0, 0.0), "P2", 2000.0);
        n.path(page, pt(200.0, 0.0), pt(300.0, 0.0), "P3", 500.0);
        let splicer = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.path[2] == "Connection splicer / line connector" && d.point_count() == Some(3)
            })
            .unwrap()
            .key
            .clone();
        // X2 attached at RP2 is created first: the order is the track's, not creation's.
        for (dt, at, length) in [
            ("X2", pt(200.0, 50.0), 50.0),
            ("X1", pt(100.0, 50.0), 100.0),
        ] {
            let (f, ch) = function::create(&n.s.doc, n.root, &splicer, &tag(dt), &n.c).unwrap();
            n.commit(ch);
            let (_, ch) = tp::new_topology_function(&n.s.doc, page, f, at, &n.c).unwrap();
            n.commit(ch);
            let rp = if dt == "X1" {
                pt(100.0, 0.0)
            } else {
                pt(200.0, 0.0)
            };
            n.path(page, at, rp, &format!("S{dt}"), length);
        }
        let w = n.wire(k1, k2, "BK", "");
        n.route(&Options::default());
        let r = n.routed(w);
        assert_eq!(r.get(SPLICERS_EXIST_KEY), Some(&Value::Bool(true)));
        assert_eq!(r.text(SPLICERS_KEY), "-X1;-X2");
        let slot = |k: &str, s: u16| {
            r.props
                .get(k, s)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string()
        };
        assert_eq!(
            (slot(SPLICERS_SORTED_KEY, 1), slot(SPLICERS_SORTED_KEY, 2)),
            ("-X1".to_string(), "-X2".to_string())
        );
        assert_eq!(
            (slot(SPLICER_DISTANCE_KEY, 1), slot(SPLICER_DISTANCE_KEY, 2)),
            ("1100".to_string(), "3050".to_string())
        );
    }

    #[test]
    fn order_lengths_round_up_to_delivery_units() {
        // CAB-050 acceptance: 10.5 m with a 2 m delivery length gives 6 units (12 m).
        let o = OrderLength {
            part: "DUCT".into(),
            total: 10_500.0,
            delivery: Some(2000.0),
        };
        assert_eq!((o.units(), o.metres()), (Some(6), Some(12.0)));
        let exact = OrderLength {
            total: 10_000.0,
            ..o.clone()
        };
        assert_eq!(exact.units(), Some(5));
        // Routed connections of one part add up.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(page, "K2", pt(100.0, 0.0), 0.0, 0.0);
        n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 5250.0);
        for c in ["BK", "BN"] {
            let w = n.wire(k1, k2, c, "");
            n.commit(vec![Change::set(
                w,
                cd::PART_NUMBER_KEY,
                Value::Text("WIRE".into()),
            )]);
        }
        n.route(&Options::default());
        let all = order_lengths(&n.s.doc);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].part.as_str(), all[0].total), ("WIRE", 10_500.0));
        assert_eq!(all[0].units(), None, "no delivery length known");
    }

    #[test]
    fn a_path_of_1000_square_mm_with_400_routed_is_40_percent_full() {
        // CAB-057 acceptance.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(page, "K2", pt(100.0, 0.0), 0.0, 0.0);
        let p = n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 100.0);
        for (c, area) in [("BK", "150"), ("BN", "250")] {
            let w = n.wire(k1, k2, c, "");
            n.commit(vec![Change::set(
                w,
                cd::CROSS_SECTION_KEY,
                Value::Text(area.into()),
            )]);
        }
        n.route(&Options::default());
        n.commit(vec![Change::set(
            p,
            PATH_CROSS_SECTION_KEY,
            Value::Dec(1000.0),
        )]);
        let ch = fill_capacities(&n.s.doc);
        n.commit(ch);
        assert_eq!(n.s.doc.get(p).unwrap().text(FILL_KEY), "40.0");
    }
}
