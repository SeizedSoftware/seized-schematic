//! Pipings (T7.35, ADR-0114; spec PRE-046…048, PRE-050, PRE-051): piping definition points
//! on autoconnecting lines, the pipings they define as signals do minus what the user takes
//! out, and the piping data walked along each piping from its definition point.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::connection::{self, End};
use crate::function::{Flag, Function};
use crate::object::{Document, Object, ObjectId};
use crate::potential::Nets;
use crate::symbol::VariantName;
use crate::value::Value;

/// A piping definition point (PRE-046).
pub const CLASS: &str = "piping_definition_point";
/// The piping data (PRE-048), on points, connections and connection definition points.
pub const NAME_KEY: &str = "piping_name";
pub const PIPE_CLASS_KEY: &str = crate::segment_template::PIPE_CLASS_KEY;
pub const SUBSTANCE_KEY: &str = crate::segment_template::SUBSTANCE_KEY;
pub const STATE_KEY: &str = "state_substance";
pub const DATA_KEYS: [&str; 4] = [NAME_KEY, PIPE_CLASS_KEY, SUBSTANCE_KEY, STATE_KEY];
/// The piping planning object a point belongs to, by id (PRE-046).
pub const PLANNING_OBJECT_KEY: &str = "piping_planning_object";
/// A connection's piping definition point, whose piping it is in.
pub const PDP_KEY: &str = "piping_definition_point";
/// A connection taken out of its piping by route editing (PRE-047).
pub const EXCLUDED_KEY: &str = "piping_excluded";
/// The branch connection of a junction carrying another substance (PRE-050).
pub const SEPARATE_KEY: &str = "separate_substance_at_junction";

pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// The piping definition points of `page`.
pub fn on_page(doc: &Document, page: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(page).filter(|o| is(o))
}

/// Place a piping definition point on the line of `page` nearest `at` within `capture` mm
/// (PRE-046), as net definition points are placed, with `data`.
pub fn place_on_line(
    doc: &Document,
    page: ObjectId,
    at: Point,
    capture: f64,
    data: &[(&str, Value)],
) -> Result<Option<(ObjectId, Vec<Change>)>, String> {
    use crate::component::{LIBRARY_KEY, NUMBER_KEY, VARIANT_KEY};
    use crate::connection_symbol as cs;
    let near = connection::page_lines(doc, page)
        .into_iter()
        .map(|(a, b)| ((a, b), cs::nearest_on_segment(a, b, at)))
        .filter(|(_, on)| on.distance(at) <= capture)
        .min_by(|(_, p), (_, q)| p.distance(at).total_cmp(&q.distance(at)));
    let Some(((a, b), on)) = near else {
        return Ok(None);
    };
    let mut changes = cs::ensure_symbol(doc, cs::PIPING_DEFINITION_POINT)?;
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    let variant: VariantName = crate::definition_point::variant_for(a, b);
    for (k, v) in [
        (LIBRARY_KEY, Value::Text(cs::LIBRARY.into())),
        (
            NUMBER_KEY,
            Value::Int(i64::from(cs::PIPING_DEFINITION_POINT)),
        ),
        (VARIANT_KEY, Value::Text(variant.label().into())),
        (
            crate::graphics::GEOMETRY_KEY,
            Value::Shape(Shape::Point { at: on }),
        ),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    for (k, v) in data {
        o.props.insert_raw(k, 0, v.clone());
    }
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok(Some((id, changes)))
}

/// The data piping planning object `seg` gives its points (PRE-046, PRE-048): its pipe
/// class and substance, and the link to it.
pub fn planning_data(seg: &Object) -> Vec<(&'static str, Value)> {
    let mut out = vec![(PLANNING_OBJECT_KEY, Value::Text(seg.id.to_string()))];
    for k in [PIPE_CLASS_KEY, SUBSTANCE_KEY] {
        let v = seg.text(k).trim();
        if !v.is_empty() {
            out.push((k, Value::Text(v.into())));
        }
    }
    out
}

/// Assign (PRE-046): point `pdp` takes piping planning object `seg`'s data.
pub fn assign(doc: &Document, pdp: ObjectId, seg: ObjectId) -> Result<Vec<Change>, String> {
    doc.get(pdp)
        .filter(|o| is(o))
        .ok_or("Select a piping definition point")?;
    let s = doc
        .get(seg)
        .filter(|s| {
            crate::segments::basic_of(doc, s) == Some(crate::segments::Basic::PipingPlanningObject)
        })
        .ok_or("Select a piping planning object")?;
    Ok(planning_data(s)
        .into_iter()
        .map(|(k, v)| Change::set(pdp, k, v))
        .collect())
}

/// Route editing (PRE-047): the change taking connection `c` out of its piping, or back in.
pub fn toggle(doc: &Document, c: ObjectId) -> Result<Change, String> {
    let o = doc
        .get(c)
        .filter(|o| o.class == connection::CLASS)
        .ok_or("Select a connection")?;
    let out = matches!(o.get(EXCLUDED_KEY), Some(Value::Bool(true)));
    Ok(Change::SetProp {
        id: c,
        key: EXCLUDED_KEY.into(),
        slot: 0,
        value: (!out).then_some(Value::Bool(true)),
    })
}

/// The piping data of one connection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Data {
    pub pdp: Option<ObjectId>,
    pub values: BTreeMap<&'static str, String>,
}

