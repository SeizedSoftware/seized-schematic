//! Routing (T7.18, ADR-0110; spec CAB-045…047, CAB-049, CAB-054, CAB-056, AUTO-042):
//! connections routed through the topology network as the shortest track between their
//! ends' topology functions, honouring connection filters, partial routing paths between
//! levels and manual track specifications; their lengths from the paths, the connection
//! point patterns and the project's extra length.
//!
//! The results are routing connections: objects of their own, one per routed multi-line
//! connection, recomputed by Route. The multi-line connection's own data stay its
//! definition points' (ADR-0037), so a connection update never erases a route. The network
//! itself is [`crate::topology_network`]'s.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::command::Change;
use crate::connection::{self, ConnectionRef};
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::format::Choice;
use crate::function::{self, Function};
use crate::object::{Document, Object, ObjectId};
use crate::topology as tp;
use crate::topology_network::{Network, Way};
use crate::value::Value;
use crate::wiring3d::{SOURCE_TERMINATION_KEY, TARGET_TERMINATION_KEY, Termination};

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
/// Whether the path's filter is switched off, its values kept (CAB-054).
pub const FILTER_OFF_KEY: &str = "topology_connection_filter_off";
/// The height difference of a partial routing path (CAB-047), derived from its routing
/// length and direction.
pub const HEIGHT_KEY: &str = "topology_height_difference";
pub const DIRECTION_KEY: &str = "topology_direction_for_height_difference";
/// The values of [`DIRECTION_KEY`]; 0: no height difference.
pub const UP: i64 = 1;
pub const DOWN: i64 = 2;
/// A path's fill capacity in percent and cross-section in mm² (AUTO-042).
pub const FILL_KEY: &str = "topology_fill_capacity";
pub const PATH_CROSS_SECTION_KEY: &str = "topology_routing_path_cross_section";
/// The extra length a topology function adds at its connection points (CAB-049).
pub const FUNCTION_EXTRA_KEY: &str = "topology_connection_point_extra_length";
/// A cable's routed length and connection point lengths (CAB-049).
pub const CABLE_LENGTH_KEY: &str = "cable_conduit_length";
pub const CABLE_POINT_LENGTH_SOURCE_KEY: &str = "cables_connection_point_length_source";
pub const CABLE_POINT_LENGTH_TARGET_KEY: &str = "cables_connection_point_length_target";
/// How far a cable is stripped at each end (CAB-049).
pub const CABLE_STRIPPING_SOURCE_KEY: &str = "cable_conduit_source_stripping_length";
pub const CABLE_STRIPPING_TARGET_KEY: &str = "cable_conduit_target_stripping_length";
/// Marks a routing connection made from a single-line cable (CAB-045).
pub const SINGLE_LINE_KEY: &str = "topology_generated_single_line";

/// Project settings (CAB-045, CAB-054): the global extra length in mm and the connection
/// property connection filters compare.
pub const EXTRA_SETTING: &str = "project.topology.global_extra_length";
pub const FILTER_PROPERTY_SETTING: &str = "project.topology.filter_property";
/// The user setting drawing the routing connections on topology pages (CON-039: show / hide
/// routing connections).
pub const SHOW_SETTING: &str = "user.topology.show_routing_connections";
/// CAB-054: the project's values for connection filters, semicolon-separated.
pub const FILTER_VALUES_SETTING: &str = "project.topology.filter_values";
/// How many of them there may be.
pub const MAX_FILTER_VALUES: usize = 100;

/// The property connection filters compare (CAB-054, RTE-018).
pub fn filter_property(s: &crate::settings::Settings) -> String {
    let property = s.text(FILTER_PROPERTY_SETTING);
    if property.trim().is_empty() {
        cd::COLOR_KEY.into()
    } else {
        property.trim().to_string()
    }
}

/// The values the project offers for connection filters (CAB-054).
pub fn offered_filter_values(s: &crate::settings::Settings) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for t in s.text(FILTER_VALUES_SETTING).split(';').map(str::trim) {
        if !t.is_empty() && !v.iter().any(|x| x == t) && v.len() < MAX_FILTER_VALUES {
            v.push(t.to_string());
        }
    }
    v
}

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
        o.props.insert_raw(tp::LENGTH_KEY, 0, Value::Dec(h.abs()));
        o.props.insert_raw(
            DIRECTION_KEY,
            0,
            Value::Int(if h >= 0.0 { UP } else { DOWN }),
        );
        changes = with_arrow(doc, page, changes, h >= 0.0)?;
    }
    Ok((id, changes))
}

/// The changes of the partial routing path command (CAB-047) at `at` on `page`, running up
/// or down: the counterpart of a partial path still alone runs the other way, takes its DT
/// and leaves the length to it, the pair's main function; without one a new pair starts.
pub fn next_partial_path(
    doc: &Document,
    page: ObjectId,
    at: seized_geom::Point,
    up: bool,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let direction = if up { UP } else { DOWN };
    let alone = doc.of_class(function::CLASS).find(|p| {
        is_partial(p)
            && matches!(p.get(DIRECTION_KEY), Some(Value::Int(d)) if *d != 0 && *d != direction)
            && !Function(p).device_key(c).is_empty()
            && doc
                .of_class(function::CLASS)
                .filter(|q| is_partial(q) && Function(q).device_key(c) == Function(p).device_key(c))
                .count()
                == 1
    });
    let tag = alone.map_or_else(Vec::new, crate::device_tag::blocks_of);
    let (id, mut changes) = new_partial_path(doc, page, at, &tag, None, c)?;
    let Some(Change::Insert(o)) = changes.first_mut() else {
        unreachable!("insert_topology inserts the function first");
    };
    o.props
        .insert_raw(function::MAIN_KEY, 0, Value::Bool(alone.is_none()));
    o.props.insert_raw(DIRECTION_KEY, 0, Value::Int(direction));
    Ok((id, with_arrow(doc, page, changes, up)?))
}

/// The changes turning the arrows of placed partial paths whose direction is no longer the
/// one they show (CAB-047).
pub fn turned_arrows(doc: &Document) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for o in doc.of_class(function::CLASS).filter(|o| is_partial(o)) {
        let (Some(page), Some(Value::Int(direction))) = (o.parent, o.get(DIRECTION_KEY)) else {
            continue;
        };
        if *direction == 0 || !Function(o).is_placed(doc) {
            continue;
        }
        let up = *direction == UP;
        let shown = crate::component::SymbolRef::of(o).map(|r| r.number);
        if shown == Some(crate::connection_symbol::partial_path(up)) {
            continue;
        }
        let mut symbols = crate::topology_symbols::Symbols::of(doc, page);
        out.extend(
            symbols
                .partial_path(up)
                .into_iter()
                .flatten()
                .map(|(key, value)| Change::set(o.id, key, value)),
        );
        if out.iter().all(|c| !matches!(c, Change::Insert(_))) {
            out.extend(symbols.library_changes(doc)?);
        }
    }
    Ok(out)
}

