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
use crate::format::Choice as _;
use crate::function::Function;
use crate::network_entry3d as entry3d;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d::{self as p3};
use crate::route_control3d::Passage;
use crate::routing;
use crate::routing3d::{self as r3, Edge, Entry, Network, RoutingDirection};
use crate::topology as tp;
use crate::trade::Trade;
use crate::value::{DisplayFormat, Lang, Value};
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

/// The layout space a routing connection was routed in.
pub const SPACE_KEY: &str = "routing3d_layout_space";
/// Its route as drawn: `x,y,z;x,y,z;…` in layout space coordinates.
pub const POINTS_KEY: &str = "routing3d_points";

/// On a duct, manual path or routing aid: the values of the project's filter criterion
/// ([`routing::FILTER_PROPERTY_SETTING`]) a connection needs to use it, semicolon-separated
/// (RTE-018); empty: any connection.
pub const FILTER_KEY: &str = "routing3d_connection_filter";
/// On the same: its filter switched off, its values kept.
pub const FILTER_OFF_KEY: &str = "routing3d_connection_filter_off";
/// On a connection: the ducts or aids its route must enter the network at from its source
/// and from its target (RTE-023).
pub const ENTRY_KEY: &str = "routing3d_entry_point";
pub const ENTRY_TARGET_KEY: &str = "routing3d_entry_point_target";
/// On a routing connection: the routing directions of its source and target points
/// (RTE-025).
pub const DIRECTION_KEY: &str = "routing3d_direction";
pub const DIRECTION_TARGET_KEY: &str = "routing3d_direction_target";

/// What a connection keeps for its ends besides [`cd::END_PAIRS`], by source and target;
/// exchanged with them (CON-025): the points' routing directions and the entry points.
pub const ROUTED_PAIRS: [(&str, &str); 2] = [
    ("routing_direction_source", "routing_direction_target"),
    (ENTRY_KEY, ENTRY_TARGET_KEY),
];

/// The global extra length of electrical connections (RTE-028): absolute (mm) and percent
/// of each length; the other trades' settings are in [`EXTRA_LENGTHS`].
pub const EXTRA_ABSOLUTE_SETTING: &str = "project.routing3d.extra_length";
pub const EXTRA_PERCENT_SETTING: &str = "project.routing3d.extra_percent";
/// Each trade with extra lengths of its own, and the two settings that hold them.
pub const EXTRA_LENGTHS: [(Trade, &str, &str); 8] = [
    (
        Trade::ElectricalEngineering,
        EXTRA_ABSOLUTE_SETTING,
        EXTRA_PERCENT_SETTING,
    ),
    (
        Trade::Hydraulics,
        "project.routing3d.extra_length_hydraulics",
        "project.routing3d.extra_percent_hydraulics",
    ),
    (
        Trade::Pneumatics,
        "project.routing3d.extra_length_pneumatics",
        "project.routing3d.extra_percent_pneumatics",
    ),
    (
        Trade::Cooling,
        "project.routing3d.extra_length_cooling",
        "project.routing3d.extra_percent_cooling",
    ),
    (
        Trade::Lubrication,
        "project.routing3d.extra_length_lubrication",
        "project.routing3d.extra_percent_lubrication",
    ),
    (
        Trade::CoolingLubricant,
        "project.routing3d.extra_length_cooling_lubricant",
        "project.routing3d.extra_percent_cooling_lubricant",
    ),
    (
        Trade::GasEngineering,
        "project.routing3d.extra_length_gas_engineering",
        "project.routing3d.extra_percent_gas_engineering",
    ),
    (
        Trade::ProcessEngineering,
        "project.routing3d.extra_length_process_engineering",
        "project.routing3d.extra_percent_process_engineering",
    ),
];
/// How the length of a connection is found where a point has no pattern (RTE-027).
pub const WITHOUT_PATTERN_SETTING: &str = "project.routing3d.without_pattern";
pub const BY_POSITION: &str = "position";
pub const BY_MAXIMUM: &str = "maximum";
/// Perpendicular bends take the minimum bending radius of the connection's part off its
/// length (RTE-027).
pub const BENDING_RADIUS_SETTING: &str = "project.routing3d.bending_radius";
/// The cross-section, mm², from which electrical connections enter the network diagonally
/// (RTE-027); 0: none do.
pub const DIAGONAL_SETTING: &str = "project.routing3d.diagonal_from";

/// How far a connection point without a pattern lies outside its placement when its
/// position is derived from its designation (RTE-027, "by connection point position").
const SAFETY_AMOUNT: f64 = 10.0;

/// Routing options from the project's settings (RTE-027, RTE-028).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub tolerance: f64,
    /// Per trade the extra length, mm, and the percentage; a trade without has none.
    pub extra: Vec<(Trade, f64, f64)>,
    /// Points without a pattern are tried upwards and downwards, and the longest route
    /// counts (RTE-027, "by maximum routing track").
    pub maximum_track: bool,
    /// The extra length of a wiring cut-out without its own (RTE-017).
    pub cutout_extra: f64,
    /// Routing ranges are crossed along their axes (RTE-016).
    pub orthogonal_ranges: bool,
    /// Bends shorten connections by their minimum bending radius (RTE-027).
    pub bending_radius: bool,
    /// Entering diagonally from this cross-section on, mm² (RTE-027); 0: never.
    pub diagonal_from: f64,
    /// The connection property connection filters compare (RTE-018).
    pub filter_property: String,
    /// The legacy terminations of points whose pattern names none (RTE-005).
    pub legacy: crate::wirefab_machine::Legacy,
    /// The parts terminations are chosen from by technical data (RTE-004), besides those the
    /// patterns name.
    pub termination_parts: Vec<crate::termination3d::TerminationPart>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            tolerance: r3::DEFAULT_TOLERANCE,
            extra: Vec::new(),
            maximum_track: false,
            cutout_extra: 2.0,
            orthogonal_ranges: false,
            bending_radius: false,
            diagonal_from: 0.0,
            filter_property: cd::COLOR_KEY.into(),
            legacy: Default::default(),
            termination_parts: Vec::new(),
        }
    }
}

impl Options {
    pub fn from_settings(s: &crate::settings::Settings) -> Options {
        Options {
            tolerance: s.dec(r3::TOLERANCE_SETTING),
            extra: EXTRA_LENGTHS
                .into_iter()
                .map(|(t, absolute, percent)| {
                    let (mm, percent) = (s.dec(absolute), s.dec(percent));
                    let least = if t == Trade::ElectricalEngineering {
                        -100.0
                    } else {
                        0.0
                    };
                    // RTE-028: two decimals; whole percents, negative ones electrical only.
                    let mm = (mm * 100.0).round() / 100.0;
                    (t, mm, percent.round().clamp(least, 100.0))
                })
                .collect(),
            maximum_track: s.text(WITHOUT_PATTERN_SETTING) == BY_MAXIMUM,
            cutout_extra: s.dec(crate::routing_aids3d::CUTOUT_EXTRA_SETTING),
            orthogonal_ranges: s.bool(crate::routing_aids3d::ORTHOGONAL_RANGES_SETTING),
            bending_radius: s.bool(BENDING_RADIUS_SETTING),
            diagonal_from: s.dec(DIAGONAL_SETTING),
            filter_property: routing::filter_property(s),
            legacy: crate::wirefab_machine::Legacy::from_settings(s),
            termination_parts: Vec::new(),
        }
    }

    /// Length `l` of a connection of `trade` with the global extra length (RTE-028): the
    /// percentage of it, then the absolute amount.
    pub fn with_extra(&self, l: f64, trade: Trade) -> f64 {
        // A fluid connection without a trade of its own counts as hydraulic.
        let trade = match trade {
            Trade::FluidPower | Trade::FluidPowerUndefined => Trade::Hydraulics,
            t => t,
        };
        self.extra
            .iter()
            .find(|(t, _, _)| *t == trade)
            .map_or(l, |(_, mm, percent)| l * (1.0 + percent / 100.0) + mm)
    }
}

/// What connection filters compare for connection `k` (RTE-018): property `key` of it or,
/// when that is a part's, of its wire part, as text.
pub fn filter_value(doc: &Document, k: &Object, key: &str) -> String {
    let o = if key.starts_with("part.") {
        crate::wiring3d::wire_part(doc, k)
    } else {
        Some(k)
    };
    o.map(|o| property_text(o, key, 0)).unwrap_or_default()
}

/// Property `key` of `o` in `slot` as text, empty without one.
pub(crate) fn property_text(o: &Object, key: &str, slot: u16) -> String {
    o.props
        .get(key, slot)
        .map(|v| match v {
            Value::Text(t) => t.trim().to_string(),
            v => v
                .display(&DisplayFormat::new(Lang::new("en"), Lang::new("en")))
                .trim()
                .to_string(),
        })
        .unwrap_or_default()
}

/// Whether `o` is a path wires run along: a wire duct, routing path, curve, routing range or
/// wiring cut-out. These have a connection filter (RTE-018).
pub fn is_path(o: &Object) -> bool {
    use crate::routing_aids3d as ra;
    o.text(crate::mechanics3d::LENGTH_KIND_KEY) == crate::mechanics3d::LengthKind::WireDuct.key()
        || [
            crate::routing3d::PATH_CLASS,
            ra::CURVE_CLASS,
            ra::RANGE_CLASS,
            ra::CUTOUT_CLASS,
        ]
        .contains(&o.class.as_str())
}

/// Whether path `o` lets connections with one of `values` through (RTE-020): one without a
/// filter lets all of them.
pub fn open_to(o: &Object, values: &[String]) -> bool {
    let filter = crate::topology_network::filter_values(o, FILTER_KEY, FILTER_OFF_KEY);
    values.is_empty() || filter.is_empty() || filter.iter().any(|v| values.contains(v))
}