impl Data {
    fn of(o: &Object) -> Data {
        let mut d = Data {
            pdp: Some(o.id),
            values: BTreeMap::new(),
        };
        d.take(o);
        d
    }

    /// The piping values `o` gives over those held.
    fn take(&mut self, o: &Object) {
        for k in DATA_KEYS {
            let v = o.text(k).trim();
            if !v.is_empty() {
                self.values.insert(k, v.to_string());
            }
        }
    }
}

/// What joins two ends in a piping: a connection, or a passing function (`isolated` when
/// it stops the piping data, PRE-048, though not the flow).
#[derive(Debug, Clone, Copy)]
enum Step {
    Connection(ObjectId),
    Through { isolated: bool },
}

/// The pipings' graph: per function point, its neighbours, and the groups the data cross.
struct Graph {
    adjacent: HashMap<End, Vec<(End, Step)>>,
    groups: Nets,
}

fn end(function: ObjectId, point: usize) -> End {
    End { function, point }
}

/// The category of process engineering function `f` (its definition key's third segment).
fn category(f: &Object) -> Option<&str> {
    let mut parts = Function(f).definition_key().split('/');
    (parts.next() == Some("process_engineering")).then_some(())?;
    parts.nth(1)
}

/// Whether `f` defines its piping's flow direction (PRE-049): pumps, compressors, fans.
pub fn defines_direction(f: &Object) -> bool {
    matches!(
        category(f),
        Some("pump" | "air_compressor" | "compressor" | "vacuum_pump" | "ventilator")
    )
}

/// Whether `f`'s symbol aligns to the flow when inserted (PRE-049): the direction-defining
/// functions, check and control valves, crushers.
pub fn aligns_to_flow(f: &Object) -> bool {
    defines_direction(f)
        || matches!(
            category(f),
            Some("check_control_valve" | "shut_off_control_valve" | "crusher")
        )
}

fn graph(doc: &Document) -> Graph {
    let joins = |c: &Object| {
        !matches!(c.get(EXCLUDED_KEY), Some(Value::Bool(true)))
            && !matches!(c.get(SEPARATE_KEY), Some(Value::Bool(true)))
    };
    let mut adjacent: HashMap<End, Vec<(End, Step)>> = HashMap::new();
    let mut groups = Nets::new();
    let mut functions: BTreeSet<ObjectId> = BTreeSet::new();
    for c in connection::connections(doc) {
        let (Some(s), Some(t)) = (c.source(), c.target()) else {
            continue;
        };
        if !joins(c.0) {
            continue;
        }
        groups.union(s, t);
        adjacent
            .entry(s)
            .or_default()
            .push((t, Step::Connection(c.0.id)));
        adjacent
            .entry(t)
            .or_default()
            .push((s, Step::Connection(c.0.id)));
        functions.insert(s.function);
        functions.insert(t.function);
    }
    // Through functions as signals pass (PRE-048): their potential transfer; a pump from
    // its inlet (2) to its outlet (1). Signal isolation stops the data, not the flow.
    for id in &functions {
        let Some(o) = doc.get(*id) else { continue };
        let isolated = Function(o).flag(Flag::SignalIsolation);
        let mut links = crate::potential::internal_links(o);
        if defines_direction(o) && Function(o).point_count() >= 2 && !links.contains(&(2, 1)) {
            links.push((2, 1));
        }
        for (a, b) in links {
            let (ea, eb) = (end(*id, a), end(*id, b));
            if !isolated {
                groups.union(ea, eb);
            }
            adjacent
                .entry(ea)
                .or_default()
                .push((eb, Step::Through { isolated }));
            adjacent
                .entry(eb)
                .or_default()
                .push((ea, Step::Through { isolated }));
        }
    }
    Graph { adjacent, groups }
}

