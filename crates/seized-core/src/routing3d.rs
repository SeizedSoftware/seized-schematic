//! Connection points on 3D placements, routing paths and the routing path network (T8.7,
//! ADR-0121; spec P3D-035, RTE-012, RTE-013, RTE-019, UI-012~).

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::layout_space;
use crate::mechanics3d as m3;
use crate::object::{Document, Object, ObjectId};
use crate::part_data as pd;
use crate::placement3d::{self as p3};
use crate::point_pattern3d as pp;
use crate::value::Value;
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

/// A placement's own connection points instead of its part's (P3D-035).
pub const LOCAL_KEY: &str = "local_connection_point_pattern";
/// The point's position, vector and routing direction (the catalogue pattern's keys). A point
/// without a position lies where its designation puts it: odd at the top, even at the bottom.
pub const POSITION_KEYS: [&str; 3] = [
    "cpp_point.x_position",
    "cpp_point.y_position",
    "cpp_point.z_position",
];
pub const VECTOR_KEYS: [&str; 3] = [
    "cpp_point.x_vector",
    "cpp_point.y_vector",
    "cpp_point.z_vector",
];
pub const ROUTING_DIRECTION_KEY: &str = "cpp_point.routing_direction";
/// The wire length reserved at a point, and its pattern's default for points without one.
pub(crate) const EXTRA_LENGTH_KEY: &str = "cpp_point.additional_length";
const EXTRA_LENGTH_DEFAULT_KEY: &str = "cpp.additional_length";

/// Manual routing paths (RTE-013).
pub const PATH_CLASS: &str = "routing_path3d";
pub const PATH_START_KEYS: [&str; 3] = ["path3d_x1", "path3d_y1", "path3d_z1"];
pub const PATH_END_KEYS: [&str; 3] = ["path3d_x2", "path3d_y2", "path3d_z2"];
pub const PATH_SECTION_KEY: &str = "path3d_cross_section";
pub const PATH_LENGTH_KEY: &str = "path3d_length";
/// The geometric length of a manual path, computed (RTE-013).
pub const PATH_AUTOMATIC_LENGTH_KEY: &str = "path3d_length_automatic";

/// The project setting: how far apart duct ends may be and still join (RTE-019).
pub const TOLERANCE_SETTING: &str = "project.routing3d.duct_tolerance";
pub const DEFAULT_TOLERANCE: f64 = 5.0;
/// The layout space's record of the aids the network was last generated from (ADR-0121).
pub const SIGNATURE_KEY: &str = "routing3d_signature";

/// A connection point's routing direction (P3D-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutingDirection {
    Automatic,
    Up,
    Down,
    Left,
    Right,
}

impl RoutingDirection {
    pub const ALL: [RoutingDirection; 5] = [
        RoutingDirection::Automatic,
        RoutingDirection::Up,
        RoutingDirection::Down,
        RoutingDirection::Left,
        RoutingDirection::Right,
    ];

    pub fn code(self) -> i64 {
        match self {
            RoutingDirection::Automatic => 0,
            RoutingDirection::Up => 1,
            RoutingDirection::Down => 2,
            RoutingDirection::Left => 3,
            RoutingDirection::Right => 4,
        }
    }

    pub fn from_code(c: i64) -> RoutingDirection {
        RoutingDirection::ALL
            .into_iter()
            .find(|d| d.code() == c)
            .unwrap_or(RoutingDirection::Automatic)
    }

    pub fn label(self) -> &'static str {
        match self {
            RoutingDirection::Automatic => "Automatic",
            RoutingDirection::Up => "Up",
            RoutingDirection::Down => "Down",
            RoutingDirection::Left => "Left",
            RoutingDirection::Right => "Right",
        }
    }
}