/// The changes inserting a partial routing path, with its symbol for page `page`: the arrow
/// up or down (CAB-047, CAB-053).
fn with_arrow(
    doc: &Document,
    page: ObjectId,
    mut changes: Vec<Change>,
    up: bool,
) -> Result<Vec<Change>, String> {
    let mut symbols = crate::topology_symbols::Symbols::of(doc, page);
    if let Some(Change::Insert(o)) = changes.first_mut() {
        for (key, value) in symbols.partial_path(up).into_iter().flatten() {
            o.props.insert_raw(key, 0, value);
        }
    }
    changes.extend(symbols.library_changes(doc)?);
    Ok(changes)
}

/// A partial path's height difference, signed: up positive (CAB-047); none without
/// a direction.
pub fn height_difference(o: &Object) -> Option<f64> {
    let length = tp::manual_length(o)?.abs();
    match o.get(DIRECTION_KEY) {
        Some(Value::Int(UP)) => Some(length),
        Some(Value::Int(DOWN)) => Some(-length),
        _ => None,
    }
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
        Options {
            extra: s.dec(EXTRA_SETTING).max(0.0),
            filter_property: filter_property(s),
        }
    }
}

pub(crate) fn number(o: &Object, key: &str) -> f64 {
    match o.get(key) {
        Some(Value::Dec(d) | Value::Coord(d)) => *d,
        Some(Value::Int(i)) => *i as f64,
        Some(Value::Text(t)) => t.replace(',', ".").trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// The project's connections and topology as Route reads them, each looked up once.
struct Router<'a> {
    doc: &'a Document,
    c: &'a Completion,
    options: &'a Options,
    network: Network,
    /// The topology functions of each device.
    functions: HashMap<String, Vec<&'a Object>>,
    /// The patterns read, and the points Route adds to local ones (CAB-046).
    patterns: BTreeMap<ObjectId, Vec<(tp::PatternPoint, tp::Status)>>,
    added: BTreeMap<ObjectId, Vec<tp::PatternPoint>>,
    /// The routing connection of each multi-line connection, by its id as text.
    routed: HashMap<&'a str, &'a Object>,
    /// The topology functions of splicers that continue connections (CAB-052).
    splicers: BTreeSet<ObjectId>,
}

/// Where a connection's end lies in its topology function's pattern.
#[derive(Debug, Clone, Default, PartialEq)]
struct EndPoint {
    /// From the device's entry point to the connection point, its additional length in
    /// (CAB-049): what a cable is stripped to reach it.
    stripping: f64,
    /// With the topology function's extra length: the connection point length.
    length: f64,
    dimension: String,
    /// The name of the wire termination processing the point asks for.
    termination: &'static str,
}

/// One connection's route (CAB-045, CAB-049).
#[derive(Debug, Clone, PartialEq)]
struct Route {
    connection: ObjectId,
    source: ObjectId,
    target: ObjectId,
    /// None when no track joins the ends.
    way: Option<Way>,
    ends: [EndPoint; 2],
    /// The splicers passed, source to target, with their distances from the source
    /// (CAB-052).
    splicers: Vec<(ObjectId, f64)>,
    /// It comes from a single-line cable (CAB-045).
    single_line: bool,
}

/// What a Route run did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub routed: usize,
    /// Connections whose ends have topology functions but no track joins them.
    pub unrouted: usize,
    /// Left as they are: protected (CAB-045).
    pub protected: usize,
    /// What the user has to correct, as text and the tag it is about: cables whose
    /// connections cannot be told apart, splicers off the track, ends without a clear
    /// topology function.
    pub messages: Vec<(Problem, String)>,
}

/// Why Route left something out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problem {
    /// CAB-046: two connections of the cable share colour and pair index.
    AmbiguousCable,
    /// CAB-051: several topology functions of the device could hold the connection point.
    AmbiguousTarget,
    /// CAB-052: the splicer has no topology function beside the connection's track.
    SplicerOffTrack,
}

impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Problem::AmbiguousCable => "Not routed, connections share colour and pair index: cable",
            Problem::AmbiguousTarget => {
                "Not routed, several topology functions could hold the connection point:"
            }
            Problem::SplicerOffTrack => {
                "The connection splicer is not beside the routing track of its connections:"
            }
        }
    }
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

/// Whether routing connection `r` belongs to the topology network, not to a layout space.
pub fn is_topology(r: &Object) -> bool {
    r.text(crate::route3d::SPACE_KEY).is_empty()
}

/// The multi-line connection routing connection `r` routes.
pub fn routed_connection(r: &Object) -> Option<ObjectId> {
    r.text(ROUTED_KEY).parse().ok().map(ObjectId)
}

fn is_single_line(k: &Object) -> bool {
    ConnectionRef(k).representation() == connection::ConnectionRepresentation::SingleLine
}

fn is_protected(o: &Object) -> bool {
    matches!(o.get(PROTECTED_KEY), Some(Value::Bool(true)))
}

impl<'a> Router<'a> {
    fn new(doc: &'a Document, options: &'a Options, c: &'a Completion) -> Router<'a> {
        // CAB-052: splicers that continue their connections; others are ends like any.
        let continuing: BTreeSet<String> = doc
            .of_class(function::CLASS)
            .filter(|f| is_continuing_splicer(f))
            .map(|f| Function(f).device_key(c))
            .collect();
        let mut functions: HashMap<String, Vec<&Object>> = HashMap::new();
        let mut splicers = BTreeSet::new();
        for t in doc
            .of_class(function::CLASS)
            .filter(|o| tp::is_topology_function(o))
        {
            let key = Function(t).device_key(c);
            if key.is_empty() {
                continue;
            }
            if continuing.contains(&key) {
                splicers.insert(t.id);
            }
            functions.entry(key).or_default().push(t);
        }
        Router {
            doc,
            c,
            options,
            network: Network::of(doc, c),
            functions,
            patterns: BTreeMap::new(),
            added: BTreeMap::new(),
            routed: doc
                .of_class(CLASS)
                .map(|r| (r.text(ROUTED_KEY), r))
                .collect(),
            splicers,
        }
    }

    fn routing_connection(&self, k: ObjectId) -> Option<&'a Object> {
        self.routed.get(k.to_string().as_str()).copied()
    }

    fn pattern(&mut self, t: &Object) -> &[(tp::PatternPoint, tp::Status)] {
        let (doc, c) = (self.doc, self.c);
        self.patterns
            .entry(t.id)
            .or_insert_with(|| tp::pattern(doc, t, c))
    }