/// The pipings of the project (PRE-047, PRE-048): per connection, its piping's data as walked
/// from the graphically first piping definition point of its piping.
pub fn pipings(doc: &Document, options: &connection::Options) -> BTreeMap<ObjectId, Data> {
    let Graph {
        adjacent,
        mut groups,
    } = graph(doc);
    // Definition points on the courses of placed connections: piping definition points by
    // the connection's source, connection definition points by the connection.
    let pages: BTreeSet<ObjectId> = doc
        .of_class(crate::props::class::PAGE)
        .map(|p| p.id)
        .collect();
    let by_key: HashMap<(End, End), ObjectId> = connection::connections(doc)
        .filter_map(|c| Some((c.key()?, c.0.id)))
        .collect();
    let mut seeds: Vec<(&Object, End)> = Vec::new();
    let mut cdps: HashMap<ObjectId, Vec<&Object>> = HashMap::new();
    for w in connection::derive(doc, &pages, options) {
        for p in w.potential_points.iter().filter_map(|p| doc.get(*p)) {
            if is(p) && !seeds.iter().any(|(x, _)| x.id == p.id) {
                seeds.push((p, w.source));
            }
        }
        let key = (w.source.min(w.target), w.source.max(w.target));
        if let Some(c) = by_key.get(&key) {
            let list = cdps.entry(*c).or_default();
            for d in w.definition_points.iter().filter_map(|d| doc.get(*d)) {
                if !list.iter().any(|x| x.id == d.id) {
                    list.push(d);
                }
            }
        }
    }
    // The graphically first point of each piping walks it: page order, higher, further left.
    seeds.sort_by(|(a, _), (b, _)| {
        let at = |o: &Object| crate::component::insertion_point(o).unwrap_or_default();
        a.parent
            .cmp(&b.parent)
            .then(at(b).y.total_cmp(&at(a).y))
            .then(at(a).x.total_cmp(&at(b).x))
            .then(a.id.cmp(&b.id))
    });
    let mut out: BTreeMap<ObjectId, Data> = BTreeMap::new();
    let mut walked: BTreeSet<End> = BTreeSet::new();
    for (pdp, seed) in seeds {
        let root = groups.find(seed);
        if !walked.insert(root) {
            continue;
        }
        let mut queue: VecDeque<(End, Data)> = VecDeque::from([(seed, Data::of(pdp))]);
        let mut seen: BTreeSet<End> = BTreeSet::from([seed]);
        while let Some((at, data)) = queue.pop_front() {
            for (next, step) in adjacent.get(&at).cloned().unwrap_or_default() {
                if matches!(step, Step::Through { isolated: true }) {
                    continue;
                }
                let mut d = data.clone();
                if let Step::Connection(c) = step {
                    // PRE-048: a connection definition point's piping values hold from its
                    // connection on.
                    for cdp in cdps.get(&c).into_iter().flatten() {
                        d.take(cdp);
                    }
                    out.entry(c).or_insert_with(|| d.clone());
                }
                if seen.insert(next) {
                    queue.push_back((next, d));
                }
            }
        }
    }
    out
}