pub(crate) fn dec(o: &Object, key: &str) -> f64 {
    match o.get(key) {
        Some(Value::Dec(x) | Value::Coord(x)) => *x,
        Some(Value::Int(i)) => *i as f64,
        Some(Value::Text(t)) => t.replace(',', ".").trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn vec_of(o: &Object, keys: [&str; 3]) -> Vec3 {
    v3(dec(o, keys[0]), dec(o, keys[1]), dec(o, keys[2]))
}

/// One connection point of a placement in its layout space (RTE-012).
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub designation: String,
    /// The plug the point is on.
    pub plug: String,
    pub position: Vec3,
    /// Unit direction; without a vector Z of the item, or out of its edge for a point
    /// without a position.
    pub direction: Vec3,
    pub routing: RoutingDirection,
    /// The wire length reserved at the point, mm (P3D-035: its additional length).
    pub extra: f64,
    /// The point object (local or the part's pattern point).
    pub id: ObjectId,
}

/// Whether placement `o` uses its own connection points (P3D-035).
pub fn is_local(o: &Object) -> bool {
    matches!(o.get(LOCAL_KEY), Some(Value::Bool(true)))
}

/// The part pattern points of placement `item` (P3D-035): of the first part with a pattern,
/// its own part references first, then those of its device's schematic functions, where a
/// device placed from the 3D mounting layout navigator has its parts.
pub(crate) fn part_points<'d>(
    doc: &'d Document,
    item: ObjectId,
    c: &Completion,
) -> Vec<&'d Object> {
    std::iter::once(item)
        .chain(crate::function::device_of(doc, item, c))
        .flat_map(|f| crate::part_reference::references(doc, f))
        .filter_map(|r| {
            crate::part_reference::stored(
                doc,
                r.text(crate::part_reference::NUMBER_KEY),
                r.text(crate::part_reference::VARIANT_KEY),
            )
        })
        .find_map(|part| pd::pattern(doc, part.text(pd::PATTERN_KEY)))
        .map(|p| pd::points(doc, p.id))
        .unwrap_or_default()
}

/// The additional length of pattern point `o`: its own, else its pattern's default; only
/// one of them counts, as in the topology (CAB-051).
pub(crate) fn extra_length(doc: &Document, o: &Object) -> f64 {
    let own = dec(o, EXTRA_LENGTH_KEY);
    if own > 0.0 {
        return own;
    }
    o.parent
        .and_then(|p| doc.get(p))
        .map_or(0.0, |p| dec(p, EXTRA_LENGTH_DEFAULT_KEY))
}

/// Copies of the part's points for placement `item`'s local pattern, each with the
/// identifying values given at the placement and the additional length it had through its
/// pattern.
pub(crate) fn part_copies(doc: &Document, item: &Object, c: &Completion) -> Vec<Object> {
    let renamed = pp::Renamed::of(item);
    part_points(doc, item.id, c)
        .into_iter()
        .map(|p| {
            let mut copy = renamed.apply(p).into_owned();
            copy.id = ObjectId::new();
            copy.parent = Some(item.id);
            let extra = extra_length(doc, p);
            if extra > 0.0 {
                copy.props
                    .insert_raw(EXTRA_LENGTH_KEY, 0, Value::Coord(extra));
            }
            copy
        })
        .collect()
}

/// The point objects placement `item` uses: its own with the local flag, else its part's with
/// the identifying values given at the placement (P3D-035).
pub fn point_objects<'d>(doc: &'d Document, item: &Object, c: &Completion) -> Vec<Cow<'d, Object>> {
    if !is_local(item) {
        let renamed = pp::Renamed::of(item);
        return part_points(doc, item.id, c)
            .into_iter()
            .map(|p| renamed.apply(p))
            .collect();
    }
    let mut v: Vec<&Object> = doc
        .children(item.id)
        .filter(|o| o.class == pd::POINT_CLASS)
        .collect();
    v.sort_by_key(|o| {
        o.get(pd::POINT_POSITION_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0)
    });
    v.into_iter().map(Cow::Borrowed).collect()
}