    /// The topology functions the end at function `f` may be routed to (CAB-043, CAB-051):
    /// the placed ones of its device, else the unplaced ones (CAB-055). A terminal strip
    /// may have one per network; of any other device it must be clear which is meant, by
    /// the only one or the only one with the point. None: it is not.
    fn candidates(&mut self, f: &Object, wanted: &tp::Wanted) -> Option<Vec<&'a Object>> {
        let key = Function(f).device_key(self.c);
        let mut v: Vec<&Object> = self
            .functions
            .get(&key)
            .into_iter()
            .flatten()
            .copied()
            .filter(|t| tp::stands_for(t, f))
            .collect();
        if v.iter().any(|t| Function(t).is_placed(self.doc)) {
            v.retain(|t| Function(t).is_placed(self.doc));
        }
        if v.len() > 1 && !v.iter().all(|t| tp::is_strip(t)) {
            v.retain(|t| wanted.find(self.pattern(t)).is_some());
            if v.len() != 1 {
                return None;
            }
        }
        Some(v)
    }

    /// What end `wanted` finds at topology function `t`. A local pattern without the point
    /// gets it at (0,0,0) (CAB-046, CAB-051), and a terminal strip keeps the points its
    /// network uses, read from the parts and terminals the first time (CAB-043).
    fn end_point(&mut self, t: &Object, wanted: &tp::Wanted) -> EndPoint {
        let (strip, local) = (tp::is_strip(t), tp::local_pattern(t).is_some());
        let mut found = wanted.find(self.pattern(t)).cloned();
        let named = !wanted.designation.is_empty() || wanted.index != 0;
        if named && ((strip && !local) || (local && found.is_none())) {
            let known = self.added.get(&t.id).and_then(|a| {
                let rows: Vec<_> = a
                    .iter()
                    .map(|p| (p.clone(), tp::Status::Unchanged))
                    .collect();
                wanted.find(&rows).cloned()
            });
            let point = known.clone().unwrap_or_else(|| {
                let rows: Vec<_> = if strip {
                    tp::updated_pattern(self.doc, t, self.c)
                        .into_iter()
                        .map(|p| (p, tp::Status::Unchanged))
                        .collect()
                } else {
                    Vec::new()
                };
                wanted
                    .find(&rows)
                    .cloned()
                    .unwrap_or_else(|| wanted.point())
            });
            if known.is_none() {
                self.added.entry(t.id).or_default().push(point.clone());
            }
            found = Some(point);
        }
        // CAB-051: a point the part does not define takes the pattern's default length.
        let point = found.unwrap_or_else(|| tp::PatternPoint {
            extra: if local {
                0.0
            } else {
                tp::default_extra(self.doc, t, self.c)
            },
            ..wanted.point()
        });
        let stripping = point.offset() + point.extra;
        let termination = Termination::from_code(point.termination);
        EndPoint {
            stripping: if point.offset() > 0.0 { stripping } else { 0.0 },
            length: stripping + number(t, FUNCTION_EXTRA_KEY),
            dimension: point.dimension,
            termination: if termination == Termination::Undefined {
                ""
            } else {
                termination.name()
            },
        }
    }

    /// The way connection `k` takes from `s` to `t`: through its track specification
    /// (CAB-056: whatever the filters), else the shortest the filters allow, along
    /// `joint` where that leads there (CAB-049).
    fn way(&self, k: &Object, s: ObjectId, t: ObjectId, joint: &[ObjectId]) -> Option<Way> {
        let specification: Vec<ObjectId> = self
            .routing_connection(k.id)
            .map(|r| tp::ids(r.text(SPECIFICATION_KEY)))
            .unwrap_or_default();
        if !specification.is_empty() {
            return self.network.through(s, t, &specification);
        }
        let value = crate::route3d::filter_value(self.doc, k, &self.options.filter_property);
        self.network.way(s, t, &|e| {
            if e.path.is_some_and(|p| joint.contains(&p)) {
                return Some(0.0);
            }
            (e.filter.is_empty() || e.filter.contains(&value)).then_some(e.length)
        })
    }

    /// The route of connection `k`: none when an end has no topology function.
    fn route(&mut self, k: &ConnectionRef<'_>, summary: &mut Summary) -> Option<Route> {
        let mut ends = Vec::new();
        for e in [k.source()?, k.target()?] {
            let f = self.doc.get(e.function)?;
            let wanted = tp::Wanted::of(self.doc, f, e.point);
            let Some(v) = self.candidates(f, &wanted) else {
                summary.problem(
                    Problem::AmbiguousTarget,
                    crate::device_tag::shown(self.doc, f, self.c),
                );
                return None;
            };
            ends.push((v, wanted));
        }
        let [(sources, from), (targets, to)] = ends.as_slice() else {
            return None;
        };
        // CAB-043: a strip in several networks is routed in the one that joins the ends.
        let mut best: Option<(&Object, &Object, Option<Way>)> = None;
        for s in sources {
            for t in targets {
                let way = self.way(k.0, s.id, t.id, &[]);
                let better = match (&best, &way) {
                    (None, _) | (Some((_, _, None)), Some(_)) => true,
                    (Some((_, _, Some(old))), Some(new)) => {
                        self.network.length(new) < self.network.length(old)
                    }
                    _ => false,
                };
                if better {
                    best = Some((s, t, way));
                }
            }
        }
        let (s, t, way) = best?;
        Some(Route {
            connection: k.0.id,
            source: s.id,
            target: t.id,
            way,
            ends: [self.end_point(s, from), self.end_point(t, to)],
            splicers: Vec::new(),
            single_line: is_single_line(k.0),
        })
    }

    /// Leads route `r` through the splicers beside its track (CAB-052).
    fn pass_splicers(&self, r: &mut Route) {
        if let Some(way) = &r.way {
            let (way, passed) = self
                .network
                .through_splicers(way, &|id| self.splicers.contains(&id));
            r.way = Some(way);
            r.splicers = passed;
        }
    }

    /// The length of route `r` in whole mm (CAB-049); 0 without a track.
    fn length(&self, r: &Route) -> f64 {
        r.way.as_ref().map_or(0.0, |w| {
            (self.network.length(w) + r.ends[0].length + r.ends[1].length + self.options.extra)
                .round()
        })
    }

    /// The local patterns with the points Route added.
    fn pattern_changes(&self) -> impl Iterator<Item = Change> {
        self.added.iter().map(|(t, points)| {
            let mut rows = self
                .doc
                .get(*t)
                .and_then(tp::local_pattern)
                .unwrap_or_default();
            rows.extend(points.iter().cloned());
            tp::set_local_pattern(*t, Some(&rows))
        })
    }
}

impl Summary {
    fn problem(&mut self, p: Problem, of: String) {
        if !self.messages.contains(&(p, of.clone())) {
            self.messages.push((p, of));
        }
    }
}

/// Whether function `f` is a connection splicer that continues its connections (CAB-052).
fn is_continuing_splicer(f: &Object) -> bool {
    const CATEGORY: &str = "Connection splicer / line connector";
    !tp::is_topology_function(f)
        && !connection::continuous_pairs(f).is_empty()
        && Function(f)
            .definition()
            .is_some_and(|d| d.path[2] == CATEGORY)
}

/// The continuing splicers each placed connection runs through in the schematic (CAB-052).
fn drawn_splicers(doc: &Document) -> Vec<(ObjectId, ObjectId)> {
    let mut pages: BTreeMap<ObjectId, Vec<(ObjectId, seized_geom::Point)>> = BTreeMap::new();
    for f in doc
        .of_class(function::CLASS)
        .filter(|f| is_continuing_splicer(f))
    {
        if let Some(page) = f.parent {
            pages.entry(page).or_default().extend(
                connection::object_points(doc, f)
                    .into_iter()
                    .map(|p| (f.id, p.at)),
            );
        }
    }
    let mut out = Vec::new();
    for (page, points) in pages {
        for (k, lines) in connection::page_courses(doc, page) {
            for (f, at) in &points {
                let on = lines
                    .iter()
                    .any(|(a, b)| a.distance(*at) < 1e-6 || b.distance(*at) < 1e-6);
                if on && !out.contains(&(k.id, *f)) {
                    out.push((k.id, *f));
                }
            }
        }
    }
    out
}