/// `net` without the edges of sources whose connection filter excludes `value` (RTE-018).
fn filtered(doc: &Document, net: &Network, value: &str) -> Option<Network> {
    let refused = |src: ObjectId| {
        doc.get(src)
            .map(|o| crate::topology_network::filter_values(o, FILTER_KEY, FILTER_OFF_KEY))
            .is_some_and(|values| !values.is_empty() && !values.iter().any(|v| v == value))
    };
    if !net.edges.iter().any(|e| refused(e.source)) {
        return None;
    }
    let mut out = net.clone();
    out.edges.retain(|e| !refused(e.source));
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

/// Where a connection leaves a placement.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EndPoint {
    pub(crate) position: Vec3,
    /// The unit direction it leaves in.
    pub(crate) direction: Vec3,
    /// The point's routing direction; none without a point in the pattern.
    pub(crate) routing: Option<RoutingDirection>,
    /// The unit direction it looks for the network in (RTE-025).
    search: Vec3,
    /// The wire length reserved at the point.
    extra: f64,
}

impl EndPoint {
    /// This point tried upwards and downwards when nothing fixes its direction (RTE-027).
    fn alternatives(&self, frame: &Rigid) -> Vec<EndPoint> {
        if self.routing.is_some() {
            return vec![self.clone()];
        }
        [1.0, -1.0]
            .map(|up| EndPoint {
                search: frame.apply_direction(v3(0.0, up, 0.0)),
                ..self.clone()
            })
            .into()
    }
}

/// Whether connection point `designation` lies at the top of its device: by its last digit,
/// odd ones do, even ones lie at the bottom (RTE-025's automatic rule).
fn at_top(designation: &str) -> bool {
    designation
        .chars()
        .rev()
        .find_map(|ch| ch.to_digit(10))
        .is_none_or(|d| d % 2 == 1)
}

/// The unit direction point `p` of a placement in `frame` looks for the network in
/// (RTE-025): its routing direction, seen from the device's front; an automatic one is the
/// direction the wire leaves in, or up or down by its designation when that is out of the
/// front.
fn search_direction(frame: &Rigid, p: &r3::Point) -> Vec3 {
    let up = frame.apply_direction(v3(0.0, 1.0, 0.0));
    let right = frame.apply_direction(v3(1.0, 0.0, 0.0));
    match p.routing {
        RoutingDirection::Up => up,
        RoutingDirection::Down => up * -1.0,
        RoutingDirection::Left => right * -1.0,
        RoutingDirection::Right => right,
        RoutingDirection::Automatic => {
            let front = up.cross(right).dot(p.direction).abs();
            if front < std::f64::consts::FRAC_1_SQRT_2 {
                p.direction
            } else if at_top(&p.designation) {
                up
            } else {
                up * -1.0
            }
        }
    }
}

/// Where a connection leaves placement `item` at point `designation` (P3D-035, RTE-027):
/// the pattern's point, else its default one.
pub(crate) fn end_point(
    doc: &Document,
    item: &Object,
    designation: &str,
    c: &Completion,
) -> EndPoint {
    let w = p3::world(doc, item);
    if let Some(p) = r3::points(doc, item, c)
        .into_iter()
        .find(|p| p.designation == designation)
    {
        return EndPoint {
            position: p.position,
            direction: p.direction,
            routing: Some(p.routing),
            search: search_direction(&w, &p),
            extra: p.extra,
        };
    }
    let (at, up) = default_point(doc, item, designation);
    let direction = w.apply_direction(up);
    EndPoint {
        position: w.apply(at),
        direction,
        routing: None,
        search: direction,
        extra: 0.0,
    }
}