/// The connection points of placement `item` in its layout space's coordinates.
pub fn points(doc: &Document, item: &Object, c: &Completion) -> Vec<Point> {
    let w = p3::world(doc, item);
    point_objects(doc, item, c)
        .into_iter()
        .map(|o| {
            let designation = o.text(pd::POINT_DESIGNATION_KEY).to_string();
            let placed = POSITION_KEYS.iter().any(|k| o.get(k).is_some());
            let raw = vec_of(&o, VECTOR_KEYS);
            let (position, outwards) = if placed {
                (w.apply(vec_of(&o, POSITION_KEYS)), v3(0.0, 0.0, 1.0))
            } else {
                let (at, up) = crate::route3d::default_point(doc, item, &designation);
                (w.apply(at), up)
            };
            // P3D-035: the vector's components are relative weights; none means Z.
            let local = if raw.length() > 0.0 {
                raw.normalized()
            } else {
                outwards
            };
            Point {
                designation,
                plug: o.text(pp::PLUG_KEY).to_string(),
                position,
                direction: w.apply_direction(local),
                routing: RoutingDirection::from_code(
                    o.get(ROUTING_DIRECTION_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or(0),
                ),
                extra: extra_length(doc, &o),
                id: o.id,
            }
        })
        .collect()
}

/// Unticking the local pattern (P3D-035): the copies go, the part's points apply again.
pub fn unmake_local(doc: &Document, item: &Object) -> Vec<Change> {
    let mut changes: Vec<Change> = doc
        .children(item.id)
        .filter(|o| o.class == pd::POINT_CLASS)
        .map(|o| Change::Remove(o.id))
        .collect();
    changes.push(Change::SetProp {
        id: item.id,
        key: LOCAL_KEY.into(),
        slot: 0,
        value: None,
    });
    changes
}

/// Change routing direction (P3D-035): every point of placements `items` set to
/// `direction`, their patterns made local.
pub fn set_routing_direction(
    doc: &Document,
    items: &[ObjectId],
    direction: RoutingDirection,
    c: &Completion,
) -> Vec<Change> {
    let mut changes = Vec::new();
    for id in items {
        let Some(item) = doc.get(*id) else {
            continue;
        };
        changes.extend(pp::set_points(doc, item, c, |_| {
            vec![(
                ROUTING_DIRECTION_KEY.into(),
                Some(Value::Int(direction.code())),
            )]
        }));
    }
    changes
}

// --- Routing paths (RTE-013) ------------------------------------------------------------

/// A manual routing path from `a` to `b` (layout space coordinates) in `space`.
pub fn manual_path(space: ObjectId, a: Vec3, b: Vec3) -> Result<Object, String> {
    if (b - a).length() <= 1e-9 {
        return Err("Enter an end point apart from the start point".into());
    }
    let mut o = Object::new(PATH_CLASS);
    o.parent = Some(space);
    for (keys, p) in [(PATH_START_KEYS, a), (PATH_END_KEYS, b)] {
        for (k, v) in keys.iter().zip([p.x, p.y, p.z]) {
            o.props.insert_raw(k, 0, Value::Dec(v));
        }
    }
    Ok(o)
}

/// Where a connection may enter the network at a path (ADR-0238).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// Anywhere along it, opposite the connection point.
    Along,
    /// At its ends only.
    Ends,
    /// Nowhere: it lies within a duct whose centre line is entered instead.
    Closed,
}

/// A path of the network: stored or derived from a duct.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub a: Vec3,
    pub b: Vec3,
    /// The manual path or duct it comes from.
    pub source: ObjectId,
    pub automatic: bool,
    pub entry: Entry,
    /// The length given for a manual path instead of its geometric one (RTE-013).
    pub fixed_length: Option<f64>,
}

impl Path {
    /// Its snap points (RTE-013): ends and middle.
    pub fn snap_points(&self) -> [Vec3; 3] {
        [self.a, (self.a + self.b) * 0.5, self.b]
    }

    /// Its length: the one given for a manual path, else geometric.
    pub fn length(&self) -> f64 {
        self.fixed_length
            .unwrap_or_else(|| (self.b - self.a).length())
    }
}

/// The manual paths of layout space `space`.
pub fn manual_paths(doc: &Document, space: ObjectId) -> Vec<Path> {
    doc.of_class(PATH_CLASS)
        .filter(|o| crate::routing_aids3d::in_space(doc, o, space))
        .map(|o| manual_path_of(o).within(&p3::carrier(doc, o)))
        .collect()
}

