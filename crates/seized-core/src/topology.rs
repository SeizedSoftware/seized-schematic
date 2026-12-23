//! Topology (T7.16, ADR-0110; spec CAB-040…042, CAB-048, CAB-053): routing points and
//! routing paths on topology pages, the networks connections and cables are routed through.
//!
//! Both are functions drawn without symbols: a routing point with a point for geometry, a
//! routing path with a polyline whose ends lie on end objects (routing points, topology
//! functions, interruption points). A routed object's track is the ids of the paths it
//! passes; its path types are derived from them.

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::{self, Function, Representation};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::{Lang, Value};

const AREA: &str = "general/general_special_functions/topology_routing_track/";
/// A routing point (CAB-042).
pub const ROUTING_POINT: &str = "general/general_special_functions/topology_routing_track/topology_routing_point/topology_routing_point";
/// A structure routing point (CAB-042): one identification structure and its topology
/// functions.
pub const STRUCTURE_ROUTING_POINT: &str = "general/general_special_functions/topology_routing_track/topology_routing_point/topology_structure_routing_point";
/// A routing path (CAB-041).
pub const ROUTING_PATH: &str = "general/general_special_functions/topology_routing_track/topology_routing_path/topology_routing_path";

/// A path's end objects, by id (CAB-041).
pub const SOURCE_KEY: &str = "topology_source_of_routing_path";
pub const TARGET_KEY: &str = "topology_target_of_routing_path";
/// A path's type (CAB-048): pipe, duct, platform….
pub const PATH_TYPE_KEY: &str = "topology_routing_path_type_routing_path";
/// The manual routing length (CAB-041, CAB-059); empty: the automatic one counts.
pub const LENGTH_KEY: &str = "topology_routing_length";
/// The routing length computed from the geometry (CAB-041), derived.
pub const AUTOMATIC_LENGTH_KEY: &str = "topology_routing_length_automatic";
/// A routed object's track: the ids of the paths it passes, in order (ADR-0110).
pub const TRACK_IDS_KEY: &str = "topology_routing_track_ids";
/// A routed object's track as shown (CAB-045): the DTs of the paths it passes,
/// semicolon-separated; derived from [`TRACK_IDS_KEY`].
pub const TRACK_KEY: &str = "topology_routing_track";
/// The types of the paths of a routed object's track, semicolon-separated (CAB-048),
/// derived.
pub const PATH_TYPES_KEY: &str = "topology_routing_path_types";

/// Marks a generated path (CAB-041; fill capacities leave it out).
pub const AUTOMATIC_PATH_KEY: &str = "topology_automatically_generated_routing_path";

/// The project options of the routing track output (CON-043).
pub const SUPPRESS_UNPLACED_SETTING: &str = "project.topology.suppress_unplaced_paths";
pub const POINTS_IN_TRACK_SETTING: &str = "project.topology.points_in_track";

/// The user setting opening the property dialog after inserting routing points and paths
/// (GED-051).
pub const DIALOG_SETTING: &str = "user.graphics.dialog_on_topology_insert";

/// The identities a topology function gives points of its part's pattern (CAB-060), as JSON.
pub const RENAMED_POINTS_KEY: &str = "topology_connection_point_pattern_identities";

/// How near (mm) a path's end must be to its end object.
const REACH: f64 = 1e-6;

/// Whether `o` is a routing point, structure ones included.
pub fn is_routing_point(o: &Object) -> bool {
    o.class == function::CLASS
        && matches!(
            Function(o).definition_key(),
            ROUTING_POINT | STRUCTURE_ROUTING_POINT
        )
}

/// Whether `o` is a structure routing point (CAB-042: it has the Connected structures tab).
pub fn is_structure_routing_point(o: &Object) -> bool {
    o.class == function::CLASS && Function(o).definition_key() == STRUCTURE_ROUTING_POINT
}

/// Whether `o` is a routing path.
pub fn is_path(o: &Object) -> bool {
    o.class == function::CLASS
        && Function(o).definition_key().starts_with(AREA)
        && Function(o).definition_key().contains("routing_path/")
}

/// Whether `o` is a topology function: a placed function of the topology representation
/// that is no routing point or path. A cable definition line on a topology page has no
/// topology connection point (CAB-043), so it is none either.
pub fn is_topology_function(o: &Object) -> bool {
    o.class == function::CLASS
        && Function(o).representation() == Representation::Topology
        && !is_routing_point(o)
        && !is_path(o)
        && !crate::cable::is_cable(o)
        && !crate::cable::is_shield(o)
}

/// What the topology navigator lists an object as (CAB-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NavKind {
    Path,
    Point,
    /// A topology function: a target of the network.
    Target,
}

/// How the topology navigator lists `o`, if at all (CAB-058).
pub fn nav_kind(o: &Object) -> Option<NavKind> {
    if is_path(o) {
        Some(NavKind::Path)
    } else if is_routing_point(o) {
        Some(NavKind::Point)
    } else if is_topology_function(o) {
        Some(NavKind::Target)
    } else {
        None
    }
}

/// The topology navigator's objects (CAB-058): paths, points and targets, or only those of
/// kind `only` (the predefined filters), by kind and then DT.
pub fn navigator<'a>(
    doc: &'a Document,
    only: Option<NavKind>,
    c: &Completion,
) -> Vec<(NavKind, String, &'a Object)> {
    let mut v: Vec<(NavKind, String, &Object)> = doc
        .of_class(function::CLASS)
        .filter_map(|o| Some((nav_kind(o)?, o)))
        .filter(|(k, _)| only.is_none_or(|w| w == *k))
        .map(|(k, o)| (k, crate::device_tag::shown(doc, o, c), o))
        .collect();
    v.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| {
            crate::page::NaturalKey::new(&a.1).cmp(&crate::page::NaturalKey::new(&b.1))
        })
    });
    v
}

/// Where end object `o` is: its insertion point.
pub(crate) fn anchor(o: &Object) -> Option<Point> {
    match crate::graphics::shape_of(o)? {
        Shape::Point { at } => Some(*at),
        _ => None,
    }
}

/// The end object of `page` at `p` within `reach` mm (CAB-041, CAB-053): a routing point,
/// a topology function or an interruption point; the nearest.
pub fn end_at(doc: &Document, page: ObjectId, p: Point, reach: f64) -> Option<ObjectId> {
    doc.children(page)
        .filter(|o| is_routing_point(o) || is_topology_function(o) || crate::interruption::is(o))
        .filter_map(|o| Some((o.id, anchor(o)?.distance(p))))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Gives new function `o` the topology representation (CAB-043), fixed once it is
/// inserted.
pub fn make_topology(o: &mut Object) {
    if o.class == function::CLASS {
        o.props.insert_raw(
            function::REPRESENTATION_KEY,
            0,
            Value::Int(Representation::Topology.code()),
        );
    }
}

pub(crate) fn insert_topology(
    doc: &Document,
    page: ObjectId,
    key: &str,
    shape: Shape,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (id, mut changes) = function::create(doc, page, key, tag, c)?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("function::create inserts the function first");
    };
    make_topology(o);
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
    Ok((id, changes))
}