/// The ends a flow walk leaves from: forwards from pump outlets, backwards from pump inlets,
/// forwards from the first piping definition point of a piping with no pump.
fn flow_walk(
    doc: &Document,
    adjacent: &HashMap<End, Vec<(End, Step)>>,
    start: End,
    forward: bool,
    flows: &mut BTreeMap<ObjectId, (End, End)>,
    pumps_met: &mut Vec<End>,
) {
    let mut queue: VecDeque<End> = VecDeque::from([start]);
    let mut seen: BTreeSet<End> = BTreeSet::from([start]);
    while let Some(at) = queue.pop_front() {
        for (next, step) in adjacent.get(&at).cloned().unwrap_or_default() {
            match step {
                Step::Connection(c) => {
                    // A pump reached at the end it would itself flow out of (forwards) or in
                    // at (backwards) points against the walk.
                    if doc.get(next.function).is_some_and(defines_direction) {
                        let against = if forward { 1 } else { 2 };
                        if next.point == against && next.function != start.function {
                            pumps_met.push(next);
                        }
                        // The walk stops at a pump: it defines its own side.
                        flows
                            .entry(c)
                            .or_insert(if forward { (at, next) } else { (next, at) });
                        continue;
                    }
                    flows
                        .entry(c)
                        .or_insert(if forward { (at, next) } else { (next, at) });
                }
                Step::Through { .. } => {
                    // Through a pump only from its inlet to its outlet.
                    let pump = doc.get(at.function).is_some_and(defines_direction);
                    let wrong = if forward {
                        at.point == 1 && next.point == 2
                    } else {
                        at.point == 2 && next.point == 1
                    };
                    if pump && wrong {
                        continue;
                    }
                }
            }
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
}

/// The flows of the project's pipings (PRE-049, NEWS-013).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flows {
    /// Per connection, the end flow leaves and the end it reaches.
    pub direction: BTreeMap<ObjectId, (End, End)>,
    /// Pumps pointing against each other, as pairs of functions.
    pub against: Vec<(ObjectId, ObjectId)>,
}

/// The flow of every piping connection (PRE-049), from end to end: away from pump outlets,
/// towards pump inlets, else from the piping's first definition point outwards. And the
/// pumps pointing against each other (NEWS-013), as pairs.
pub fn flows(doc: &Document, options: &connection::Options) -> Flows {
    let Graph { adjacent, .. } = graph(doc);
    let mut out: BTreeMap<ObjectId, (End, End)> = BTreeMap::new();
    let mut contradictions: Vec<(ObjectId, ObjectId)> = Vec::new();
    let mut pumps: Vec<&Object> = doc
        .of_class(crate::function::CLASS)
        .filter(|f| defines_direction(f) && Function(f).point_count() >= 2)
        .collect();
    pumps.sort_by_key(|f| f.id);
    for p in &pumps {
        for forward in [true, false] {
            let start = end(p.id, if forward { 1 } else { 2 });
            let mut met = Vec::new();
            flow_walk(doc, &adjacent, start, forward, &mut out, &mut met);
            for m in met {
                let pair = (p.id.min(m.function), p.id.max(m.function));
                if !contradictions.contains(&pair) {
                    contradictions.push(pair);
                }
            }
        }
    }
    // Pipings without pumps: from their definition point.
    let data = pipings(doc, options);
    for (c, d) in &data {
        if out.contains_key(c) || d.pdp.is_none() {
            continue;
        }
        let Some(k) = connection::connections(doc).find(|k| k.0.id == *c) else {
            continue;
        };
        let Some(s) = k.source() else { continue };
        flow_walk(doc, &adjacent, s, true, &mut out, &mut Vec::new());
    }
    Flows {
        direction: out,
        against: contradictions,
    }
}

/// The functions flow enters `connections` at and those it leaves them at (PRE-047,
/// PRE-049): the source and the target of the piping they make.
pub fn ends(flows: &Flows, connections: &[ObjectId]) -> (Vec<ObjectId>, Vec<ObjectId>) {
    let (mut from, mut to) = (BTreeSet::new(), BTreeSet::new());
    for (a, b) in connections.iter().filter_map(|c| flows.direction.get(c)) {
        from.insert(a.function);
        to.insert(b.function);
    }
    (
        from.difference(&to).copied().collect(),
        to.difference(&from).copied().collect(),
    )
}

/// The position of function point `e` on its page.
pub fn point_at(doc: &Document, e: End) -> Option<Point> {
    let f = doc.get(e.function)?;
    let (_, v) = crate::component::placed_variant(doc, f)?;
    v.points.get(e.point.checked_sub(1)?).map(|p| p.at)
}

/// The flow under `at` on `page` (PRE-049): the direction of the piping connection whose
/// course runs within `tol` of it, as a vector.
pub fn flow_under(
    doc: &Document,
    page: ObjectId,
    at: Point,
    tol: f64,
    options: &connection::Options,
) -> Option<Point> {
    let flows = flows(doc, options).direction;
    let pages = [page].into_iter().collect();
    let hit = connection::derive(doc, &pages, options)
        .into_iter()
        .find(|w| {
            w.lines.iter().any(|(a, b)| {
                crate::connection_symbol::nearest_on_segment(*a, *b, at).distance(at) <= tol
            })
        })?;
    let key = (hit.source.min(hit.target), hit.source.max(hit.target));
    let c = connection::connections(doc).find(|c| c.key() == Some(key))?;
    let (from, to) = flows.get(&c.0.id)?;
    let (a, b) = (point_at(doc, *from)?, point_at(doc, *to)?);
    Some(Point::new(b.x - a.x, b.y - a.y))
}

/// The variant of `symbol` aligned to `flow` (PRE-049): the one whose first connection
/// point lies furthest along the flow from its second, so flow enters at the second (the
/// inlet) and leaves at the first.
pub fn aligned_variant(symbol: &crate::symbol::Symbol, flow: Point) -> Option<VariantName> {
    symbol
        .variants
        .iter()
        .filter(|(_, v)| v.points.len() >= 2)
        .map(|(name, v)| {
            let d = Point::new(
                v.points[0].at.x - v.points[1].at.x,
                v.points[0].at.y - v.points[1].at.y,
            );
            (*name, d.x * flow.x + d.y * flow.y)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, score)| *score > 0.0)
        .map(|(name, _)| name)
}

/// A container connection point's container (catalog-free link, PRE-052).
pub const CONTAINER_KEY: &str = "container_function";

pub fn is_container(f: &Object) -> bool {
    category(f) == Some("container")
}

pub fn is_flange(f: &Object) -> bool {
    category(f) == Some("container_connection_point")
}

/// The container flange `f` belongs to (PRE-052): of the containers on its page, the
/// smallest whose symbol's bounding rectangle holds its insertion point.
pub fn container_of<'a>(doc: &'a Document, f: &Object) -> Option<&'a Object> {
    let at = crate::component::insertion_point(f)?;
    let page = f.parent?;
    doc.children(page)
        .filter(|o| o.class == crate::function::CLASS && is_container(o))
        .filter_map(|o| {
            let (_, v) = crate::component::placed_variant(doc, o)?;
            let r = v
                .shapes
                .iter()
                .map(Shape::bounds)
                .reduce(seized_geom::Rect::union)?;
            (r.min.x <= at.x && at.x <= r.max.x && r.min.y <= at.y && at.y <= r.max.y)
                .then_some((o, (r.max.x - r.min.x) * (r.max.y - r.min.y)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(o, _)| o)
}

/// The change linking flange `f` to the container it lies in, or unlinking it (PRE-052).
pub fn assign_flange(doc: &Document, f: &Object) -> Option<Change> {
    let want = container_of(doc, f).map(|c| Value::Text(c.id.to_string()));
    (f.get(CONTAINER_KEY) != want.as_ref()).then(|| Change::SetProp {
        id: f.id,
        key: CONTAINER_KEY.into(),
        slot: 0,
        value: want,
    })
}

/// The pipings navigator's tree (PRE-058): substance, piping name, state, and the piping
/// definition points with them, sorted.
pub fn tree(doc: &Document) -> BTreeMap<(String, String, String), Vec<ObjectId>> {
    let mut out: BTreeMap<(String, String, String), Vec<ObjectId>> = BTreeMap::new();
    for o in doc.of_class(CLASS) {
        out.entry((
            o.text(SUBSTANCE_KEY).to_string(),
            o.text(NAME_KEY).to_string(),
            o.text(STATE_KEY).to_string(),
        ))
        .or_default()
        .push(o.id);
    }
    for v in out.values_mut() {
        v.sort();
    }
    out
}

/// Delete (PRE-058): the definition points of piping `name`; the next potential update
/// takes their data off the connections.
pub fn delete_piping(doc: &Document, name: &str) -> Vec<Change> {
    doc.of_class(CLASS)
        .filter(|o| o.text(NAME_KEY) == name)
        .map(|o| Change::Remove(o.id))
        .collect()
}

/// The connections in the piping of point `pdp` (PRE-047): what the route highlight shows.
pub fn members(doc: &Document, pdp: ObjectId, options: &connection::Options) -> Vec<ObjectId> {
    pipings(doc, options)
        .into_iter()
        .filter(|(_, d)| d.pdp == Some(pdp))
        .map(|(c, _)| c)
        .collect()
}

/// The changes giving every connection its piping data, and taking them from connections
/// no longer in a piping (PRE-048). Runs with the project-wide potential update.
pub fn sync(doc: &Document, options: &connection::Options) -> Vec<Change> {
    let data = pipings(doc, options);
    let mut out = Vec::new();
    for c in connection::connections(doc) {
        let o = c.0;
        let wanted = data.get(&o.id);
        let set = |key: &str, value: Option<Value>, out: &mut Vec<Change>| {
            if o.get(key) != value.as_ref() {
                out.push(Change::SetProp {
                    id: o.id,
                    key: key.into(),
                    slot: 0,
                    value,
                });
            }
        };
        match wanted {
            Some(d) => {
                set(
                    PDP_KEY,
                    d.pdp.map(|id| Value::Text(id.to_string())),
                    &mut out,
                );
                for k in DATA_KEYS {
                    set(k, d.values.get(k).map(|v| Value::Text(v.clone())), &mut out);
                }
            }
            // Out of every piping: what a piping gave goes, what was entered stays.
            None if !o.text(PDP_KEY).is_empty() => {
                set(PDP_KEY, None, &mut out);
                for k in DATA_KEYS {
                    set(k, None, &mut out);
                }
            }
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use crate::symbol_starter;
    use seized_geom::pt;

    fn setup() -> (Session, ObjectId, ObjectId) {
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        let ch = crate::segments::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        (s, root_id, page_id)
    }

    fn coil(s: &mut Session, page: ObjectId, y: f64) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(40.0, y),
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        id
    }

    /// K1 above K2 above K3: connections K1-K2 (top) and K2-K3 (bottom); K2 passes them on.
    fn column(s: &mut Session, page: ObjectId) -> [ObjectId; 3] {
        let ids = [
            coil(s, page, 190.0),
            coil(s, page, 150.0),
            coil(s, page, 110.0),
        ];
        s.commit(
            "pass",
            vec![Change::set(
                ids[1],
                Flag::NetConnecting.key(),
                Value::Bool(true),
            )],
        )
        .unwrap();
        ids
    }

    fn run(s: &mut Session) {
        let options = s.connections.clone();
        let changes = crate::potential::update(&s.doc, &options);
        s.commit_system("update", changes).unwrap();
    }

    /// The middles of the column's lines, top first.
    fn line_middles(s: &Session, page: ObjectId) -> Vec<Point> {
        let mut v: Vec<Point> = connection::page_lines(&s.doc, page)
            .into_iter()
            .map(|(a, b)| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
            .collect();
        v.sort_by(|a, b| b.y.total_cmp(&a.y));
        v
    }

    fn by_top(s: &Session) -> Vec<ObjectId> {
        // Connections in the column's order: the one ending highest first.
        let mut v: Vec<(f64, ObjectId)> = connection::connections(&s.doc)
            .filter_map(|c| {
                let e = c.source()?;
                let f = s.doc.get(e.function)?;
                Some((crate::component::insertion_point(f)?.y, c.0.id))
            })
            .collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().map(|(_, id)| id).collect()
    }

    /// Coil 1 of the starter library placed as variant `v` at `at`, given the process
    /// engineering definition of `category` when given.
    fn put(
        s: &mut Session,
        page: ObjectId,
        at: Point,
        v: VariantName,
        category: Option<&str>,
    ) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            v,
            at,
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        if let Some(cat) = category {
            let lib = crate::function_definitions::library();
            let of_category = |d: &&crate::function_definitions::Definition| {
                d.key.split('/').nth(2) == Some(cat)
                    && d.key.starts_with("process_engineering/")
                    && !d.general
                    && !d.key.ends_with("/graphic")
            };
            // Two points where the category has such definitions (pumps), else its first.
            let key = lib
                .definitions
                .iter()
                .filter(of_category)
                .find(|d| d.key.contains("2_connection_points"))
                .or_else(|| lib.definitions.iter().find(of_category))
                .map(|d| d.key.clone())
                .unwrap_or_else(|| panic!("a {cat} definition"));
            s.commit_system(
                "definition",
                vec![Change::set(
                    id,
                    crate::function::DEFINITION_KEY,
                    Value::Text(key),
                )],
            )
            .unwrap();
        }
        id
    }

    #[test]
    fn a_pump_on_a_left_to_right_line_faces_its_inlet_left() {
        // PRE-049 acceptance: a pump's outlet feeds a line to the right; a second pump
        // inserted on it takes the variant with its inlet (point 2) left.
        let (mut s, _, page) = setup();
        let y = 100.0;
        put(&mut s, page, pt(40.0, y), VariantName::D, Some("pump"));
        put(&mut s, page, pt(80.0, y), VariantName::B, None);
        run(&mut s);
        let options = s.connections.clone();
        let flow = flow_under(&s.doc, page, pt(60.0, y), 2.0, &options).expect("a flow");
        assert!(
            flow.x > 0.0 && flow.y.abs() < 1e-9,
            "left to right: {flow:?}"
        );
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let v = aligned_variant(&sym, flow).unwrap();
        let points = &sym.variants[&v].points;
        assert!(
            points[1].at.x < points[0].at.x,
            "inlet left of outlet in {v:?}"
        );
        // Flow the other way, the other variant.
        let back = aligned_variant(&sym, Point::new(-1.0, 0.0)).unwrap();
        assert_ne!(back, v);
    }

    #[test]
    fn two_pumps_pointing_at_each_other_are_reported() {
        // NEWS-013 acceptance.
        let (mut s, _, page) = setup();
        let y = 100.0;
        let a = put(&mut s, page, pt(40.0, y), VariantName::D, Some("pump"));
        let b = put(&mut s, page, pt(80.0, y), VariantName::B, Some("pump"));
        run(&mut s);
        let options = s.connections.clone();
        let against = flows(&s.doc, &options).against;
        assert_eq!(against, [(a.min(b), a.max(b))]);
        let issues = crate::check::found(&s.doc, crate::check::numbers::PIPING_DIRECTION);
        assert_eq!(issues.len(), 1);
        // One pump turned round: no contradiction.
        let (_, _) = (a, b);
        let (mut s, _, page) = setup();
        put(&mut s, page, pt(40.0, y), VariantName::D, Some("pump"));
        put(&mut s, page, pt(80.0, y), VariantName::D, None);
        run(&mut s);
        let options = s.connections.clone();
        assert!(flows(&s.doc, &options).against.is_empty());
    }

    #[test]
    fn a_piping_that_starts_elsewhere_than_planned_is_reported() {
        // PRE-041: source and target on the diagram against the pre-planning.
        use crate::check::{found, numbers::PIPING_ENDS};
        use crate::segment_graphics::{SOURCE_KEY, TARGET_KEY, end_value};
        use crate::segments::{Basic, new_segment};
        let (mut s, root, page) = setup();
        let y = 100.0;
        let pump = put(&mut s, page, pt(40.0, y), VariantName::D, Some("pump"));
        let tank = put(&mut s, page, pt(80.0, y), VariantName::B, None);
        run(&mut s);
        let mut segment = |parent, kind: Basic, d: &str| {
            let (id, ch) = new_segment(&s.doc, parent, &kind.builtin_name(), d).unwrap();
            s.commit("segment", vec![ch]).unwrap();
            id
        };
        let area = segment(root, Basic::StructureSegment, "A1");
        let planned_pump = segment(area, Basic::PlanningObject, "P1");
        let planned_tank = segment(area, Basic::PlanningObject, "T1");
        let pipe = segment(area, Basic::PipingPlanningObject, "L1");
        let link = |f: ObjectId, seg: ObjectId| {
            let key = crate::planning::LINK_KEY;
            Change::set(f, key, Value::Text(seg.to_string()))
        };
        let ends = |from: ObjectId, to: ObjectId| {
            vec![
                Change::set(pipe, SOURCE_KEY, end_value(from)),
                Change::set(pipe, TARGET_KEY, end_value(to)),
            ]
        };
        let mut changes = vec![link(pump, planned_pump), link(tank, planned_tank)];
        changes.extend(ends(planned_pump, planned_tank));
        s.commit_system("plan", changes).unwrap();
        let data = [(PLANNING_OBJECT_KEY, Value::Text(pipe.to_string()))];
        let (pdp, ch) = place_on_line(&s.doc, page, pt(60.0, y), 2.0, &data)
            .unwrap()
            .unwrap();
        s.commit("pdp", ch).unwrap();
        run(&mut s);
        assert!(found(&s.doc, PIPING_ENDS).is_empty(), "as planned");
        s.commit_system("turn", ends(planned_tank, planned_pump))
            .unwrap();
        let issues = found(&s.doc, PIPING_ENDS);
        assert_eq!(issues.len(), 2, "both ends");
        assert!(issues.iter().all(|i| i.object == Some(pdp)));
        assert_eq!(issues[0].args[1], "source");
        // Planned to come from the area as a whole: the pump is in it.
        s.commit_system("area", ends(area, area)).unwrap();
        assert!(found(&s.doc, PIPING_ENDS).is_empty());
    }

    #[test]
    fn a_flange_dropped_in_a_container_is_assigned_to_it() {
        // PRE-052 acceptance.
        let (mut s, _, page) = setup();
        let container = put(
            &mut s,
            page,
            pt(100.0, 100.0),
            VariantName::A,
            Some("container"),
        );
        let (_, v) =
            crate::component::placed_variant(&s.doc, s.doc.get(container).unwrap()).unwrap();
        let r = v
            .shapes
            .iter()
            .map(Shape::bounds)
            .reduce(seized_geom::Rect::union)
            .unwrap();
        let inside = Point::new((r.min.x + r.max.x) / 2.0, (r.min.y + r.max.y) / 2.0);
        let flange = put(
            &mut s,
            page,
            inside,
            VariantName::B,
            Some("container_connection_point"),
        );
        let outside = put(
            &mut s,
            page,
            pt(200.0, 50.0),
            VariantName::B,
            Some("container_connection_point"),
        );
        let ch = assign_flange(&s.doc, s.doc.get(flange).unwrap()).unwrap();
        s.commit_system("assign", vec![ch]).unwrap();
        assert_eq!(
            s.doc.get(flange).unwrap().text(CONTAINER_KEY),
            container.to_string()
        );
        assert!(container_of(&s.doc, s.doc.get(outside).unwrap()).is_none());
    }

    #[test]
    fn deleting_a_piping_removes_its_points() {
        // PRE-058 acceptance.
        let (mut s, _, page) = setup();
        column(&mut s, page);
        run(&mut s);
        let at = line_middles(&s, page)[0];
        let data = [
            (NAME_KEY, Value::Text("L1".into())),
            (SUBSTANCE_KEY, Value::Text("Water".into())),
        ];
        let (pdp, ch) = place_on_line(&s.doc, page, at, 2.0, &data)
            .unwrap()
            .unwrap();
        s.commit("pdp", ch).unwrap();
        let t = tree(&s.doc);
        assert_eq!(
            t[&("Water".to_string(), "L1".to_string(), String::new())],
            [pdp]
        );
        s.commit("delete", delete_piping(&s.doc, "L1")).unwrap();
        assert!(s.doc.get(pdp).is_none());
        run(&mut s);
        assert!(
            connection::connections(&s.doc).all(|c| c.0.text(NAME_KEY).is_empty()),
            "the update takes the data off"
        );
    }

    #[test]
    fn a_placed_piping_planning_object_gives_its_point_class_and_substance() {
        // PRE-046 acceptance.
        let (mut s, root, page) = setup();
        column(&mut s, page);
        run(&mut s);
        let (area, ch) = crate::segments::new_segment(
            &s.doc,
            root,
            &crate::segments::Basic::StructureSegment.builtin_name(),
            "A1",
        )
        .unwrap();
        s.commit("area", vec![ch]).unwrap();
        let (po, ch) = crate::segments::new_segment(
            &s.doc,
            area,
            &crate::segments::Basic::PipingPlanningObject.builtin_name(),
            "P1",
        )
        .unwrap();
        s.commit("po", vec![ch]).unwrap();
        s.commit(
            "data",
            vec![
                Change::set(po, PIPE_CLASS_KEY, Value::Text("PN16".into())),
                Change::set(po, SUBSTANCE_KEY, Value::Text("Water".into())),
            ],
        )
        .unwrap();
        let at = line_middles(&s, page)[0];
        let data = planning_data(s.doc.get(po).unwrap());
        let (pdp, ch) = place_on_line(&s.doc, page, at, 2.0, &data)
            .unwrap()
            .unwrap();
        s.commit("pdp", ch).unwrap();
        let o = s.doc.get(pdp).unwrap();
        assert_eq!(o.text(PIPE_CLASS_KEY), "PN16");
        assert_eq!(o.text(SUBSTANCE_KEY), "Water");
        assert_eq!(o.text(PLANNING_OBJECT_KEY), po.to_string());
        // The piping's connections take them.
        run(&mut s);
        let conns = by_top(&s);
        for c in &conns {
            assert_eq!(s.doc.get(*c).unwrap().text(SUBSTANCE_KEY), "Water");
        }
    }

    #[test]
    fn a_line_removed_from_its_piping_leaves_it() {
        // PRE-047 acceptance: the removed connection is no longer a member (highlighted)
        // and loses the piping's data.
        let (mut s, _, page) = setup();
        column(&mut s, page);
        run(&mut s);
        let at = line_middles(&s, page)[0];
        let (pdp, ch) = place_on_line(
            &s.doc,
            page,
            at,
            2.0,
            &[(NAME_KEY, Value::Text("L1".into()))],
        )
        .unwrap()
        .unwrap();
        s.commit("pdp", ch).unwrap();
        run(&mut s);
        let conns = by_top(&s);
        let options = s.connections.clone();
        assert_eq!(members(&s.doc, pdp, &options).len(), 2);
        let ch = toggle(&s.doc, conns[1]).unwrap();
        s.commit("route", vec![ch]).unwrap();
        run(&mut s);
        assert_eq!(members(&s.doc, pdp, &options), [conns[0]]);
        assert_eq!(s.doc.get(conns[1]).unwrap().text(NAME_KEY), "");
        assert_eq!(s.doc.get(conns[0]).unwrap().text(NAME_KEY), "L1");
    }

    #[test]
    fn a_later_connection_definition_points_class_wins_after_it() {
        // PRE-048 acceptance.
        let (mut s, _, page) = setup();
        column(&mut s, page);
        run(&mut s);
        let lines = line_middles(&s, page);
        let (_, ch) = place_on_line(
            &s.doc,
            page,
            lines[0],
            2.0,
            &[(PIPE_CLASS_KEY, Value::Text("A".into()))],
        )
        .unwrap()
        .unwrap();
        s.commit("pdp", ch).unwrap();
        let (_, ch) = crate::definition_point::place(
            &s.doc,
            page,
            lines[1],
            2.0,
            None,
            &[(PIPE_CLASS_KEY, Value::Text("B".into()))],
        )
        .unwrap()
        .unwrap();
        s.commit("cdp", ch).unwrap();
        run(&mut s);
        let conns = by_top(&s);
        let class = |c: ObjectId| s.doc.get(c).unwrap().text(PIPE_CLASS_KEY).to_string();
        assert_eq!(class(conns[0]), "A");
        assert_eq!(class(conns[1]), "B");
        // PRE-041: the connection with the other class is reported.
        let issues = crate::check::found(&s.doc, crate::check::numbers::PIPING_OTHER_CLASS);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].args[1..], ["B", "A"]);
        // Signal isolation stops the piping.
        let k2 = {
            let e = connection::connections(&s.doc)
                .find(|c| c.0.id == conns[1])
                .and_then(|c| c.source())
                .unwrap();
            e.function
        };
        s.commit(
            "isolate",
            vec![Change::set(
                k2,
                Flag::SignalIsolation.key(),
                Value::Bool(true),
            )],
        )
        .unwrap();
        run(&mut s);
        let conns = by_top(&s);
        assert_eq!(s.doc.get(conns[1]).unwrap().text(PDP_KEY), "");
    }
}