impl Path {
    /// It in the coordinates that `frame` is given in: a path that a 3D macro brought is
    /// stored in those of its item, and goes with it.
    fn within(mut self, frame: &Rigid) -> Path {
        self.a = frame.apply(self.a);
        self.b = frame.apply(self.b);
        self
    }
}

/// Manual path `o` of a layout space as part of item `item` (RTE-007), so that it goes with
/// it into a 3D macro.
pub(crate) fn path_on(doc: &Document, o: &Object, item: &Object) -> Object {
    let to_item = p3::world(doc, item)
        .inverse()
        .then_inner(&p3::carrier(doc, o));
    let p = manual_path_of(o).within(&to_item);
    let mut o = o.clone();
    o.parent = Some(item.id);
    for (keys, p) in [(PATH_START_KEYS, p.a), (PATH_END_KEYS, p.b)] {
        for (k, v) in keys.iter().zip([p.x, p.y, p.z]) {
            o.props.insert_raw(k, 0, Value::Dec(v));
        }
    }
    o
}

/// Stored manual path `o`, in the coordinates of what it belongs to.
fn manual_path_of(o: &Object) -> Path {
    Path {
        a: vec_of(o, PATH_START_KEYS),
        b: vec_of(o, PATH_END_KEYS),
        source: o.id,
        automatic: false,
        entry: Entry::Along,
        fixed_length: Some(dec(o, PATH_LENGTH_KEY)).filter(|l| *l > 0.0),
    }
}

/// The geometric length of manual path `o` (RTE-013).
pub fn automatic_length(o: &Object) -> f64 {
    let p = manual_path_of(o);
    (p.b - p.a).length()
}

/// A wire duct in its layout space: its frame, and its size along and across it.
struct Duct {
    id: ObjectId,
    frame: Rigid,
    length: f64,
    width: f64,
    height: f64,
}

impl Duct {
    fn of(doc: &Document, o: &Object) -> Duct {
        Duct {
            id: o.id,
            frame: p3::world(doc, o),
            length: dec(o, m3::LENGTH_KEY),
            width: dec(o, m3::PROFILE_WIDTH_KEY),
            height: dec(o, m3::PROFILE_HEIGHT_KEY),
        }
    }

    /// The point of its centre line `x` along it.
    fn at(&self, x: f64) -> Vec3 {
        self.frame.apply(v3(x, self.width / 2.0, self.height / 2.0))
    }

    fn ends(&self) -> [Vec3; 2] {
        [self.at(0.0), self.at(self.length)]
    }

    /// How far point `p` lies outside it, and the point of its centre line nearest `p`.
    fn gap(&self, p: Vec3) -> (f64, Vec3) {
        let l = self.frame.inverse().apply(p);
        let x = l.x.clamp(0.0, self.length);
        let nearest = v3(x, l.y.clamp(0.0, self.width), l.z.clamp(0.0, self.height));
        ((l - nearest).length(), self.at(x))
    }
}

/// How far point `p` lies outside wire duct `source`; none when that is no wire duct.
pub(crate) fn clearance(doc: &Document, source: ObjectId, p: Vec3) -> Option<f64> {
    doc.get(source)
        .filter(|o| m3::length_kind(o) == Some(m3::LengthKind::WireDuct))
        .map(|o| Duct::of(doc, o).gap(p).0)
}