/// CAB-041: a placed topology function without a path is joined to the closest routing
/// point of its page by a generated path, which stays for later runs; one whose function
/// got a path of its own, or whose end is gone, goes.
fn automatic_paths(doc: &Document, c: &Completion) -> Vec<Change> {
    let mut out = Vec::new();
    let mut joined: BTreeSet<ObjectId> = BTreeSet::new();
    let mut automatic = Vec::new();
    for p in doc.of_class(function::CLASS).filter(|o| tp::is_path(o)) {
        let Some((a, b)) = tp::ends(p) else { continue };
        if tp::is_automatic(p) && Function(p).is_placed(doc) {
            automatic.push((p.id, a, b));
        } else {
            joined.extend([a, b]);
        }
    }
    for (id, a, b) in automatic {
        if joined.contains(&a) || doc.get(a).is_none() || doc.get(b).is_none() {
            out.push(Change::Remove(id));
        } else {
            joined.insert(a);
        }
    }
    for t in doc
        .of_class(function::CLASS)
        .filter(|o| tp::is_topology_function(o) && !joined.contains(&o.id))
    {
        out.extend(tp::automatic_path(doc, t, c));
    }
    out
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
/// What a part reference shows of its part's order over the project (CAB-050): delivery
/// units, and their length in metres. The placeholders of a summarized parts list.
pub const ORDER_UNITS_KEY: &str = "part_ref.order_units";
pub const ORDER_LENGTH_KEY: &str = "part_ref.order_length";
/// The length one part reference adds to its part's total, in the project's unit.
pub const TOTAL_LENGTH_KEY: &str = "part_ref_sum.total_length_with_unit_of_the_project";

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

/// The length in mm part reference `r` stands for (CAB-050): a routing path's routing
/// length, which its "subset / length" follows, else the subset entered there (a busbar's,
/// say), else the unfolded length of a 3D busbar or its cable's length.
pub fn reference_length(doc: &Document, r: &Object, project: cd::LengthUnit) -> Option<f64> {
    use crate::part_reference as pr;
    let owner = doc.get(r.parent?)?;
    if tp::is_path(owner) {
        // The pair of a partial path is one path: the main one's.
        return tp::length(owner).map(f64::abs);
    }
    if let Some(v) = r.get(pr::SUBSET_KEY).and_then(Value::as_dec) {
        let unit = cd::LengthUnit::from_code(
            r.get(pr::SUBSET_UNIT_KEY)
                .and_then(Value::as_int)
                .unwrap_or(0),
        );
        return Some(unit.convert(v, cd::LengthUnit::Mm, project));
    }
    crate::copper::Rail::of(owner)
        .map(|rail| rail.unfolded_length())
        .or_else(|| crate::cable_parts::counted_length(doc, r))
}

/// The order lengths of the parts of routing paths and routed connections (CAB-050), by
/// part number.
pub fn order_lengths(doc: &Document, project: cd::LengthUnit) -> Vec<OrderLength> {
    let mut totals: BTreeMap<String, f64> = BTreeMap::new();
    for r in doc.of_class(crate::part_reference::CLASS) {
        if let Some(length) = reference_length(doc, r, project) {
            *totals
                .entry(r.text(crate::part_reference::NUMBER_KEY).to_string())
                .or_default() += length;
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

impl Router<'_> {
    /// Route `r`'s routing connection under `root`: the existing one updated, else a new one.
    fn write(&self, root: ObjectId, r: &Route) -> Vec<Change> {
        let quarter = self.options.extra / 4.0;
        let track = r
            .way
            .as_ref()
            .map(|w| self.network.track(w))
            .unwrap_or_default();
        // CAB-052: the splicers passed, alphabetically and in order.
        let passed: Vec<(String, f64)> = r
            .splicers
            .iter()
            .filter_map(|(id, d)| {
                let t = self.doc.get(*id)?;
                Some((crate::device_tag::shown(self.doc, t, self.c), *d))
            })
            .collect();
        let mut names: Vec<&str> = passed.iter().map(|(n, _)| n.as_str()).collect();
        names.sort_by(|a, b| crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b)));
        let text = |t: &str| Value::Text(t.into());
        let mut values: Vec<(&str, u16, Option<Value>)> = vec![
            (ROUTED_KEY, 0, Some(Value::Text(r.connection.to_string()))),
            (SOURCE_KEY, 0, Some(Value::Text(r.source.to_string()))),
            (TARGET_KEY, 0, Some(Value::Text(r.target.to_string()))),
            (LENGTH_KEY, 0, Some(Value::Dec(self.length(r)))),
            (
                POINT_LENGTH_SOURCE_KEY,
                0,
                Some(Value::Dec(r.ends[0].length + quarter)),
            ),
            (
                POINT_LENGTH_TARGET_KEY,
                0,
                Some(Value::Dec(r.ends[1].length + quarter)),
            ),
            (tp::TRACK_IDS_KEY, 0, Some(Value::Text(tp::id_text(&track)))),
            (SPLICERS_EXIST_KEY, 0, Some(Value::Bool(!passed.is_empty()))),
            (SPLICERS_KEY, 0, Some(Value::Text(names.join(";")))),
            (SINGLE_LINE_KEY, 0, Some(Value::Bool(r.single_line))),
        ];
        // CAB-045: what the pattern says about the wire's ends.
        for (e, [termination, dimension]) in r.ends.iter().zip([
            [SOURCE_TERMINATION_KEY, crate::fluid_check::SOURCE_KEY],
            [TARGET_TERMINATION_KEY, crate::fluid_check::TARGET_KEY],
        ]) {
            for (key, v) in [(termination, e.termination), (dimension, &e.dimension)] {
                values.push((key, 0, (!v.is_empty()).then(|| text(v))));
            }
        }
        // Slot k + 1 of the sorted splicers and their distances; stale slots cleared.
        let existing = self.routing_connection(r.connection);
        let old = existing.map_or(0, |e| {
            e.props
                .iter()
                .filter(|(k, ..)| *k == SPLICERS_SORTED_KEY)
                .count()
        });
        for k in 0..old.max(passed.len()) {
            let slot = u16::try_from(k + 1).unwrap_or(u16::MAX);
            let p = passed.get(k);
            values.push((SPLICERS_SORTED_KEY, slot, p.map(|(n, _)| text(n))));
            values.push((
                SPLICER_DISTANCE_KEY,
                slot,
                p.map(|(_, d)| Value::Text(format!("{}", d.round()))),
            ));
        }
        match existing {
            Some(e) => values
                .into_iter()
                .filter(|(k, slot, v)| e.props.get(k, *slot) != v.as_ref())
                .map(|(k, slot, value)| Change::SetProp {
                    id: e.id,
                    key: k.into(),
                    slot,
                    value,
                })
                .collect(),
            None => {
                let mut n = Object::new(CLASS);
                n.parent = Some(root);
                for (k, slot, v) in values {
                    if let Some(v) = v {
                        n.props.insert_raw(k, slot, v);
                    }
                }
                vec![Change::Insert(n)]
            }
        }
    }
}

/// How a cable is routed: which of its connections count, and why it is not.
enum CablePlan {
    /// Its connections, those of the multi-line representation when it has any (CAB-045).
    Route(Vec<ObjectId>),
    Protected,
    Ambiguous,
}

fn cable_plan(doc: &Document, cable: &crate::cable::Cable) -> CablePlan {
    let all: Vec<&Object> = cable
        .connections
        .iter()
        .filter_map(|k| doc.get(*k))
        .collect();
    let single = all.iter().all(|k| is_single_line(k));
    let mine: Vec<&Object> = all
        .into_iter()
        .filter(|k| routable(&ConnectionRef(k)) && is_single_line(k) == single)
        .collect();
    let protected = mine.iter().any(|k| {
        is_protected(k)
            || routing_connection_of(doc, k.id).is_some_and(|r| is_topology(r) && is_protected(r))
    }) || cable
        .functions
        .iter()
        .filter_map(|f| doc.get(*f))
        .any(is_protected);
    if protected {
        return CablePlan::Protected;
    }
    // CAB-046: every connection must be told apart by colour or number and pair index.
    let mut seen = BTreeSet::new();
    let unique = mine.iter().all(|k| {
        let pair = k.get(cd::PAIR_INDEX_KEY).map(|v| format!("{v:?}"));
        seen.insert((k.text(cd::COLOR_KEY).trim().to_string(), pair))
    });
    if !unique {
        return CablePlan::Ambiguous;
    }
    CablePlan::Route(mine.iter().map(|k| k.id).collect())
}

/// Route (CAB-046): the connections of `only` (every one when none) whose ends have
/// topology functions routed through the network and their routing connections written.
///
/// * Topology functions without a path are joined to the closest routing point first
///   (CAB-041).
/// * A cable is routed as a whole (CAB-049): its connections once, then again along the
///   track most of them took, its joint path. Protected cables and connections stay as
///   they are (CAB-045); a cable whose connections cannot be told apart is left out.
/// * A single-line cable is routed when it has no multi-line connections (CAB-045);
///   individual single-line connections never are.
pub fn route(
    doc: &Document,
    root: ObjectId,
    only: Option<&[ObjectId]>,
    o: &Options,
    c: &Completion,
) -> (Vec<Change>, Summary) {
    let mut out = automatic_paths(doc, c);
    let mut with_paths;
    let doc = if out.is_empty() {
        doc
    } else {
        with_paths = doc.clone();
        crate::compress::apply_all(&mut with_paths, &out);
        &with_paths
    };
    let mut router = Router::new(doc, o, c);
    let mut summary = Summary::default();
    let wanted: Option<BTreeSet<ObjectId>> = only.map(|ids| ids.iter().copied().collect());
    let is_wanted = |id: &ObjectId| wanted.as_ref().is_none_or(|w| w.contains(id));
    let mut routes: BTreeMap<ObjectId, Route> = BTreeMap::new();
    let mut of_cables: BTreeSet<ObjectId> = BTreeSet::new();
    // The routing connections that stay whatever this run finds.
    let mut kept: BTreeSet<ObjectId> = BTreeSet::new();
    for cable in crate::cable::cables(doc, c) {
        of_cables.extend(&cable.connections);
        if !cable.connections.iter().any(is_wanted) {
            continue;
        }
        let mine = match cable_plan(doc, &cable) {
            CablePlan::Route(mine) => mine,
            CablePlan::Protected => {
                summary.protected += cable.connections.len();
                kept.extend(&cable.connections);
                continue;
            }
            CablePlan::Ambiguous => {
                summary.problem(Problem::AmbiguousCable, cable.dt.clone());
                continue;
            }
        };
        let mut found: Vec<Route> = mine
            .iter()
            .filter_map(|k| connection::ConnectionRef::of(doc.get(*k)?))
            .filter_map(|k| router.route(&k, &mut summary))
            .collect();
        out.extend(router.route_cable(&cable, &mut found));
        routes.extend(found.into_iter().map(|r| (r.connection, r)));
    }
    for k in connection::connections(doc) {
        if !is_wanted(&k.0.id) || of_cables.contains(&k.0.id) || !routable(&k) {
            continue;
        }
        if is_single_line(k.0) {
            continue;
        }
        if is_protected(k.0) || router.routing_connection(k.0.id).is_some_and(is_protected) {
            summary.protected += 1;
            kept.insert(k.0.id);
            continue;
        }
        if let Some(mut r) = router.route(&k, &mut summary) {
            router.pass_splicers(&mut r);
            routes.insert(r.connection, r);
        }
    }
    for r in routes.values() {
        if r.way.is_some() {
            summary.routed += 1;
        } else {
            summary.unrouted += 1;
        }
        out.extend(router.write(root, r));
    }
    // CAB-052: a splicer drawn in a connection must be beside its track.
    for (k, f) in drawn_splicers(doc) {
        let (Some(r), Some(f)) = (routes.get(&k), doc.get(f)) else {
            continue;
        };
        let key = Function(f).device_key(c);
        let passed = r.splicers.iter().any(|(t, _)| {
            doc.get(*t)
                .is_some_and(|t| Function(t).device_key(c) == key)
        });
        if r.way.is_some() && !passed {
            summary.problem(
                Problem::SplicerOffTrack,
                crate::device_tag::shown(doc, f, c),
            );
        }
    }
    // CAB-045: a routing connection goes when its connection or topology functions did.
    for r in doc.of_class(CLASS).filter(|r| is_topology(r)) {
        let stale = routed_connection(r).is_none_or(|k| {
            doc.get(k).is_none()
                || (is_wanted(&k) && !kept.contains(&k) && !routes.contains_key(&k))
        });
        if stale {
            out.push(Change::Remove(r.id));
        }
    }
    out.extend(router.pattern_changes());
    (out, summary)
}

impl Router<'_> {
    /// Cable `cable` routed as a whole (CAB-049), `routes` those of its connections: the
    /// track most of them took is its joint path, along which all are routed again. The
    /// changes give the cable its track, length and stripping lengths.
    fn route_cable(&self, cable: &crate::cable::Cable, routes: &mut [Route]) -> Vec<Change> {
        let mut counts: BTreeMap<Vec<ObjectId>, usize> = BTreeMap::new();
        for r in routes.iter() {
            if let Some(w) = &r.way {
                *counts.entry(self.network.track(w)).or_default() += 1;
            }
        }
        let joint = counts
            .into_iter()
            .max_by_key(|(_, n)| *n)
            .map(|(t, _)| t)
            .unwrap_or_default();
        for r in routes.iter_mut() {
            if r.way.is_some()
                && let Some(k) = self.doc.get(r.connection)
            {
                r.way = self.way(k, r.source, r.target, &joint);
            }
            self.pass_splicers(r);
        }
        let Some(f) = cable.functions.first().copied() else {
            return Vec::new();
        };
        let routed: Vec<&Route> = routes.iter().filter(|r| r.way.is_some()).collect();
        let Some(way) = routed.iter().filter_map(|r| r.way.as_ref()).find(|w| {
            let mut t = self.network.track(w);
            t.retain(|p| joint.contains(p));
            t == joint
        }) else {
            return Vec::new();
        };
        let longest = |end: usize, g: fn(&EndPoint) -> f64| {
            routed.iter().map(|r| g(&r.ends[end])).fold(0.0, f64::max)
        };
        let quarter = self.options.extra / 4.0;
        let (source, target) = (
            longest(0, |e| e.length) + quarter,
            longest(1, |e| e.length) + quarter,
        );
        let mut out = vec![tp::set_track(f, &self.network.track(way))];
        out.extend(
            [
                (
                    CABLE_LENGTH_KEY,
                    (self.network.length(way) + self.options.extra / 2.0 + source + target).round(),
                ),
                (CABLE_POINT_LENGTH_SOURCE_KEY, source),
                (CABLE_POINT_LENGTH_TARGET_KEY, target),
                (CABLE_STRIPPING_SOURCE_KEY, longest(0, |e| e.stripping)),
                (CABLE_STRIPPING_TARGET_KEY, longest(1, |e| e.stripping)),
            ]
            .into_iter()
            .map(|(k, v)| Change::set(f, k, Value::Dec(v))),
        );
        out
    }
}

