//! Routing connections in layout spaces (T8.8, ADR-0121; spec RTE-001, RTE-002, RTE-020,
//! RTE-024, RTE-027, RTE-028): multi-line connections whose ends have 3D placements routed
//! through the routing path network from connection point to connection point.
//!
//! The results are the same routing connections topology routing writes (ADR-0110), with
//! the same length and track keys, so reports read both; they also hold the layout space
//! and the route's polyline for the 3D view.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::connection::{self, ConnectionRepresentation};
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d::{self as p3};
use crate::routing;
use crate::routing3d::{self as r3, Network};
use crate::topology as tp;
use crate::value::Value;
use seized_geom::view3d::{Vec3, v3};

/// The layout space a routing connection was routed in.
pub const SPACE_KEY: &str = "routing3d_layout_space";
/// Its route as drawn: `x,y,z;x,y,z;…` in layout space coordinates.
pub const POINTS_KEY: &str = "routing3d_points";

/// On a duct, manual path or routing aid: the values of the filter property a connection
/// needs to use it, comma-separated (RTE-018); empty: any connection.
pub const FILTER_KEY: &str = "routing3d_connection_filter";
/// The connection property connection filters compare (RTE-018).
pub const FILTER_PROPERTY_SETTING: &str = "project.routing3d.filter_property";
/// On a connection: the duct or aid its route must enter the network at (RTE-023).
pub const ENTRY_KEY: &str = "routing3d_entry_point";
/// On a routing connection: the routing direction of its source point (RTE-025).
pub const DIRECTION_KEY: &str = "routing3d_direction";

/// The global extra length (RTE-028): absolute (mm) and percent of each length.
pub const EXTRA_ABSOLUTE_SETTING: &str = "project.routing3d.extra_length";
pub const EXTRA_PERCENT_SETTING: &str = "project.routing3d.extra_percent";

/// How far a connection point without a pattern lies outside its placement when its
/// position is derived from its designation (RTE-027, "by connection point position").
const SAFETY_AMOUNT: f64 = 10.0;

/// Routing options from the project's settings (RTE-027, RTE-028).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub tolerance: f64,
    pub extra_absolute: f64,
    pub extra_percent: f64,
    /// The extra length of a wiring cut-out without its own (RTE-017).
    pub cutout_extra: f64,
    /// Routing ranges are crossed along their axes (RTE-016).
    pub orthogonal_ranges: bool,
    /// The connection property connection filters compare (RTE-018).
    pub filter_property: &'static str,
    /// The legacy terminations of points whose pattern names none (RTE-005).
    pub legacy: crate::wirefab_machine::Legacy,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            tolerance: r3::DEFAULT_TOLERANCE,
            extra_absolute: 0.0,
            extra_percent: 0.0,
            cutout_extra: 2.0,
            orthogonal_ranges: false,
            filter_property: cd::COLOR_KEY,
            legacy: Default::default(),
        }
    }
}

impl Options {
    pub fn from_settings(s: &crate::settings::Settings) -> Options {
        Options {
            tolerance: s.dec(r3::TOLERANCE_SETTING),
            extra_absolute: s.dec(EXTRA_ABSOLUTE_SETTING),
            extra_percent: s.dec(EXTRA_PERCENT_SETTING),
            cutout_extra: s.dec(crate::routing_aids3d::CUTOUT_EXTRA_SETTING),
            orthogonal_ranges: s.bool(crate::routing_aids3d::ORTHOGONAL_RANGES_SETTING),
            filter_property: filter_property(&s.text(FILTER_PROPERTY_SETTING)),
            legacy: crate::wirefab_machine::Legacy::from_settings(s),
        }
    }

    /// Length `l` with the global extra length (RTE-028): the percentage of it, then the
    /// absolute amount.
    pub fn with_extra(&self, l: f64) -> f64 {
        l * (1.0 + self.extra_percent / 100.0) + self.extra_absolute
    }
}

/// The connection properties a connection filter may compare (RTE-018), by key; an unknown
/// setting compares the colour.
const FILTER_PROPERTIES: [&str; 3] = [cd::COLOR_KEY, cd::DESIGNATION_KEY, cd::CROSS_SECTION_KEY];

fn filter_property(key: &str) -> &'static str {
    FILTER_PROPERTIES
        .into_iter()
        .find(|k| *k == key)
        .unwrap_or(cd::COLOR_KEY)
}

/// `net` without the edges of sources whose connection filter excludes `value` (RTE-018).
fn filtered(doc: &Document, net: &Network, value: &str) -> Option<Network> {
    let refused = |src: ObjectId| {
        doc.get(src).is_some_and(|o| {
            let f = o.text(FILTER_KEY);
            !f.trim().is_empty() && !f.split(',').any(|v| v.trim() == value.trim())
        })
    };
    if !net.edges.iter().any(|e| refused(e.3)) {
        return None;
    }
    let mut out = net.clone();
    out.edges.retain(|e| !refused(e.3));
    Some(out)
}

/// The 3D placement of function `f`'s device, with its layout space.
pub fn placement_of<'d>(
    doc: &'d Document,
    f: ObjectId,
    c: &Completion,
) -> Option<(&'d Object, ObjectId)> {
    let key = Function(doc.get(f)?).device_key(c);
    if key.is_empty() {
        return None;
    }
    doc.of_class(crate::function::CLASS)
        .filter(|o| p3::is_item(o) && Function(o).device_key(c) == key)
        .find_map(|o| Some((o, p3::layout_space_of(doc, o)?)))
}

/// Where a connection leaves placement `item` at point `designation` (P3D-035, RTE-027):
/// the pattern's point, else a point derived from the designation: odd ones at the top
/// centre, even ones at the bottom centre, a safety amount outside.
pub(crate) fn end_point(doc: &Document, item: &Object, designation: &str) -> (Vec3, Vec3) {
    if let Some(p) = r3::points(doc, item)
        .into_iter()
        .find(|p| p.designation == designation)
    {
        return (p.position, p.direction);
    }
    let w = p3::world(doc, item);
    let size = item_size(doc, item).unwrap_or((40.0, 80.0, 60.0));
    let odd = designation
        .chars()
        .rev()
        .find(|ch| ch.is_ascii_digit())
        .and_then(|ch| ch.to_digit(10))
        .is_none_or(|d| d % 2 == 1);
    let (y, dir) = if odd {
        (size.1 + SAFETY_AMOUNT, v3(0.0, 1.0, 0.0))
    } else {
        (-SAFETY_AMOUNT, v3(0.0, -1.0, 0.0))
    };
    (
        w.apply(v3(size.0 / 2.0, y, size.2 / 2.0)),
        w.apply_direction(dir),
    )
}

/// A cuboid placement's width, height and depth (P3D-018): its placement area's size and
/// how far its front mounting surface stands off it.
fn item_size(doc: &Document, item: &Object) -> Option<(f64, f64, f64)> {
    use crate::logic3d::{self as lg, Kind};
    let logic = lg::of_item(doc, item.id);
    let dec = |o: &Object, k: &str| match o.get(k) {
        Some(Value::Dec(x)) => *x,
        _ => 0.0,
    };
    let area = logic
        .iter()
        .find(|o| lg::kind(o) == Some(Kind::PlacementArea))?;
    let depth = logic
        .iter()
        .find(|o| lg::kind(o) == Some(Kind::MountingSurface) && o.text(lg::NAME_KEY) == "Front")
        .map_or(0.0, |f| p3::placement(f).translation.z);
    Some((dec(area, lg::WIDTH_KEY), dec(area, lg::HEIGHT_KEY), depth))
}