/// The changes placing a routing point at `at` on `page` (CAB-042, CAB-053): a structure
/// routing point with `structure`.
pub fn new_routing_point(
    doc: &Document,
    page: ObjectId,
    at: Point,
    structure: bool,
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let key = if structure {
        STRUCTURE_ROUTING_POINT
    } else {
        ROUTING_POINT
    };
    insert_topology(doc, page, key, Shape::Point { at }, tag, c)
}

/// The end objects of a path drawn through `points` on `page` (CAB-041), refused without
/// one at each end, closed, or joining two networks one strip is in.
fn path_ends(
    doc: &Document,
    page: ObjectId,
    points: &[Point],
    c: &Completion,
) -> Result<(ObjectId, ObjectId), String> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Err("A routing path needs a start and an end".into());
    };
    if points.len() < 2 {
        return Err("A routing path needs a start and an end".into());
    }
    let source = end_at(doc, page, *first, REACH).ok_or(
        "A routing path starts at a routing point, a topology function or an interruption point",
    )?;
    let target = end_at(doc, page, *last, REACH).ok_or(
        "A routing path ends at a routing point, a topology function or an interruption point",
    )?;
    if source == target {
        return Err("A routing path cannot be closed".into());
    }
    match joined_network_problem(doc, source, target, c) {
        Some(problem) => Err(problem),
        None => Ok((source, target)),
    }
}

/// The changes drawing a routing path through `points` on `page` (CAB-041): both ends on
/// end objects (refused otherwise), never closed, at least two points; its ends are stored.
pub fn new_path(
    doc: &Document,
    page: ObjectId,
    points: &[Point],
    tag: &[(Block, String)],
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (source, target) = path_ends(doc, page, points, c)?;
    let shape = Shape::Polyline {
        points: points.to_vec(),
        closed: false,
        bulges: Vec::new(),
    };
    let (id, mut changes) = insert_topology(doc, page, ROUTING_PATH, shape, tag, c)?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("insert_topology inserts the function first");
    };
    o.props
        .insert_raw(SOURCE_KEY, 0, Value::Text(source.to_string()));
    o.props
        .insert_raw(TARGET_KEY, 0, Value::Text(target.to_string()));
    Ok((id, changes))
}

/// The change of parent and geometry placing `id` on `page` as `shape`.
fn placed_as(id: ObjectId, page: ObjectId, shape: Shape) -> [Change; 2] {
    [
        Change::SetParent {
            id,
            parent: Some(page),
        },
        Change::set(id, crate::graphics::GEOMETRY_KEY, Value::Shape(shape)),
    ]
}

/// The changes placing unplaced routing point or topology function `id` at `at` on `page`
/// (CAB-058, CAB-063: place > topology). The unplaced paths joining it to objects on that
/// page come with it as straight lines: a generated path has no course of its own.
pub fn place(
    doc: &Document,
    id: ObjectId,
    page: ObjectId,
    at: Point,
) -> Result<Vec<Change>, String> {
    let mut symbols = crate::topology_symbols::Symbols::of(doc, page);
    let mut out = place_showing(doc, id, page, at, &mut symbols)?;
    out.extend(symbols.library_changes(doc)?);
    Ok(out)
}

/// [`place`], with the page's symbols at hand: for placing many at once.
pub(crate) fn place_showing(
    doc: &Document,
    id: ObjectId,
    page: ObjectId,
    at: Point,
    symbols: &mut crate::topology_symbols::Symbols,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("the function no longer exists")?;
    if is_path(o) || nav_kind(o).is_none() {
        return Err("Not a routing point or topology function".into());
    }
    if Function(o).is_placed(doc) {
        return Err("The function is placed already".into());
    }
    let mut out = placed_as(id, page, Shape::Point { at }).to_vec();
    if is_topology_function(o) {
        let values = symbols.choose(Function(o).definition_key());
        out.extend(
            values
                .into_iter()
                .flatten()
                .map(|(key, value)| Change::set(id, key, value)),
        );
    }
    for p in doc
        .of_class(function::CLASS)
        .filter(|p| is_path(p) && !Function(p).is_placed(doc))
    {
        let other = match ends(p) {
            Some((a, b)) if a == id => b,
            Some((a, b)) if b == id => a,
            _ => continue,
        };
        let Some(end) = doc
            .get(other)
            .filter(|q| q.parent == Some(page))
            .and_then(anchor)
        else {
            continue;
        };
        let points = if ends(p).is_some_and(|(a, _)| a == id) {
            vec![at, end]
        } else {
            vec![end, at]
        };
        let shape = Shape::Polyline {
            points,
            closed: false,
            bulges: Vec::new(),
        };
        out.extend(placed_as(p.id, page, shape));
    }
    Ok(out)
}

/// The changes placing unplaced routing path `id` through `points` on `page` (CAB-058); it
/// joins the end objects it is drawn between.
pub fn place_path(
    doc: &Document,
    id: ObjectId,
    page: ObjectId,
    points: &[Point],
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let (source, target) = path_ends(doc, page, points, c)?;
    let shape = Shape::Polyline {
        points: points.to_vec(),
        closed: false,
        bulges: Vec::new(),
    };
    let mut out = placed_as(id, page, shape).to_vec();
    out.push(Change::set(id, SOURCE_KEY, Value::Text(source.to_string())));
    out.push(Change::set(id, TARGET_KEY, Value::Text(target.to_string())));
    Ok(out)
}

/// The changes joining placed topology function `t` to the closest routing point of its
/// page by a generated path (CAB-041), if there is one it may join.
pub(crate) fn automatic_path(doc: &Document, t: &Object, c: &Completion) -> Vec<Change> {
    let (Some(page), Some(at)) = (t.parent, anchor(t)) else {
        return Vec::new();
    };
    let nearest = doc
        .children(page)
        .filter(|o| is_routing_point(o))
        .filter_map(|o| Some((anchor(o)?, o.id)))
        .min_by(|(a, x), (b, y)| {
            a.distance(at)
                .total_cmp(&b.distance(at))
                .then_with(|| x.cmp(y))
        });
    let Some((end, point)) = nearest else {
        return Vec::new();
    };
    if joined_network_problem(doc, t.id, point, c).is_some() {
        return Vec::new();
    }
    let shape = Shape::Polyline {
        points: vec![at, end],
        closed: false,
        bulges: Vec::new(),
    };
    let Ok((_, mut changes)) = insert_topology(doc, page, ROUTING_PATH, shape, &[], c) else {
        return Vec::new();
    };
    if let Some(Change::Insert(o)) = changes.first_mut() {
        for (k, v) in [
            (SOURCE_KEY, Value::Text(t.id.to_string())),
            (TARGET_KEY, Value::Text(point.to_string())),
            (AUTOMATIC_PATH_KEY, Value::Bool(true)),
        ] {
            o.props.insert_raw(k, 0, v);
        }
    }
    changes
}

/// The snap point at the middle of path `o`'s course (CAB-041), where a drag takes hold of
/// its routing connections (CAB-056).
pub fn middle(o: &Object) -> Option<Point> {
    let Some(Shape::Polyline { points, .. }) = crate::graphics::shape_of(o) else {
        return None;
    };
    let mut left = points.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>() / 2.0;
    for w in points.windows(2) {
        let length = w[0].distance(w[1]);
        if left <= length && length > 0.0 {
            return Some(w[0] + (w[1] - w[0]) * (left / length));
        }
        left -= length;
    }
    None
}