/// The multi-line connections a selection stands for (CAB-046): connections themselves,
/// those of the cables, devices and pages in it, those through its routing paths, and those
/// its routing connections route. The project stands for all of them.
pub fn connections_in(doc: &Document, selection: &[ObjectId], c: &Completion) -> Vec<ObjectId> {
    let mut out: BTreeSet<ObjectId> = BTreeSet::new();
    let mut pages: BTreeSet<ObjectId> = BTreeSet::new();
    let mut devices: BTreeSet<String> = BTreeSet::new();
    let mut cables: BTreeSet<ObjectId> = BTreeSet::new();
    for o in selection.iter().filter_map(|id| doc.get(*id)) {
        match o.class.as_str() {
            crate::props::class::PROJECT => {
                return connection::connections(doc).map(|k| k.0.id).collect();
            }
            crate::props::class::PAGE => {
                pages.insert(o.id);
            }
            connection::CLASS => {
                out.insert(o.id);
            }
            CLASS => out.extend(routed_connection(o)),
            function::CLASS if tp::is_path(o) => {
                out.extend(
                    through_path(doc, o.id)
                        .into_iter()
                        .filter_map(routed_connection),
                );
            }
            function::CLASS if crate::cable::is_cable(o) => {
                cables.insert(o.id);
            }
            function::CLASS => {
                devices.insert(Function(o).device_key(c));
            }
            _ => {}
        }
    }
    devices.remove("");
    if !cables.is_empty() {
        for cable in crate::cable::cables(doc, c) {
            if cable.functions.iter().any(|f| cables.contains(f)) {
                out.extend(cable.connections);
            }
        }
    }
    // A topology page stands for the devices placed on it.
    for t in pages.iter().flat_map(|p| doc.children(*p)) {
        if tp::is_topology_function(t) {
            devices.insert(Function(t).device_key(c));
        }
    }
    for k in connection::connections(doc) {
        let of_device = |e: Option<connection::End>| {
            e.and_then(|e| doc.get(e.function))
                .is_some_and(|f| devices.contains(&Function(f).device_key(c)))
        };
        if k.pages().iter().any(|p| pages.contains(p))
            || (!devices.is_empty() && (of_device(k.source()) || of_device(k.target())))
        {
            out.insert(k.0.id);
        }
    }
    out.into_iter().collect()
}