/// `net` with its routing ranges (RTE-016): points `ends` added as nodes where they lie in a
/// range, and every two nodes in one range joined by the range's distance (direct or
/// orthogonal); the edges carry the range's id.
fn with_ranges(
    net: &Network,
    ranges: &[(ObjectId, crate::routing_aids3d::Cuboid)],
    ends: &[Vec3],
    o: &Options,
) -> Network {
    let mut out = net.clone();
    let mut added: Vec<usize> = Vec::new();
    for p in ends {
        if ranges.iter().any(|(_, c)| c.contains(*p, o.tolerance)) {
            out.nodes.push(*p);
            added.push(out.nodes.len() - 1);
        }
    }
    for (id, c) in ranges {
        let inside: Vec<usize> = (0..out.nodes.len())
            .filter(|i| c.contains(out.nodes[*i], o.tolerance))
            .collect();
        for (k, &a) in inside.iter().enumerate() {
            for &b in &inside[k + 1..] {
                let l = c.distance(out.nodes[a], out.nodes[b], o.orthogonal_ranges);
                out.edges.push((a, b, l, *id));
            }
        }
    }
    out
}

/// The node of `net` nearest `p` that still has an edge (a filter may have removed every
/// edge of a node, RTE-018).
fn nearest_linked(net: &Network, p: Vec3) -> Option<usize> {
    let mut linked = vec![false; net.nodes.len()];
    for (a, b, ..) in &net.edges {
        linked[*a] = true;
        linked[*b] = true;
    }
    (0..net.nodes.len()).filter(|i| linked[*i]).min_by(|x, y| {
        (net.nodes[*x] - p)
            .length()
            .total_cmp(&(net.nodes[*y] - p).length())
    })
}

/// The shortest track between nodes `from` and `to`: the node sequence and its length.
pub(crate) fn shortest(net: &Network, from: usize, to: usize) -> Option<(Vec<usize>, f64)> {
    if from == to {
        return Some((vec![from], 0.0));
    }
    let mut dist: BTreeMap<usize, f64> = BTreeMap::from([(from, 0.0)]);
    let mut prev: BTreeMap<usize, usize> = BTreeMap::new();
    let mut done: BTreeSet<usize> = BTreeSet::new();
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
        for (a, b, l, _) in &net.edges {
            let next = if *a == node {
                *b
            } else if *b == node {
                *a
            } else {
                continue;
            };
            let nd = d + l;
            if dist.get(&next).is_none_or(|old| nd < *old) {
                dist.insert(next, nd);
                prev.insert(next, node);
            }
        }
    }
    let mut nodes = vec![to];
    let mut at = to;
    while at != from {
        at = *prev.get(&at)?;
        nodes.push(at);
    }
    nodes.reverse();
    Some((nodes, dist[&to]))
}

/// The end nodes of path `source`: those nearest its main line's ends (a duct's centre
/// line, not its transverse end paths; a manual path's ends).
fn path_ends(net: &Network, lines: &[r3::Path], source: ObjectId) -> Option<(usize, usize)> {
    let line = lines.iter().find(|p| p.source == source)?;
    Some((net.nearest(line.a)?, net.nearest(line.b)?))
}

/// The track from `from` to `to` through paths `via` in order (RTE-024: a routing track
/// specification), each entered from its nearer end.
fn through(
    net: &Network,
    lines: &[r3::Path],
    from: usize,
    to: usize,
    via: &[ObjectId],
) -> Option<(Vec<usize>, f64)> {
    let mut nodes = vec![from];
    let mut total = 0.0;
    let mut at = from;
    for p in via {
        let (a, b) = path_ends(net, lines, *p)?;
        let (seg, l, leave) = [(a, b), (b, a)]
            .into_iter()
            .filter_map(|(enter, leave)| {
                let (n1, l1) = shortest(net, at, enter)?;
                let (n2, l2) = shortest(net, enter, leave)?;
                Some(([n1, n2[1..].to_vec()].concat(), l1 + l2, leave))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))?;
        nodes.extend(&seg[1..]);
        total += l;
        at = leave;
    }
    let (rest, l) = shortest(net, at, to)?;
    nodes.extend(&rest[1..]);
    Some((nodes, total + l))
}

/// The paths a node sequence runs along, consecutive repeats once.
fn track_of(net: &Network, nodes: &[usize]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for w in nodes.windows(2) {
        if let Some((.., s)) = net
            .edges
            .iter()
            .find(|(a, b, ..)| (*a == w[0] && *b == w[1]) || (*a == w[1] && *b == w[0]))
            && out.last() != Some(s)
        {
            out.push(*s);
        }
    }
    out
}

/// One routed connection.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub connection: ObjectId,
    pub space: ObjectId,
    pub source: ObjectId,
    pub target: ObjectId,
    pub track: Vec<ObjectId>,
    pub points: Vec<Vec3>,
    /// With the global extra length, whole mm; 0 when no track was found.
    pub length: f64,
    /// The source point's routing direction (RTE-025); empty without a point.
    pub direction: String,
}

/// What a Route run did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub routed: usize,
    /// Both ends placed in one layout space but no track joins them.
    pub unrouted: usize,
    /// Single-line connections, which are never routed (RTE-001).
    pub single_line: usize,
    /// Messages raised: cross-sections outside a point's range, missing termination parts.
    pub messages: usize,
}

/// Whether connection `k` can be routed in 3D at all (RTE-001): an eligible definition and
/// not single-line.
pub fn routable(k: &connection::ConnectionRef<'_>) -> bool {
    routing::routable(k)
        && k.representation() != ConnectionRepresentation::SingleLine
        && !crate::net_chain::superseded(k.0)
}

/// The route of connection `k` through `net`, its spec honoured.
fn route_one(
    doc: &Document,
    k: &connection::ConnectionRef<'_>,
    networks: &mut BTreeMap<ObjectId, Network>,
    o: &Options,
    c: &Completion,
) -> Option<Route> {
    let (s, t) = (k.source()?, k.target()?);
    let (si, space) = placement_of(doc, s.function, c)?;
    let (ti, space_t) = placement_of(doc, t.function, c)?;
    if space != space_t {
        return None;
    }
    let (ps, _) = end_point(
        doc,
        si,
        &routing::designation(doc.get(s.function)?, s.point),
    );
    let (pt, _) = end_point(
        doc,
        ti,
        &routing::designation(doc.get(t.function)?, t.point),
    );
    let net = networks
        .entry(space)
        .or_insert_with(|| r3::network(doc, space, o.tolerance));
    let spec: Vec<ObjectId> = routing::routing_connection_of(doc, k.0.id)
        .map(|r| {
            r.text(routing::SPECIFICATION_KEY)
                .split_whitespace()
                .filter_map(|t| t.parse().ok().map(ObjectId))
                .collect()
        })
        .unwrap_or_default();
    // RTE-018: filters bar sources unless the route is specified.
    let filtered_net;
    let net: &Network = match spec
        .is_empty()
        .then(|| filtered(doc, net, k.0.text(o.filter_property)))
        .flatten()
    {
        Some(f) => {
            filtered_net = f;
            &filtered_net
        }
        None => net,
    };
    let empty = Route {
        connection: k.0.id,
        space,
        source: si.id,
        target: ti.id,
        track: Vec::new(),
        points: Vec::new(),
        length: 0.0,
        direction: String::new(),
    };
    // RTE-016: ends lying in a routing range join the network through it.
    let ranges = crate::routing_aids3d::ranges(doc, space);
    let in_range = |p: Vec3| ranges.iter().any(|(_, c)| c.contains(p, o.tolerance));
    let ranged;
    let net: &Network = if ranges.is_empty() {
        net
    } else {
        ranged = with_ranges(net, &ranges, &[ps, pt], o);
        &ranged
    };
    let end_node = |p: Vec3| {
        if in_range(p) {
            net.nodes.iter().position(|n| (*n - p).length() < 1e-9)
        } else {
            nearest_linked(net, p)
        }
    };
    // RTE-023: a forced entry point enters at that source's node nearest the source point.
    let entry = ObjectId::parse(k.0.text(ENTRY_KEY));
    let entry_node = entry.and_then(|e| {
        net.edges
            .iter()
            .filter(|x| x.3 == e)
            .flat_map(|x| [x.0, x.1])
            .min_by(|a, b| {
                (net.nodes[*a] - ps)
                    .length()
                    .total_cmp(&(net.nodes[*b] - ps).length())
            })
    });
    let (Some(ns), Some(nt)) = (entry_node.or_else(|| end_node(ps)), end_node(pt)) else {
        return Some(empty);
    };
    let found = if spec.is_empty() {
        shortest(net, ns, nt)
    } else {
        let lines = r3::all_paths(doc, space, o.tolerance);
        through(net, &lines, ns, nt, &spec)
    };
    let Some((nodes, inside)) = found else {
        return Some(empty);
    };
    let entry_length = (net.nodes[ns] - ps).length() + (net.nodes[nt] - pt).length();
    let mut points = vec![ps];
    points.extend(nodes.iter().map(|n| net.nodes[*n]));
    points.push(pt);
    let track = track_of(net, &nodes);
    // RTE-017: each wiring cut-out passed adds its extra length once.
    let cutouts: f64 = track
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|a| a.class == crate::routing_aids3d::CUTOUT_CLASS)
        .map(|a| crate::routing_aids3d::extra_length(a, o.cutout_extra))
        .sum();
    // RTE-025: the source point's routing direction goes with the route.
    let source_designation = routing::designation(doc.get(s.function)?, s.point);
    let direction = r3::points(doc, si)
        .into_iter()
        .find(|p| p.designation == source_designation)
        .map(|p| p.routing.label().to_string())
        .unwrap_or_default();
    Some(Route {
        track,
        points,
        length: o.with_extra(inside + entry_length + cutouts).round(),
        direction,
        ..empty
    })
}