/// The routing path within `tol` of `p` on `page`.
pub fn path_at(doc: &Document, page: ObjectId, p: Point, tol: f64) -> Option<ObjectId> {
    doc.children(page)
        .filter(|o| is_path(o))
        .find(|o| crate::graphics::shape_of(o).is_some_and(|s| s.hit(p, tol, false)))
        .map(|o| o.id)
}

/// A path's end objects (CAB-041).
pub fn ends(o: &Object) -> Option<(ObjectId, ObjectId)> {
    let id = |k: &str| o.text(k).parse().ok().map(ObjectId);
    Some((id(SOURCE_KEY)?, id(TARGET_KEY)?))
}

/// The automatic routing length of path `o` (CAB-041): its polyline's length. A page holds
/// real millimetres whatever its scale (GED-004: the scale enlarges the sheet), so this is
/// the length a dimension along the path shows.
pub fn automatic_length(o: &Object) -> Option<f64> {
    let Some(Shape::Polyline { points, .. }) = crate::graphics::shape_of(o) else {
        return None;
    };
    Some(points.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>())
}

/// Whether path `o` was generated (CAB-041, CAB-055): it joins a topology function without
/// a path of its own to a routing point.
pub fn is_automatic(o: &Object) -> bool {
    matches!(o.get(AUTOMATIC_PATH_KEY), Some(Value::Bool(true)))
}

/// The manual routing length of path or routing point `o` (CAB-059); none when empty.
pub fn manual_length(o: &Object) -> Option<f64> {
    o.get(LENGTH_KEY)
        .and_then(Value::as_dec)
        .filter(|l| *l > 0.0)
}

/// The routing length of path `o` (CAB-041): the manual one, else the automatic one. A
/// generated path only stands for being near its routing point: nothing is computed for it.
pub fn length(o: &Object) -> Option<f64> {
    manual_length(o).or_else(|| {
        if is_automatic(o) {
            Some(0.0)
        } else {
            automatic_length(o)
        }
    })
}

/// Object ids stored as text, separated by blanks.
pub(crate) fn ids(text: &str) -> Vec<ObjectId> {
    text.split_whitespace()
        .filter_map(|t| t.parse().ok().map(ObjectId))
        .collect()
}

pub(crate) fn id_text(ids: &[ObjectId]) -> String {
    ids.iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The track of routed object `o`: the paths it passes, in order.
pub fn track(o: &Object) -> Vec<ObjectId> {
    ids(o.text(TRACK_IDS_KEY))
}

/// The change giving routed object `id` the track `paths`.
pub fn set_track(id: ObjectId, paths: &[ObjectId]) -> Change {
    Change::set(id, TRACK_IDS_KEY, Value::Text(id_text(paths)))
}

/// What the shown routing track holds (CON-043).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrackOutput {
    /// Unplaced routing paths are left out.
    pub suppress_unplaced: bool,
    /// Routing points with a length of their own are shown between the paths.
    pub points: bool,
}

impl TrackOutput {
    pub fn from_settings(s: &crate::settings::Settings) -> TrackOutput {
        TrackOutput {
            suppress_unplaced: s.bool(SUPPRESS_UNPLACED_SETTING),
            points: s.bool(POINTS_IN_TRACK_SETTING),
        }
    }
}

/// The routing point a partial routing path sits on (CAB-047).
pub(crate) fn point_under(doc: &Document, partial: &Object) -> Option<ObjectId> {
    let at = anchor(partial)?;
    doc.children(partial.parent?)
        .filter(|r| is_routing_point(r))
        .find(|r| anchor(r).is_some_and(|q| q.distance(at) < REACH))
        .map(|r| r.id)
}

/// The other partial routing path of `o`'s pair (CAB-047): exactly two share a DT.
pub(crate) fn partial_partner<'a>(
    doc: &'a Document,
    o: &Object,
    c: &Completion,
) -> Option<&'a Object> {
    let key = Function(o).device_key(c);
    if key.is_empty() {
        return None;
    }
    let mut others = doc.of_class(function::CLASS).filter(|p| {
        p.id != o.id && crate::routing::is_partial(p) && Function(p).device_key(c) == key
    });
    let first = others.next()?;
    others.next().is_none().then_some(first)
}

/// The two objects path `o` joins: its ends, or the routing points its pair of partial
/// paths sits on.
fn joins(doc: &Document, o: &Object, c: &Completion) -> Vec<ObjectId> {
    if crate::routing::is_partial(o) {
        return [Some(o), partial_partner(doc, o, c)]
            .into_iter()
            .flatten()
            .filter_map(|p| point_under(doc, p))
            .collect();
    }
    ends(o).map_or_else(Vec::new, |(a, b)| vec![a, b])
}

/// The track of routed object `o` as shown (CAB-045): its paths' DTs, semicolon-separated,
/// with what `out` leaves out and adds (CON-043). A path passed there and back, to a
/// splicer beside the track, is named once.
pub fn track_text(doc: &Document, o: &Object, c: &Completion, out: TrackOutput) -> String {
    let paths: Vec<&Object> = track(o).into_iter().filter_map(|id| doc.get(id)).collect();
    let mut shown: Vec<ObjectId> = Vec::new();
    for (k, p) in paths.iter().enumerate() {
        if shown.last() != Some(&p.id) && !(out.suppress_unplaced && !Function(p).is_placed(doc)) {
            shown.push(p.id);
        }
        let Some(next) = paths.get(k + 1).filter(|n| out.points && n.id != p.id) else {
            continue;
        };
        let following = joins(doc, next, c);
        shown.extend(joins(doc, p, c).into_iter().find(|n| {
            following.contains(n)
                && doc
                    .get(*n)
                    .is_some_and(|q| is_routing_point(q) && manual_length(q).is_some())
        }));
    }
    shown
        .into_iter()
        .filter_map(|id| doc.get(id))
        .map(|p| crate::device_tag::shown(doc, p, c))
        // Generated paths have no DT of their own.
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(";")
}

/// The path types entered on the project's paths in `lang` (CAB-048: a type entered once
/// is offered on the others), in natural order.
pub fn path_types_in_use(doc: &Document, lang: &Lang, source: &Lang) -> Vec<String> {
    let mut v: Vec<String> = doc
        .of_class(function::CLASS)
        .filter(|o| is_path(o))
        .map(|o| path_type(o, lang, source).to_string())
        .filter(|t| !t.is_empty())
        .collect();
    v.sort_by(|a, b| crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b)));
    v.dedup();
    v
}

/// The type of path `o` in `lang` (CAB-048: multilingual), its source language `source`
/// standing in.
pub fn path_type<'a>(o: &'a Object, lang: &Lang, source: &Lang) -> &'a str {
    match o.get(PATH_TYPE_KEY) {
        Some(Value::MlText(m)) => m.get(lang, source).unwrap_or("").trim(),
        Some(Value::Text(t)) => t.trim(),
        _ => "",
    }
}