/// How routing connections run over a page (CAB-045).
#[derive(Debug, Clone, PartialEq)]
pub struct Course {
    /// None for a path routed connections pass, however many.
    pub routing_connection: Option<ObjectId>,
    pub points: Vec<seized_geom::Point>,
    /// Along its track; otherwise the direct line between its ends.
    pub routed: bool,
}

/// The routing connections on topology page `page` (CAB-045): along each path of their
/// track drawn there, or directly from end to end when they found none.
pub fn page_courses(doc: &Document, page: ObjectId) -> Vec<Course> {
    use seized_geom::Shape;
    let on_page = |id: ObjectId| doc.get(id).filter(|o| o.parent == Some(page));
    let mut out = Vec::new();
    let mut passed = BTreeSet::new();
    for r in doc.of_class(CLASS).filter(|r| is_topology(r)) {
        let track = tp::track(r);
        if !track.is_empty() {
            passed.extend(track);
            continue;
        }
        let end = |k: &str| {
            let id = r.text(k).parse().ok().map(ObjectId)?;
            on_page(id).and_then(tp::anchor)
        };
        if let (Some(a), Some(b)) = (end(SOURCE_KEY), end(TARGET_KEY))
            && a != b
        {
            out.push(Course {
                routing_connection: Some(r.id),
                points: vec![a, b],
                routed: false,
            });
        }
    }
    for p in passed {
        if let Some(Shape::Polyline { points, .. }) = on_page(p).and_then(crate::graphics::shape_of)
        {
            out.push(Course {
                routing_connection: None,
                points: points.clone(),
                routed: true,
            });
        }
    }
    out
}