/// The paths derived from the wire ducts of `space` (RTE-019): each duct's centre line; from
/// an end that meets another duct's side, a path to that duct's centre line; and a short
/// transverse path at each end no other duct joins.
///
/// The gap the tolerance bridges is the one between the ducts, not between their centre
/// lines: a duct ending at another's side is half that duct's width from its centre line.
pub fn duct_paths(doc: &Document, space: ObjectId, tolerance: f64) -> Vec<Path> {
    let ducts: Vec<Duct> = p3::items_in(doc, space)
        .into_iter()
        .filter(|o| o.text(m3::LENGTH_KIND_KEY) == m3::LengthKind::WireDuct.key())
        .map(|o| Duct::of(doc, o))
        .collect();
    let mut out = Vec::new();
    for duct in &ducts {
        let path = |a: Vec3, b: Vec3, entry: Entry| Path {
            a,
            b,
            source: duct.id,
            automatic: true,
            entry,
            fixed_length: None,
        };
        let [a, b] = duct.ends();
        out.push(path(a, b, Entry::Along));
        let others = || ducts.iter().filter(|d| d.id != duct.id);
        for end in [a, b] {
            // The network merges ends this close by itself.
            if others().any(|d| d.ends().iter().any(|e| (end - *e).length() <= tolerance)) {
                continue;
            }
            let mut joined = false;
            for (gap, centre) in others().map(|d| d.gap(end)) {
                if gap <= tolerance {
                    joined = true;
                    if (centre - end).length() > tolerance {
                        out.push(path(end, centre, Entry::Closed));
                    }
                }
            }
            if !joined {
                // RTE-019: an open end takes manual paths from across the duct.
                let across = duct.frame.apply_direction(v3(0.0, duct.width / 2.0, 0.0));
                out.push(path(end - across, end + across, Entry::Closed));
            }
        }
    }
    out
}

/// Every path of `space`'s network: ducts', manual paths, and the routing aids' (curves,
/// cut-outs, clamps; ADR-0133). A duct's main line comes first among its paths.
pub fn all_paths(doc: &Document, space: ObjectId, tolerance: f64) -> Vec<Path> {
    let mut paths = duct_paths(doc, space, tolerance);
    paths.extend(manual_paths(doc, space));
    paths.extend(crate::routing_aids3d::paths(doc, space));
    paths
}

/// The routing path network (ADR-0121): nodes, and edges between them with their length
/// and source.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Network {
    pub nodes: Vec<Vec3>,
    pub edges: Vec<Edge>,
}

/// A piece of a path between nodes `a` and `b` of a network.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub length: f64,
    /// The duct, path or aid it is a piece of.
    pub source: ObjectId,
    pub entry: Entry,
}

impl Network {
    /// The groups of nodes joined by edges, as each node's group number.
    pub fn components(&self) -> Vec<usize> {
        let mut parent: Vec<usize> = (0..self.nodes.len()).collect();
        fn find(p: &mut [usize], x: usize) -> usize {
            let mut r = x;
            while p[r] != r {
                r = p[r];
            }
            let mut y = x;
            while p[y] != r {
                let n = p[y];
                p[y] = r;
                y = n;
            }
            r
        }
        for e in &self.edges {
            let (ra, rb) = (find(&mut parent, e.a), find(&mut parent, e.b));
            if ra != rb {
                parent[ra] = rb;
            }
        }
        (0..self.nodes.len())
            .map(|x| find(&mut parent, x))
            .collect()
    }

    /// Whether paths from sources `a` and `b` are connected through the network.
    pub fn connects(&self, a: ObjectId, b: ObjectId) -> bool {
        let comp = self.components();
        let of = |s: ObjectId| -> Vec<usize> {
            self.edges
                .iter()
                .filter(|e| e.source == s)
                .map(|e| comp[e.a])
                .collect()
        };
        let (ca, cb) = (of(a), of(b));
        ca.iter().any(|c| cb.contains(c))
    }

    /// The node nearest `p`.
    pub fn nearest(&self, p: Vec3) -> Option<usize> {
        (0..self.nodes.len()).min_by(|x, y| {
            (self.nodes[*x] - p)
                .length()
                .total_cmp(&(self.nodes[*y] - p).length())
        })
    }
}