/// The path types of routed object `o` (CAB-048) in `lang`: the types of its track's
/// paths in order, semicolon-separated, a type once where consecutive paths share it;
/// paths without a type are left out.
pub fn path_types(doc: &Document, o: &Object, lang: &Lang, source: &Lang) -> String {
    let mut out: Vec<&str> = Vec::new();
    for p in track(o).into_iter().filter_map(|id| doc.get(id)) {
        let t = path_type(p, lang, source);
        if !t.is_empty() && out.last() != Some(&t) {
            out.push(t);
        }
    }
    out.join(";")
}

// Topology functions (T7.17; CAB-043, CAB-044, CAB-051, CAB-060).

/// The terminal strip definition: a strip's topology function (CAB-043: only strips, not
/// single terminals, are topology functions).
const STRIP_DEFINITION: &str = "electrical_engineering/terminals_and_plugs/terminal_strip_definition/terminal_strip_definition/terminal_strip_definition";

/// A topology function's local connection point pattern, as JSON (CAB-060); absent: the
/// part's pattern is read.
pub const LOCAL_PATTERN_KEY: &str = "topology_local_connection_point_pattern";

/// One point of a connection point pattern (CAB-051, CAB-060). Designation, plug
/// designation, bus interface name, level and internal/external index identify it; the rest
/// locates and describes it.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PatternPoint {
    pub designation: String,
    pub plug: String,
    pub bus: String,
    pub level: i64,
    /// 1 internal, 2 external; 0 for either.
    pub index: i64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// The additional length (mm) this point adds to a routed connection.
    pub extra: f64,
    /// The routing direction, by the code of [`crate::routing3d::RoutingDirection`].
    pub direction: i64,
    /// The direction a wire leaves the point in.
    pub vector: [f64; 3],
    /// The connection category, by its code.
    pub category: i64,
    /// The connection dimension: a bolt diameter or a thread, such as M3 or G1/8.
    pub dimension: String,
    /// Cross-sections (mm²) and AWG sizes the point takes; empty: any.
    pub min_cross_section: Option<f64>,
    pub max_cross_section: Option<f64>,
    pub min_awg: String,
    pub max_awg: String,
    pub max_connections: i64,
    pub dual_sleeve: bool,
    /// The wire termination processing, by the code of [`crate::wiring3d::Termination`].
    pub termination: i64,
}

impl PatternPoint {
    fn owned_identity(&self) -> Identity {
        let (d, p, b, l, i) = self.identity();
        (d.into(), p.into(), b.into(), l, i)
    }

    fn set_identity(&mut self, to: Identity) {
        (
            self.designation,
            self.plug,
            self.bus,
            self.level,
            self.index,
        ) = to;
    }

    /// What identifies the point: equal identities are the same point (CAB-060).
    pub fn identity(&self) -> (&str, &str, &str, i64, i64) {
        (
            &self.designation,
            &self.plug,
            &self.bus,
            self.level,
            self.index,
        )
    }

    /// The distance from the device's entry point: X + Y + Z, rectangular wiring (CAB-049).
    pub fn offset(&self) -> f64 {
        self.x.abs() + self.y.abs() + self.z.abs()
    }
}

/// Which pattern point a connection's end wants (CAB-051): a function's connection point,
/// or a terminal's side.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wanted {
    pub designation: String,
    pub plug: String,
    pub level: i64,
    pub index: i64,
}

impl Wanted {
    /// Connection point `point` of function `f`. A terminal is wanted by its designation,
    /// level and side; without a designation its side alone tells its points apart (CAB-043).
    pub fn of(doc: &Document, f: &Object, point: usize) -> Wanted {
        let terminal = crate::terminal::is_terminal(f);
        let index = if terminal {
            crate::terminal::internal_sides(doc, f)
                .get(point.wrapping_sub(1))
                .map_or(0, |internal| if *internal { 1 } else { 2 })
        } else {
            0
        };
        Wanted {
            designation: crate::routing::designation(f, point),
            plug: String::new(),
            level: if terminal {
                crate::terminal::level(f)
            } else {
                0
            },
            index,
        }
    }

    /// How well `p` is the wanted point: none when it is another one. What a pattern point
    /// leaves open (level or side 0) fits any.
    fn fit(&self, p: &PatternPoint) -> Option<usize> {
        if p.designation != self.designation {
            return None;
        }
        [(p.level, self.level), (p.index, self.index)]
            .into_iter()
            .map(|(a, b)| match (a, b) {
                _ if a == b => Some(1),
                (0, _) | (_, 0) => Some(0),
                _ => None,
            })
            .sum()
    }

    /// The point of `rows` this asks for: the best fitting one the function has.
    pub fn find<'a>(&self, rows: &'a [(PatternPoint, Status)]) -> Option<&'a PatternPoint> {
        rows.iter()
            .filter(|(_, s)| *s != Status::PartOnly)
            .filter_map(|(p, _)| Some((self.fit(p)?, p)))
            // The first of equal ones: a pattern's order is the user's.
            .rev()
            .max_by_key(|(k, _)| *k)
            .map(|(_, p)| p)
    }

    /// The point made for it where the pattern has none (CAB-046, CAB-051): at (0,0,0).
    pub fn point(&self) -> PatternPoint {
        PatternPoint {
            designation: self.designation.clone(),
            plug: self.plug.clone(),
            level: self.level,
            index: self.index,
            ..Default::default()
        }
    }
}

/// How a row of a local pattern stands to the part's (CAB-060).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// As the part defines it.
    Unchanged,
    /// Defined on the part, not on the function.
    PartOnly,
    /// Defined on the function, not on the part.
    FunctionOnly,
}

/// The network routing path, point or topology function `start` belongs to (ADR-0110): all
/// that paths join it to, it included.
pub fn network(doc: &Document, start: ObjectId) -> std::collections::BTreeSet<ObjectId> {
    let edges: Vec<(ObjectId, ObjectId, ObjectId)> = doc
        .of_class(function::CLASS)
        .filter(|o| is_path(o))
        .filter_map(|o| ends(o).map(|(a, b)| (o.id, a, b)))
        .collect();
    network_over(&edges, start)
}

fn network_over(
    edges: &[(ObjectId, ObjectId, ObjectId)],
    start: ObjectId,
) -> std::collections::BTreeSet<ObjectId> {
    let mut seen = std::collections::BTreeSet::from([start]);
    let mut todo = vec![start];
    while let Some(n) = todo.pop() {
        for (p, a, b) in edges {
            let joined: &[ObjectId] = if n == *p {
                &[*a, *b]
            } else if n == *a {
                &[*p, *b]
            } else if n == *b {
                &[*p, *a]
            } else {
                &[]
            };
            for j in joined {
                if seen.insert(*j) {
                    todo.push(*j);
                }
            }
        }
    }
    seen
}