/// The changes giving connections `ids` back to the filters and the shortest track
/// (CAB-056: the specification deleted).
pub fn clear_specifications(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    ids.iter()
        .filter_map(|id| routing_connection_of(doc, *id))
        .filter(|r| !r.text(SPECIFICATION_KEY).is_empty())
        .map(|r| Change::SetProp {
            id: r.id,
            key: SPECIFICATION_KEY.into(),
            slot: 0,
            value: None,
        })
        .collect()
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
        .filter(|o| !tp::is_automatic(o))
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
            // Symbol references are not the user's to write.
            self.s.commit_system("t", ch).unwrap();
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

        pub(crate) fn track(&self, r: &Object) -> String {
            tp::track_text(&self.s.doc, r, &self.c, tp::TrackOutput::default())
        }

        pub(crate) fn set(&mut self, id: ObjectId, key: &str, v: Value) {
            self.commit(vec![Change::set(id, key, v)]);
        }

        /// A cable definition line of DT `dt` on `page`.
        pub(crate) fn cable(&mut self, page: ObjectId, dt: &str) -> ObjectId {
            let (a, b) = (pt(0.0, 50.0), pt(50.0, 50.0));
            let (id, ch) = crate::cable::new_line(&self.s.doc, page, a, b, false, &self.c).unwrap();
            self.commit(ch);
            self.set(id, Block::Device.key(), Value::Text(dt.into()));
            id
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
        assert_eq!(n.track(r), "-P1;-P2");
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
        // The counterpart, running down, takes the DT of the one still alone.
        let (down, ch) = next_partial_path(&n.s.doc, f2, pt(0.0, 0.0), false, &n.c).unwrap();
        n.commit(ch);
        let main = |id| Function(n.s.doc.get(id).unwrap()).is_main();
        assert!(main(up) && !main(down));
        assert_eq!(height_difference(n.s.doc.get(up).unwrap()), Some(3000.0));
        assert!(new_partial_path(&n.s.doc, f2, pt(50.0, 50.0), &tag("V2"), None, &n.c).is_err());
        // Cable W1 with two wires.
        let cable = n.cable(f1, "W1");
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

    /// K1 to K2 along three paths of 3500 mm, splicers X1 and X2 of `continuous` point
    /// pairs beside its two routing points, 100 and 50 mm off; routed.
    fn beside_two_splicers(continuous: &str) -> (Net, ObjectId) {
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
            n.set(
                f,
                connection::CONTINUOUS_KEY,
                Value::Text(continuous.into()),
            );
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
        (n, w)
    }

    #[test]
    fn two_splicers_are_listed_source_to_target_with_distances() {
        // CAB-052 acceptance (T7.20): a connection passing two splicers lists them in
        // source-to-target order with their distances from the source.
        let (n, w) = beside_two_splicers("1-2");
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
            ("1100".to_string(), "3250".to_string())
        );
        // It runs to each splicer and back, which the shown track names once.
        assert_eq!(r.get(LENGTH_KEY), Some(&Value::Dec(3800.0)));
        assert_eq!(n.track(r), "-P1;-SX1;-P2;-SX2;-P3");
    }

    #[test]
    fn splicers_without_continuous_connections_are_not_passed() {
        // CAB-052: they are handled like normal devices.
        let (n, w) = beside_two_splicers("");
        let r = n.routed(w);
        assert_eq!(r.get(SPLICERS_EXIST_KEY), Some(&Value::Bool(false)));
        assert_eq!(r.get(LENGTH_KEY), Some(&Value::Dec(3500.0)));
    }

    #[test]
    fn a_single_line_cable_is_routed_until_it_has_multi_line_connections() {
        // CAB-045: single-line cables give routing connections marked as such; multi-line
        // ones take precedence; an individual single-line connection is never routed.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(page, "K2", pt(100.0, 0.0), 0.0, 0.0);
        n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 700.0);
        n.cable(page, "W1");
        let single = |n: &mut Net, dt: &str| {
            let w = n.wire(k1, k2, "", dt);
            let code = connection::ConnectionRepresentation::SingleLine.code();
            let change = Change::set(w, connection::REPRESENTATION_KEY, Value::Int(code));
            n.s.commit_system("t", vec![change]).unwrap();
            w
        };
        let of_cable = single(&mut n, "W1");
        let alone = single(&mut n, "");
        assert_eq!(n.route(&Options::default()).routed, 1);
        assert!(routing_connection_of(&n.s.doc, alone).is_none());
        let r = n.routed(of_cable);
        assert_eq!(r.get(SINGLE_LINE_KEY), Some(&Value::Bool(true)));
        assert_eq!(r.get(LENGTH_KEY), Some(&Value::Dec(700.0)));
        let core = n.wire(k1, k2, "BK", "W1");
        assert_eq!(n.route(&Options::default()).routed, 1);
        assert!(routing_connection_of(&n.s.doc, of_cable).is_none());
        assert_eq!(
            n.routed(core).get(SINGLE_LINE_KEY),
            Some(&Value::Bool(false))
        );
    }

    #[test]
    fn a_cable_is_routed_whole_or_not_at_all() {
        // CAB-046: its connections must be told apart; CAB-045: protected anywhere, it
        // keeps its track; CAB-049: routing one connection routes them all.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 0.0), 120.0, 30.0);
        let k2 = n.device(page, "K2", pt(100.0, 0.0), 0.0, 0.0);
        n.path(page, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 700.0);
        let cable = n.cable(page, "W1");
        let a = n.wire(k1, k2, "BN", "W1");
        let b = n.wire(k1, k2, "BN", "W1");
        let s = n.route(&Options::default());
        assert_eq!((s.routed, s.messages.len()), (0, 1));
        assert_eq!(s.messages[0], (Problem::AmbiguousCable, "-W1".into()));
        n.set(b, cd::COLOR_KEY, Value::Text("BU".into()));
        let (ch, s) = route(&n.s.doc, n.root, Some(&[a]), &Options::default(), &n.c);
        n.commit(ch);
        assert_eq!(s.routed, 2);
        let c = n.s.doc.get(cable).unwrap();
        assert_eq!(c.get(CABLE_LENGTH_KEY), Some(&Value::Dec(850.0)));
        assert_eq!(c.get(CABLE_STRIPPING_SOURCE_KEY), Some(&Value::Dec(150.0)));
        // CAB-051 acceptance: without coordinates the stripping length is 0.
        assert_eq!(c.get(CABLE_STRIPPING_TARGET_KEY), Some(&Value::Dec(0.0)));
        n.set(cable, PROTECTED_KEY, Value::Bool(true));
        let s = n.route(&Options {
            extra: 400.0,
            ..Options::default()
        });
        assert_eq!((s.routed, s.protected), (0, 2));
        assert_eq!(n.routed(a).get(LENGTH_KEY), Some(&Value::Dec(850.0)));
    }

    #[test]
    fn a_strip_keeps_in_each_network_the_points_used_there() {
        // CAB-043 acceptance: a terminal strip in two networks gets two partial patterns.
        const TERMINAL: &str = "electrical_engineering/terminals_and_plugs/terminal/terminals_2_connection_points/terminal_general_2_connection_points";
        let mut n = Net::new();
        let (p1, p2) = (n.page(), n.page());
        let k1 = n.device(p1, "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(p2, "K2", pt(0.0, 0.0), 0.0, 0.0);
        let mut terminals = Vec::new();
        for d in ["1", "2", "3"] {
            let (t, mut ch) =
                function::create(&n.s.doc, n.root, TERMINAL, &tag("X1"), &n.c).unwrap();
            if let Some(Change::Insert(o)) = ch.first_mut() {
                o.props
                    .insert_raw(crate::terminal::DESIGNATION_KEY, 0, Value::Text(d.into()));
            }
            n.commit(ch);
            terminals.push(t);
        }
        let mut strips = Vec::new();
        for page in [p1, p2] {
            let (t, ch) =
                tp::new_topology_function(&n.s.doc, page, terminals[0], pt(100.0, 0.0), &n.c)
                    .unwrap();
            n.commit(ch);
            strips.push(t);
        }
        n.path(p1, pt(0.0, 0.0), pt(100.0, 0.0), "P1", 100.0);
        n.path(p2, pt(0.0, 0.0), pt(100.0, 0.0), "P2", 200.0);
        let w1 = n.wire(k1, terminals[0], "BK", "");
        let w2 = n.wire(k2, terminals[1], "BK", "");
        assert_eq!(n.route(&Options::default()).routed, 2);
        assert_eq!(n.routed(w1).text(TARGET_KEY), strips[0].to_string());
        assert_eq!(n.routed(w2).text(TARGET_KEY), strips[1].to_string());
        let points = |n: &Net, t: ObjectId| -> Vec<String> {
            tp::local_pattern(n.s.doc.get(t).unwrap())
                .unwrap()
                .into_iter()
                .map(|p| p.designation)
                .collect()
        };
        assert_eq!(points(&n, strips[0]), ["1"]);
        assert_eq!(points(&n, strips[1]), ["2"]);
        // It grows with what is routed later.
        n.wire(k1, terminals[2], "BK", "");
        n.route(&Options::default());
        assert_eq!(points(&n, strips[0]), ["1", "3"]);
    }

    #[test]
    fn a_function_without_a_path_joins_the_closest_routing_point() {
        // CAB-041: by a generated path that stays, costs nothing and gives way to one drawn.
        let mut n = Net::new();
        let page = n.page();
        let k1 = n.device(page, "K1", pt(0.0, 30.0), 0.0, 0.0);
        let k2 = n.device(page, "K2", pt(300.0, 0.0), 0.0, 0.0);
        n.point(page, pt(0.0, 0.0), "RP1");
        n.point(page, pt(200.0, 0.0), "RP2");
        n.path(page, pt(0.0, 0.0), pt(200.0, 0.0), "P1", 900.0);
        n.path(page, pt(200.0, 0.0), pt(300.0, 0.0), "P2", 100.0);
        let w = n.wire(k1, k2, "BK", "");
        assert_eq!(n.route(&Options::default()).routed, 1);
        assert_eq!(n.routed(w).get(LENGTH_KEY), Some(&Value::Dec(1000.0)));
        let automatic = |n: &Net| -> Vec<ObjectId> {
            n.s.doc
                .of_class(function::CLASS)
                .filter(|o| tp::is_path(o) && tp::is_automatic(o))
                .map(|o| o.id)
                .collect()
        };
        let first = automatic(&n);
        assert_eq!(first.len(), 1);
        n.route(&Options::default());
        assert_eq!(automatic(&n), first, "it persists");
        n.path(page, pt(0.0, 30.0), pt(200.0, 0.0), "P3", 400.0);
        n.route(&Options::default());
        assert!(automatic(&n).is_empty());
        assert_eq!(n.routed(w).get(LENGTH_KEY), Some(&Value::Dec(500.0)));
    }

    #[test]
    fn a_three_level_topology_routes_and_reports_its_lengths() {
        // Three floors: risers of 3000 mm as partial paths, the second floor's network
        // continued on another page by interruption points, a routing point with a length.
        let mut n = Net::new();
        let floors: Vec<ObjectId> = (0..3).map(|_| n.page()).collect();
        let annex = n.page();
        let k1 = n.device(floors[0], "K1", pt(0.0, 0.0), 0.0, 0.0);
        let k2 = n.device(annex, "K2", pt(100.0, 0.0), 0.0, 0.0);
        n.point(floors[0], pt(100.0, 0.0), "RP0");
        n.path(floors[0], pt(0.0, 0.0), pt(100.0, 0.0), "P0", 1000.0);
        let middle = n.point(floors[1], pt(0.0, 0.0), "RP1");
        n.set(middle, tp::LENGTH_KEY, Value::Dec(250.0));
        n.point(floors[2], pt(0.0, 0.0), "RP2");
        for (name, low, high, at) in [
            ("V1", floors[0], floors[1], pt(100.0, 0.0)),
            ("V2", floors[1], floors[2], pt(0.0, 0.0)),
        ] {
            for (page, at, height) in [(low, at, Some(3000.0)), (high, pt(0.0, 0.0), None)] {
                let (_, ch) =
                    new_partial_path(&n.s.doc, page, at, &tag(name), height, &n.c).unwrap();
                n.commit(ch);
            }
        }
        for (page, at) in [(floors[2], pt(50.0, 0.0)), (annex, pt(0.0, 0.0))] {
            let mut o = Object::new(crate::interruption::CLASS);
            o.parent = Some(page);
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text("I1".into()));
            o.props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point { at }),
            );
            n.commit(vec![Change::Insert(o)]);
        }
        n.path(floors[2], pt(0.0, 0.0), pt(50.0, 0.0), "P2", 600.0);
        n.path(annex, pt(0.0, 0.0), pt(100.0, 0.0), "P3", 400.0);
        let w = n.wire(k1, k2, "BK", "");
        assert_eq!(n.route(&Options::default()).routed, 1);
        let r = n.routed(w);
        assert_eq!(n.track(r), "-P0;-V1;-V2;-P2;-P3");
        assert_eq!(r.get(LENGTH_KEY), Some(&Value::Dec(8250.0)));
        // CON-043: routing points with a length in the track, unplaced paths left out.
        let shown = |points| {
            let out = tp::TrackOutput {
                suppress_unplaced: true,
                points,
            };
            tp::track_text(&n.s.doc, r, &n.c, out)
        };
        assert_eq!(shown(true), "-P0;-V1;-RP1;-V2;-P2;-P3");
        assert_eq!(shown(false), "-P0;-V1;-V2;-P2;-P3");
        // The report of routed connections and the path list give the same lengths.
        let passing = crate::report_topology::passing(&n.s.doc, None, &n.c);
        assert_eq!(passing.len(), 1);
        assert_eq!(passing[0].track.len(), 5);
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
        let all = order_lengths(&n.s.doc, cd::LengthUnit::Mm);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].part.as_str(), all[0].total), ("WIRE", 10_500.0));
        assert_eq!(all[0].units(), None, "no delivery length known");
        // A path's part reference stands for its routing length, and a summarized parts list
        // shows the project's order for its part.
        let path =
            n.s.doc
                .of_class(function::CLASS)
                .find(|o| tp::is_path(o))
                .unwrap()
                .id;
        let root =
            n.s.doc
                .of_class(crate::props::class::PROJECT)
                .next()
                .unwrap();
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let store_id = store.id;
        n.commit(vec![Change::Insert(store)]);
        let (part, change) = crate::parts::new_part(&n.s.doc, store_id, "DUCT", "").unwrap();
        n.commit(vec![change]);
        n.commit(vec![Change::set(part, DELIVERY_KEY, Value::Dec(2000.0))]);
        n.commit(vec![Change::set(
            path,
            function::MAIN_KEY,
            Value::Bool(true),
        )]);
        let ch = crate::part_reference::set_rows(
            &n.s.doc,
            path,
            &[crate::part_reference::Row::new("DUCT", "")],
        )
        .unwrap();
        n.commit(ch);
        let r = crate::part_reference::references(&n.s.doc, path)[0];
        let settings = crate::settings::Settings::default();
        let en = crate::value::Lang::new("en");
        let display = crate::value::DisplayFormat::new(en.clone(), en);
        let ctx = crate::derived::Context::new(&n.s.doc, &settings, display);
        let shown = |key: &str| crate::derived::value(&ctx, r, key, 0);
        assert_eq!(shown(ORDER_UNITS_KEY), Some(Value::Int(3)));
        assert_eq!(shown(ORDER_LENGTH_KEY), Some(Value::Dec(6.0)));
        assert_eq!(
            shown(TOTAL_LENGTH_KEY),
            shown("part_ref.subset_length_in_unit_of_project")
        );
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