/// The network of layout space `space` (RTE-019, ADR-0121): every duct's and manual path's
/// snap points as nodes, merged within `tolerance`; each path split at the nodes lying on
/// it.
pub fn network(doc: &Document, space: ObjectId, tolerance: f64) -> Network {
    let paths = all_paths(doc, space, tolerance);
    let mut net = Network::default();
    let node = |p: Vec3, net: &mut Network| -> usize {
        if let Some(i) = net
            .nodes
            .iter()
            .position(|n| (*n - p).length() <= tolerance)
        {
            i
        } else {
            net.nodes.push(p);
            net.nodes.len() - 1
        }
    };
    // Each path's own snap points, as the nodes they merged into.
    let own: Vec<[usize; 3]> = paths
        .iter()
        .map(|p| p.snap_points().map(|s| node(s, &mut net)))
        .collect();
    // Each path runs through its own nodes and every other node lying on it, in order along
    // it. A node merged from a neighbour's end may lie just beyond this path's end: it
    // counts as this path's end.
    for (p, own) in paths.iter().zip(&own) {
        let d = p.b - p.a;
        let len = d.length();
        let stretch = p.length() / len.max(1e-9);
        let along = |n: Vec3| (n - p.a).dot(d) / (len * len);
        let mut on: Vec<(f64, usize)> = own
            .iter()
            .zip([0.0, 0.5, 1.0])
            .map(|(i, t)| (t, *i))
            .collect();
        on.extend(net.nodes.iter().enumerate().filter_map(|(i, n)| {
            let t = along(*n);
            let foot = p.a + d * t;
            ((-1e-9..=1.0 + 1e-9).contains(&t) && (*n - foot).length() <= tolerance)
                .then_some((t, i))
        }));
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        on.dedup_by_key(|x| x.1);
        for w in on.windows(2) {
            let (a, b) = (w[0].1, w[1].1);
            if a != b {
                net.edges.push(Edge {
                    a,
                    b,
                    length: (net.nodes[b] - net.nodes[a]).length() * stretch,
                    source: p.source,
                    entry: p.entry,
                });
            }
        }
    }
    net
}

/// The rule connections enter the network by. A network recorded under another one shows as
/// outdated, so that its connections are routed again (ADR-0238).
const ENTRY_RULE: u8 = 2;

/// The signature of the routing aids of `space` (ADR-0121): their geometry and the
/// tolerance, compared with the one recorded at the last generation.
pub fn signature(doc: &Document, space: ObjectId, tolerance: f64) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ENTRY_RULE.hash(&mut h);
    tolerance.to_bits().hash(&mut h);
    let mut aids: BTreeMap<ObjectId, Vec<u64>> = BTreeMap::new();
    for p in all_paths(doc, space, tolerance) {
        aids.entry(p.source)
            .or_default()
            .extend([p.a.x, p.a.y, p.a.z, p.b.x, p.b.y, p.b.z, p.length()].map(f64::to_bits));
    }
    aids.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Whether layout space `space`'s network is outdated (UI-012~): its aids changed since
/// the last generation, or it was never generated though it has aids.
pub fn outdated(doc: &Document, space: ObjectId, tolerance: f64) -> bool {
    let Some(o) = doc.get(space) else {
        return false;
    };
    let has_aids = !all_paths(doc, space, tolerance).is_empty();
    match o.get(SIGNATURE_KEY) {
        Some(Value::Text(s)) => *s != signature(doc, space, tolerance),
        _ => has_aids,
    }
}

/// What a layout space's network was generated from (RTE-019).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub space: ObjectId,
    pub ducts: usize,
    pub manual_paths: usize,
    /// Curves, cut-outs, clamps and the like.
    pub aids: usize,
    /// How many separate networks they form: wires do not get from one to another.
    pub networks: usize,
}

/// The report of layout space `space`'s network.
pub fn report(doc: &Document, space: ObjectId, tolerance: f64) -> Report {
    let sources = |paths: Vec<Path>| {
        let ids: std::collections::BTreeSet<ObjectId> = paths.iter().map(|p| p.source).collect();
        ids.len()
    };
    let net = network(doc, space, tolerance);
    let groups = net.components();
    let networks: std::collections::BTreeSet<usize> =
        net.edges.iter().map(|e| groups[e.a]).collect();
    Report {
        space,
        ducts: sources(duct_paths(doc, space, tolerance)),
        manual_paths: sources(manual_paths(doc, space)),
        aids: sources(crate::routing_aids3d::paths(doc, space)),
        networks: networks.len(),
    }
}

/// Generate routing path network (RTE-019): the current aids recorded.
pub fn generate(doc: &Document, space: ObjectId, tolerance: f64) -> Result<Change, String> {
    doc.get(space)
        .filter(|o| o.class == layout_space::CLASS)
        .ok_or("Open a layout space")?;
    Ok(Change::set(
        space,
        SIGNATURE_KEY,
        Value::Text(signature(doc, space, tolerance)),
    ))
}