/// Why joining `a` and `b` by a new path would be refused (CAB-043): the network it makes
/// holds two topology functions of one device, a terminal strip placed twice in it.
fn joined_network_problem(
    doc: &Document,
    a: ObjectId,
    b: ObjectId,
    c: &Completion,
) -> Option<String> {
    let mut edges: Vec<(ObjectId, ObjectId, ObjectId)> = doc
        .of_class(function::CLASS)
        .filter(|o| is_path(o))
        .filter_map(|o| ends(o).map(|(x, y)| (o.id, x, y)))
        .collect();
    // The new path, by a placeholder id of its own.
    edges.push((ObjectId::new(), a, b));
    // Each plug definition of a plug has a topology function of its own (CAB-043).
    let mut seen: std::collections::BTreeSet<(String, Option<crate::plug::PinEnd>)> =
        Default::default();
    for id in network_over(&edges, a) {
        let Some(o) = doc.get(id).filter(|o| is_topology_function(o)) else {
            continue;
        };
        let key = Function(o).device_key(c);
        if key.is_empty() {
            continue;
        }
        let end = crate::plug::is_plug_definition(o).then(|| crate::plug::gender(o));
        if !seen.insert((key, end)) {
            return Some(format!(
                "{} is placed in this network already: a device appears once per network",
                crate::device_tag::shown(doc, o, c)
            ));
        }
    }
    None
}

/// The definition of the topology function standing for function `o` (CAB-043): a
/// terminal's strip for a terminal, a pin's plug definition for a pin, its own otherwise.
pub fn topology_definition(o: &Object) -> String {
    if crate::terminal::is_terminal(o) {
        STRIP_DEFINITION.into()
    } else if let Some(d) = crate::plug::is_pin(o)
        .then(|| crate::plug::plug_definition_of(crate::plug::end(o)))
        .flatten()
    {
        d
    } else {
        Function(o).definition_key().to_string()
    }
}

/// Whether topology function `t` is a terminal strip's: a strip may stand in several
/// networks (CAB-043).
pub fn is_strip(t: &Object) -> bool {
    crate::terminal::is_strip_definition(t)
}

/// Whether topology function `t` stands for function `f` of its device (CAB-043): of a
/// plug, only the one of the plug definition whose pins it holds.
pub fn stands_for(t: &Object, f: &Object) -> bool {
    use crate::plug;
    if !plug::is_plug_definition(t) || !(plug::is_pin(f) || plug::is_plug_definition(f)) {
        return true;
    }
    let end = if plug::is_pin(f) {
        plug::end(f)
    } else {
        plug::gender(f)
    };
    let mine = plug::gender(t);
    mine == end || mine == plug::PinEnd::Combined || end == plug::PinEnd::Combined
}

/// The changes making function `source`'s topology function at `at` on `page` (CAB-044):
/// a new function of `source`'s device, its DT and its topology definition, of the topology
/// representation, with the topology symbol of its category for the page's scale at its
/// topology connection point. Refused where
/// the device has a topology function already, unless it is a terminal strip (CAB-043: a
/// strip may be in several networks).
pub fn new_topology_function(
    doc: &Document,
    page: ObjectId,
    source: ObjectId,
    at: Point,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let o = doc.get(source).ok_or("the function no longer exists")?;
    if o.class != function::CLASS {
        return Err("Only functions have topology functions".into());
    }
    let definition = topology_definition(o);
    let strip = definition == STRIP_DEFINITION;
    let key = Function(o).device_key(c);
    let taken = doc
        .of_class(function::CLASS)
        .filter(|f| is_topology_function(f) && stands_for(f, o))
        .any(|f| !key.is_empty() && Function(f).device_key(c) == key);
    if taken && !strip {
        return Err(format!(
            "{} has a topology function already: one per device",
            crate::device_tag::shown(doc, o, c)
        ));
    }
    let tag = crate::device_tag::blocks_of(o);
    let (id, mut changes) = insert_topology(doc, page, &definition, Shape::Point { at }, &tag, c)?;
    if let Some(Change::Insert(o)) = changes.first_mut() {
        let mut symbols = crate::topology_symbols::Symbols::of(doc, page);
        show_symbol(o, &mut symbols);
        changes.extend(symbols.library_changes(doc)?);
    }
    Ok((id, changes))
}

/// Gives new topology function `o` its symbol (CAB-043); without one the program marks it with a square.
pub(crate) fn show_symbol(o: &mut Object, symbols: &mut crate::topology_symbols::Symbols) {
    let values = symbols.choose(Function(o).definition_key());
    for (key, value) in values.into_iter().flatten() {
        o.props.insert_raw(key, 0, value);
    }
}

/// The changes giving function `f` an unplaced topology function (CAB-055, CAB-058).
pub fn new_unplaced_topology_function(
    doc: &Document,
    root: ObjectId,
    f: ObjectId,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let f = doc.get(f).ok_or("the function no longer exists")?;
    let tag = crate::device_tag::blocks_of(f);
    let (id, mut changes) = function::create(doc, root, &topology_definition(f), &tag, c)?;
    if let Some(Change::Insert(o)) = changes.first_mut() {
        make_topology(o);
    }
    Ok((id, changes))
}

/// The local pattern stored on topology function `o`, if it has one (CAB-060).
pub fn local_pattern(o: &Object) -> Option<Vec<PatternPoint>> {
    let text = o.text(LOCAL_PATTERN_KEY);
    (!text.is_empty())
        .then(|| serde_json::from_str(text).ok())
        .flatten()
}

/// The change storing `points` as `id`'s local pattern, or removing it with `None`.
pub fn set_local_pattern(id: ObjectId, points: Option<&[PatternPoint]>) -> Change {
    Change::SetProp {
        id,
        key: LOCAL_PATTERN_KEY.into(),
        slot: 0,
        value: points
            .map(|p| Value::Text(serde_json::to_string(p).expect("pattern points serialize"))),
    }
}

/// What tells a pattern point from another: its designation, plug designation, bus
/// interface, level and internal/external index (CAB-060).
type Identity = (String, String, String, i64, i64);

/// The changed identities of the part's points at `o` (CAB-060: with the part's pattern
/// only the identifying fields are edited): the part's own and what stands for it here.
fn renamed_points(o: &Object) -> Vec<(Identity, Identity)> {
    serde_json::from_str(o.text(RENAMED_POINTS_KEY)).unwrap_or_default()
}

/// The change storing the identities `rows` have that differ from the part's points, taken
/// in the part's order.
pub fn set_renamed_points(
    doc: &Document,
    o: &Object,
    rows: &[PatternPoint],
    c: &Completion,
) -> Option<Change> {
    let renamed: Vec<(Identity, Identity)> = part_pattern(doc, o, c)
        .iter()
        .zip(rows)
        .filter(|(part, row)| part.identity() != row.identity())
        .map(|(part, row)| (part.owned_identity(), row.owned_identity()))
        .collect();
    (renamed != renamed_points(o)).then(|| Change::SetProp {
        id: o.id,
        key: RENAMED_POINTS_KEY.into(),
        slot: 0,
        value: (!renamed.is_empty())
            .then(|| Value::Text(serde_json::to_string(&renamed).expect("texts serialize"))),
    })
}