fn points_text(points: &[Vec3]) -> String {
    points
        .iter()
        .map(|p| format!("{:.3},{:.3},{:.3}", p.x, p.y, p.z))
        .collect::<Vec<_>>()
        .join(";")
}

/// A routing connection's polyline.
pub fn route_points(o: &Object) -> Vec<Vec3> {
    o.text(POINTS_KEY)
        .split(';')
        .filter_map(|p| {
            let mut it = p.split(',').map(|x| x.trim().parse::<f64>());
            Some(v3(it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?))
        })
        .collect()
}

/// Whether routing connection `r` has a 3D route: it was routed in a layout space and found
/// its way. Its track may still be empty: two devices beside the same point of the network
/// are wired through that point, along no path.
pub fn is_routed(r: &Object) -> bool {
    !r.text(SPACE_KEY).is_empty() && !r.text(POINTS_KEY).is_empty()
}

/// The changes writing route `r` into the routing connection of its connection, with the
/// first message routing raised for it (RTE-006).
pub(crate) fn write(doc: &Document, root: ObjectId, r: &Route, message: &str) -> Vec<Change> {
    let ids = r
        .track
        .iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    let values: Vec<(&str, Value)> = vec![
        (routing::ROUTED_KEY, Value::Text(r.connection.to_string())),
        (routing::SOURCE_KEY, Value::Text(r.source.to_string())),
        (routing::TARGET_KEY, Value::Text(r.target.to_string())),
        (routing::LENGTH_KEY, Value::Dec(r.length)),
        (tp::TRACK_IDS_KEY, Value::Text(ids)),
        (SPACE_KEY, Value::Text(r.space.to_string())),
        (POINTS_KEY, Value::Text(points_text(&r.points))),
        (DIRECTION_KEY, Value::Text(r.direction.clone())),
        (crate::wiring3d::MESSAGE_KEY, Value::Text(message.into())),
    ];
    match routing::routing_connection_of(doc, r.connection) {
        Some(existing) => values
            .into_iter()
            .filter(|(k, v)| existing.get(k) != Some(v))
            .map(|(k, v)| Change::set(existing.id, k, v))
            .collect(),
        None => {
            let mut o = Object::new(routing::CLASS);
            o.parent = Some(root);
            for (k, v) in values {
                o.props.insert_raw(k, 0, v);
            }
            vec![Change::Insert(o)]
        }
    }
}

/// Route (RTE-002, RTE-020): connections `only` (every one when none) whose ends have 3D
/// placements in one layout space routed through its network, which is rebuilt from the
/// current aids first (RTE-002) and recorded as generated.
pub fn route(
    doc: &Document,
    root: ObjectId,
    only: Option<&[ObjectId]>,
    o: &Options,
    c: &Completion,
) -> (Vec<Change>, Summary) {
    let mut out = Vec::new();
    let mut summary = Summary::default();
    let mut networks: BTreeMap<ObjectId, Network> = BTreeMap::new();
    for k in connection::connections(doc) {
        if only.is_some_and(|ids| !ids.contains(&k.0.id)) {
            continue;
        }
        // RTE-008, RTE-010, RTE-029: a connection no longer routed (a phase busbar's, one a
        // daisy chain superseded) loses its 3D route.
        if !routing::routable(&k) || crate::net_chain::superseded(k.0) {
            out.extend(delete_routes(doc, &[k.0.id]));
            continue;
        }
        if k.representation() == ConnectionRepresentation::SingleLine {
            summary.single_line += 1;
            continue;
        }
        // ADR-0136: a freely routed connection keeps to its own curve or piping run.
        let free = crate::free_route3d::shape_of(doc, k.0.id);
        let Some(r) = (match free {
            Some(shape) => crate::free_route3d::route_along(doc, &k, shape, o, c),
            None => route_one(doc, &k, &mut networks, o, c),
        }) else {
            continue;
        };
        let mut message = String::new();
        if r.points.is_empty() {
            summary.unrouted += 1;
            message = "No routing track joins the connection's ends".into();
        } else {
            summary.routed += 1;
            // RTE-004: the ends' terminations from their connection point patterns.
            let (ch, messages) = crate::wiring3d::terminate_routed(doc, k.0, &o.legacy, c);
            out.extend(ch);
            summary.messages += messages.len();
            if let Some(m) = messages.into_iter().next() {
                message = m;
            }
        }
        out.extend(write(doc, root, &r, &message));
    }
    // RTE-002: the networks routed on are the current ones.
    for space in networks.keys() {
        if let Ok(ch) = r3::generate(doc, *space, o.tolerance) {
            out.push(ch);
        }
    }
    (out, summary)
}

/// Delete route (RTE-020): the 3D routing connections of connections `ids`, and their free
/// curves or piping runs.
pub fn delete_routes(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    ids.iter()
        .filter_map(|id| routing::routing_connection_of(doc, *id))
        .filter(|r| !r.text(SPACE_KEY).is_empty())
        .map(|r| r.id)
        // ADR-0136: a free curve or piping run goes with its connection's route.
        .chain(
            ids.iter()
                .filter_map(|id| crate::free_route3d::shape_of(doc, *id))
                .map(|o| o.id),
        )
        .map(Change::Remove)
        .collect()
}

/// Change route (RTE-024): connections `ids` given the routing track specification
/// `paths`; Route then takes them through those paths, whatever else.
pub fn change_route(doc: &Document, ids: &[ObjectId], paths: &[ObjectId]) -> Vec<Change> {
    let spec = paths
        .iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    ids.iter()
        .filter_map(|id| routing::routing_connection_of(doc, *id))
        .map(|r| Change::set(r.id, routing::SPECIFICATION_KEY, Value::Text(spec.clone())))
        .collect()
}

/// Routing path network tracking (RTE-020): every duct and path connected to `from`.
pub fn tracked(
    doc: &Document,
    space: ObjectId,
    from: ObjectId,
    tolerance: f64,
) -> BTreeSet<ObjectId> {
    let net = r3::network(doc, space, tolerance);
    let comp = net.components();
    let groups: BTreeSet<usize> = net
        .edges
        .iter()
        .filter(|e| e.3 == from)
        .map(|e| comp[e.0])
        .collect();
    net.edges
        .iter()
        .filter(|e| groups.contains(&comp[e.0]))
        .map(|e| e.3)
        .collect()
}

/// The colour a routed connection is drawn in (RTE-001): from its wire part, else its
/// connection colour (IEC 60757 codes or English names); none means the default.
pub fn wire_color(doc: &Document, connection: &Object) -> Option<[f32; 4]> {
    let part_color = crate::part_reference::references(doc, connection.id)
        .into_iter()
        .next()
        .and_then(|r| {
            crate::part_reference::stored(
                doc,
                r.text(crate::part_reference::NUMBER_KEY),
                r.text(crate::part_reference::VARIANT_KEY),
            )
        })
        .and_then(cd::part_color);
    let text = part_color.unwrap_or_else(|| connection.text(cd::COLOR_KEY).to_string());
    cd::rgba(&text)
}