/// Delete automatic routing paths (RTE-019): the record cleared, so the marker shows the
/// network as not generated.
pub fn delete_automatic(space: ObjectId) -> Change {
    Change::SetProp {
        id: space,
        key: SIGNATURE_KEY.into(),
        slot: 0,
        value: None,
    }
}

/// The frame of a point for drawing: at its position, Z along its direction.
pub fn point_frame(p: &Point) -> Rigid {
    let z = p.direction;
    let x0 = if z.x.abs() < 0.9 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let x = (x0 - z * x0.dot(z)).normalized();
    Rigid::from_frame(p.position, x, z.cross(x), z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::logic3d::{self as lg, Kind};
    use crate::mechanics3d::{LengthHandle, LengthKind};
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::{Model, Quat};

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    fn project() -> (Session, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        (s, root_id, space)
    }

    fn store() -> impl FnMut(&Model) -> Result<String, String> {
        let mut n = 0;
        move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        }
    }

    /// A duct's start and end on the panel's surface.
    type Run = ((f64, f64), (f64, f64));

    /// A panel with ducts from `a` to `b` (panel surface coordinates, y each).
    fn panel_with_ducts(s: &mut Session, space: ObjectId, ducts: &[Run]) -> Vec<ObjectId> {
        let mut st = store();
        let (p, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (1000.0, 1000.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = lg::of_item(&s.doc, p)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        ducts
            .iter()
            .map(|(a, b)| {
                let (d, c) = m3::length_item(
                    s.doc.get(surface).unwrap(),
                    LengthKind::WireDuct,
                    (40.0, 60.0),
                    (*a, *b),
                    LengthHandle::Center,
                    &mut st,
                )
                .unwrap();
                s.commit("duct", c).unwrap();
                d
            })
            .collect()
    }

    #[test]
    fn ducts_within_the_tolerance_join_and_beyond_it_do_not() {
        // RTE-019 AC: 4 mm apart join, 6 mm apart do not (tolerance 5).
        for (gap, joined) in [(4.0, true), (6.0, false)] {
            let (mut s, _, space) = project();
            let d = panel_with_ducts(
                &mut s,
                space,
                &[
                    ((0.0, 500.0), (300.0, 500.0)),
                    ((300.0 + gap, 500.0), (600.0, 500.0)),
                ],
            );
            let net = network(&s.doc, space, DEFAULT_TOLERANCE);
            assert_eq!(net.connects(d[0], d[1]), joined, "gap {gap}");
        }
    }

    #[test]
    fn a_duct_ending_at_the_side_of_another_joins_it() {
        // RTE-019: adjacent ducts are connected. The upright duct is 40 mm wide about
        // x = 100, so its side is at x = 120.
        for (gap, joined) in [(0.0, true), (4.0, true), (6.0, false)] {
            let (mut s, _, space) = project();
            let d = panel_with_ducts(
                &mut s,
                space,
                &[
                    ((100.0, 100.0), (100.0, 900.0)),
                    ((120.0 + gap, 300.0), (600.0, 300.0)),
                ],
            );
            let net = network(&s.doc, space, DEFAULT_TOLERANCE);
            assert_eq!(net.connects(d[0], d[1]), joined, "gap {gap}");
        }
    }

    #[test]
    fn a_manual_path_ending_on_a_snap_point_joins_the_network() {
        // RTE-013 AC: a path ending on another path's snap point is part of the network
        // after regeneration; the marker shows the change until then.
        let (mut s, _, space) = project();
        let d = panel_with_ducts(&mut s, space, &[((0.0, 500.0), (400.0, 500.0))]);
        assert!(
            outdated(&s.doc, space, DEFAULT_TOLERANCE),
            "never generated"
        );
        s.commit(
            "gen",
            vec![generate(&s.doc, space, DEFAULT_TOLERANCE).unwrap()],
        )
        .unwrap();
        assert!(!outdated(&s.doc, space, DEFAULT_TOLERANCE));
        // The duct's middle snap point, in the layout space.
        let duct = duct_paths(&s.doc, space, DEFAULT_TOLERANCE)
            .into_iter()
            .find(|p| p.source == d[0] && (p.b - p.a).length() > 100.0)
            .unwrap();
        let middle = duct.snap_points()[1];
        let path = manual_path(space, middle + v3(0.0, -300.0, 0.0), middle).unwrap();
        let free = manual_path(space, v3(0.0, 0.0, 500.0), v3(10.0, 0.0, 500.0)).unwrap();
        let (pid, fid) = (path.id, free.id);
        s.commit("path", vec![Change::Insert(path), Change::Insert(free)])
            .unwrap();
        assert!(outdated(&s.doc, space, DEFAULT_TOLERANCE));
        s.commit(
            "gen",
            vec![generate(&s.doc, space, DEFAULT_TOLERANCE).unwrap()],
        )
        .unwrap();
        let expected = Report {
            space,
            ducts: 1,
            manual_paths: 2,
            aids: 0,
            networks: 2,
        };
        assert_eq!(report(&s.doc, space, DEFAULT_TOLERANCE), expected);
        assert!(!outdated(&s.doc, space, DEFAULT_TOLERANCE));
        assert_eq!(automatic_length(s.doc.get(pid).unwrap()), 300.0);
        let net = network(&s.doc, space, DEFAULT_TOLERANCE);
        assert!(net.connects(pid, d[0]));
        assert!(!net.connects(fid, d[0]));
        // Delete automatic routing paths: not generated any more.
        s.commit("del", vec![delete_automatic(space)]).unwrap();
        assert!(outdated(&s.doc, space, DEFAULT_TOLERANCE));
        assert!(manual_path(space, middle, middle).is_err());
    }

    #[test]
    fn a_point_defined_graphically_and_a_device_routed_down_sets_the_local_flag() {
        // P3D-035 AC: define a point, edit its vector, change the routing direction to Down.
        let (mut s, _, space) = project();
        let item = p3::new_item(
            space,
            "K1",
            "",
            &Rigid {
                translation: v3(100.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            },
            "",
        );
        let id = item.id;
        s.commit("item", vec![Change::Insert(item)]).unwrap();
        let none = Completion::default();
        let c = pp::define_point(
            &s.doc,
            s.doc.get(id).unwrap(),
            "A1",
            v3(10.0, 20.0, 30.0),
            v3(0.0, 0.0, 1.0),
            &none,
        );
        s.commit("define", c).unwrap();
        let o = s.doc.get(id).unwrap();
        assert!(is_local(o));
        let pts = points(&s.doc, o, &none);
        assert_eq!(pts.len(), 1);
        assert!(close(pts[0].position, v3(110.0, 20.0, 30.0)));
        assert!(
            close(pts[0].direction, v3(0.0, 0.0, 1.0)),
            "a new row points along Z"
        );
        // X = 0.5, Z = 1: the spec's "about 26.5°" example, 26.6° off Z towards X, 63.4° off X.
        let pid = pts[0].id;
        s.commit(
            "vector",
            vec![
                Change::set(pid, VECTOR_KEYS[0], Value::Coord(0.5)),
                Change::set(pid, VECTOR_KEYS[2], Value::Coord(1.0)),
            ],
        )
        .unwrap();
        let d = points(&s.doc, s.doc.get(id).unwrap(), &none)[0].direction;
        assert!((d.z.atan2(d.x).to_degrees() - 63.43).abs() < 0.01, "{d:?}");
        s.commit(
            "down",
            set_routing_direction(&s.doc, &[id], RoutingDirection::Down, &none),
        )
        .unwrap();
        let p = &points(&s.doc, s.doc.get(id).unwrap(), &none)[0];
        assert_eq!(p.routing, RoutingDirection::Down);
        assert!(is_local(s.doc.get(id).unwrap()));
        // Unticking removes the copies.
        s.commit("unlocal", unmake_local(&s.doc, s.doc.get(id).unwrap()))
            .unwrap();
        assert!(!is_local(s.doc.get(id).unwrap()));
        assert!(points(&s.doc, s.doc.get(id).unwrap(), &none).is_empty());
    }
}