fn num(o: &Object, k: &str) -> f64 {
    match o.get(k) {
        Some(Value::Dec(d) | Value::Coord(d)) => *d,
        Some(Value::Int(i)) => *i as f64,
        Some(Value::Text(t)) => t.replace(',', ".").trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Pattern point `p` of the parts, with the pattern's default additional length standing in
/// for its own (CAB-051: only one additional length counts, the point's own first).
fn point_of(p: &Object, default_extra: f64) -> PatternPoint {
    use crate::part_data as pd;
    let n = |k: &str| num(p, k);
    let limit = |k: &str| p.get(k).map(|_| n(k)).filter(|v| *v > 0.0);
    let own = n("cpp_point.additional_length");
    PatternPoint {
        designation: p.text(pd::POINT_DESIGNATION_KEY).to_string(),
        plug: p.text("cpp_point.plug_designation").to_string(),
        bus: p.text("cpp_point.bus_interface_name").to_string(),
        level: n("cpp_point.level") as i64,
        index: n("cpp_point.internal_external_index") as i64,
        x: n("cpp_point.x_position"),
        y: n("cpp_point.y_position"),
        z: n("cpp_point.z_position"),
        extra: if own > 0.0 { own } else { default_extra },
        direction: n(crate::routing3d::ROUTING_DIRECTION_KEY) as i64,
        vector: [
            n("cpp_point.x_vector"),
            n("cpp_point.y_vector"),
            n("cpp_point.z_vector"),
        ],
        category: n("cpp_point.connection_category") as i64,
        dimension: match p.get("cpp_point.connection_dimension") {
            Some(Value::Text(t)) => t.clone(),
            Some(_) if n("cpp_point.connection_dimension") > 0.0 => {
                format!("{}", n("cpp_point.connection_dimension"))
            }
            _ => String::new(),
        },
        min_cross_section: limit(crate::wiring3d::POINT_MIN_KEY),
        max_cross_section: limit(crate::wiring3d::POINT_MAX_KEY),
        min_awg: p.text("cpp_point.min_awg").to_string(),
        max_awg: p.text("cpp_point.max_awg").to_string(),
        max_connections: n("cpp_point.max_number_of_connections") as i64,
        dual_sleeve: matches!(
            p.get("cpp_point.dual_sleeve_prescribed"),
            Some(Value::Bool(true))
        ),
        termination: n(crate::wiring3d::POINT_TERMINATION_KEY) as i64,
    }
}

/// The parts of topology function `o`'s device in the project.
fn parts_of<'a>(doc: &'a Document, o: &Object, c: &Completion) -> Vec<&'a Object> {
    function::device_of(doc, o.id, c)
        .iter()
        .flat_map(|f| crate::part_reference::references(doc, *f))
        .filter_map(|r| {
            crate::parts::find(
                doc,
                r.text(crate::part_reference::NUMBER_KEY),
                r.text(crate::part_reference::VARIANT_KEY),
            )
        })
        .collect()
}

/// The pattern of the part of topology function `o`'s device (CAB-051): the connection
/// point pattern named at the first part of the device that has one in the project, else
/// the connection points of the parts' function templates, which have no positions.
pub fn part_pattern(doc: &Document, o: &Object, c: &Completion) -> Vec<PatternPoint> {
    use crate::part_data as pd;
    let parts = parts_of(doc, o, c);
    if let Some(pattern) = parts
        .iter()
        .find_map(|part| pd::pattern(doc, part.text(pd::PATTERN_KEY)))
    {
        let default_extra = num(pattern, "cpp.additional_length");
        return pd::points(doc, pattern.id)
            .into_iter()
            .map(|p| point_of(p, default_extra))
            .collect();
    }
    let mut out: Vec<PatternPoint> = Vec::new();
    for t in parts
        .iter()
        .flat_map(|part| crate::function_template::templates(doc, part.id))
    {
        for (_, designation) in crate::function_template::designations(t) {
            let p = PatternPoint {
                designation: designation.to_string(),
                level: num(t, crate::function_template::LEVEL_KEY) as i64,
                ..Default::default()
            };
            if !out.iter().any(|q| q.identity() == p.identity()) {
                out.push(p);
            }
        }
    }
    out
}

/// The additional length a point has that the part's pattern does not define (CAB-051):
/// the pattern's default.
pub fn default_extra(doc: &Document, o: &Object, c: &Completion) -> f64 {
    use crate::part_data as pd;
    parts_of(doc, o, c)
        .iter()
        .find_map(|part| pd::pattern(doc, part.text(pd::PATTERN_KEY)))
        .map_or(0.0, |p| num(p, "cpp.additional_length"))
}

/// Points generated from the device's other functions (CAB-051): one per connection point
/// designation, at (0,0,0).
pub fn generated_pattern(doc: &Document, o: &Object, c: &Completion) -> Vec<PatternPoint> {
    let mut out: Vec<PatternPoint> = Vec::new();
    for f in function::device_of(doc, o.id, c)
        .into_iter()
        .filter(|f| *f != o.id)
        .filter_map(|f| doc.get(f))
        // The pins of a plug are in the pattern of their plug definition (CAB-043).
        .filter(|f| !is_topology_function(f) && stands_for(o, f))
    {
        // A strip's terminals by their designations and levels; other functions by their
        // connection point designations.
        let designations: Vec<String> = if crate::terminal::is_terminal(f) {
            vec![crate::terminal::designation(f).to_string()]
        } else {
            (1..=Function(f).point_count())
                .filter_map(|n| {
                    f.props
                        .get(crate::symbol::POINT_DESIGNATION, n as u16)
                        .and_then(Value::as_text)
                        .map(str::to_string)
                })
                .collect()
        };
        for d in designations.into_iter().filter(|d| !d.is_empty()) {
            let p = PatternPoint {
                designation: d,
                level: crate::terminal::level(f),
                ..Default::default()
            };
            if !out.iter().any(|q| q.identity() == p.identity()) {
                out.push(p);
            }
        }
    }
    out
}

/// The connection point pattern of topology function `o` (CAB-051, CAB-060) with each row's
/// status: the local pattern compared with the part's, else the part's, else points
/// generated from the device's functions.
pub fn pattern(doc: &Document, o: &Object, c: &Completion) -> Vec<(PatternPoint, Status)> {
    let part = part_pattern(doc, o, c);
    let Some(local) = local_pattern(o) else {
        if part.is_empty() {
            return generated_pattern(doc, o, c)
                .into_iter()
                .map(|p| (p, Status::Unchanged))
                .collect();
        }
        let renamed = renamed_points(o);
        // A renamed point is one of the function's own, and the part's stays unmatched.
        let (mut out, mut left) = (Vec::new(), Vec::new());
        for p in part {
            let own = p.owned_identity();
            match renamed.iter().find(|(from, _)| *from == own) {
                Some((_, to)) => {
                    let mut here = p.clone();
                    here.set_identity(to.clone());
                    out.push((here, Status::FunctionOnly));
                    left.push((p, Status::PartOnly));
                }
                None => out.push((p, Status::Unchanged)),
            }
        }
        out.extend(left);
        return out;
    };
    let mut out: Vec<(PatternPoint, Status)> = local
        .into_iter()
        .map(|p| {
            let status = if part.is_empty() || part.iter().any(|q| q.identity() == p.identity()) {
                Status::Unchanged
            } else {
                Status::FunctionOnly
            };
            (p, status)
        })
        .collect();
    for q in &part {
        if !out.iter().any(|(p, _)| p.identity() == q.identity()) {
            out.push((q.clone(), Status::PartOnly));
        }
    }
    out
}