/// The diameter a routed connection is drawn at (RTE-001): its wire part's outside
/// diameter; none without a part, drawn as a line.
pub fn wire_diameter(doc: &Document, connection: &Object) -> Option<f64> {
    let r = crate::part_reference::references(doc, connection.id)
        .into_iter()
        .next()?;
    let p = crate::part_reference::stored(
        doc,
        r.text(crate::part_reference::NUMBER_KEY),
        r.text(crate::part_reference::VARIANT_KEY),
    )?;
    match p.get("part.outside_diameter")? {
        Value::Dec(x) | Value::Coord(x) => Some(*x),
        // The catalog's outside diameter is a length (millimetres in its base unit).
        Value::Quantity(q) => Some(q.value_in(crate::units::UnitGroup::Length.base())),
        Value::Text(t) => t.replace(',', ".").trim().parse().ok(),
        _ => None,
    }
    .filter(|d| *d > 0.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
    use crate::format::Choice;
    use crate::identifier::Block;
    use crate::layout_space;
    use crate::logic3d::{self as lg, Kind};
    use crate::mechanics3d::{self as m3, DistanceReference, LengthHandle, LengthKind};
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{Model, Rigid};

    /// A layout space with a mounting panel, shared by the 3D wiring modules' tests.
    pub(crate) struct P {
        pub(crate) s: Session,
        pub(crate) root: ObjectId,
        pub(crate) space: ObjectId,
        pub(crate) surface: ObjectId,
        n: u32,
    }

    impl P {
        pub(crate) fn new() -> P {
            let root = Object::new(class::PROJECT);
            let root_id = root.id;
            let mut s = Session::new(Document::new(), PropertyRegistry::standard());
            s.commit_system("p", vec![Change::Insert(root)]).unwrap();
            let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
            s.commit("ls", vec![c]).unwrap();
            let mut p = P {
                s,
                root: root_id,
                space,
                surface: space,
                n: 0,
            };
            let mut st = p.store();
            let (panel, c) = m3::mounting_panel(
                &p.s.doc,
                &[],
                space,
                &Rigid::IDENTITY,
                (1000.0, 1000.0, 3.0),
                &mut st,
            )
            .unwrap();
            p.s.commit("panel", c).unwrap();
            p.surface = lg::of_item(&p.s.doc, panel)
                .into_iter()
                .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
                .unwrap()
                .id;
            p
        }

        pub(crate) fn store(&mut self) -> impl FnMut(&Model) -> Result<String, String> + use<> {
            self.n += 1000;
            let mut n = self.n;
            move |_m: &Model| {
                n += 1;
                Ok(format!("{n:064x}"))
            }
        }

        pub(crate) fn duct(&mut self, a: (f64, f64), b: (f64, f64)) -> ObjectId {
            let mut st = self.store();
            let (d, c) = m3::length_item(
                self.s.doc.get(self.surface).unwrap(),
                LengthKind::WireDuct,
                (40.0, 60.0),
                (a, b),
                LengthHandle::Center,
                &mut st,
            )
            .unwrap();
            self.s.commit("duct", c).unwrap();
            d
        }

        /// A schematic function of device `dt` and its 3D placement at `at`.
        pub(crate) fn device(&mut self, dt: &str, at: (f64, f64)) -> ObjectId {
            let mut f = Object::new(crate::function::CLASS);
            f.parent = Some(self.root);
            f.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            f.props.insert_raw(
                crate::symbol::POINT_DESIGNATION,
                1,
                Value::Text("A1".into()),
            );
            let fid = f.id;
            self.s.commit_system("f", vec![Change::Insert(f)]).unwrap();
            let mut st = self.store();
            let (_, c) = crate::devices3d::place_devices(
                &self.s.doc,
                self.s.doc.get(self.surface).unwrap(),
                at,
                &[crate::devices3d::ToPlace {
                    function: fid,
                    size: (40.0, 80.0, 60.0),
                }],
                (0.0, DistanceReference::Edges),
                &mut st,
            )
            .unwrap();
            self.s.commit("place", c).unwrap();
            fid
        }

        pub(crate) fn wire(&mut self, a: ObjectId, b: ObjectId, color: &str) -> ObjectId {
            let mut k = Object::new(connection::CLASS);
            k.parent = Some(self.root);
            for (key, v) in [
                (connection::SOURCE_FUNCTION_KEY, Value::Text(a.to_string())),
                (connection::SOURCE_POINT_KEY, Value::Int(1)),
                (connection::TARGET_FUNCTION_KEY, Value::Text(b.to_string())),
                (connection::TARGET_POINT_KEY, Value::Int(1)),
                (cd::COLOR_KEY, Value::Text(color.into())),
            ] {
                k.props.insert_raw(key, 0, v);
            }
            let id = k.id;
            self.s.commit_system("k", vec![Change::Insert(k)]).unwrap();
            id
        }

        pub(crate) fn route(&mut self, only: Option<&[ObjectId]>, o: &Options) -> Summary {
            let (ch, summary) = route(&self.s.doc, self.root, only, o, &Completion::default());
            self.s.commit_system("route", ch).unwrap();
            summary
        }

        pub(crate) fn routed(&self, k: ObjectId) -> &Object {
            routing::routing_connection_of(&self.s.doc, k).unwrap()
        }

        pub(crate) fn length(&self, k: ObjectId) -> f64 {
            match self.routed(k).get(routing::LENGTH_KEY) {
                Some(Value::Dec(x)) => *x,
                _ => panic!(),
            }
        }
    }

    #[test]
    fn a_conductor_routes_through_a_duct_with_a_length_and_a_track() {
        // RTE-001 AC: a length and a track, drawn black; a single-line connection is not
        // routed. RTE-002 AC: a duct edited without regenerating is routed on the new
        // network, which is recorded.
        let mut p = P::new();
        let duct = p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        let s = p.route(None, &Options::default());
        assert_eq!(s.routed, 1);
        let r = p.routed(k);
        assert_eq!(tp::track(r), [duct]);
        assert!(p.length(k) > 500.0, "{}", p.length(k));
        assert!(route_points(r).len() >= 3);
        assert_eq!(
            wire_color(&p.s.doc, p.s.doc.get(k).unwrap()),
            Some([0.05, 0.05, 0.05, 1.0])
        );
        assert!(!r3::outdated(&p.s.doc, p.space, r3::DEFAULT_TOLERANCE));
        // The duct moved: Route rebuilds the network itself.
        let moved = p3::set_placement(
            duct,
            &p3::placement(p.s.doc.get(duct).unwrap()).then_inner(&Rigid {
                translation: v3(0.0, -100.0, 0.0),
                rotation: seized_geom::model3d::Quat::IDENTITY,
            }),
        );
        p.s.commit("move", moved).unwrap();
        let before = p.length(k);
        p.route(None, &Options::default());
        assert!(p.length(k) > before, "longer to the moved duct");
        assert!(!r3::outdated(&p.s.doc, p.space, r3::DEFAULT_TOLERANCE));
        // Single-line: never routed.
        let single = p.wire(a, b, "BK");
        p.s.commit_system(
            "sl",
            vec![Change::set(
                single,
                connection::REPRESENTATION_KEY,
                Value::Int(ConnectionRepresentation::SingleLine.code()),
            )],
        )
        .unwrap();
        let s = p.route(Some(&[single]), &Options::default());
        assert_eq!(s.single_line, 1);
        assert!(routing::routing_connection_of(&p.s.doc, single).is_none());
        // Delete route.
        p.s.commit_system("delete", delete_routes(&p.s.doc, &[k]))
            .unwrap();
        assert!(routing::routing_connection_of(&p.s.doc, k).is_none());
    }

    #[test]
    fn devices_beside_the_same_network_point_are_routed_through_it() {
        // RTE-006: the wire has a length and no path along a duct; it is routed, in the
        // wiring manager and for wire fabrication.
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (340.0, 600.0));
        let b = p.device("-K2", (420.0, 600.0));
        let k = p.wire(a, b, "BK");
        assert_eq!(p.route(None, &Options::default()).routed, 1);
        assert!(tp::track(p.routed(k)).is_empty());
        assert!(p.length(k) > 0.0);
        let c = Completion::default();
        let rows = crate::wiring3d::rows(&p.s.doc, None, &c);
        assert_eq!(rows[0].status, crate::wiring3d::Status::Routed);
        let wires = crate::wirefab::wires(
            &p.s.doc,
            None,
            crate::wirefab_machine::DualSleeves::default(),
            &c,
        );
        assert_eq!(wires.len(), 1);
    }

    #[test]
    fn tracking_colours_exactly_the_connected_network() {
        // RTE-020 AC.
        let mut p = P::new();
        let a = p.duct((0.0, 500.0), (300.0, 500.0));
        let b = p.duct((302.0, 500.0), (600.0, 500.0));
        let lone = p.duct((0.0, 100.0), (300.0, 100.0));
        let t = tracked(&p.s.doc, p.space, a, r3::DEFAULT_TOLERANCE);
        assert!(t.contains(&a) && t.contains(&b));
        assert!(!t.contains(&lone));
    }

    #[test]
    fn moving_one_of_three_wires_changes_only_its_track() {
        // RTE-024 AC.
        let mut p = P::new();
        let upper = p.duct((0.0, 500.0), (800.0, 500.0));
        let lower = p.duct((0.0, 200.0), (800.0, 200.0));
        // Both ducts join at their left ends through a vertical duct.
        let _riser = p.duct((0.0, 200.0), (0.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let ks = [p.wire(a, b, "BK"), p.wire(a, b, "BU"), p.wire(a, b, "RD")];
        p.route(None, &Options::default());
        for k in ks {
            assert_eq!(tp::track(p.routed(k)), [upper]);
        }
        let ch = change_route(&p.s.doc, &ks[1..2], &[lower]);
        p.s.commit_system("change", ch).unwrap();
        p.route(None, &Options::default());
        assert_eq!(tp::track(p.routed(ks[0])), [upper]);
        assert_eq!(tp::track(p.routed(ks[2])), [upper]);
        let moved = tp::track(p.routed(ks[1]));
        assert!(moved.contains(&lower), "{moved:?}");
        assert_eq!(
            p.routed(ks[1]).text(routing::SPECIFICATION_KEY),
            lower.to_string()
        );
        assert!(p.routed(ks[0]).text(routing::SPECIFICATION_KEY).is_empty());
    }

    /// Connection point A1 of `f`'s placement: a crimp for 0.5…4 mm² with a 2.5 mm² sleeve.
    fn crimp_point(p: &mut P, f: ObjectId) {
        let item = placement_of(&p.s.doc, f, &Completion::default())
            .unwrap()
            .0
            .id;
        let c = r3::define_point(
            &p.s.doc,
            p.s.doc.get(item).unwrap(),
            "A1",
            v3(20.0, 0.0, 60.0),
        );
        p.s.commit("point", c).unwrap();
        let point = r3::point_objects(&p.s.doc, p.s.doc.get(item).unwrap())[0].id;
        p.s.commit(
            "crimp",
            vec![
                Change::set(
                    point,
                    crate::wiring3d::POINT_TERMINATION_KEY,
                    Value::Int(crate::wiring3d::Termination::Crimp.code()),
                ),
                Change::set(
                    point,
                    crate::wiring3d::POINT_PART_KEY,
                    Value::Text("2.5=SLEEVE-2.5".into()),
                ),
                Change::set(point, crate::wiring3d::POINT_MIN_KEY, Value::Coord(0.5)),
                Change::set(point, crate::wiring3d::POINT_MAX_KEY, Value::Coord(4.0)),
            ],
        )
        .unwrap();
    }

    #[test]
    fn a_crimp_pattern_adds_the_sleeve_and_a_thick_wire_raises_the_message() {
        // RTE-004 AC.
        use crate::wiring3d as w3;
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        crimp_point(&mut p, a);
        let thin = p.wire(a, b, "BK");
        let thick = p.wire(a, b, "BK");
        p.s.commit_system(
            "cs",
            vec![
                Change::set(thin, cd::CROSS_SECTION_KEY, Value::Text("2.5".into())),
                Change::set(thick, cd::CROSS_SECTION_KEY, Value::Text("10".into())),
            ],
        )
        .unwrap();
        let s = p.route(None, &Options::default());
        assert_eq!(s.routed, 2);
        let k = p.s.doc.get(thin).unwrap();
        assert_eq!(k.text(w3::SOURCE_TERMINATION_KEY), "Crimp");
        let refs = crate::part_reference::references(&p.s.doc, thin);
        assert_eq!(refs.len(), 1);
        assert_eq!(
            refs[0].text(crate::part_reference::NUMBER_KEY),
            "SLEEVE-2.5"
        );
        assert_eq!(
            refs[0].get(w3::ALLOCATION_KEY),
            Some(&Value::Int(w3::Allocation::Source.code()))
        );
        assert!(p.routed(thin).text(w3::MESSAGE_KEY).is_empty());
        let m = p.routed(thick).text(w3::MESSAGE_KEY).to_string();
        assert!(m.contains("10 mm²") && m.contains("does not fit"), "{m}");
        // Routing again replaces the sleeve rather than adding a second.
        p.route(None, &Options::default());
        assert_eq!(crate::part_reference::references(&p.s.doc, thin).len(), 1);
    }

    #[test]
    fn routing_the_not_routed_rows_empties_that_filter() {
        // RTE-006 AC.
        use crate::wiring3d::{self as w3, Status};
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let ks = [p.wire(a, b, "BK"), p.wire(a, b, "BU")];
        let c = Completion::default();
        let rows = w3::rows(&p.s.doc, Some(p.space), &c);
        let count = |rows: &[w3::Row], s: Status| {
            w3::counts(rows)
                .into_iter()
                .find(|(x, _)| *x == s)
                .unwrap()
                .1
        };
        assert_eq!(count(&rows, Status::NotRouted), 2);
        assert_eq!(count(&rows, Status::Routed), 0);
        let not_routed: Vec<ObjectId> = rows
            .iter()
            .filter(|r| r.status == Status::NotRouted)
            .map(|r| r.connection)
            .collect();
        p.route(Some(&not_routed), &Options::default());
        let rows = w3::rows(&p.s.doc, Some(p.space), &c);
        assert_eq!(count(&rows, Status::NotRouted), 0);
        assert_eq!(count(&rows, Status::Routed), 2);
        assert!(
            rows.iter()
                .all(|r| r.length.is_some() && ks.contains(&r.connection))
        );
    }

    #[test]
    fn exported_wires_are_numbered_and_not_repeated_without_re_export() {
        // RTE-033 AC: two wires numbered 1, 2 with every column; a wire above the maximum
        // length is listed as not exported with the reason. RTE-034 AC: a second run
        // without re-export outputs nothing, with it the same wires again. RTE-040 AC: a
        // short wire is output at CadCabel's minimum.
        use crate::wirefab::{self as wf, Machine, Scheme};
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let ks = [p.wire(a, b, "BK"), p.wire(a, b, "BU")];
        p.route(None, &Options::default());
        let c = Completion::default();
        let wires = wf::wires(&p.s.doc, None, Default::default(), &c);
        assert_eq!(wires.iter().map(|w| w.number).collect::<Vec<_>>(), [1, 2]);
        assert!(wires.iter().all(|w| ks.contains(&w.connection)));
        assert!(wires[0].columns().iter().filter(|c| !c.is_empty()).count() >= 8);
        let generic = Scheme::shipped(Machine::Generic);
        let first = wf::export(&p.s.doc, &wires, &generic, false);
        assert_eq!(first.rows.len(), 2);
        p.s.commit_system("state", first.state).unwrap();
        assert!(
            wf::export(&p.s.doc, &wires, &generic, false)
                .rows
                .is_empty()
        );
        assert_eq!(wf::export(&p.s.doc, &wires, &generic, true).rows.len(), 2);
        // A different machine has its own state.
        assert_eq!(
            wf::export(&p.s.doc, &wires, &Scheme::shipped(Machine::CadCabel), false)
                .rows
                .len(),
            2
        );
        let mut short = Scheme::shipped(Machine::Generic);
        short.limits.max_length = wires[0].length - 1.0;
        let refused = wf::export(&p.s.doc, &wires, &short, true);
        assert_eq!(refused.not_exported.len(), 2);
        assert!(refused.not_exported[0].1.contains("maximum length"));
        let mut tiny = wires[0].clone();
        tiny.length = 100.0;
        let cad = wf::export(&p.s.doc, &[tiny], &Scheme::shipped(Machine::CadCabel), true);
        assert_eq!(cad.rows[0].length, 230.0);
    }

    #[test]
    fn dual_sleeves_follow_the_policy_and_the_prescribed_flag() {
        // RTE-005 AC: "Use when prescribed": two wires on an unflagged point export without
        // a dual sleeve; flagged, with one. RTE-036: the twin processing's command then.
        use crate::wirefab::{self as wf, Machine, Scheme};
        use crate::wirefab_machine::{Command, DualSleeves, Processing};
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let x = p.device("-K3", (700.0, 600.0));
        crimp_point(&mut p, a);
        let ks = [p.wire(a, b, "BK"), p.wire(a, x, "BK")];
        p.s.commit_system(
            "cs",
            ks.iter()
                .map(|k| Change::set(*k, cd::CROSS_SECTION_KEY, Value::Text("1.5".into())))
                .collect(),
        )
        .unwrap();
        p.route(None, &Options::default());
        let c = Completion::default();
        let dual = |p: &P, policy| {
            wf::wires(&p.s.doc, None, policy, &c)
                .iter()
                .map(|w| w.dual_sleeve_source)
                .collect::<Vec<_>>()
        };
        assert_eq!(dual(&p, DualSleeves::WhenPrescribed), [false, false]);
        assert_eq!(dual(&p, DualSleeves::Always), [true, true]);
        let item = placement_of(&p.s.doc, a, &c).unwrap().0;
        let point = r3::point_objects(&p.s.doc, item)[0].id;
        p.s.commit(
            "flag",
            vec![Change::set(
                point,
                crate::wirefab_machine::POINT_DUAL_SLEEVE_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        assert_eq!(dual(&p, DualSleeves::WhenPrescribed), [true, true]);
        assert_eq!(dual(&p, DualSleeves::Never), [false, false]);
        let mut scheme = Scheme::shipped(Machine::RittalWt);
        scheme.processing = vec![Processing {
            termination: "Crimp".into(),
            single: "Sleeve".into(),
            twin: "Twin".into(),
        }];
        scheme.commands = vec![
            Command {
                processing: "Sleeve".into(),
                to_cross_section: 6.0,
                command: "S".into(),
            },
            Command {
                processing: "Twin".into(),
                to_cross_section: 6.0,
                command: "T".into(),
            },
        ];
        let wires = wf::wires(&p.s.doc, None, DualSleeves::WhenPrescribed, &c);
        let out = wf::export(&p.s.doc, &wires, &scheme, false);
        assert!(
            out.rows.iter().all(|w| w.command_source == "T"),
            "twin sleeve"
        );
    }

    #[test]
    fn a_point_without_a_pattern_termination_takes_its_category_s() {
        // RTE-005: the legacy procedure, the pattern's own termination first.
        use crate::wirefab_machine::{Legacy, POINT_CATEGORY_KEY};
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let c = Completion::default();
        let item = placement_of(&p.s.doc, a, &c).unwrap().0.id;
        let ch = r3::define_point(
            &p.s.doc,
            p.s.doc.get(item).unwrap(),
            "A1",
            v3(20.0, 0.0, 60.0),
        );
        p.s.commit("point", ch).unwrap();
        let point = r3::point_objects(&p.s.doc, p.s.doc.get(item).unwrap())[0].id;
        p.s.commit(
            "category",
            vec![Change::set(point, POINT_CATEGORY_KEY, Value::Int(3))],
        )
        .unwrap();
        let k = p.wire(a, b, "BK");
        let o = Options {
            legacy: Legacy {
                by_category: vec![("3".into(), "Cable lug".into())],
                default: "Stripped".into(),
                own_types: vec![(7, "Ultrasonic weld".into())],
            },
            ..Options::default()
        };
        p.route(None, &o);
        let w = p.s.doc.get(k).unwrap();
        assert_eq!(w.text(crate::wiring3d::SOURCE_TERMINATION_KEY), "Cable lug");
        // The target device's point has no pattern point: untouched.
        assert_eq!(w.text(crate::wiring3d::TARGET_TERMINATION_KEY), "");
        // NEWS-025: a processing type the company added shows its text.
        let own = Change::set(point, crate::wiring3d::POINT_TERMINATION_KEY, Value::Int(7));
        p.s.commit("own", vec![own]).unwrap();
        p.route(None, &o);
        let w = p.s.doc.get(k).unwrap();
        assert_eq!(
            w.text(crate::wiring3d::SOURCE_TERMINATION_KEY),
            "Ultrasonic weld"
        );
    }

    #[test]
    fn a_deleted_exported_wire_is_on_the_removal_list() {
        // RTE-041 AC: a deleted exported wire appears; a length-only change only with the
        // option off.
        use crate::wirefab::{self as wf, Machine, Scheme};
        let mut p = P::new();
        p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let x = p.device("-K3", (300.0, 600.0));
        let ks = [p.wire(a, b, "BK"), p.wire(a, x, "BU")];
        p.route(None, &Options::default());
        let c = Completion::default();
        let wires = |p: &P| wf::wires(&p.s.doc, None, Default::default(), &c);
        let out = wf::export(
            &p.s.doc,
            &wires(&p),
            &Scheme::shipped(Machine::Generic),
            false,
        );
        p.s.commit_system("export", out.state).unwrap();
        assert!(wf::removal_list(&p.s.doc, &wires(&p), false).is_empty());
        // The second wire's device moves: only its length changes.
        let longer = Options {
            extra_absolute: 100.0,
            ..Options::default()
        };
        p.route(Some(&ks[1..]), &longer);
        assert!(wf::removal_list(&p.s.doc, &wires(&p), true).is_empty());
        let changed = wf::removal_list(&p.s.doc, &wires(&p), false);
        assert_eq!(changed.len(), 1);
        assert!(!changed[0].deleted);
        assert_eq!(changed[0].columns[0], "BU");
        // The first is deleted.
        p.s.commit_system("delete", vec![Change::Remove(ks[0])])
            .unwrap();
        let removed = wf::removal_list(&p.s.doc, &wires(&p), true);
        assert_eq!(removed.len(), 1);
        assert!(removed[0].deleted);
        assert_eq!(removed[0].columns[0], "BK");
    }

    #[test]
    fn ten_percent_extra_length_on_500_mm_gives_550() {
        // RTE-028 AC.
        let o = Options {
            extra_percent: 10.0,
            ..Options::default()
        };
        assert!((o.with_extra(500.0) - 550.0).abs() < 1e-9);
        let o = Options {
            extra_absolute: 20.0,
            ..Options::default()
        };
        assert!((o.with_extra(500.0) - 520.0).abs() < 1e-9);
    }

    use crate::routing_aids3d as ra;

    fn track(p: &P, k: ObjectId) -> Vec<String> {
        p.routed(k)
            .text(tp::TRACK_IDS_KEY)
            .split_whitespace()
            .map(String::from)
            .collect()
    }

    fn cuboid(at: (f64, f64, f64), size: (f64, f64, f64)) -> ra::Cuboid {
        ra::Cuboid {
            frame: Rigid {
                translation: v3(at.0, at.1, at.2),
                rotation: seized_geom::model3d::Quat::IDENTITY,
            },
            size: v3(size.0, size.1, size.2),
        }
    }

    #[test]
    fn a_wire_next_to_an_item_8_mm_from_a_duct_routes() {
        // RTE-003 AC: the devices' tops end 8 mm short of the duct's edge.
        let mut p = P::new();
        let duct = p.duct((0.0, 708.0), (800.0, 708.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        let s = p.route(None, &Options::default());
        assert_eq!(s.routed, 1);
        assert!(track(&p, k).contains(&duct.to_string()));
    }

    #[test]
    fn a_wire_between_two_rear_points_crosses_a_range_orthogonal_is_longer() {
        // RTE-016 AC.
        let mut p = P::new();
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 400.0));
        let k = p.wire(a, b, "BK");
        let r = ra::range(p.space, &cuboid((0.0, 450.0, 0.0), (800.0, 300.0, 100.0))).unwrap();
        let rid = r.id;
        p.s.commit("range", vec![Change::Insert(r)]).unwrap();
        let s = p.route(None, &Options::default());
        assert_eq!(s.routed, 1);
        assert_eq!(track(&p, k), [rid.to_string()]);
        let direct = p.length(k);
        assert!(
            (direct - (500.0f64.hypot(200.0)).round()).abs() < 1.0,
            "{direct}"
        );
        let orthogonal = Options {
            orthogonal_ranges: true,
            ..Options::default()
        };
        p.route(None, &orthogonal);
        assert!((p.length(k) - 700.0).abs() < 1.0, "{}", p.length(k));
        assert!(p.length(k) > direct);
    }

    #[test]
    fn a_cutout_with_extra_length_5_adds_exactly_5() {
        // RTE-017 AC.
        let mut p = P::new();
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        let c = ra::cutout(
            p.space,
            &cuboid((300.0, 700.0, 0.0), (40.0, 40.0, 3.0)),
            Some(0.0),
        )
        .unwrap();
        let cid = c.id;
        let paths = [
            r3::manual_path(p.space, v3(120.0, 690.0, 33.0), v3(320.0, 720.0, 13.0)).unwrap(),
            r3::manual_path(p.space, v3(320.0, 720.0, -10.0), v3(620.0, 690.0, 33.0)).unwrap(),
        ];
        let mut ch = vec![Change::Insert(c)];
        ch.extend(paths.into_iter().map(Change::Insert));
        p.s.commit("aids", ch).unwrap();
        p.route(None, &Options::default());
        assert!(
            track(&p, k).contains(&cid.to_string()),
            "{:?}",
            track(&p, k)
        );
        let without = p.length(k);
        p.s.commit(
            "extra",
            vec![Change::set(cid, ra::EXTRA_LENGTH_KEY, Value::Dec(5.0))],
        )
        .unwrap();
        p.route(None, &Options::default());
        assert_eq!(p.length(k), without + 5.0);
    }

    #[test]
    fn a_tie_on_a_curve_carrying_too_thick_a_bundle_is_a_mismatch() {
        // RTE-007 AC; RTE-014: a curve guides the wires.
        let mut p = P::new();
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let curve = ra::curve(
            p.space,
            &[
                ra::CurvePoint::at(v3(120.0, 690.0, 33.0)),
                ra::CurvePoint::at(v3(370.0, 800.0, 60.0)),
                ra::CurvePoint::at(v3(620.0, 690.0, 33.0)),
            ],
        )
        .unwrap();
        let cid = curve.id;
        p.s.commit("curve", vec![Change::Insert(curve)]).unwrap();
        // A wire part 4 mm across in the project's parts store.
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(p.root);
        let sid = store.id;
        p.s.commit_system("store", vec![Change::Insert(store)])
            .unwrap();
        let (part, c) = crate::parts::new_part(&p.s.doc, sid, "W4", "").unwrap();
        p.s.commit_system("part", vec![c]).unwrap();
        p.s.commit_system(
            "d",
            vec![Change::set(
                part,
                "part.outside_diameter",
                Value::Quantity(crate::units::Quantity::in_base(
                    crate::units::UnitGroup::Length,
                    4.0,
                )),
            )],
        )
        .unwrap();
        let wires: Vec<ObjectId> = (0..3).map(|_| p.wire(a, b, "BK")).collect();
        for w in &wires {
            let refs = crate::part_reference::new_references(
                *w,
                &[crate::part_reference::Row::new("W4", "")],
            )
            .unwrap();
            p.s.commit_system("ref", refs).unwrap();
        }
        let tie = ra::binding(p.space, "tie", &[cid], (0.0, 5.0)).unwrap();
        let tie_id = tie.id;
        p.s.commit("tie", vec![Change::Insert(tie)]).unwrap();
        let s = p.route(None, &Options::default());
        assert_eq!(s.routed, 3);
        assert!(track(&p, wires[0]).contains(&cid.to_string()));
        let b = ra::bundles(&p.s.doc, p.space);
        let tie_bundle = b.iter().find(|x| x.accessory == tie_id).unwrap();
        assert!((tie_bundle.diameter - 48.0f64.sqrt()).abs() < 1e-9);
        assert!(!tie_bundle.fits());
        assert!(tie_bundle.unknown.is_empty());
        // A tie for up to 8 mm takes it.
        p.s.commit(
            "max",
            vec![Change::set(tie_id, ra::MAX_DIAMETER_KEY, Value::Dec(8.0))],
        )
        .unwrap();
        assert!(ra::bundles(&p.s.doc, p.space)[0].fits());
    }

    #[test]
    fn a_comb_dragged_to_length_keeps_a_matching_cut_out() {
        // MD-057 AC: the cut-out has the comb outline's width and depth and follows the
        // comb's length.
        use crate::outline::{self as ol, Kind, Outline, PointKind};
        use seized_geom::pt;
        let mut comb_outline = Outline::new(Kind::Extrusion);
        comb_outline.elements = vec![ol::Element::Rectangle {
            corner: pt(0.0, 0.0),
            width: 30.0,
            height: 40.0,
        }];
        ol::add_point(
            &mut comb_outline,
            PointKind::WiringCombFront,
            pt(0.0, 40.0),
            None,
        )
        .unwrap();
        ol::add_point(
            &mut comb_outline,
            PointKind::WiringCombFront,
            pt(20.0, 40.0),
            None,
        )
        .unwrap();
        ol::add_point(
            &mut comb_outline,
            PointKind::WiringCombRear,
            pt(10.0, 15.0),
            None,
        )
        .unwrap();
        let cutout = ol::comb_cutout(&comb_outline);
        assert_eq!(cutout, Some((20.0, 25.0)));
        let mut p = P::new();
        let mut st = p.store();
        let surface = p.s.doc.get(p.surface).unwrap().clone();
        let (comb, c) = ra::wiring_comb(
            &p.s.doc,
            &surface,
            (30.0, 40.0),
            cutout,
            ((0.0, 700.0), (200.0, 700.0)),
            &mut st,
        )
        .unwrap();
        p.s.commit("comb", c).unwrap();
        let size = |p: &P| {
            let cut =
                p.s.doc
                    .children(comb)
                    .find(|o| o.class == ra::CUTOUT_CLASS)
                    .unwrap();
            ra::Cuboid::of(cut).unwrap().size
        };
        assert_eq!((size(&p).x, size(&p).y, size(&p).z), (200.0, 20.0, 25.0));
        let mut st = p.store();
        let ch = crate::mechanics3d::set_length(&p.s.doc, comb, 350.0, &mut st).unwrap();
        p.s.commit_system("length", ch).unwrap();
        assert_eq!(size(&p).x, 350.0);
    }

    #[test]
    fn a_wire_between_two_devices_runs_through_two_comb_cutouts_and_a_rear_range() {
        // RTE-011 AC: comb front, cut-out, rear range, cut-out, comb front, in order.
        let mut p = P::new();
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        let mut cuts = Vec::new();
        for (x0, x1) in [(50.0, 250.0), (550.0, 750.0)] {
            let mut st = p.store();
            let surface = p.s.doc.get(p.surface).unwrap().clone();
            let (comb, c) = ra::wiring_comb(
                &p.s.doc,
                &surface,
                (30.0, 30.0),
                None,
                ((x0, 700.0), (x1, 700.0)),
                &mut st,
            )
            .unwrap();
            p.s.commit("comb", c).unwrap();
            let cut =
                p.s.doc
                    .children(comb)
                    .find(|o| o.class == ra::CUTOUT_CLASS)
                    .unwrap()
                    .id;
            cuts.push(cut);
        }
        let r = ra::range(p.space, &cuboid((0.0, 600.0, -60.0), (800.0, 200.0, 55.0))).unwrap();
        let rid = r.id;
        p.s.commit("range", vec![Change::Insert(r)]).unwrap();
        let s = p.route(None, &Options::default());
        assert_eq!(s.routed, 1);
        assert_eq!(
            track(&p, k),
            [cuts[0].to_string(), rid.to_string(), cuts[1].to_string()]
        );
        // The check run: the devices stay out of the rear range; a range over a device is
        // reported.
        let (completion, settings) = (Completion::default(), crate::settings::Settings::default());
        assert!(
            ra::range_issues(&crate::check::CheckContext {
                doc: &p.s.doc,
                completion: &completion,
                settings: &settings,
                pages: None,
                objects: None,
            })
            .is_empty()
        );
        let over = ra::range(p.space, &cuboid((80.0, 580.0, 10.0), (100.0, 100.0, 50.0))).unwrap();
        p.s.commit("range over", vec![Change::Insert(over)])
            .unwrap();
        let found = ra::range_issues(&crate::check::CheckContext {
            doc: &p.s.doc,
            completion: &completion,
            settings: &settings,
            pages: None,
            objects: None,
        });
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].number, crate::check::numbers::RANGE_INTRUSION);
        // Deleting a comb deletes its cut-out.
        let comb = p.s.doc.get(cuts[0]).unwrap().parent.unwrap();
        p.s.commit(
            "del",
            crate::devices3d::delete_with_subordinates(&p.s.doc, comb),
        )
        .unwrap();
        assert!(p.s.doc.get(cuts[0]).is_none());
    }

    /// The id of `p`'s manual path from `a` to `b`.
    fn path(p: &mut P, a: (f64, f64, f64), b: (f64, f64, f64)) -> ObjectId {
        let o = r3::manual_path(p.space, v3(a.0, a.1, a.2), v3(b.0, b.1, b.2)).unwrap();
        let id = o.id;
        p.s.commit("path", vec![Change::Insert(o)]).unwrap();
        id
    }

    #[test]
    fn a_blue_wire_skips_a_red_duct_unless_specified() {
        // RTE-018 AC.
        let mut p = P::new();
        let red = p.duct((0.0, 708.0), (800.0, 708.0));
        p.s.commit(
            "filter",
            vec![Change::set(red, FILTER_KEY, Value::Text("Red".into()))],
        )
        .unwrap();
        let around = path(&mut p, (120.0, 900.0, 33.0), (620.0, 900.0, 33.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let red_wire = p.wire(a, b, "Red");
        let blue = p.wire(a, b, "Blue");
        p.route(None, &Options::default());
        assert_eq!(track(&p, red_wire), [red.to_string()]);
        assert_eq!(track(&p, blue), [around.to_string()]);
        // Specified through the red duct, the blue wire may use it.
        let c = change_route(&p.s.doc, &[blue], &[red]);
        p.s.commit("spec", c).unwrap();
        p.route(None, &Options::default());
        assert_eq!(track(&p, blue), [red.to_string()]);
    }

    #[test]
    fn a_forced_entry_duct_comes_first_and_the_direction_is_written() {
        // RTE-023 AC; RTE-025 AC.
        let mut p = P::new();
        let left = p.duct((100.0, 200.0), (100.0, 800.0));
        let right = p.duct((800.0, 200.0), (800.0, 800.0));
        let bottom = p.duct((100.0, 200.0), (800.0, 200.0));
        let a = p.device("-K1", (600.0, 500.0));
        let b = p.device("-K2", (650.0, 100.0));
        let k = p.wire(a, b, "BK");
        p.route(None, &Options::default());
        assert_eq!(track(&p, k), [right.to_string()]);
        p.s.commit(
            "entry",
            vec![crate::route_control3d::set_entry(k, Some(left))],
        )
        .unwrap();
        p.route(None, &Options::default());
        let t = track(&p, k);
        assert_eq!(t[0], left.to_string(), "{t:?}");
        assert!(t.contains(&bottom.to_string()));
        // RTE-025: the source point's direction set to Right goes with the route.
        let item = placement_of(&p.s.doc, a, &Completion::default())
            .unwrap()
            .0
            .id;
        let c = r3::define_point(
            &p.s.doc,
            p.s.doc.get(item).unwrap(),
            "A1",
            v3(20.0, 90.0, 30.0),
        );
        p.s.commit("point", c).unwrap();
        let c = r3::set_routing_direction(&p.s.doc, &[item], r3::RoutingDirection::Right);
        p.s.commit("dir", c).unwrap();
        p.route(None, &Options::default());
        assert_eq!(p.routed(k).text(DIRECTION_KEY), "Right");
    }

    #[test]
    fn an_inserted_routing_connection_is_routed_and_reported() {
        // RTE-022 AC.
        let mut p = P::new();
        p.duct((0.0, 708.0), (800.0, 708.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let o = crate::route_control3d::insert_connection(
            &p.s.doc,
            connection::End {
                function: a,
                point: 1,
            },
            connection::End {
                function: b,
                point: 1,
            },
            &Default::default(),
        )
        .unwrap();
        let k = o.id;
        p.s.commit("insert", vec![Change::Insert(o)]).unwrap();
        let s = p.route(Some(&[k]), &Options::default());
        assert_eq!(s.routed, 1);
        let (completion, settings) = (Completion::default(), crate::settings::Settings::default());
        let found = crate::route_control3d::inserted_issues(&crate::check::CheckContext {
            doc: &p.s.doc,
            completion: &completion,
            settings: &settings,
            pages: None,
            objects: None,
        });
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].number,
            crate::check::numbers::ROUTING_WITHOUT_SCHEMATIC
        );
    }

    #[test]
    fn a_duct_three_quarters_full_is_yellow_and_more_than_the_limit_red() {
        // RTE-026 AC: a 40 × 60 duct (2400 mm²); 10 mm wires of 78.5 mm² each.
        use crate::route_control3d::{FillState, fill};
        let mut p = P::new();
        let duct = p.duct((0.0, 708.0), (800.0, 708.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(p.root);
        let sid = store.id;
        p.s.commit_system("store", vec![Change::Insert(store)])
            .unwrap();
        let (part, c) = crate::parts::new_part(&p.s.doc, sid, "W10", "").unwrap();
        p.s.commit_system("part", vec![c]).unwrap();
        p.s.commit_system(
            "d",
            vec![Change::set(
                part,
                "part.outside_diameter",
                Value::Quantity(crate::units::Quantity::in_base(
                    crate::units::UnitGroup::Length,
                    10.0,
                )),
            )],
        )
        .unwrap();
        let add = |p: &mut P, n: usize| {
            for _ in 0..n {
                let w = p.wire(a, b, "BK");
                let refs = crate::part_reference::new_references(
                    w,
                    &[crate::part_reference::Row::new("W10", "")],
                )
                .unwrap();
                p.s.commit_system("ref", refs).unwrap();
            }
            p.route(None, &Options::default());
            fill(&p.s.doc, p.space, r3::DEFAULT_TOLERANCE, 80.0, 70.0)
                .into_iter()
                .find(|f| f.source == duct)
                .unwrap()
        };
        let f = add(&mut p, 23);
        assert!((f.percent.unwrap() - 75.3).abs() < 0.1, "{f:?}");
        assert_eq!(f.state, Some(FillState::Yellow));
        let f = add(&mut p, 3);
        assert!(f.percent.unwrap() > 85.0, "{f:?}");
        assert_eq!(f.state, Some(FillState::Red));
    }
}