/// Where connection point `designation` of placement `item` lies while nothing places it, and
/// the direction it points in, in the item's coordinates (P3D-035): at the top centre for an
/// odd one, at the bottom centre for an even one, a safety amount outside.
pub(crate) fn default_point(doc: &Document, item: &Object, designation: &str) -> (Vec3, Vec3) {
    let size = item_size(doc, item).unwrap_or((40.0, 80.0, 60.0));
    let (y, up) = if at_top(designation) {
        (size.1 + SAFETY_AMOUNT, 1.0)
    } else {
        (-SAFETY_AMOUNT, -1.0)
    };
    (v3(size.0 / 2.0, y, size.2 / 2.0), v3(0.0, up, 0.0))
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
                out.edges.push(Edge {
                    a,
                    b,
                    length: c.distance(out.nodes[a], out.nodes[b], o.orthogonal_ranges),
                    source: *id,
                    entry: Entry::Ends,
                });
            }
        }
    }
    out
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
        for e in &net.edges {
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

/// The end nodes of path `source`: of a duct's centre line, not its transverse end paths; of
/// a manual path or a curve. None for an aid without a path, a routing range.
fn path_ends(net: &Network, lines: &[r3::Path], source: ObjectId) -> Option<(usize, usize)> {
    let mut of = lines.iter().filter(|p| p.source == source);
    let first = of.next()?;
    let last = if first.automatic {
        first
    } else {
        of.next_back().unwrap_or(first)
    };
    Some((net.nearest(first.a)?, net.nearest(last.b)?))
}

/// The track from `from` to `to` through paths `via` in order (RTE-024: a routing track
/// specification). A path is passed from end to end, except that the connection joins it
/// where it already is on it, and leaves it where the next one or `to` lies on it.
fn through(
    net: &Network,
    lines: &[r3::Path],
    from: usize,
    to: usize,
    via: &[ObjectId],
) -> Option<(Vec<usize>, f64)> {
    let on = |p: ObjectId| -> BTreeSet<usize> {
        net.edges
            .iter()
            .filter(|e| e.source == p)
            .flat_map(|e| [e.a, e.b])
            .collect()
    };
    // The best way to each node the paths so far can be left at.
    let mut ways: BTreeMap<usize, (Vec<usize>, f64)> = BTreeMap::from([(from, (vec![from], 0.0))]);
    for (k, p) in via.iter().enumerate() {
        let nodes = on(*p);
        let ends = match path_ends(net, lines, *p) {
            Some((a, b)) => BTreeSet::from([a, b]),
            None => nodes.clone(),
        };
        let mut leaves = ends.clone();
        match via.get(k + 1) {
            Some(next) => leaves.extend(nodes.intersection(&on(*next))),
            None => leaves.extend(nodes.get(&to)),
        }
        let along = Network {
            nodes: net.nodes.clone(),
            edges: net
                .edges
                .iter()
                .filter(|e| e.source == *p)
                .copied()
                .collect(),
        };
        let mut next: BTreeMap<usize, (Vec<usize>, f64)> = BTreeMap::new();
        for (at, (way, length)) in &ways {
            for enter in ends
                .iter()
                .chain(nodes.get(at).filter(|n| !ends.contains(n)))
            {
                let Some((n1, l1)) = shortest(net, *at, *enter) else {
                    continue;
                };
                for leave in &leaves {
                    // Both ends opposite the same place of the only path.
                    let across = via.len() == 1 && *leave == to && *at == from;
                    if leave == enter && !across {
                        continue;
                    }
                    let Some((n2, l2)) = shortest(&along, *enter, *leave) else {
                        continue;
                    };
                    let total = length + l1 + l2;
                    if next.get(leave).is_none_or(|(_, old)| total < *old) {
                        next.insert(*leave, ([&way[..], &n1[1..], &n2[1..]].concat(), total));
                    }
                }
            }
        }
        ways = next;
    }
    ways.into_iter()
        .filter_map(|(at, (way, length))| {
            let (rest, l) = shortest(net, at, to)?;
            Some(([&way[..], &rest[1..]].concat(), length + l))
        })
        .min_by(|x, y| x.1.total_cmp(&y.1))
}

/// The paths a node sequence runs along, consecutive repeats once.
fn track_of(net: &Network, nodes: &[usize]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for w in nodes.windows(2) {
        if let Some(e) = net
            .edges
            .iter()
            .find(|e| (e.a == w[0] && e.b == w[1]) || (e.a == w[1] && e.b == w[0]))
            && out.last() != Some(&e.source)
        {
            out.push(e.source);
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
    /// The routing directions of the source and target points (RTE-025); none without a
    /// point.
    pub directions: [Option<RoutingDirection>; 2],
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
    let from = end_point(
        doc,
        si,
        &routing::designation(doc.get(s.function)?, s.point),
        c,
    );
    let to = end_point(
        doc,
        ti,
        &routing::designation(doc.get(t.function)?, t.point),
        c,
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
        .then(|| filtered(doc, net, &filter_value(doc, k.0, &o.filter_property)))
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
        directions: [from.routing, to.routing],
    };
    // CON-014: the mechanical feedthroughs it is led through on its way.
    let passages = crate::route_control3d::passages(doc, k.0, space, c);
    // RTE-016: ends lying in a routing range join the network through it.
    let ranges = crate::routing_aids3d::ranges(doc, space);
    let in_range = |p: Vec3| ranges.iter().any(|(_, c)| c.contains(p, o.tolerance));
    let ranged;
    let net: &Network = if ranges.is_empty() {
        net
    } else {
        let ends: Vec<Vec3> = [from.position, to.position]
            .into_iter()
            .chain(
                passages
                    .iter()
                    .flat_map(|p| p.points.each_ref().map(|e| e.position)),
            )
            .collect();
        ranged = with_ranges(net, &ranges, &ends, o);
        &ranged
    };
    // RTE-023: a forced entry point is entered whatever the direction.
    let forced = [ENTRY_KEY, ENTRY_TARGET_KEY].map(|key| {
        ObjectId::parse(k.0.text(key)).filter(|e| {
            net.edges
                .iter()
                .any(|x| x.source == *e && x.entry != Entry::Closed)
        })
    });
    let lines = if spec.is_empty() {
        Vec::new()
    } else {
        r3::all_paths(doc, space, o.tolerance)
    };
    let ways = Ways {
        doc,
        k,
        net,
        lines: &lines,
        in_range: &in_range,
        o,
    };
    let found = if o.maximum_track {
        // RTE-027: both directions tried where no pattern gives one, the longest counts.
        let (wf, wt) = (p3::world(doc, si), p3::world(doc, ti));
        from.alternatives(&wf)
            .iter()
            .flat_map(|f| to.alternatives(&wt).into_iter().map(|t| (f.clone(), t)))
            .filter_map(|(f, t)| ways.through(&f, &passages, &t, &spec, forced))
            .reduce(|a, b| if b.length > a.length { b } else { a })
    } else {
        ways.through(&from, &passages, &to, &spec, forced)
    };
    let Some(way) = found else {
        return Some(empty);
    };
    Some(Route {
        track: way.track,
        points: way.points,
        length: o
            .with_extra(way.length, crate::fluid_line::trade_of(k.0))
            .round(),
        ..empty
    })
}

/// The length a connection with the data of `like` would have between `a` and `b` (RTE-029),
/// through the `networks` found so far; none when no track joins them.
pub(crate) fn length_between(
    doc: &Document,
    like: &Object,
    [a, b]: [connection::End; 2],
    networks: &mut BTreeMap<ObjectId, Network>,
    o: &Options,
    c: &Completion,
) -> Option<f64> {
    // One of its own, so the track specification and entry points of `like` stay behind.
    let mut k = Object::new(connection::CLASS);
    k.parent = like.parent;
    for key in cd::INHERITED
        .into_iter()
        .chain([connection::DEFINITION_KEY])
    {
        if let Some(v) = like.get(key) {
            k.props.insert_raw(key, 0, v.clone());
        }
    }
    for (e, function, point) in [
        (
            a,
            connection::SOURCE_FUNCTION_KEY,
            connection::SOURCE_POINT_KEY,
        ),
        (
            b,
            connection::TARGET_FUNCTION_KEY,
            connection::TARGET_POINT_KEY,
        ),
    ] {
        let id = Value::Text(e.function.to_string());
        k.props.insert_raw(function, 0, id);
        k.props.insert_raw(point, 0, Value::Int(e.point as i64));
    }
    let r = route_one(doc, &connection::ConnectionRef(&k), networks, o, c)?;
    (!r.points.is_empty()).then_some(r.length)
}

/// What finding a connection's way through a network needs.
struct Ways<'a> {
    doc: &'a Document,
    k: &'a connection::ConnectionRef<'a>,
    net: &'a Network,
    lines: &'a [r3::Path],
    /// Whether a point lies in a routing range.
    in_range: &'a dyn Fn(Vec3) -> bool,
    o: &'a Options,
}

/// A way found: the paths it runs along, its course and its length.
#[derive(Clone)]
struct Way {
    track: Vec<ObjectId>,
    points: Vec<Vec3>,
    length: f64,
}

impl Way {
    /// This way, then through passage `p` from its point `enter` to the other one, then
    /// `next`.
    fn then(mut self, p: &Passage, enter: usize, next: Way) -> Way {
        self.track.push(p.item);
        let [a, b] = p.points.each_ref().map(|e| e.position);
        self.points.push(if enter == 0 { b } else { a });
        self.length += (b - a).length();
        self.track.extend(next.track);
        self.points.extend(next.points);
        self.points.dedup_by(|a, b| (*a - *b).length() < 1e-9);
        self.length += next.length;
        self
    }
}

impl Ways<'_> {
    /// The shortest way from `from` through every one of `passages` in order to `to`, each
    /// passed in either direction (CON-014). The routing track specification `spec` is
    /// divided where it names a passage; one that names none counts up to the first.
    fn through(
        &self,
        from: &EndPoint,
        passages: &[Passage],
        to: &EndPoint,
        spec: &[ObjectId],
        forced: [Option<ObjectId>; 2],
    ) -> Option<Way> {
        let Some((first, more)) = passages.split_first() else {
            return self.between(from, to, spec, forced);
        };
        let cut = |spec: &[ObjectId], p: &Passage| match spec.iter().position(|s| *s == p.item) {
            Some(i) => (spec[..i].to_vec(), spec[i + 1..].to_vec()),
            None => (spec.to_vec(), Vec::new()),
        };
        // The best way up to each point of the passage the way is at.
        let (own, mut rest) = cut(spec, first);
        let mut at = first;
        let mut best = first
            .points
            .each_ref()
            .map(|p| self.between(from, p, &own, [forced[0], None]));
        for next in more {
            let (own, after) = cut(&rest, next);
            rest = after;
            best = next
                .points
                .each_ref()
                .map(|p| self.leave(&best, at, p, &own, None));
            at = next;
        }
        self.leave(&best, at, to, &rest, forced[1])
    }

    /// The shortest continuation of `best`, the ways to each point of passage `p`, through
    /// it to `to`.
    fn leave(
        &self,
        best: &[Option<Way>; 2],
        p: &Passage,
        to: &EndPoint,
        spec: &[ObjectId],
        forced: Option<ObjectId>,
    ) -> Option<Way> {
        [0, 1]
            .into_iter()
            .filter_map(|enter| {
                let next = self.between(&p.points[1 - enter], to, spec, [None, forced])?;
                Some(best[enter].clone()?.then(p, enter, next))
            })
            .min_by(|a, b| a.length.total_cmp(&b.length))
    }

    /// The way from `from` to `to`; none when nothing joins them.
    fn between(
        &self,
        from: &EndPoint,
        to: &EndPoint,
        spec: &[ObjectId],
        forced: [Option<ObjectId>; 2],
    ) -> Option<Way> {
        let Ways {
            doc,
            k,
            net,
            lines,
            in_range,
            o,
        } = *self;
        // What lies ahead of a point is preferred; what does not lead to the other end gives way
        // to the nearest path (RTE-003: no connection stays unrouted for it).
        // A specified path that no other one joins is entered itself.
        let specified = [
            forced[0].or(spec.first().copied()),
            forced[1].or(spec.last().copied()),
        ];
        let found = [
            (true, true, forced),
            (true, false, forced),
            (false, true, forced),
            (false, false, forced),
        ]
        .into_iter()
        .chain((!spec.is_empty()).then_some((false, false, specified)))
        .find_map(|(ahead_s, ahead_t, only)| {
            let mut net = net.clone();
            let mut enter = |p: &EndPoint, ahead: bool, only: Option<ObjectId>| {
                if only.is_none() && in_range(p.position) {
                    let own = net
                        .nodes
                        .iter()
                        .position(|n| (*n - p.position).length() < 1e-9)?;
                    return Some((own, None));
                }
                let ahead = (ahead && only.is_none()).then_some(p.search);
                let place = entry3d::nearest(&net, p.position, ahead, only)?;
                Some((entry3d::enter(&mut net, &place), Some(place)))
            };
            let (ns, ps) = enter(from, ahead_s, only[0])?;
            let (nt, pt) = enter(to, ahead_t, only[1])?;
            let (nodes, inside) = if spec.is_empty() {
                shortest(&net, ns, nt)?
            } else {
                through(&net, lines, ns, nt, spec)?
            };
            Some((net, [ps, pt], nodes, inside))
        });
        let (net, places, nodes, inside) = found?;
        let min_radius = crate::free_route3d::min_radius(doc, k.0);
        let diagonal = o.diagonal_from > 0.0
            && !crate::free_route3d::is_pipe(k.0)
            && crate::wiring3d::cross_section(k.0).is_some_and(|cs| cs >= o.diagonal_from);
        let diameter = wire_diameter(doc, k.0).unwrap_or(0.0);
        // The way from a connection point to its place on the network, both included.
        let way = |p: &EndPoint, place: Option<entry3d::Place>| -> Vec<Vec3> {
            let Some(place) = place else {
                return vec![p.position];
            };
            let mut way = vec![p.position];
            if !diagonal {
                let clearance = r3::clearance(doc, place.source, p.position)
                    .unwrap_or_else(|| (place.at - p.position).length());
                let distance = entry3d::entry_distance(clearance, diameter, min_radius);
                way.extend(entry3d::corners(
                    p.position,
                    p.direction,
                    place.at,
                    distance,
                ));
            }
            way.push(place.at);
            way
        };
        let mut points = way(from, places[0]);
        let mut exit = way(to, places[1]);
        let outside = entry3d::length(&points) + entry3d::length(&exit);
        points.extend(nodes.iter().map(|n| net.nodes[*n]));
        exit.reverse();
        points.extend(exit);
        points.dedup_by(|a, b| (*a - *b).length() < 1e-9);
        let mut track = track_of(&net, &nodes);
        // A connection crossing a duct uses it, though it runs along none of it.
        if track.is_empty() {
            track.extend(places.iter().flatten().map(|p| p.source));
            track.dedup();
        }
        if let Some(entry) = forced[0]
            && track.first() != Some(&entry)
        {
            track.insert(0, entry);
        }
        if let Some(entry) = forced[1]
            && track.last() != Some(&entry)
        {
            track.push(entry);
        }
        // RTE-017: each wiring cut-out passed adds its extra length once.
        let cutouts: f64 = track
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|a| a.class == crate::routing_aids3d::CUTOUT_CLASS)
            .map(|a| crate::routing_aids3d::extra_length(a, o.cutout_extra))
            .sum();
        // RTE-027: only a part with a minimum bending radius is shortened.
        let bends = min_radius
            .filter(|_| o.bending_radius)
            .map_or(0.0, |r| entry3d::bend_reduction(&points, r));
        let length = outside + inside + cutouts + from.extra + to.extra - bends;
        Some(Way {
            track,
            points,
            length,
        })
    }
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

/// Where the connections of function `f`'s device end on the devices placed in layout space
/// `space`: what the preview of connections points at while the device is placed (P3D-006).
pub fn connected_ends(doc: &Document, f: ObjectId, space: ObjectId, c: &Completion) -> Vec<Vec3> {
    let key_of = |id: ObjectId| doc.get(id).map(|o| Function(o).device_key(c));
    let Some(key) = key_of(f).filter(|k| !k.is_empty()) else {
        return Vec::new();
    };
    connection::connections(doc)
        .filter(routable)
        .filter_map(|k| {
            let (s, t) = (k.source()?, k.target()?);
            let own = |e: connection::End| key_of(e.function).as_ref() == Some(&key);
            let other = match (own(s), own(t)) {
                (true, false) => t,
                (false, true) => s,
                _ => return None,
            };
            let (item, _) = placement_of(doc, other.function, c).filter(|(_, at)| *at == space)?;
            let point = routing::designation(doc.get(other.function)?, other.point);
            Some(end_point(doc, item, &point, c).position)
        })
        .collect()
}

/// Whether routing connection `r` has a 3D route: it was routed in a layout space and found
/// its way.
pub fn is_routed(r: &Object) -> bool {
    !r.text(SPACE_KEY).is_empty() && !r.text(POINTS_KEY).is_empty()
}

/// The changes writing route `r` into the routing connection of its connection, with the
/// first message routing raised for it (RTE-006).
pub(crate) fn write(
    doc: &Document,
    root: ObjectId,
    r: &Route,
    message: Option<&crate::termination3d::Fault>,
) -> Vec<Change> {
    let ids = r
        .track
        .iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    let direction = |end: usize| {
        let label = r.directions[end].map_or("", RoutingDirection::label);
        Value::Text(label.into())
    };
    let values: Vec<(&str, Value)> = vec![
        (routing::ROUTED_KEY, Value::Text(r.connection.to_string())),
        (routing::SOURCE_KEY, Value::Text(r.source.to_string())),
        (routing::TARGET_KEY, Value::Text(r.target.to_string())),
        (routing::LENGTH_KEY, Value::Dec(r.length)),
        (tp::TRACK_IDS_KEY, Value::Text(ids)),
        (SPACE_KEY, Value::Text(r.space.to_string())),
        (POINTS_KEY, Value::Text(points_text(&r.points))),
        (DIRECTION_KEY, direction(0)),
        (DIRECTION_TARGET_KEY, direction(1)),
        (
            crate::wiring3d::MESSAGE_KEY,
            Value::Text(message.map(|m| m.text()).unwrap_or_default()),
        ),
        (
            crate::wiring3d::MESSAGE_NUMBER_KEY,
            Value::Int(message.map_or(0, |m| i64::from(m.number))),
        ),
        (
            crate::wiring3d::MESSAGE_ARGS_KEY,
            Value::Text(message.map(|m| m.args.join("\t")).unwrap_or_default()),
        ),
    ];
    // RTE-025: the connection carries its points' directions too (PRPB-009).
    let mut out: Vec<Change> = ROUTED_PAIRS[..1]
        .iter()
        .flat_map(|(source, target)| [*source, *target])
        .zip(r.directions)
        .filter_map(|(key, d)| {
            let value = d.map(|d| Value::Int(d.code()));
            let now = doc.get(r.connection)?.get(key);
            (now != value.as_ref()).then(|| Change::SetProp {
                id: r.connection,
                key: key.into(),
                slot: 0,
                value,
            })
        })
        .collect();
    match routing::routing_connection_of(doc, r.connection) {
        Some(existing) => out.extend(
            values
                .into_iter()
                .filter(|(k, v)| existing.get(k) != Some(v))
                .map(|(k, v)| Change::set(existing.id, k, v)),
        ),
        None => {
            let mut o = Object::new(routing::CLASS);
            o.parent = Some(root);
            for (k, v) in values {
                o.props.insert_raw(k, 0, v);
            }
            out.push(Change::Insert(o));
        }
    }
    out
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
    let wires = crate::termination3d::WiresAtPoints::of(doc);
    let terminations = crate::wiring3d::Terminations {
        legacy: &o.legacy,
        parts: &o.termination_parts,
        wires: &wires,
    };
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
        let message = if r.points.is_empty() {
            summary.unrouted += 1;
            Some(crate::termination3d::Fault::no_track(doc, k.0, c))
        } else {
            summary.routed += 1;
            // RTE-004: the ends' terminations from their connection point patterns.
            let (ch, faults) = crate::wiring3d::terminate_routed(doc, k.0, &terminations, c);
            out.extend(ch);
            // CON-026: the 2D connection takes the length.
            for (key, v) in [
                (cd::LENGTH_KEY, Value::Dec(r.length)),
                (cd::LENGTH_UNIT_KEY, Value::Int(cd::LengthUnit::Mm.code())),
            ] {
                if k.0.get(key) != Some(&v) {
                    out.push(Change::set(k.0.id, key, v));
                }
            }
            summary.messages += faults.len();
            faults.into_iter().next()
        };
        out.extend(write(doc, root, &r, message.as_ref()));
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

/// `changes`, what routing writes, with a placed connection's data on its definition point,
/// which it gets when it has none (CON-026): the connection keeps them when it is updated
/// from its page. A point that takes only the designation leaves them on the connection.
pub fn on_definition_points(
    doc: &Document,
    changes: Vec<Change>,
    options: &connection::Options,
) -> Vec<Change> {
    let handed_on: BTreeSet<&str> = cd::definition_point_keys().collect();
    let mut data: BTreeMap<ObjectId, Vec<(String, Option<Value>)>> = BTreeMap::new();
    let mut out = Vec::new();
    for change in changes {
        match change {
            Change::SetProp {
                id,
                key,
                slot: 0,
                value,
            } if handed_on.contains(key.as_str())
                && doc.get(id).is_some_and(|o| o.class == connection::CLASS) =>
            {
                data.entry(id).or_default().push((key, value));
            }
            c => out.push(c),
        }
    }
    if data.is_empty() {
        return out;
    }
    // Each point placed is there for the next connection on the same line.
    let mut scratch = doc.clone();
    for (id, values) in data {
        let values: Vec<(&str, Option<Value>)> = values
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        let on_point =
            crate::unplaced::set_data(&scratch, id, &values, options).unwrap_or_default();
        // The connection shows them before its page is next updated.
        let own = values
            .into_iter()
            .filter(|(k, v)| scratch.get(id).is_some_and(|o| o.get(k) != v.as_ref()))
            .map(|(k, value)| Change::SetProp {
                id,
                key: k.into(),
                slot: 0,
                value,
            });
        let own: Vec<Change> = own.filter(|c| !on_point.contains(c)).collect();
        crate::compress::apply_all(&mut scratch, &on_point);
        out.extend(on_point);
        out.extend(own);
    }
    out
}

/// Change route (RTE-024): connections `ids` given the routing track specification
/// `paths`; Route then takes them through those paths, whatever else. One not routed yet
/// gets its routing connection for it, under `root`.
pub fn change_route(
    doc: &Document,
    root: ObjectId,
    ids: &[ObjectId],
    paths: &[ObjectId],
) -> Vec<Change> {
    ids.iter()
        .filter_map(|id| specify(doc, root, *id, paths))
        .collect()
}

/// Moves connections `ids` from paths `from` to paths `to` (RTE-024): of the specification
/// each has, or for a connection without one of what it runs through now, `to` takes the
/// place of `from`; what led to `from` only is left to routing.
pub fn move_route(
    doc: &Document,
    root: ObjectId,
    ids: &[ObjectId],
    from: &[ObjectId],
    to: &[ObjectId],
) -> Vec<Change> {
    ids.iter()
        .filter_map(|id| {
            let now: Vec<ObjectId> = routing::routing_connection_of(doc, *id)
                .map(|r| tp::ids(r.text(routing::SPECIFICATION_KEY)))
                .unwrap_or_default();
            let mut spec = Vec::new();
            let mut placed = false;
            for p in now {
                if from.contains(&p) {
                    if !placed {
                        spec.extend(to);
                        placed = true;
                    }
                } else if !to.contains(&p) {
                    spec.push(p);
                }
            }
            if !placed {
                spec.extend(to);
            }
            specify(doc, root, *id, &spec)
        })
        .collect()
}

fn specify(doc: &Document, root: ObjectId, id: ObjectId, paths: &[ObjectId]) -> Option<Change> {
    let spec = paths
        .iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(r) = routing::routing_connection_of(doc, id) {
        return Some(Change::set(
            r.id,
            routing::SPECIFICATION_KEY,
            Value::Text(spec),
        ));
    }
    doc.get(id)?;
    let mut r = Object::new(routing::CLASS);
    r.parent = Some(root);
    for (k, v) in [
        (routing::ROUTED_KEY, id.to_string()),
        (routing::SPECIFICATION_KEY, spec),
    ] {
        r.props.insert_raw(k, 0, Value::Text(v));
    }
    Some(Change::Insert(r))
}

/// What exchanging source and target of connections `ids` does to what routing left
/// (CON-025): their entry points, routing directions and routing connections turned round,
/// the order of the passed paths reversed.
pub fn exchange(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    let mut out = Vec::new();
    let mut set = |o: &Object, key: &str, value: Option<Value>| {
        if o.get(key) != value.as_ref() {
            out.push(Change::SetProp {
                id: o.id,
                key: key.into(),
                slot: 0,
                value,
            });
        }
    };
    let mut swap = |o: &Object, a: &str, b: &str| {
        set(o, a, o.get(b).cloned());
        set(o, b, o.get(a).cloned());
    };
    for k in ids.iter().filter_map(|id| doc.get(*id)) {
        for (s, t) in ROUTED_PAIRS {
            swap(k, s, t);
        }
        if let Some(r) = routing::routing_connection_of(doc, k.id) {
            swap(r, routing::SOURCE_KEY, routing::TARGET_KEY);
            swap(r, DIRECTION_KEY, DIRECTION_TARGET_KEY);
        }
    }
    for r in ids
        .iter()
        .filter_map(|id| routing::routing_connection_of(doc, *id))
    {
        for (key, separator) in [
            (tp::TRACK_IDS_KEY, ' '),
            (routing::SPECIFICATION_KEY, ' '),
            (POINTS_KEY, ';'),
        ] {
            let text = r.text(key);
            let turned: Vec<&str> = text.split(separator).rev().collect();
            let turned = turned.join(&separator.to_string());
            if turned != text {
                out.push(Change::set(r.id, key, Value::Text(turned)));
            }
        }
    }
    out
}

/// Routing path network tracking (RTE-020): every duct and path a connection can get to from
/// `from`. Connection filters count: what no connection allowed on `from` may use ends it.
pub fn tracked(
    doc: &Document,
    space: ObjectId,
    from: ObjectId,
    tolerance: f64,
) -> BTreeSet<ObjectId> {
    let net = r3::network(doc, space, tolerance);
    let allowed = |id: ObjectId| {
        doc.get(id)
            .map(|o| crate::topology_network::filter_values(o, FILTER_KEY, FILTER_OFF_KEY))
            .unwrap_or_default()
    };
    let mut values = allowed(from);
    if values.is_empty() {
        // Any connection may start there: one of each value a filter names, and one of none.
        let sources: BTreeSet<ObjectId> = net.edges.iter().map(|e| e.source).collect();
        values.extend(sources.into_iter().flat_map(allowed));
        values.push(String::new());
        values.sort_unstable();
        values.dedup();
    }
    let mut out = BTreeSet::new();
    for value in values {
        let open = filtered(doc, &net, &value);
        let net = open.as_ref().unwrap_or(&net);
        let comp = net.components();
        let of_start = net.edges.iter().filter(|e| e.source == from);
        let groups: BTreeSet<usize> = of_start.map(|e| comp[e.a]).collect();
        let reached = net.edges.iter().filter(|e| groups.contains(&comp[e.a]));
        out.extend(reached.map(|e| e.source));
    }
    out
}

/// The connections routed through one of `paths` (RTE-024).
pub fn connections_through(doc: &Document, paths: &[ObjectId]) -> Vec<ObjectId> {
    doc.of_class(routing::CLASS)
        .filter(|r| is_routed(r))
        .filter(|r| tp::track(r).iter().any(|p| paths.contains(p)))
        .filter_map(routing::routed_connection)
        .collect()
}

/// The colour a routed connection is drawn in (RTE-001): from its wire part, else its
/// connection colour, as `table` displays it (CON-030). A colour the table does not list is
/// known by its IEC 60757 code or English name; none means the default.
pub fn wire_color(
    doc: &Document,
    connection: &Object,
    table: &[cd::ColorEntry],
) -> Option<[f32; 4]> {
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
    match table.iter().find(|e| e.code == text) {
        Some(e) => {
            let [r, g, b] = crate::color::rgb(e.display, crate::color::Background::White);
            Some([r, g, b, u8::MAX].map(|c| f32::from(c) / 255.0))
        }
        None => cd::rgba(&text),
    }
}

/// The diameter a routed connection is drawn at (RTE-001): its wire part's outside
/// diameter; none without a part, drawn as a line.
pub fn wire_diameter(doc: &Document, connection: &Object) -> Option<f64> {
    wire_measure(doc, connection, "part.outside_diameter")
}

/// The length property `key` of the part of `connection`, mm; none without a positive one.
pub fn wire_measure(doc: &Document, connection: &Object, key: &str) -> Option<f64> {
    let p = crate::wiring3d::wire_part(doc, connection)?;
    match p.get(key)? {
        Value::Dec(x) | Value::Coord(x) => Some(*x),
        // The catalog has it as a length (millimetres in its base unit).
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
    use seized_geom::model3d::Model;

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
                    unit: fid.into(),
                    size: (40.0, 80.0, 60.0),
                    body: None,
                    pattern: None,
                }],
                (0.0, DistanceReference::Edges),
                &mut st,
            )
            .unwrap();
            self.s.commit("place", c).unwrap();
            fid
        }

        /// Gives function `f` the part RELAY, whose pattern `New(1)` has the point A1 at
        /// (5, 80, 30), directed up. Returns the pattern and the point.
        pub(crate) fn with_pattern(&mut self, f: ObjectId) -> (ObjectId, ObjectId) {
            let mut store = Object::new(crate::parts::DATABASE_CLASS);
            store.parent = Some(self.root);
            let sid = store.id;
            self.s
                .commit_system("store", vec![Change::Insert(store)])
                .unwrap();
            let (part, c) = crate::parts::new_part(&self.s.doc, sid, "RELAY", "").unwrap();
            self.s.commit_system("part", vec![c]).unwrap();
            let (pattern, c) = crate::part_data::new_pattern(&self.s.doc, sid);
            self.s.commit_system("pattern", vec![c]).unwrap();
            let (point, c) = crate::part_data::add_point(&self.s.doc, pattern, "A1");
            self.s.commit_system("point", vec![c]).unwrap();
            let mut ch = vec![Change::set(
                part,
                crate::part_data::PATTERN_KEY,
                Value::Text("New(1)".into()),
            )];
            for (k, v) in r3::POSITION_KEYS.iter().zip([5.0, 80.0, 30.0]) {
                ch.push(Change::set(point, k, Value::Coord(v)));
            }
            ch.push(Change::set(point, r3::VECTOR_KEYS[1], Value::Coord(1.0)));
            self.s.commit_system("data", ch).unwrap();
            let row = crate::part_reference::Row::new("RELAY", "");
            let refs = crate::part_reference::new_references(f, &[row]).unwrap();
            self.s.commit_system("ref", refs).unwrap();
            (pattern, point)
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
    fn tracking_ends_where_a_filter_keeps_every_connection_out() {
        // RTE-020: from a red duct past a blue one there is no way; from an open one both.
        let mut p = P::new();
        let red = p.duct((0.0, 500.0), (300.0, 500.0));
        let open = p.duct((303.0, 500.0), (600.0, 500.0));
        let blue = p.duct((603.0, 500.0), (900.0, 500.0));
        let changes = [(red, "Red"), (blue, "Blue")]
            .map(|(id, v)| Change::set(id, FILTER_KEY, Value::Text(v.into())));
        p.s.commit("filter", changes.to_vec()).unwrap();
        let from = |id| tracked(&p.s.doc, p.space, id, r3::DEFAULT_TOLERANCE);
        assert_eq!(from(red), BTreeSet::from([red, open]));
        assert_eq!(from(open), BTreeSet::from([red, open, blue]));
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
            wire_color(&p.s.doc, p.s.doc.get(k).unwrap(), &[]),
            Some([0.05, 0.05, 0.05, 1.0])
        );
        // CON-030: the display colour the project's table gives the code, found by its case.
        let shown = |table: &str| {
            let table = cd::parse_color_table(table);
            wire_color(&p.s.doc, p.s.doc.get(k).unwrap(), &table)
        };
        assert_eq!(shown("BK\ten=Black\t247"), Some([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(shown("bk\ten=Black\t247"), shown(""));
        assert_eq!(shown(cd::DEFAULT_COLOR_TABLE), Some([0.0, 0.0, 0.0, 1.0]));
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
        // P3D-006: the one wire that can be routed, seen from either device.
        let ends = |f| connected_ends(&p.s.doc, f, p.space, &Completion::default());
        let (from_a, from_b) = (ends(a), ends(b));
        assert!(
            from_a.iter().all(|e| (600.0..=640.0).contains(&e.x)),
            "{from_a:?}"
        );
        assert!(
            from_b.iter().all(|e| (100.0..=140.0).contains(&e.x)),
            "{from_b:?}"
        );
        assert_eq!((from_a.len(), from_b.len()), (2, 2));
        assert!(connected_ends(&p.s.doc, a, a, &Completion::default()).is_empty());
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
    fn a_wire_between_neighbours_counts_as_routed_everywhere() {
        // RTE-006: in the wiring manager and for wire fabrication.
        let mut p = P::new();
        let duct = p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (340.0, 600.0));
        let b = p.device("-K2", (420.0, 600.0));
        let k = p.wire(a, b, "BK");
        assert_eq!(p.route(None, &Options::default()).routed, 1);
        assert_eq!(tp::track(p.routed(k)), [duct]);
        assert!(p.length(k) > 0.0);
        let c = Completion::default();
        let rows = crate::wiring3d::rows(&p.s.doc, None, &Default::default(), &c);
        assert_eq!(rows[0].status, crate::wiring3d::Status::Routed);
        let wires = crate::wirefab::wires(&p.s.doc, None, Default::default(), &c);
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
        let ch = change_route(&p.s.doc, p.root, &ks[1..2], &[lower]);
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
    /// Point A1 of `f`'s placement asks for a crimp, with a sleeve for 2.5 mm²; the point.
    pub(crate) fn crimp_point(p: &mut P, f: ObjectId) -> ObjectId {
        let item = placement_of(&p.s.doc, f, &Completion::default())
            .unwrap()
            .0
            .id;
        let c = crate::point_pattern3d::define_point(
            &p.s.doc,
            p.s.doc.get(item).unwrap(),
            "A1",
            v3(20.0, 0.0, 60.0),
            v3(0.0, 0.0, 1.0),
            &Completion::default(),
        );
        p.s.commit("point", c).unwrap();
        let point =
            r3::point_objects(&p.s.doc, p.s.doc.get(item).unwrap(), &Completion::default())[0].id;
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
        point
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
        let here = w3::of_selection(&p.s.doc, &[p.space], &c);
        let list = |p: &P| w3::rows(&p.s.doc, here.as_ref(), &Default::default(), &c);
        let rows = list(&p);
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
        let rows = list(&p);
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
        assert!(
            wires[0]
                .columns(&wf::Scheme::shipped(wf::Machine::Generic))
                .iter()
                .filter(|c| !c.is_empty())
                .count()
                >= 8
        );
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
            let rules = wf::Rules {
                dual: policy,
                ..wf::Rules::default()
            };
            wf::wires(&p.s.doc, None, rules, &c)
                .iter()
                .map(|w| w.dual_sleeve_source)
                .collect::<Vec<_>>()
        };
        assert_eq!(dual(&p, DualSleeves::WhenPrescribed), [false, false]);
        assert_eq!(dual(&p, DualSleeves::Always), [true, true]);
        let item = placement_of(&p.s.doc, a, &c).unwrap().0;
        let point = r3::point_objects(&p.s.doc, item, &c)[0].id;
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
        let wires = wf::wires(&p.s.doc, None, wf::Rules::default(), &c);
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
        let ch = crate::point_pattern3d::define_point(
            &p.s.doc,
            p.s.doc.get(item).unwrap(),
            "A1",
            v3(20.0, 0.0, 60.0),
            v3(0.0, 0.0, 1.0),
            &Completion::default(),
        );
        p.s.commit("point", ch).unwrap();
        let point =
            r3::point_objects(&p.s.doc, p.s.doc.get(item).unwrap(), &Completion::default())[0].id;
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
            extra: vec![(Trade::ElectricalEngineering, 100.0, 0.0)],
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
        let mut s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        s.set_override(EXTRA_PERCENT_SETTING, Value::Dec(10.0))
            .unwrap();
        s.set_override(EXTRA_LENGTHS[1].1, Value::Dec(20.0))
            .unwrap();
        s.set_override(EXTRA_LENGTHS[1].2, Value::Dec(-10.0))
            .unwrap();
        let o = Options::from_settings(&s);
        assert!((o.with_extra(500.0, Trade::ElectricalEngineering) - 550.0).abs() < 1e-9);
        // Hydraulics has its own; a negative percentage counts for electrical ones only.
        assert!((o.with_extra(500.0, Trade::Hydraulics) - 520.0).abs() < 1e-9);
        assert!((o.with_extra(500.0, Trade::FluidPower) - 520.0).abs() < 1e-9);
        assert!((o.with_extra(500.0, Trade::Pneumatics) - 500.0).abs() < 1e-9);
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
        let tie = ra::binding(p.space, "tie", &[cid], &[], (0.0, 5.0)).unwrap();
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
        comb_outline.origin = pt(15.0, 0.0);
        let mut p = P::new();
        let mut st = p.store();
        let surface = p.s.doc.get(p.surface).unwrap().clone();
        let points = ((0.0, 700.0), (200.0, 700.0));
        let center = crate::mechanics3d::LengthHandle::Center;
        let kind = crate::mechanics3d::LengthKind::WiringComb;
        let (comb, mut c) = crate::mechanics3d::outlined_item(
            &surface,
            kind,
            &comb_outline,
            points,
            center,
            &mut st,
        )
        .unwrap();
        c.extend(ra::tag_cutouts(&p.s.doc, &c, &Completion::default()).unwrap());
        p.s.commit("comb", c).unwrap();
        let cut = |p: &P| {
            p.s.doc
                .get(ra::cutouts_of(&p.s.doc, comb)[0])
                .unwrap()
                .clone()
        };
        let size = |p: &P| ra::Cuboid::of(&cut(p)).unwrap().size;
        // RTE-011: a device of its own, under the comb's front in the navigator.
        let front = |p: &P| {
            let on = p.s.doc.get(cut(p).parent.unwrap()).unwrap();
            assert_eq!(on.text(lg::NAME_KEY), "wiring comb front 1");
            crate::devices3d::on_surface(&p.s.doc, on.id)[0].2.clone()
        };
        assert_eq!(front(&p), "U1 200 × 20 mm");
        let place = |p: &P| ra::cuboid_of(&p.s.doc, &cut(p)).unwrap().frame.translation;
        let before = place(&p);
        assert!(
            (before - v3(0.0, 685.0, 18.0)).length() < 1e-9,
            "{before:?}"
        );
        assert_eq!((size(&p).x, size(&p).y, size(&p).z), (200.0, 20.0, 25.0));
        let mut st = p.store();
        let ch = crate::mechanics3d::set_length(&p.s.doc, comb, 350.0, &mut st).unwrap();
        p.s.commit_system("length", ch).unwrap();
        assert_eq!(size(&p).x, 350.0);
        assert_eq!(front(&p), "U1 350 × 20 mm");
        // The cut-out goes with its comb, and a copy of the comb has one of its own.
        let by = Rigid {
            translation: v3(0.0, -100.0, 0.0),
            rotation: seized_geom::model3d::Quat::IDENTITY,
        };
        let o = p.s.doc.get(comb).unwrap();
        let moved = p3::set_placement(comb, &p3::placement(o).then_inner(&by));
        p.s.commit("move", moved).unwrap();
        assert!((place(&p) - before - by.translation).length() < 1e-9);
        let mut st = p.store();
        let o = p.s.doc.get(comb).unwrap();
        let (second, c) = crate::mechanics3d::adopt_length(&p.s.doc, o, -50.0, &mut st).unwrap();
        p.s.commit("adopt", c).unwrap();
        assert_eq!(
            ra::comb_cutout_of(&p.s.doc, second),
            Some(((0.0, 15.0), (20.0, 25.0)))
        );
    }

    #[test]
    fn a_wire_between_two_devices_runs_through_two_comb_cutouts_and_a_rear_range() {
        // RTE-011 AC: comb front, cut-out, rear range, cut-out, comb front, in order.
        let mut p = P::new();
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        let (mut combs, mut cuts) = (Vec::new(), Vec::new());
        for (x0, x1) in [(50.0, 250.0), (550.0, 750.0)] {
            let mut st = p.store();
            let surface = p.s.doc.get(p.surface).unwrap().clone();
            let (comb, c) = m3::length_item(
                &surface,
                LengthKind::WiringComb,
                (30.0, 30.0),
                ((x0, 700.0), (x1, 700.0)),
                LengthHandle::Center,
                &mut st,
            )
            .unwrap();
            p.s.commit("comb", c).unwrap();
            combs.push(comb);
            let cut = ra::cutouts_of(&p.s.doc, comb)[0];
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
        p.s.commit(
            "del",
            crate::devices3d::delete_with_subordinates(&p.s.doc, combs[0]),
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
        let c = change_route(&p.s.doc, p.root, &[blue], &[red]);
        p.s.commit("spec", c).unwrap();
        p.route(None, &Options::default());
        assert_eq!(track(&p, blue), [red.to_string()]);
        // Moved off it again (RTE-024), the filter bars it; switched off, it bars nothing.
        let c = change_route(&p.s.doc, p.root, &[blue], &[]);
        p.s.commit("free", c).unwrap();
        p.route(None, &Options::default());
        assert_eq!(track(&p, blue), [around.to_string()]);
        p.s.commit(
            "off",
            vec![Change::set(red, FILTER_OFF_KEY, Value::Bool(true))],
        )
        .unwrap();
        p.route(None, &Options::default());
        assert_eq!(track(&p, blue), [red.to_string()]);
    }

    #[test]
    fn moving_connections_from_one_path_to_another_specifies_the_new_one() {
        // RTE-024.
        let mut p = P::new();
        let near = p.duct((0.0, 708.0), (800.0, 708.0));
        let far = path(&mut p, (120.0, 900.0, 33.0), (620.0, 900.0, 33.0));
        let (a, b) = (
            p.device("-K1", (100.0, 600.0)),
            p.device("-K2", (600.0, 600.0)),
        );
        let k = p.wire(a, b, "BK");
        p.route(None, &Options::default());
        assert_eq!(track(&p, k), [near.to_string()]);
        let c = move_route(&p.s.doc, p.root, &[k], &[near], &[far]);
        p.s.commit("move", c).unwrap();
        p.route(None, &Options::default());
        assert_eq!(track(&p, k), [far.to_string()]);
        let c = move_route(&p.s.doc, p.root, &[k], &[far], &[near]);
        p.s.commit("back", c).unwrap();
        assert_eq!(
            p.routed(k).text(routing::SPECIFICATION_KEY),
            near.to_string()
        );
    }

    #[test]
    fn exchanging_source_and_target_turns_the_route_round() {
        // CON-025, RTE-023 at the target.
        let mut p = P::new();
        let left = p.duct((100.0, 200.0), (100.0, 800.0));
        let right = p.duct((800.0, 200.0), (800.0, 800.0));
        let bottom = p.duct((100.0, 200.0), (800.0, 200.0));
        let a = p.device("-K1", (600.0, 500.0));
        let b = p.device("-K2", (650.0, 100.0));
        let k = p.wire(a, b, "BK");
        p.s.commit(
            "entry",
            vec![crate::route_control3d::set_entry(k, true, Some(left))],
        )
        .unwrap();
        p.route(None, &Options::default());
        let ids = [right, bottom, left].map(|d| d.to_string());
        assert_eq!(track(&p, k), ids);
        let (source, points) = (
            p.routed(k).text(routing::SOURCE_KEY).to_string(),
            route_points(p.routed(k)),
        );
        let c = exchange(&p.s.doc, &[k]);
        p.s.commit("exchange", c).unwrap();
        let mut turned = ids.clone();
        turned.reverse();
        assert_eq!(track(&p, k), turned);
        assert_eq!(p.routed(k).text(routing::TARGET_KEY), source);
        assert_eq!(route_points(p.routed(k)).first(), points.last());
        let o = p.s.doc.get(k).unwrap();
        assert_eq!(o.text(ENTRY_KEY), left.to_string());
        assert_eq!(o.text(ENTRY_TARGET_KEY), "");
    }

    #[test]
    fn without_patterns_the_maximum_routing_track_can_count() {
        // RTE-027.
        let mut p = P::new();
        p.duct((0.0, 708.0), (800.0, 708.0));
        p.duct((0.0, 300.0), (800.0, 300.0));
        p.duct((0.0, 300.0), (0.0, 708.0));
        let (a, b) = (
            p.device("-K1", (100.0, 500.0)),
            p.device("-K2", (600.0, 500.0)),
        );
        let k = p.wire(a, b, "BK");
        p.route(None, &Options::default());
        let by_position = p.length(k);
        let o = Options {
            maximum_track: true,
            ..Options::default()
        };
        p.route(None, &o);
        assert!(
            p.length(k) > by_position + 500.0,
            "{} by position, {} at most",
            by_position,
            p.length(k)
        );
        // A pattern fixes the direction: the source alone is tried both ways no more.
        p.with_pattern(a);
        p.route(None, &o);
        assert!(p.length(k) > by_position);
    }

    #[test]
    fn a_wire_is_led_through_the_current_transformer_it_passes() {
        // CON-014: two ducts with a gap only the transformer bridges.
        let mut p = P::new();
        let left = p.duct((0.0, 708.0), (400.0, 708.0));
        let right = p.duct((700.0, 708.0), (900.0, 708.0));
        let (a, b) = (
            p.device("-K1", (100.0, 600.0)),
            p.device("-K2", (800.0, 600.0)),
        );
        let t = p.device("-T1", (530.0, 600.0));
        let k = p.wire(a, b, "BK");
        p.s.commit_system(
            "through",
            vec![
                Change::set(
                    k,
                    connection::FEEDTHROUGHS_KEY,
                    Value::Text(format!("{t}:1:2")),
                ),
                Change::SetProp {
                    id: t,
                    key: crate::symbol::POINT_DESIGNATION.into(),
                    slot: 2,
                    value: Some(Value::Text("P2".into())),
                },
            ],
        )
        .unwrap();
        let c = Completion::default();
        let settings = crate::settings::Settings::default();
        let numbers = |p: &P| -> Vec<u32> {
            crate::route_control3d::passage_issues(&crate::check::CheckContext {
                doc: &p.s.doc,
                completion: &c,
                settings: &settings,
                pages: None,
                objects: None,
            })
            .iter()
            .map(|i| i.number)
            .collect()
        };
        // Without pattern points it is passed by, and no other way joins the ducts.
        assert_eq!(p.route(None, &Options::default()).unrouted, 1);
        assert_eq!(numbers(&p), [crate::check::numbers::FEEDTHROUGH_PATTERN]);
        let item = placement_of(&p.s.doc, t, &c).unwrap().0.id;
        for (name, x) in [("A1", -5.0), ("P2", 45.0)] {
            let ch = crate::point_pattern3d::define_point(
                &p.s.doc,
                p.s.doc.get(item).unwrap(),
                name,
                v3(x, 90.0, 30.0),
                v3(x.signum(), 0.0, 0.0),
                &c,
            );
            p.s.commit("point", ch).unwrap();
        }
        assert!(numbers(&p).is_empty());
        assert_eq!(p.route(None, &Options::default()).routed, 1);
        assert_eq!(track(&p, k), [left, item, right].map(|x| x.to_string()));
        let forth = p.length(k);
        // The wire takes it from whichever side is nearer.
        p.s.commit_system(
            "other way",
            vec![Change::set(
                k,
                connection::FEEDTHROUGHS_KEY,
                Value::Text(format!("{t}:2:1")),
            )],
        )
        .unwrap();
        p.route(None, &Options::default());
        assert_eq!(p.length(k), forth);
        // Away from the network's reach, the message names the transformer.
        p.s.commit("cut", vec![Change::Remove(right)]).unwrap();
        p.s.commit("cut", vec![Change::Remove(left)]).unwrap();
        assert_eq!(p.route(None, &Options::default()).unrouted, 1);
        assert_eq!(numbers(&p), [crate::check::numbers::FEEDTHROUGH_ENTRY]);
        assert_eq!(
            p.routed(k).get(crate::wiring3d::MESSAGE_NUMBER_KEY),
            Some(&Value::Int(i64::from(
                crate::check::numbers::NO_TRACK_THROUGH
            )))
        );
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
        // Beside the right duct, and just below the bottom one.
        assert_eq!(track(&p, k), [right.to_string(), bottom.to_string()]);
        p.s.commit(
            "entry",
            vec![crate::route_control3d::set_entry(k, false, Some(left))],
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
        let c = crate::point_pattern3d::define_point(
            &p.s.doc,
            p.s.doc.get(item).unwrap(),
            "A1",
            v3(20.0, 90.0, 30.0),
            v3(0.0, 0.0, 1.0),
            &Completion::default(),
        );
        p.s.commit("point", c).unwrap();
        let c = r3::set_routing_direction(
            &p.s.doc,
            &[item],
            r3::RoutingDirection::Right,
            &Completion::default(),
        );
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

    // T14.9: lengths worked out by hand. A duct drawn at y is 40 mm wide about it and its
    // centre line is 33 mm off the panel's back, as is the point A1 the devices have at
    // their top: 90 mm above their lower edge, 20 mm from their left one, directed up.

    /// The placement of function `f`.
    fn item_of(p: &P, f: ObjectId) -> ObjectId {
        placement_of(&p.s.doc, f, &Completion::default())
            .unwrap()
            .0
            .id
    }

    /// Gives `f`'s placement the point A1 at `at` on it, directed along `vector`.
    fn point_at(p: &mut P, f: ObjectId, at: (f64, f64, f64), vector: (f64, f64, f64)) -> ObjectId {
        let c = Completion::default();
        let item = item_of(p, f);
        let ch = crate::point_pattern3d::define_point(
            &p.s.doc,
            p.s.doc.get(item).unwrap(),
            "A1",
            v3(at.0, at.1, at.2),
            v3(0.0, 0.0, 1.0),
            &c,
        );
        p.s.commit("point", ch).unwrap();
        let point = r3::point_objects(&p.s.doc, p.s.doc.get(item).unwrap(), &c)[0].id;
        let ch = r3::VECTOR_KEYS
            .iter()
            .zip([vector.0, vector.1, vector.2])
            .map(|(k, v)| Change::set(point, k, Value::Coord(v)))
            .collect();
        p.s.commit("vector", ch).unwrap();
        point
    }

    /// The length of the only wire from `a` to `b`, routed with `o`.
    fn routed_length(p: &mut P, k: ObjectId, o: &Options) -> f64 {
        assert_eq!(p.route(Some(&[k]), o).routed, 1);
        p.length(k)
    }

    #[test]
    fn two_devices_10_mm_apart_get_the_wire_between_them() {
        let mut p = P::new();
        let duct = p.duct((0.0, 730.0), (800.0, 730.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (150.0, 600.0));
        let k = p.wire(a, b, "BK");
        // 40 up into the duct, 50 along it, 40 down.
        assert_eq!(routed_length(&mut p, k, &Options::default()), 130.0);
        assert_eq!(tp::track(p.routed(k)), [duct]);
        assert_eq!(
            route_points(p.routed(k)),
            [
                v3(120.0, 690.0, 33.0),
                v3(120.0, 730.0, 33.0),
                v3(170.0, 730.0, 33.0),
                v3(170.0, 690.0, 33.0),
            ]
        );
        // RTE-024: specified through the duct it is in, the way stays the same.
        let ch = change_route(&p.s.doc, p.root, &[k], &[duct]);
        p.s.commit_system("spec", ch).unwrap();
        assert_eq!(routed_length(&mut p, k, &Options::default()), 130.0);
    }

    #[test]
    fn devices_on_opposite_sides_of_a_duct_are_wired_across_it() {
        let mut p = P::new();
        let duct = p.duct((0.0, 730.0), (800.0, 730.0));
        let a = p.device("-K1", (100.0, 600.0));
        let opposite = p.device("-K2", (100.0, 770.0));
        let beside = p.device("-K3", (200.0, 770.0));
        for f in [opposite, beside] {
            point_at(&mut p, f, (20.0, 0.0, 30.0), (0.0, -1.0, 0.0));
        }
        let ks = [p.wire(a, opposite, "BK"), p.wire(a, beside, "BK")];
        // 40 to the centre line from either side; the second also 100 along the duct.
        assert_eq!(routed_length(&mut p, ks[0], &Options::default()), 80.0);
        assert_eq!(routed_length(&mut p, ks[1], &Options::default()), 180.0);
        // Both fill the duct (RTE-026), though the first runs along none of it.
        for k in ks {
            assert_eq!(tp::track(p.routed(k)), [duct]);
        }
    }

    #[test]
    fn a_wire_across_two_junctions_takes_the_upright_between_them() {
        let mut p = P::new();
        let upright = p.duct((40.0, 200.0), (40.0, 800.0));
        let upper = p.duct((60.0, 730.0), (700.0, 730.0));
        let lower = p.duct((60.0, 300.0), (700.0, 300.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (200.0, 360.0));
        point_at(&mut p, b, (20.0, 0.0, 30.0), (0.0, -1.0, 0.0));
        let k = p.wire(a, b, "BK");
        // 40 up; 80 left to the upright's centre; 430 down; 180 right; 60 up to the device.
        assert_eq!(routed_length(&mut p, k, &Options::default()), 790.0);
        assert_eq!(tp::track(p.routed(k)), [upper, upright, lower]);
        // RTE-024: each path is left where the next one lies, not at its far end.
        let ch = change_route(&p.s.doc, p.root, &[k], &[upper, upright, lower]);
        p.s.commit_system("spec", ch).unwrap();
        assert_eq!(routed_length(&mut p, k, &Options::default()), 790.0);
    }

    #[test]
    fn a_specified_duct_away_from_both_devices_is_passed_from_end_to_end() {
        let mut p = P::new();
        p.duct((40.0, 200.0), (40.0, 800.0));
        p.duct((760.0, 200.0), (760.0, 800.0));
        p.duct((60.0, 730.0), (740.0, 730.0));
        let lower = p.duct((60.0, 300.0), (740.0, 300.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        assert_eq!(routed_length(&mut p, k, &Options::default()), 580.0);
        let ch = change_route(&p.s.doc, p.root, &[k], &[lower]);
        p.s.commit_system("spec", ch).unwrap();
        // 40 + 80 left, 430 down, 720 right, 430 up, 140 left + 40.
        assert_eq!(routed_length(&mut p, k, &Options::default()), 1880.0);
    }

    #[test]
    fn a_wire_leaving_the_front_goes_out_before_it_turns() {
        // RTE-003: 30 mm from the point to the duct's side, so 10 mm out; 8 mm: 4 mm out.
        let mut p = P::new();
        p.duct((0.0, 730.0), (800.0, 730.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (200.0, 600.0));
        for f in [a, b] {
            point_at(&mut p, f, (20.0, 80.0, 60.0), (0.0, 0.0, 1.0));
        }
        let k = p.wire(a, b, "BK");
        // At either end 10 out, 50 up, 40 back to the centre line; 100 along the duct.
        assert_eq!(routed_length(&mut p, k, &Options::default()), 300.0);
        let mut p = P::new();
        p.duct((0.0, 708.0), (800.0, 708.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (200.0, 600.0));
        for f in [a, b] {
            point_at(&mut p, f, (20.0, 80.0, 60.0), (0.0, 0.0, 1.0));
        }
        let k = p.wire(a, b, "BK");
        // 4 out, 28 up, 34 back, twice, and 100.
        assert_eq!(routed_length(&mut p, k, &Options::default()), 232.0);
    }

    #[test]
    fn a_point_looks_for_a_duct_in_its_routing_direction() {
        // P3D-035's case: the upper duct is nearer, the wiring runs down.
        let mut p = P::new();
        let upper = p.duct((0.0, 730.0), (800.0, 730.0));
        let lower = p.duct((0.0, 500.0), (800.0, 500.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (200.0, 600.0));
        for f in [a, b] {
            point_at(&mut p, f, (20.0, 80.0, 60.0), (0.0, 0.0, 1.0));
        }
        let k = p.wire(a, b, "BK");
        p.route(None, &Options::default());
        assert_eq!(tp::track(p.routed(k)), [upper]);
        let items = [item_of(&p, a), item_of(&p, b)];
        let c = Completion::default();
        let ch = r3::set_routing_direction(&p.s.doc, &items, RoutingDirection::Down, &c);
        p.s.commit("down", ch).unwrap();
        p.route(None, &Options::default());
        assert_eq!(tp::track(p.routed(k)), [lower]);
    }

    #[test]
    fn a_path_ahead_that_leads_nowhere_gives_way_to_the_nearest() {
        // RTE-003: no connection stays unrouted for the preferred direction.
        let mut p = P::new();
        p.duct((0.0, 900.0), (300.0, 900.0));
        let below = p.duct((0.0, 560.0), (800.0, 560.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 600.0));
        let k = p.wire(a, b, "BK");
        assert_eq!(p.route(None, &Options::default()).routed, 1);
        assert_eq!(tp::track(p.routed(k)), [below]);
    }

    /// Gives connection `k` a new wire part with `props`.
    fn wire_part(p: &mut P, k: ObjectId, props: &[(&str, f64)]) {
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(p.root);
        let sid = store.id;
        p.s.commit_system("store", vec![Change::Insert(store)])
            .unwrap();
        let (part, c) = crate::parts::new_part(&p.s.doc, sid, "W", "").unwrap();
        p.s.commit_system("part", vec![c]).unwrap();
        let set = props
            .iter()
            .map(|(key, mm)| {
                let q = crate::units::Quantity::in_base(crate::units::UnitGroup::Length, *mm);
                Change::set(part, key, Value::Quantity(q))
            })
            .collect();
        p.s.commit_system("props", set).unwrap();
        let refs =
            crate::part_reference::new_references(k, &[crate::part_reference::Row::new("W", "")])
                .unwrap();
        p.s.commit_system("ref", refs).unwrap();
    }

    #[test]
    fn bends_shorten_a_wire_by_its_minimum_bending_radius_when_the_project_says_so() {
        // RTE-027: two bends of 10 mm radius take 2 × (20 − 5π) = 8.6 mm off 130.
        let mut p = P::new();
        p.duct((0.0, 730.0), (800.0, 730.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (150.0, 600.0));
        let k = p.wire(a, b, "BK");
        let on = Options {
            bending_radius: true,
            ..Options::default()
        };
        assert_eq!(routed_length(&mut p, k, &on), 130.0, "no part, no radius");
        wire_part(&mut p, k, &[(crate::free_route3d::MIN_RADIUS_KEY, 10.0)]);
        assert_eq!(routed_length(&mut p, k, &Options::default()), 130.0);
        assert_eq!(routed_length(&mut p, k, &on), 121.0);
    }

    #[test]
    fn a_thick_wire_enters_diagonally() {
        // RTE-027: from the front, 30 above and 50 below the duct's centre line: √(30² + 50²)
        // = 58.3 at either end instead of 10 + 50 + 40.
        let mut p = P::new();
        p.duct((0.0, 730.0), (800.0, 730.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (200.0, 600.0));
        for f in [a, b] {
            point_at(&mut p, f, (20.0, 80.0, 60.0), (0.0, 0.0, 1.0));
        }
        let ks = [p.wire(a, b, "BK"), p.wire(a, b, "BK")];
        p.s.commit_system(
            "cs",
            vec![
                Change::set(ks[0], cd::CROSS_SECTION_KEY, Value::Text("10".into())),
                Change::set(ks[1], cd::CROSS_SECTION_KEY, Value::Text("16".into())),
            ],
        )
        .unwrap();
        let o = Options {
            diagonal_from: 16.0,
            ..Options::default()
        };
        assert_eq!(routed_length(&mut p, ks[0], &o), 300.0);
        assert_eq!(routed_length(&mut p, ks[1], &o), 217.0);
    }

    #[test]
    fn a_given_path_length_and_additional_lengths_count() {
        // RTE-013: slack reserved on a path, here half as much again; P3D-035: 15 mm
        // reserved at one point.
        let mut p = P::new();
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (200.0, 600.0));
        let door = path(&mut p, (0.0, 730.0, 33.0), (400.0, 730.0, 33.0));
        let k = p.wire(a, b, "BK");
        assert_eq!(routed_length(&mut p, k, &Options::default()), 180.0);
        p.s.commit(
            "slack",
            vec![Change::set(door, r3::PATH_LENGTH_KEY, Value::Dec(600.0))],
        )
        .unwrap();
        assert_eq!(routed_length(&mut p, k, &Options::default()), 230.0);
        let point = point_at(&mut p, a, (20.0, 90.0, 30.0), (0.0, 1.0, 0.0));
        p.s.commit(
            "extra",
            vec![Change::set(
                point,
                "cpp_point.additional_length",
                Value::Coord(15.0),
            )],
        )
        .unwrap();
        assert_eq!(routed_length(&mut p, k, &Options::default()), 245.0);
    }

    #[test]
    fn a_placed_device_uses_the_pattern_of_its_schematic_functions_part() {
        // P3D-035: the 3D item has no part reference of its own.
        let mut p = P::new();
        p.duct((0.0, 730.0), (800.0, 730.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (200.0, 600.0));
        p.with_pattern(a);
        let k = p.wire(a, b, "BK");
        // From 5 mm beside the left edge, 50 below the centre line: 50 + 115 + 40.
        assert_eq!(routed_length(&mut p, k, &Options::default()), 205.0);
    }

    #[test]
    fn a_network_recorded_by_the_earlier_rule_is_outdated_until_routed() {
        let mut p = P::new();
        p.duct((0.0, 730.0), (800.0, 730.0));
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (150.0, 600.0));
        let k = p.wire(a, b, "BK");
        p.route(None, &Options::default());
        // As the version before left it: its record and the length of 613 mm.
        let r = p.routed(k).id;
        p.s.commit_system(
            "old",
            vec![
                Change::set(
                    p.space,
                    r3::SIGNATURE_KEY,
                    Value::Text("0123456789abcdef".into()),
                ),
                Change::set(r, routing::LENGTH_KEY, Value::Dec(613.0)),
            ],
        )
        .unwrap();
        assert!(r3::outdated(&p.s.doc, p.space, r3::DEFAULT_TOLERANCE));
        assert_eq!(p.length(k), 613.0, "nothing changes before Route");
        p.route(None, &Options::default());
        assert!(!r3::outdated(&p.s.doc, p.space, r3::DEFAULT_TOLERANCE));
        assert_eq!(p.length(k), 130.0);
    }
}