/// "Update connection point pattern" (CAB-060): the part's pattern with the points generated
/// from the device's functions, matching ones merged into one row.
pub fn updated_pattern(doc: &Document, o: &Object, c: &Completion) -> Vec<PatternPoint> {
    let mut out = part_pattern(doc, o, c);
    for p in generated_pattern(doc, o, c) {
        if !out.iter().any(|q| q.designation == p.designation) {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the pattern of `o` places connection point `designation`.
    fn point_position(doc: &Document, o: &Object, designation: &str, c: &Completion) -> [f64; 3] {
        let wanted = Wanted {
            designation: designation.into(),
            ..Default::default()
        };
        wanted
            .find(&pattern(doc, o, c))
            .map_or([0.0; 3], |p| [p.x, p.y, p.z])
    }
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use crate::value::MlText;

    fn fixture() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        page.props
            .insert_raw("page_type", 0, Value::Text("topology".into()));
        let id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, id)
    }

    fn tag(dt: &str) -> Vec<(Block, String)> {
        vec![(Block::Device, dt.into())]
    }

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn the_definitions_are_the_library_s() {
        let lib = crate::function_definitions::library();
        for k in [ROUTING_POINT, STRUCTURE_ROUTING_POINT, ROUTING_PATH] {
            assert!(lib.get(k).is_some(), "{k}");
        }
    }

    #[test]
    fn a_path_runs_between_end_objects() {
        // CAB-041 acceptance: a path through three vertices ending on empty area is
        // refused; between two routing points it is drawn, its ends stored; CAB-042: a
        // structure routing point by its definition.
        let (mut s, page) = fixture();
        let c = Completion::default();
        let point = |s: &mut Session, at: Point, structure: bool, dt: &str| {
            let (id, ch) = new_routing_point(&s.doc, page, at, structure, &tag(dt), &c).unwrap();
            s.commit("rp", ch).unwrap();
            id
        };
        let a = point(&mut s, pt(0.0, 0.0), false, "RP1");
        let b = point(&mut s, pt(100.0, 50.0), true, "RP2");
        assert!(!is_structure_routing_point(s.doc.get(a).unwrap()));
        assert!(is_structure_routing_point(s.doc.get(b).unwrap()));
        let through = [pt(0.0, 0.0), pt(50.0, 0.0), pt(50.0, 50.0)];
        let e = new_path(&s.doc, page, &through, &tag("W1"), &c).unwrap_err();
        assert!(e.contains("ends at"), "{e}");
        let e = new_path(
            &s.doc,
            page,
            &[pt(1.0, 1.0), pt(100.0, 50.0)],
            &tag("W1"),
            &c,
        )
        .unwrap_err();
        assert!(e.contains("starts at"), "{e}");
        assert!(
            new_path(
                &s.doc,
                page,
                &[pt(0.0, 0.0), pt(9.0, 0.0), pt(0.0, 0.0)],
                &tag("W1"),
                &c
            )
            .is_err(),
            "closed"
        );
        let (p, ch) = new_path(
            &s.doc,
            page,
            &[pt(0.0, 0.0), pt(50.0, 0.0), pt(100.0, 50.0)],
            &tag("W1"),
            &c,
        )
        .unwrap();
        s.commit("path", ch).unwrap();
        let o = s.doc.get(p).unwrap();
        assert!(is_path(o) && !is_routing_point(o));
        assert_eq!(Function(o).representation(), Representation::Topology);
        assert_eq!(ends(o), Some((a, b)));
        let auto = 50.0 + 50.0f64.hypot(50.0);
        assert!((length(o).unwrap() - auto).abs() < 1e-9);
        // A manual length counts instead. The page scale leaves the automatic one: a page of
        // 1:10 is ten times as large, its millimetres are the same.
        s.commit("len", vec![Change::set(p, LENGTH_KEY, Value::Dec(3000.0))])
            .unwrap();
        assert_eq!(length(s.doc.get(p).unwrap()), Some(3000.0));
        s.commit("scale", vec![Change::set(page, "scale", Value::Dec(10.0))])
            .unwrap();
        let a10 = automatic_length(s.doc.get(p).unwrap()).unwrap();
        assert!((a10 - auto).abs() < 1e-9);
    }

    #[test]
    fn routed_objects_list_their_path_types() {
        // CAB-048 acceptance: a connection through a duct then a platform shows
        // "duct;platform".
        let (mut s, page) = fixture();
        let c = Completion::default();
        let mut ids = Vec::new();
        for (k, x) in [0.0, 100.0, 200.0, 300.0].into_iter().enumerate() {
            let (id, ch) =
                new_routing_point(&s.doc, page, pt(x, 0.0), false, &tag(&format!("RP{k}")), &c)
                    .unwrap();
            s.commit("rp", ch).unwrap();
            ids.push(id);
        }
        let mut paths = Vec::new();
        for (k, kind) in ["duct", "duct", "platform"].into_iter().enumerate() {
            let x = k as f64 * 100.0;
            let (id, ch) = new_path(
                &s.doc,
                page,
                &[pt(x, 0.0), pt(x + 100.0, 0.0)],
                &tag("W"),
                &c,
            )
            .unwrap();
            s.commit("p", ch).unwrap();
            let ml = MlText::single(Lang::new("en"), kind);
            s.commit("t", vec![Change::set(id, PATH_TYPE_KEY, Value::MlText(ml))])
                .unwrap();
            paths.push(id);
        }
        let mut wire = Object::new(crate::connection::CLASS);
        let w = wire.id;
        wire.parent = Some(page);
        s.commit("w", vec![Change::Insert(wire), set_track(w, &paths)])
            .unwrap();
        let o = s.doc.get(w).unwrap();
        assert_eq!(track(o), paths);
        let en = Lang::new("en");
        assert_eq!(path_types(&s.doc, o, &en, &en), "duct;platform");
    }

    const CONTACTOR: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    /// An unplaced function of `key` with DT `dt` under the project, designations `points`.
    fn function_of(s: &mut Session, key: &str, dt: &str, points: &[&str]) -> ObjectId {
        let root = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let (id, mut ch) =
            function::create(&s.doc, root, key, &tag(dt), &Completion::default()).unwrap();
        if let Some(Change::Insert(o)) = ch.first_mut() {
            for (n, d) in points.iter().enumerate() {
                o.props.insert_raw(
                    crate::symbol::POINT_DESIGNATION,
                    n as u16 + 1,
                    Value::Text((*d).into()),
                );
            }
        }
        s.commit("f", ch).unwrap();
        id
    }

    fn terminal_key() -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == crate::function_definitions::ReportRole::Terminal
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone()
    }

    #[test]
    fn a_device_has_one_topology_function_a_strip_one_per_network() {
        // CAB-044 acceptance: a multi-line contactor becomes a topology function of its
        // device (its DT, its definition); a second one is refused. CAB-043 acceptance: a
        // terminal strip placed twice in one network is refused; in two networks it gets
        // two topology functions, each with its own pattern.
        let (mut s, page) = fixture();
        let c = Completion::default();
        assert!(lib_has(STRIP_DEFINITION));
        let k1 = function_of(&mut s, CONTACTOR, "K1", &["A1", "A2"]);
        let (t, ch) = new_topology_function(&s.doc, page, k1, pt(100.0, 100.0), &c).unwrap();
        s.commit("t", ch).unwrap();
        let o = s.doc.get(t).unwrap();
        assert!(is_topology_function(o));
        assert_eq!(Function(o).definition_key(), CONTACTOR);
        assert_eq!(Function(o).block(Block::Device), "K1");
        assert_eq!(
            function::device_of(&s.doc, k1, &c).len(),
            2,
            "one device: the multi-line function and its topology function"
        );
        let e = new_topology_function(&s.doc, page, k1, pt(150.0, 100.0), &c).unwrap_err();
        assert!(e.contains("one per device"), "{e}");
        // Strip X1 of terminals 1 and 2: they become topology functions of the strip.
        let mut x1 = None;
        for d in ["1", "2"] {
            let id = function_of(&mut s, &terminal_key(), "X1", &[]);
            s.commit(
                "d",
                vec![Change::set(
                    id,
                    crate::terminal::DESIGNATION_KEY,
                    Value::Text(d.into()),
                )],
            )
            .unwrap();
            x1.get_or_insert(id);
        }
        let x1 = x1.unwrap();
        let mut strips = Vec::new();
        for x in [0.0, 200.0] {
            let (id, ch) = new_topology_function(&s.doc, page, x1, pt(x, 0.0), &c).unwrap();
            s.commit("x", ch).unwrap();
            assert_eq!(
                Function(s.doc.get(id).unwrap()).definition_key(),
                STRIP_DEFINITION
            );
            strips.push(id);
        }
        let (rp, ch) =
            new_routing_point(&s.doc, page, pt(100.0, 0.0), false, &tag("RP1"), &c).unwrap();
        s.commit("rp", ch).unwrap();
        let (_, ch) =
            new_path(&s.doc, page, &[pt(0.0, 0.0), pt(100.0, 0.0)], &tag("W"), &c).unwrap();
        s.commit("p", ch).unwrap();
        let e = new_path(
            &s.doc,
            page,
            &[pt(100.0, 0.0), pt(200.0, 0.0)],
            &tag("W"),
            &c,
        )
        .unwrap_err();
        assert!(e.contains("once per network"), "{e}");
        // In another network the second strip function is fine.
        let (_, ch) =
            new_routing_point(&s.doc, page, pt(300.0, 0.0), false, &tag("RP2"), &c).unwrap();
        s.commit("rp2", ch).unwrap();
        let (_, ch) = new_path(
            &s.doc,
            page,
            &[pt(200.0, 0.0), pt(300.0, 0.0)],
            &tag("W"),
            &c,
        )
        .unwrap();
        s.commit("p2", ch).unwrap();
        assert!(network(&s.doc, strips[0]).contains(&rp));
        assert!(!network(&s.doc, strips[0]).contains(&strips[1]));
        // Each has its pattern, generated from the strip's terminals.
        for id in &strips {
            let p = pattern(&s.doc, s.doc.get(*id).unwrap(), &c);
            let names: Vec<&str> = p.iter().map(|(p, _)| p.designation.as_str()).collect();
            assert_eq!(names, ["1", "2"]);
        }
    }

    fn lib_has(key: &str) -> bool {
        crate::function_definitions::library().get(key).is_some()
    }

    #[test]
    fn patterns_locate_points_and_show_their_status() {
        // CAB-051 acceptance: a terminal without coordinates routes at (0,0,0); a point of
        // the part's pattern at its position. CAB-060 acceptance: a part-derived row whose
        // plug designation changes gives two rows of differing status.
        let (mut s, page) = fixture();
        let c = Completion::default();
        let root = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let (pat, ch) = crate::part_data::new_pattern(&s.doc, root);
        s.commit("pattern", vec![ch]).unwrap();
        let (pt1, ch) = crate::part_data::add_point(&s.doc, pat, "A1");
        s.commit("point", vec![ch]).unwrap();
        s.commit(
            "pos",
            vec![
                Change::set(pt1, "cpp_point.x_position", Value::Coord(10.0)),
                Change::set(pt1, "cpp_point.y_position", Value::Coord(20.0)),
                Change::set(pt1, "cpp_point.plug_designation", Value::Text("X".into())),
            ],
        )
        .unwrap();
        let name = s
            .doc
            .get(pat)
            .unwrap()
            .text(crate::part_data::PATTERN_NAME_KEY)
            .to_string();
        let (part, ch) = crate::parts::new_part(&s.doc, root, "K.1", "").unwrap();
        s.commit("part", vec![ch]).unwrap();
        s.commit(
            "pp",
            vec![Change::set(
                part,
                crate::part_data::PATTERN_KEY,
                Value::Text(name),
            )],
        )
        .unwrap();
        let k1 = function_of(&mut s, CONTACTOR, "K1", &["A1", "A2"]);
        s.commit(
            "ref",
            crate::part_reference::set_rows(
                &s.doc,
                k1,
                &[crate::part_reference::Row::new("K.1", "")],
            )
            .unwrap(),
        )
        .unwrap();
        let (t, ch) = new_topology_function(&s.doc, page, k1, pt(0.0, 0.0), &c).unwrap();
        s.commit("t", ch).unwrap();
        let o = s.doc.get(t).unwrap();
        assert_eq!(point_position(&s.doc, o, "A1", &c), [10.0, 20.0, 0.0]);
        assert_eq!(
            point_position(&s.doc, o, "A2", &c),
            [0.0; 3],
            "not in the pattern"
        );
        // Updated: the part's point and the generated A2, merged by designation.
        let updated = updated_pattern(&s.doc, o, &c);
        let names: Vec<&str> = updated.iter().map(|p| p.designation.as_str()).collect();
        assert_eq!(names, ["A1", "A2"]);
        // A local pattern whose A1 has another plug designation.
        let mut local = updated.clone();
        local[0].plug = "Y".into();
        s.commit("local", vec![set_local_pattern(t, Some(&local))])
            .unwrap();
        let rows = pattern(&s.doc, s.doc.get(t).unwrap(), &c);
        let a1: Vec<Status> = rows
            .iter()
            .filter(|(p, _)| p.designation == "A1")
            .map(|(_, s)| *s)
            .collect();
        assert_eq!(a1, [Status::FunctionOnly, Status::PartOnly]);
        s.commit("off", vec![set_local_pattern(t, None)]).unwrap();
        assert!(local_pattern(s.doc.get(t).unwrap()).is_none());
        // The same with the part's pattern in use: only the identity is kept here, the
        // position stays the part's.
        let mut rows = part_pattern(&s.doc, s.doc.get(t).unwrap(), &c);
        rows[0].plug = "Y".into();
        let ch = set_renamed_points(&s.doc, s.doc.get(t).unwrap(), &rows, &c).unwrap();
        s.commit("identity", vec![ch]).unwrap();
        let shown: Vec<(String, f64, Status)> = pattern(&s.doc, s.doc.get(t).unwrap(), &c)
            .into_iter()
            .map(|(p, st)| (p.plug, p.x, st))
            .collect();
        assert_eq!(
            shown,
            [
                ("Y".to_string(), 10.0, Status::FunctionOnly),
                ("X".to_string(), 10.0, Status::PartOnly)
            ]
        );
    }
}
