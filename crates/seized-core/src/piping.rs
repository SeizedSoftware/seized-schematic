//! Pipings (T7.35, ADR-0114; spec PRE-046…048, PRE-050, PRE-051): piping definition points
//! on autoconnecting lines, the pipings they define as signals do minus what the user takes
//! out, and the piping data walked along each piping from its definition point.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::connection::{self, End};
use crate::connection_data as cd;
use crate::connection_symbol as cs;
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
/// What the last update gave a connection from its piping, as JSON by property.
pub const TRANSFERRED_KEY: &str = "piping_transferred";
/// The definition point whose cross-section or diameter a piping's connection takes.
pub const SIZE_KEY: &str = "piping_size_point";
/// The connection's source and target follow the flow of its piping (PRE-042).
pub const FLOW_KEY: &str = "piping_flow";
/// Source and target of the piping are exchanged at its definition point (PRE-047).
pub const EXCHANGE_KEY: &str = "piping_exchange_source_and_target";
/// Project setting (PRE-042): the connections of a piping run in one direction.
pub const LOGIC_SETTING: &str = "project.pandi.piping_logic";
/// The branch of a piping junction carries another substance (PRE-050).
pub const SEPARATE_KEY: &str = "separate_substance_at_junction";

/// Project setting (PRE-048): the unit of diameters entered for pipings.
pub const DIAMETER_UNIT_SETTING: &str = "project.pandi.diameter_unit";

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

/// Dragging from `from` to `to` (PRE-046): a piping definition point on every line crossed,
/// each with `data`.
pub fn place_across(
    doc: &Document,
    page: ObjectId,
    from: Point,
    to: Point,
    data: &[(&str, Value)],
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let (_, crossings) = crate::definition_point::place_across(doc, page, from, to, None)?;
    let mut ids = Vec::new();
    let mut changes = Vec::new();
    for c in crossings {
        let Change::Insert(o) = c else { continue };
        let Some(at) = crate::definition_point::insertion_point(&o) else {
            continue;
        };
        if let Some((id, ch)) = place_on_line(doc, page, at, 1e-3, data)? {
            // The symbol is loaded once.
            changes.extend(
                ch.into_iter()
                    .filter(|c| ids.is_empty() || matches!(c, Change::Insert(o) if o.id == id)),
            );
            ids.push(id);
        }
    }
    Ok((ids, changes))
}

/// What a piping planning object gives its points (PRE-048).
pub const PLANNED_KEYS: [&str; 4] = [
    PIPE_CLASS_KEY,
    SUBSTANCE_KEY,
    cd::CROSS_SECTION_KEY,
    cd::CROSS_SECTION_UNIT_KEY,
];

/// The data piping planning object `seg` gives its points (PRE-046, PRE-048): its pipe
/// class, substance and diameter, and the link to it.
pub fn planning_data(seg: &Object) -> Vec<(&'static str, Value)> {
    let mut out = vec![(PLANNING_OBJECT_KEY, Value::Text(seg.id.to_string()))];
    out.extend(
        PLANNED_KEYS
            .into_iter()
            .filter_map(|k| Some((k, planned(seg, k)?))),
    );
    out
}

/// What piping planning object `seg` gives its points under `key` of [`PLANNED_KEYS`]: a
/// diameter, a length there, as the text and unit connections have.
pub fn planned(seg: &Object, key: &str) -> Option<Value> {
    let diameter = || match seg.get(cd::CROSS_SECTION_KEY)? {
        Value::Quantity(q) => Some(q),
        _ => None,
    };
    match key {
        cd::CROSS_SECTION_KEY => {
            let q = diameter()?;
            Some(Value::Text(q.format_number(q.group.base(), 3)))
        }
        // Lengths are held in millimetres.
        cd::CROSS_SECTION_UNIT_KEY => {
            diameter().map(|_| Value::Int(crate::format::Choice::code(cd::CrossSectionUnit::Mm)))
        }
        _ => seg
            .get(key)
            .filter(|v| v.as_text().is_none_or(|t| !t.trim().is_empty()))
            .cloned(),
    }
}

/// The graphically first of definition points `points`: by page order, then from the top
/// down and from left to right.
pub fn graphically_first<'a>(doc: &Document, points: &[&'a Object]) -> Option<&'a Object> {
    let pages = crate::page::pages(doc, &Default::default());
    let place = |p: &Object| {
        let page = pages.iter().position(|q| Some(q.id()) == p.parent);
        let at = crate::component::insertion_point(p).unwrap_or(Point::ORIGIN);
        (page.unwrap_or(usize::MAX), -at.y, at.x)
    };
    points.iter().copied().min_by(|a, b| {
        let (a, b) = (place(a), place(b));
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(a.2.total_cmp(&b.2))
    })
}

/// The states given to substance `substance` anywhere in the project (PRE-046), sorted.
pub fn states_of(doc: &Document, substance: &str) -> Vec<String> {
    let states: BTreeSet<String> = doc
        .of_class(CLASS)
        .chain(doc.of_class(crate::definition_point::CLASS))
        .filter(|o| o.text(SUBSTANCE_KEY) == substance)
        .map(|o| o.text(STATE_KEY).trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    states.into_iter().collect()
}

/// The cross-sections and diameters of the parts in `parts`, a parts database (PRE-046), with
/// the unit the part gives, in natural order.
pub fn part_diameters(parts: &Document) -> Vec<(String, Option<cd::CrossSectionUnit>)> {
    use crate::format::Choice;
    const UNIT: &str = "part.unit_for_connection_cross_section_diameter";
    const OWN: &str = "part.cross_section";
    let unit = |part: Option<&Object>| {
        let code = part?.get(UNIT).and_then(Value::as_int)?;
        Some(cd::CrossSectionUnit::from_code(code))
    };
    let text = |v: &Value| match v {
        Value::Dec(d) => d.to_string(),
        v => v.as_text().unwrap_or_default().trim().to_string(),
    };
    let own = doc_values(parts, crate::parts::CLASS, OWN);
    let templates = doc_values(
        parts,
        crate::function_template::CLASS,
        crate::cable_parts::CROSS_SECTION_KEY,
    );
    let mut out: Vec<(String, Option<cd::CrossSectionUnit>)> = own
        .map(|(o, v)| (text(v), unit(Some(o))))
        .chain(templates.map(|(o, v)| (text(v), unit(o.parent.and_then(|p| parts.get(p))))))
        .filter(|(t, _)| !t.is_empty())
        .collect();
    out.sort_by(|a, b| {
        use crate::page::NaturalKey;
        NaturalKey::new(&a.0)
            .cmp(&NaturalKey::new(&b.0))
            .then_with(|| a.1.map(|u| u.code()).cmp(&b.1.map(|u| u.code())))
    });
    out.dedup();
    out
}

fn doc_values<'a>(
    doc: &'a Document,
    class: &'a str,
    key: &'a str,
) -> impl Iterator<Item = (&'a Object, &'a Value)> {
    doc.of_class(class)
        .filter_map(move |o| Some((o, o.get(key)?)))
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

/// The piping data of one connection.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Data {
    pub pdp: Option<ObjectId>,
    pub values: BTreeMap<&'static str, String>,
    /// The definition point whose cross-section or diameter holds here.
    pub size: Option<ObjectId>,
}

impl Data {
    fn of(o: &Object) -> Data {
        let mut d = Data {
            pdp: Some(o.id),
            ..Data::default()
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
        if !o.text(cd::CROSS_SECTION_KEY).trim().is_empty() {
            self.size = Some(o.id);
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

impl Graph {
    fn neighbours(&self, at: End) -> &[(End, Step)] {
        self.adjacent.get(&at).map_or(&[], Vec::as_slice)
    }

    fn join(&mut self, a: End, b: End, step: Step) {
        if !matches!(step, Step::Through { isolated: true }) {
            self.groups.union(a, b);
        }
        self.adjacent.entry(a).or_default().push((b, step));
        self.adjacent.entry(b).or_default().push((a, step));
    }

    /// Every end the piping reaches from `start` without going along connection `without`.
    fn side(&self, start: End, without: ObjectId) -> BTreeSet<End> {
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            for (next, step) in self.neighbours(at) {
                if !matches!(step, Step::Connection(c) if *c == without) && seen.insert(*next) {
                    queue.push_back(*next);
                }
            }
        }
        seen
    }
}

/// A piping definition point on the course of a placed connection.
struct Seed<'a> {
    point: &'a Object,
    connection: ObjectId,
    /// An end of that connection.
    end: End,
}

/// The branch of a piping junction (PRE-050): its third connection point, the ends of the
/// connection it lies on, and whether it carries a substance of its own.
struct Branch {
    point: End,
    through: (End, End),
    separate: bool,
}

/// What lies on the courses of the placed connections: found once for data and flow.
#[derive(Default)]
struct Courses<'a> {
    /// The graphically first point of each piping first: page order, higher, further left.
    seeds: Vec<Seed<'a>>,
    /// The connection definition points of each connection.
    points: HashMap<ObjectId, Vec<&'a Object>>,
    branches: Vec<Branch>,
}

fn courses<'a>(doc: &'a Document, options: &connection::Options) -> Courses<'a> {
    let mut out = Courses::default();
    let junctions: Vec<(&Object, Point)> = doc
        .of_class(cs::CLASS)
        .filter(|o| cs::is_piping_junction(o))
        .filter_map(|o| Some((o, cs::ConnectionSymbol(o).insertion_point()?)))
        .collect();
    if junctions.is_empty() && doc.of_class(CLASS).next().is_none() {
        return out;
    }
    let pages: BTreeSet<ObjectId> = doc
        .of_class(crate::props::class::PAGE)
        .map(|p| p.id)
        .collect();
    let by_key: HashMap<(End, End), ObjectId> = connection::connections(doc)
        .filter_map(|c| Some((c.key()?, c.0.id)))
        .collect();
    for w in connection::derive(doc, &pages, options) {
        let Some(c) = by_key
            .get(&(w.source.min(w.target), w.source.max(w.target)))
            .copied()
        else {
            continue;
        };
        for p in w.potential_points.iter().filter_map(|p| doc.get(*p)) {
            if is(p) && !out.seeds.iter().any(|s| s.point.id == p.id) {
                out.seeds.push(Seed {
                    point: p,
                    connection: c,
                    end: w.source,
                });
            }
        }
        let list = out.points.entry(c).or_default();
        for d in w.definition_points.iter().filter_map(|d| doc.get(*d)) {
            if !list.iter().any(|x| x.id == d.id) {
                list.push(d);
            }
        }
        for (j, at) in &junctions {
            let point = end(j.id, cs::PIPING_BRANCH_POINT);
            let here = j.parent.is_some_and(|p| w.pages.contains(&p))
                && point != w.source
                && point != w.target
                && w.lines
                    .iter()
                    .any(|(a, b)| cs::nearest_on_segment(*a, *b, *at).distance(*at) < 1e-6);
            if here && !out.branches.iter().any(|b| b.point == point) {
                out.branches.push(Branch {
                    point,
                    through: (w.source, w.target),
                    separate: matches!(j.get(SEPARATE_KEY), Some(Value::Bool(true))),
                });
            }
        }
    }
    out.seeds.sort_by(|a, b| {
        let at = |o: &Object| crate::component::insertion_point(o).unwrap_or_default();
        let (a, b) = (a.point, b.point);
        a.parent
            .cmp(&b.parent)
            .then(at(b).y.total_cmp(&at(a).y))
            .then(at(a).x.total_cmp(&at(b).x))
            .then(a.id.cmp(&b.id))
    });
    out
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

fn graph(doc: &Document, courses: &Courses<'_>) -> Graph {
    let mut out = Graph {
        adjacent: HashMap::new(),
        groups: Nets::new(),
    };
    let mut functions: BTreeSet<ObjectId> = BTreeSet::new();
    for c in connection::connections(doc) {
        let (Some(s), Some(t)) = (c.source(), c.target()) else {
            continue;
        };
        if matches!(c.0.get(EXCLUDED_KEY), Some(Value::Bool(true))) {
            continue;
        }
        out.join(s, t, Step::Connection(c.0.id));
        functions.insert(s.function);
        functions.insert(t.function);
    }
    // Through functions as signals pass (PRE-048): their potential transfer; a pump from
    // its inlet (2) to its outlet (1). Signal isolation stops the data, not the flow.
    for id in &functions {
        let Some(o) = doc.get(*id).filter(|o| o.class == crate::function::CLASS) else {
            continue;
        };
        let isolated = Function(o).flag(Flag::SignalIsolation);
        for (a, b) in passes(o) {
            out.join(end(*id, a), end(*id, b), Step::Through { isolated });
        }
    }
    // PRE-050: a junction's branch goes on from the piping it lies on.
    for b in &courses.branches {
        let step = Step::Through {
            isolated: b.separate,
        };
        out.join(b.through.0, b.point, step);
        out.join(b.through.1, b.point, step);
    }
    out
}

/// The pairs of connection points function `o` passes a piping between.
fn passes(o: &Object) -> Vec<(usize, usize)> {
    let mut links = crate::potential::internal_links(o);
    if defines_direction(o)
        && Function(o).point_count() >= 2
        && !links.contains(&(2, 1))
        && !links.contains(&(1, 2))
    {
        links.push((2, 1));
    }
    links
}

/// The pipings of the project (PRE-047, PRE-048): per connection, its piping's data as walked
/// from the graphically first piping definition point of its piping.
pub fn pipings(doc: &Document, options: &connection::Options) -> BTreeMap<ObjectId, Data> {
    let courses = courses(doc, options);
    data_of(&mut graph(doc, &courses), &courses)
}

fn data_of(graph: &mut Graph, courses: &Courses<'_>) -> BTreeMap<ObjectId, Data> {
    let mut out: BTreeMap<ObjectId, Data> = BTreeMap::new();
    let mut walked: BTreeSet<End> = BTreeSet::new();
    for seed in &courses.seeds {
        let root = graph.groups.find(seed.end);
        if !walked.insert(root) {
            continue;
        }
        let mut queue = VecDeque::from([(seed.end, Data::of(seed.point))]);
        let mut seen: BTreeSet<End> = BTreeSet::from([seed.end]);
        while let Some((at, data)) = queue.pop_front() {
            for (next, step) in graph.neighbours(at) {
                let mut d = data.clone();
                match step {
                    Step::Through { isolated: true } => continue,
                    Step::Through { .. } => {}
                    Step::Connection(c) => {
                        // PRE-048: a connection definition point's piping values hold from
                        // its connection on.
                        for point in courses.points.get(c).into_iter().flatten() {
                            d.take(point);
                        }
                        out.entry(*c).or_insert_with(|| d.clone());
                    }
                }
                if seen.insert(*next) {
                    queue.push_back((*next, d));
                }
            }
        }
    }
    out
}

/// Walks the flow from `start`, `forward` with it or back against it, over ends not in
/// `seen` yet, and notes the pumps met that point against the walk.
fn flow_walk(
    doc: &Document,
    graph: &Graph,
    start: End,
    forward: bool,
    mut seen: BTreeSet<End>,
    flows: &mut BTreeMap<ObjectId, (End, End)>,
    pumps_met: &mut Vec<End>,
) {
    let mut queue: VecDeque<End> = VecDeque::from([start]);
    seen.insert(start);
    while let Some(at) = queue.pop_front() {
        for (next, step) in graph.neighbours(at).iter().copied() {
            if seen.contains(&next) {
                continue;
            }
            let pump = doc.get(next.function).is_some_and(defines_direction);
            match step {
                Step::Connection(c) => {
                    flows
                        .entry(c)
                        .or_insert(if forward { (at, next) } else { (next, at) });
                    if pump {
                        // The walk stops at a pump, which defines its own side. Reached at
                        // the end it would itself flow out of (forwards) or in at
                        // (backwards), it points against the walk.
                        let against = if forward { 1 } else { 2 };
                        if next.point == against && next.function != start.function {
                            pumps_met.push(next);
                        }
                        continue;
                    }
                }
                Step::Through { .. } => {
                    // Through a pump only from its inlet to its outlet.
                    let wrong = if forward {
                        at.point == 1 && next.point == 2
                    } else {
                        at.point == 2 && next.point == 1
                    };
                    if pump && at.function == next.function && wrong {
                        continue;
                    }
                }
            }
            seen.insert(next);
            queue.push_back(next);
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
/// towards pump inlets, else as the piping's first definition point says. And the pumps
/// pointing against each other (NEWS-013), as pairs.
pub fn flows(doc: &Document, options: &connection::Options) -> Flows {
    let courses = courses(doc, options);
    flows_in(doc, options, &graph(doc, &courses), &courses)
}

fn flows_in(
    doc: &Document,
    options: &connection::Options,
    graph: &Graph,
    courses: &Courses<'_>,
) -> Flows {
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
            flow_walk(
                doc,
                graph,
                start,
                forward,
                BTreeSet::new(),
                &mut out,
                &mut met,
            );
            for m in met {
                let pair = (p.id.min(m.function), p.id.max(m.function));
                if !contradictions.contains(&pair) {
                    contradictions.push(pair);
                }
            }
        }
    }
    // Pipings without pumps: from their definition point both ways.
    for seed in &courses.seeds {
        if out.contains_key(&seed.connection) {
            continue;
        }
        let Some((from, to)) = seed_direction(doc, options, graph, seed) else {
            continue;
        };
        out.insert(seed.connection, (from, to));
        let ends = BTreeSet::from([from, to]);
        for (start, forward) in [(to, true), (from, false)] {
            let mut met = Vec::new();
            flow_walk(doc, graph, start, forward, ends.clone(), &mut out, &mut met);
        }
    }
    Flows {
        direction: out,
        against: contradictions,
    }
}

/// The direction a piping definition point gives the connection it lies on (PRE-047): from
/// the device planned as the source of its planning object, or towards the one planned as
/// its target; else as the connection's own source and target are determined, turned round
/// by "Exchange source and target" at the point.
fn seed_direction(
    doc: &Document,
    options: &connection::Options,
    graph: &Graph,
    seed: &Seed<'_>,
) -> Option<(End, End)> {
    let (a, b) = connection::ConnectionRef::of(doc.get(seed.connection)?)?.key()?;
    let (s, t) = connection::orient(doc, a, b, options);
    if let Some(from_s) = planned_direction(doc, graph, seed, s, t) {
        return Some(if from_s { (s, t) } else { (t, s) });
    }
    let exchanged = matches!(seed.point.get(EXCHANGE_KEY), Some(Value::Bool(true)));
    Some(if exchanged { (t, s) } else { (s, t) })
}

/// Whether the piping planning object of `seed` has the flow run from `s` to `t` (`true`) or
/// back (`false`); none when it names no source and target placed on the piping.
fn planned_direction(
    doc: &Document,
    graph: &Graph,
    seed: &Seed<'_>,
    s: End,
    t: End,
) -> Option<bool> {
    use crate::segment_graphics as sgr;
    let plan = doc.get(ObjectId::parse(seed.point.text(PLANNING_OBJECT_KEY))?)?;
    let planned = |ends: &BTreeSet<End>, segment: ObjectId| {
        ends.iter().any(|e| {
            doc.get(e.function)
                .and_then(crate::planning::linked_segment)
                .and_then(|x| doc.get(x))
                .is_some_and(|x| {
                    crate::segments::chain(doc, x)
                        .iter()
                        .any(|x| x.id == segment)
                })
        })
    };
    let (near, far) = (
        graph.side(s, seed.connection),
        graph.side(t, seed.connection),
    );
    let side = |key: &str| -> Option<bool> {
        let wanted = sgr::end_of(plan, key)?;
        match (planned(&near, wanted), planned(&far, wanted)) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    };
    side(sgr::SOURCE_KEY).or_else(|| side(sgr::TARGET_KEY).map(|at_s| !at_s))
}

/// Whether the planning object of piping definition point `pdp` says where the piping starts
/// and ends, so that its direction is not exchanged at the point (PRE-047).
pub fn is_directed_by_plan(doc: &Document, pdp: &Object) -> bool {
    use crate::segment_graphics as sgr;
    ObjectId::parse(pdp.text(PLANNING_OBJECT_KEY))
        .and_then(|id| doc.get(id))
        .is_some_and(|plan| {
            [sgr::SOURCE_KEY, sgr::TARGET_KEY]
                .iter()
                .all(|k| sgr::end_of(plan, k).is_some())
        })
}

/// The connections whose definition points turn them round against the flow of their piping
/// (PRE-049): the flow decides unless "Exchange source and target" is set at one.
pub fn exchanged_against_flow(doc: &Document, options: &connection::Options) -> Vec<ObjectId> {
    let flows = flows(doc, options);
    connection::connections(doc)
        .filter(|c| c.exchanged() && flows.direction.contains_key(&c.0.id))
        .map(|c| c.0.id)
        .collect()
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

/// The lines of page `page` whose connections have a direction (PRE-049), each from where
/// the flow comes. Reads the connections as last updated.
pub fn directed_courses(
    doc: &Document,
    page: ObjectId,
) -> Vec<(&Object, Vec<connection::Segment>)> {
    courses_along(doc, page, has_flow)
}

/// The lines on `page` of the piping of point `pdp`, each the way its connection runs
/// (PRE-047): what route editing shows.
pub fn route_lines(doc: &Document, page: ObjectId, pdp: ObjectId) -> Vec<connection::Segment> {
    let pdp = pdp.to_string();
    courses_along(doc, page, |o| o.text(PDP_KEY) == pdp)
        .into_iter()
        .flat_map(|(_, lines)| lines)
        .collect()
}

/// The lines on `page` of the connections `keep` picks, each from its connection's start.
fn courses_along(
    doc: &Document,
    page: ObjectId,
    keep: impl Fn(&Object) -> bool,
) -> Vec<(&Object, Vec<connection::Segment>)> {
    let same = |p: Point, q: Point| p.distance(q) < 1e-6;
    connection::page_courses(doc, page)
        .into_iter()
        .filter(|(o, _)| keep(o))
        .filter_map(|(o, mut lines)| {
            let c = connection::ConnectionRef::of(o)?;
            let (from, to) = if c.exchanged() {
                (c.target()?, c.source()?)
            } else {
                (c.source()?, c.target()?)
            };
            let (first, last) = (lines.first()?.0, lines.last()?.1);
            let at = |e: End| point_at(doc, e);
            // A course is tracked from either end; on another page only one half of it lies.
            let backwards = at(from).is_some_and(|p| same(p, last) && !same(p, first))
                || at(to).is_some_and(|p| same(p, first) && !same(p, last));
            if backwards {
                lines.reverse();
                for l in &mut lines {
                    *l = (l.1, l.0);
                }
            }
            Some((o, lines))
        })
        .collect()
}

/// Whether the update gave connection `o` the direction of its piping (PRE-042).
pub fn has_flow(o: &Object) -> bool {
    matches!(o.get(FLOW_KEY), Some(Value::Bool(true)))
}

/// The line of `page` within `tol` of `at` and what flows there (PRE-049).
struct Under {
    line: connection::Segment,
    /// The connection's ends at the line's first and second point.
    ends: (End, End),
    /// Whether the flow runs from the line's first point to its second; none unknown.
    forward: Option<bool>,
}

fn line_under(
    doc: &Document,
    page: ObjectId,
    at: Point,
    tol: f64,
    options: &connection::Options,
) -> Option<Under> {
    let pages = [page].into_iter().collect();
    let on = |(a, b): &&connection::Segment| {
        a.distance(*b) > 1e-6 && cs::nearest_on_segment(*a, *b, at).distance(at) <= tol
    };
    let hit = connection::derive(doc, &pages, options)
        .into_iter()
        .find(|w| w.lines.iter().any(|l| on(&l)))?;
    let line = *hit.lines.iter().find(on)?;
    let key = (hit.source.min(hit.target), hit.source.max(hit.target));
    let from = connection::connections(doc)
        .find(|c| c.key() == Some(key))
        .and_then(|c| match flows(doc, options).direction.get(&c.0.id) {
            Some((from, _)) => Some(*from),
            // Without piping-oriented logic it runs from the connection's source.
            None if options.piping_logic => None,
            None => c.source(),
        });
    Some(Under {
        line,
        ends: (hit.source, hit.target),
        forward: from.map(|e| e == hit.source),
    })
}

/// The size in a connection dimension or cross-section as entered, whatever unit or prefix
/// stands around it: `DN50`, `50 mm`, `1/2"`.
fn nominal(text: &str) -> Option<f64> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '/')))
        .unwrap_or(rest.len());
    let number = |t: &str| t.replace(',', ".").parse::<f64>().ok();
    match rest[..end].split_once('/') {
        Some((a, b)) => Some(number(a)? / number(b).filter(|b| *b != 0.0)?),
        None => number(&rest[..end]),
    }
}

/// The variants of `symbol` that fit into the line of P&I page `page` under `at` (PRE-049):
/// those whose first two connection points lie along it and face its ends. `f` is the
/// function placed, or stands in for the new one.
///
/// Of the kinds that align to the flow only those remain that let it in at the second point
/// and out at the first; of a reducer those whose narrower point faces the function with the
/// smaller connection dimension.
pub fn matching_variants(
    doc: &Document,
    page: ObjectId,
    at: Point,
    tol: f64,
    symbol: &crate::symbol::Symbol,
    f: &Object,
    options: &connection::Options,
) -> Vec<VariantName> {
    let Some(Under {
        line: (a, b),
        ends,
        forward,
    }) = line_under(doc, page, at, tol, options)
    else {
        return Vec::new();
    };
    let length = a.distance(b);
    let along = Point::new((b.x - a.x) / length, (b.y - a.y) / length);
    // Along the line from the first point to the second: +1, against it: -1.
    let mut fitting: Vec<(VariantName, f64)> = symbol
        .variants
        .iter()
        .filter_map(|(name, v)| {
            let [p, q, ..] = v.points.as_slice() else {
                return None;
            };
            let d = Point::new(q.at.x - p.at.x, q.at.y - p.at.y);
            let across = d.x * along.y - d.y * along.x;
            let way = d.x * along.x + d.y * along.y;
            let outwards = |c: crate::symbol::Direction, sign: f64| {
                let c = c.vector();
                (c.x * along.x + c.y * along.y) * sign > 0.99
            };
            let fits = across.abs() < 1e-6
                && way.abs() > 1e-6
                && outwards(p.direction, -way.signum())
                && outwards(q.direction, way.signum());
            fits.then_some((*name, way.signum()))
        })
        .collect();
    let wanted = if aligns_to_flow(f) {
        // In at the second, out at the first.
        forward.map(|yes| if yes { -1.0 } else { 1.0 })
    } else if is_reducer(f) {
        let size = |e: End| {
            let o = doc.get(e.function)?;
            nominal(&crate::fluid_check::function_dimension(o, e.point)?)
        };
        // Drawn with the narrower side at the second point, unless its data says else.
        let own = |k: usize| nominal(&crate::fluid_check::function_dimension(f, k)?);
        let second_is_narrower = match (own(1), own(2)) {
            (Some(x), Some(y)) if x != y => y < x,
            _ => true,
        };
        match (size(ends.0), size(ends.1)) {
            (Some(x), Some(y)) if x != y => Some(if (y < x) == second_is_narrower {
                1.0
            } else {
                -1.0
            }),
            _ => None,
        }
    } else {
        None
    };
    if let Some(w) = wanted {
        fitting.retain(|(_, way)| *way == w);
    }
    fitting.into_iter().map(|(name, _)| name).collect()
}

fn is_reducer(f: &Object) -> bool {
    crate::function::Function(f)
        .definition_key()
        .rsplit('/')
        .next()
        .is_some_and(|d| d.starts_with("reducer"))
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
/// smallest whose symbol's or drawn box's bounding rectangle holds its insertion point.
pub fn container_of<'a>(doc: &'a Document, f: &Object) -> Option<&'a Object> {
    let at = crate::component::insertion_point(f)?;
    let page = f.parent?;
    doc.children(page)
        .filter(|o| o.class == crate::function::CLASS && is_container(o))
        .filter_map(|o| {
            let r = match crate::component::placed_variant(doc, o) {
                Some((_, v)) => v
                    .shapes
                    .iter()
                    .map(Shape::bounds)
                    .reduce(seized_geom::Rect::union)?,
                None => crate::graphics::shape_of(o)?.bounds(),
            };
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

/// [`assign_flange`] for every flange of `page`: they follow when they or a container move.
pub fn assign_flanges(doc: &Document, page: ObjectId) -> Vec<Change> {
    doc.children(page)
        .filter(|o| o.class == crate::function::CLASS && is_flange(o))
        .filter_map(|o| assign_flange(doc, o))
        .collect()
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

/// Update piping (PRE-058), after the update gave the connections their data: the functions
/// along the pipings of `points` take the pipe class of the connection they lie on.
pub fn to_functions(doc: &Document, points: &[ObjectId]) -> Vec<Change> {
    let on: BTreeSet<String> = points.iter().map(ToString::to_string).collect();
    let mut given: BTreeMap<ObjectId, &str> = BTreeMap::new();
    for c in connection::connections(doc) {
        let class = c.0.text(PIPE_CLASS_KEY).trim();
        if class.is_empty() || !on.contains(c.0.text(PDP_KEY)) {
            continue;
        }
        for e in [c.source(), c.target()].into_iter().flatten() {
            if doc
                .get(e.function)
                .is_some_and(|f| f.class == crate::function::CLASS)
            {
                given.entry(e.function).or_insert(class);
            }
        }
    }
    given
        .into_iter()
        .filter(|(f, class)| {
            doc.get(*f)
                .is_some_and(|f| f.text(PIPE_CLASS_KEY) != *class)
        })
        .map(|(f, class)| Change::set(f, PIPE_CLASS_KEY, Value::Text(class.into())))
        .collect()
}

/// The piping definition points of piping planning object `seg`.
pub fn points_of(doc: &Document, seg: ObjectId) -> Vec<&Object> {
    let seg = seg.to_string();
    doc.of_class(CLASS)
        .filter(|p| p.text(PLANNING_OBJECT_KEY) == seg)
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

/// The cross-section or diameter of `connection`'s piping (PRE-048), with its unit, over what
/// the layers below its own definition points `points` give.
pub(crate) fn add_size(
    doc: &Document,
    connection: &Object,
    points: &[&Object],
    resolved: &mut BTreeMap<&'static str, Value>,
) {
    let given = |o: &Object| !o.text(cd::CROSS_SECTION_KEY).trim().is_empty();
    if points.iter().any(|p| given(p)) {
        return;
    }
    let Some(from) = ObjectId::parse(connection.text(SIZE_KEY)).and_then(|id| doc.get(id)) else {
        return;
    };
    for key in [cd::CROSS_SECTION_KEY, cd::CROSS_SECTION_UNIT_KEY] {
        match from.get(key) {
            Some(v) => resolved.insert(key, v.clone()),
            None => resolved.remove(key),
        };
    }
}

/// What the last update gave a connection from its piping, by property: what differs from it
/// was entered at the connection and stays (PRE-048).
fn transferred(o: &Object) -> Option<BTreeMap<String, String>> {
    serde_json::from_str(o.text(TRANSFERRED_KEY)).ok()
}

/// The connections' part of the pipings (ADR-0114): data, direction and definition points,
/// and the direction arrows placed by hand turned with the flow.
pub fn sync(doc: &Document, options: &connection::Options) -> Vec<Change> {
    let courses = courses(doc, options);
    let mut graph = graph(doc, &courses);
    let data = data_of(&mut graph, &courses);
    let flows = if options.piping_logic {
        flows_in(doc, options, &graph, &courses).direction
    } else {
        BTreeMap::new()
    };
    let mut out = Vec::new();
    for c in connection::connections(doc) {
        let mut wanted = data_changes(c.0, data.get(&c.0.id));
        wanted.extend(direction_changes(doc, options, c, flows.get(&c.0.id)));
        out.extend(
            wanted
                .into_iter()
                .filter(|(key, value)| c.0.get(key) != value.as_ref())
                .map(|(key, value)| Change::SetProp {
                    id: c.0.id,
                    key: key.into(),
                    slot: 0,
                    value,
                }),
        );
    }
    if options.piping_logic {
        out.extend(crate::piping_drawing::turned_arrows(doc, &out));
    }
    out
}

/// The piping properties of connection `o` in a piping with `data`, or in none.
fn data_changes(o: &Object, data: Option<&Data>) -> Vec<(&'static str, Option<Value>)> {
    let known = !o.text(PDP_KEY).is_empty();
    if data.is_none() && !known {
        return Vec::new();
    }
    let before = transferred(o);
    let text = |v: &str| (!v.is_empty()).then(|| Value::Text(v.to_string()));
    let id = |id: Option<ObjectId>| id.map(|id| Value::Text(id.to_string()));
    let mut out = vec![
        (PDP_KEY, id(data.and_then(|d| d.pdp))),
        (SIZE_KEY, id(data.and_then(|d| d.size))),
    ];
    for k in DATA_KEYS {
        let now = o.text(k);
        // Connections updated before entered values were kept have no record.
        let entered = !now.is_empty()
            && match &before {
                Some(b) => b.get(k).map_or("", String::as_str) != now,
                None => !known,
            };
        if !entered {
            let v = data.and_then(|d| d.values.get(k));
            out.push((k, v.and_then(|v| text(v))));
        }
    }
    out.push((
        TRANSFERRED_KEY,
        data.map(|d| Value::Text(serde_json::to_string(&d.values).expect("texts serialize"))),
    ));
    out
}

/// The ends of connection `c` along `flow`, or as they are determined without one, turned
/// round where a definition point exchanges them (CON-024).
fn direction_changes(
    doc: &Document,
    options: &connection::Options,
    c: connection::ConnectionRef<'_>,
    flow: Option<&(End, End)>,
) -> Vec<(&'static str, Option<Value>)> {
    let (from, to) = match (flow, c.key()) {
        (Some(f), _) => *f,
        (None, Some((a, b))) if has_flow(c.0) => connection::orient(doc, a, b, options),
        _ => return Vec::new(),
    };
    let (s, t) = if c.exchanged() {
        (to, from)
    } else {
        (from, to)
    };
    vec![
        (FLOW_KEY, flow.map(|_| Value::Bool(true))),
        (
            connection::SOURCE_FUNCTION_KEY,
            Some(Value::Text(s.function.to_string())),
        ),
        (
            connection::SOURCE_POINT_KEY,
            Some(Value::Int(s.point as i64)),
        ),
        (
            connection::TARGET_FUNCTION_KEY,
            Some(Value::Text(t.function.to_string())),
        ),
        (
            connection::TARGET_POINT_KEY,
            Some(Value::Int(t.point as i64)),
        ),
    ]
}

/// Whether route editing can take a connection into the piping, or out of it (PRE-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteEdit {
    Add,
    Remove,
}

/// Route editing (PRE-047): what a click on connection `c` does to the piping of definition
/// point `pdp`, with its changes; none where the line cannot be changed. A component between
/// the line and the piping stops passing it on, or passes it again; lines joined without a
/// component, and components that always pass, take the mark [`EXCLUDED_KEY`]. A line behind
/// a component that does not pass the piping is only taken in with `extend` (Shift).
pub fn route_edit(
    doc: &Document,
    pdp: ObjectId,
    c: ObjectId,
    extend: bool,
    options: &connection::Options,
) -> Option<(RouteEdit, Vec<Change>)> {
    let courses = courses(doc, options);
    let mut graph = graph(doc, &courses);
    let data = data_of(&mut graph, &courses);
    route_edit_in(doc, &courses, &graph, &data, pdp, c, extend)
}

/// The lines of page `page` route editing can still take into the piping of `pdp`.
pub fn route_candidates(
    doc: &Document,
    page: ObjectId,
    pdp: ObjectId,
    extend: bool,
    options: &connection::Options,
) -> Vec<connection::Segment> {
    let courses = courses(doc, options);
    let mut graph = graph(doc, &courses);
    let data = data_of(&mut graph, &courses);
    connection::page_courses(doc, page)
        .into_iter()
        .filter(|(o, _)| {
            matches!(
                route_edit_in(doc, &courses, &graph, &data, pdp, o.id, extend),
                Some((RouteEdit::Add, _))
            )
        })
        .flat_map(|(_, lines)| lines)
        .collect()
}

fn route_edit_in(
    doc: &Document,
    courses: &Courses<'_>,
    graph: &Graph,
    data: &BTreeMap<ObjectId, Data>,
    pdp: ObjectId,
    c: ObjectId,
    extend: bool,
) -> Option<(RouteEdit, Vec<Change>)> {
    let seed = courses.seeds.iter().find(|s| s.point.id == pdp)?;
    // Another point of the same piping stands for its first one.
    let first = data.get(&seed.connection)?.pdp;
    let member = |id: &ObjectId| data.get(id).is_some_and(|d| d.pdp == first);
    let line = connection::ConnectionRef::of(doc.get(c)?)?;
    let (a, b) = line.key()?;
    let mark = |out: bool| Change::SetProp {
        id: c,
        key: EXCLUDED_KEY.into(),
        slot: 0,
        value: out.then_some(Value::Bool(true)),
    };
    if member(&c) {
        if c == seed.connection {
            return None;
        }
        let near = if graph.side(a, c).contains(&seed.end) {
            a
        } else {
            b
        };
        let through: Vec<usize> = graph
            .neighbours(near)
            .iter()
            .filter(|(e, s)| matches!(s, Step::Through { .. }) && e.function == near.function)
            .map(|(e, _)| e.point)
            .collect();
        let joined = graph
            .neighbours(near)
            .iter()
            .any(|(_, s)| matches!(s, Step::Connection(x) if *x != c));
        let changes = (!joined && !through.is_empty())
            .then(|| set_passing(doc, near, &through, false))
            .flatten()
            .unwrap_or_else(|| vec![mark(true)]);
        return Some((RouteEdit::Remove, changes));
    }
    if data.get(&c).is_some_and(|d| d.pdp.is_some()) {
        // It belongs to another piping.
        return None;
    }
    if matches!(line.0.get(EXCLUDED_KEY), Some(Value::Bool(true))) {
        return Some((RouteEdit::Add, vec![mark(false)]));
    }
    // A component between the piping and the line.
    let reached = |e: End| {
        let others: Vec<usize> = connection::connections(doc)
            .filter(|x| member(&x.0.id))
            .flat_map(|x| [x.source(), x.target()])
            .flatten()
            .filter(|x| x.function == e.function && x.point != e.point)
            .map(|x| x.point)
            .collect();
        others.first().copied().map(|p| (e, p))
    };
    let (e, from) = reached(a).or_else(|| reached(b))?;
    let f = doc.get(e.function)?;
    let isolated = Function(f).flag(Flag::SignalIsolation);
    // What the function's definition passes by itself was taken out by route editing before.
    let by_default = passes_by_definition(f, from, e.point);
    if isolated || !(extend || by_default) {
        return None;
    }
    Some((
        RouteEdit::Add,
        set_passing(doc, e, std::slice::from_ref(&from), true)?,
    ))
}

/// Whether function `f`'s definition transfers between points `a` and `b`.
fn passes_by_definition(f: &Object, a: usize, b: usize) -> bool {
    let logic = Function(f).default_logic();
    let refers = |from: usize, to: usize| {
        let designation = f.props.get(crate::symbol::POINT_DESIGNATION, to as u16);
        let designation = designation.and_then(Value::as_text).unwrap_or("");
        logic.get(from - 1).is_some_and(|l| {
            crate::point_logic::parse_refs(&l.transfer_to, false)
                .is_ok_and(|r| r.iter().any(|r| r.designation == designation))
        })
    };
    refers(a, b) || refers(b, a)
}

/// The connection point logic that has function `e.function` pass between point `e.point`
/// and each of `others`, or stop passing (PRE-047). None where the points have no
/// designations to name them by, or the function passes whatever its logic says.
fn set_passing(doc: &Document, e: End, others: &[usize], on: bool) -> Option<Vec<Change>> {
    let f = doc.get(e.function)?;
    if Function(f).flag(Flag::NetConnecting) {
        return None;
    }
    let name = |p: usize| {
        f.props
            .get(crate::symbol::POINT_DESIGNATION, p as u16)
            .and_then(Value::as_text)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    };
    let mut logic = Function(f).logic();
    let own = name(e.point)?;
    let mut set = |from: usize, to: &str, on: bool| -> Option<()> {
        let l = logic.get_mut(from.checked_sub(1)?)?;
        let mut refs = crate::point_logic::parse_refs(&l.transfer_to, false).ok()?;
        refs.retain(|r| r.designation != to || r.plug.is_some());
        if on {
            refs.push(crate::point_logic::PointRef {
                from: None,
                plug: None,
                designation: to.into(),
            });
        }
        let texts: Vec<String> = refs.iter().map(ToString::to_string).collect();
        l.transfer_to = texts.join(";");
        Some(())
    };
    for p in others {
        let other = name(*p)?;
        set(*p, &own, on)?;
        set(e.point, &other, on)?;
    }
    let changes = crate::function::logic_changes(Function(f), &logic);
    // A pump passes from its inlet to its outlet by its kind.
    (!changes.is_empty() && !(defines_direction(f) && !on)).then_some(changes)
}

/// The changes that make the connections of `pdp`'s piping run with its flow where the
/// piping-oriented logic is off (PRE-047): a connection definition point with "Exchange
/// source and target" on each that runs against it.
pub fn exchange_contradicting(
    doc: &Document,
    pdp: ObjectId,
    options: &connection::Options,
) -> Result<Vec<Change>, String> {
    let flows = flows(doc, options).direction;
    let mut out = Vec::new();
    for c in connection::connections(doc) {
        let Some((from, _)) = flows.get(&c.0.id) else {
            continue;
        };
        if c.0.text(PDP_KEY) != pdp.to_string() || c.source() == Some(*from) {
            continue;
        }
        let points = connection::stored_definition_points(c.0);
        if let Some(p) = points.iter().find_map(|p| doc.get(*p)) {
            out.push(Change::set(
                p.id,
                connection::EXCHANGE_KEY,
                Value::Bool(!c.exchanged()),
            ));
            continue;
        }
        let Some(page) = c.pages().first().copied() else {
            continue;
        };
        let middle = connection::page_courses(doc, page)
            .into_iter()
            .find(|(o, _)| o.id == c.0.id)
            .and_then(|(_, lines)| {
                lines
                    .into_iter()
                    .max_by(|p, q| p.0.distance(p.1).total_cmp(&q.0.distance(q.1)))
            })
            .map(|(a, b)| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
        if let Some(at) = middle
            && let Some((_, changes)) = crate::definition_point::place(
                doc,
                page,
                at,
                1.0,
                None,
                &[(connection::EXCHANGE_KEY, Value::Bool(true))],
            )?
        {
            out.extend(changes);
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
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

    /// The column with a piping definition point on its upper line, connections updated.
    pub(crate) fn column_with_point() -> (Document, ObjectId) {
        let (mut s, _, page) = setup();
        column(&mut s, page);
        run(&mut s);
        let at = line_middles(&s, page)[0];
        let (_, ch) = place_on_line(&s.doc, page, at, 2.0, &[]).unwrap().unwrap();
        s.commit("pdp", ch).unwrap();
        run(&mut s);
        (s.doc.clone(), page)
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
        let a = put(&mut s, page, pt(40.0, y), VariantName::D, Some("pump"));
        let b = put(&mut s, page, pt(80.0, y), VariantName::B, None);
        run(&mut s);
        let options = s.connections.clone();
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let function = |definition: &str| {
            let mut f = Object::new(crate::function::CLASS);
            f.props.insert_raw(
                crate::function::DEFINITION_KEY,
                0,
                Value::Text(definition.into()),
            );
            f
        };
        let fits = |s: &Session, x: f64, f: &Object| {
            matching_variants(&s.doc, page, pt(x, y), 2.0, &sym, f, &options)
        };
        let of = |id: ObjectId| {
            let o = s.doc.get(id).unwrap();
            crate::function::Function(o).definition_key().to_string()
        };
        let pump = function(&of(a));
        let found = fits(&s, 60.0, &pump);
        assert!(!found.is_empty());
        for v in found {
            let points = &sym.variants[&v].points;
            assert!(
                points[1].at.x < points[0].at.x,
                "inlet left of outlet in {v:?}"
            );
        }
        // What has no direction fits both ways, and only along the line.
        let plain = fits(&s, 60.0, &function("electrical_engineering"));
        assert!(plain.contains(&VariantName::B) && plain.contains(&VariantName::D));
        assert!(!plain.contains(&VariantName::A));
        assert!(fits(&s, 200.0, &pump).is_empty(), "beside every line");
        // A reducer's narrower side faces the smaller dimension.
        let reducer = function(
            "process_engineering/pipeline_part/pipeline_parts/pipeline_part_2_connection_points/reducer_2_connection_points",
        );
        let all = crate::fluid_check::ALL_KEY;
        s.commit(
            "dimensions",
            vec![
                Change::set(a, all, Value::Text("DN80".into())),
                Change::set(b, all, Value::Text("DN 50 mm".into())),
            ],
        )
        .unwrap();
        for v in fits(&s, 60.0, &reducer) {
            let points = &sym.variants[&v].points;
            assert!(points[1].at.x > points[0].at.x, "narrow side right: {v:?}");
        }
        assert_eq!(nominal("G1/2\""), Some(0.5));
        assert_eq!(nominal("none"), None);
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
        s.commit("delete", vec![Change::Remove(pdp)]).unwrap();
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
        let (what, ch) = route_edit(&s.doc, pdp, conns[1], false, &options).unwrap();
        assert_eq!(what, RouteEdit::Remove);
        s.commit("route", ch).unwrap();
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

    /// Connection `c`'s ends as functions, source first.
    fn ends_of(s: &Session, c: ObjectId) -> (ObjectId, ObjectId) {
        let c = connection::ConnectionRef(s.doc.get(c).unwrap());
        (c.source().unwrap().function, c.target().unwrap().function)
    }

    #[test]
    fn the_connections_of_a_piping_run_one_way() {
        // PRE-042, PRE-049: from the definition point both ways; exchanged there (PRE-047),
        // the whole piping turns round, and with the logic off device tags decide again.
        let (mut s, _, page) = setup();
        let [k1, k2, k3] = column(&mut s, page);
        // Device tags alone would have both connections start at the middle one.
        s.commit(
            "tags",
            [(k1, "K2"), (k2, "K1"), (k3, "K3")]
                .map(|(id, dt)| {
                    let key = crate::identifier::Block::Device.key();
                    Change::set(id, key, Value::Text(dt.into()))
                })
                .to_vec(),
        )
        .unwrap();
        let update = |s: &mut Session| {
            let ch = connection::regenerate(&s.doc, &s.connections.clone());
            s.commit_system("connections", ch).unwrap();
            run(s);
        };
        update(&mut s);
        let conns = by_top_line(&s);
        assert_eq!(ends_of(&s, conns[0]).0, k2);
        assert_eq!(ends_of(&s, conns[1]).0, k2);
        let at = line_middles(&s, page)[0];
        let (pdp, ch) = place_on_line(&s.doc, page, at, 2.0, &[]).unwrap().unwrap();
        s.commit("pdp", ch).unwrap();
        update(&mut s);
        assert_eq!(ends_of(&s, conns[0]), (k2, k1));
        assert_eq!(ends_of(&s, conns[1]), (k3, k2), "one way through");
        let again = connection::regenerate(&s.doc, &s.connections.clone());
        assert!(
            again.is_empty(),
            "the update keeps the direction: {again:?}"
        );
        s.commit(
            "exchange",
            vec![Change::set(pdp, EXCHANGE_KEY, Value::Bool(true))],
        )
        .unwrap();
        update(&mut s);
        assert_eq!(ends_of(&s, conns[0]), (k1, k2));
        assert_eq!(ends_of(&s, conns[1]), (k2, k3));
        s.connections.piping_logic = false;
        update(&mut s);
        assert_eq!(ends_of(&s, conns[1]).0, k2);
        assert_eq!(ends_of(&s, conns[0]).0, k2);
    }

    /// The connections by the height of their lines, highest first.
    fn by_top_line(s: &Session) -> Vec<ObjectId> {
        let mut v: Vec<(f64, ObjectId)> = connection::connections(&s.doc)
            .filter_map(|c| {
                let y = |e: End| Some(crate::component::insertion_point(s.doc.get(e.function)?)?.y);
                Some((y(c.source()?)? + y(c.target()?)?, c.0.id))
            })
            .collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().map(|(_, id)| id).collect()
    }

    #[test]
    fn a_value_entered_at_a_connection_and_a_diameter_are_kept_along_the_piping() {
        // PRE-048: the pipe class at a connection comes before its definition points'.
        let (mut s, _, page) = setup();
        column(&mut s, page);
        run(&mut s);
        let at = line_middles(&s, page)[0];
        let data = [
            (PIPE_CLASS_KEY, Value::Text("A".into())),
            (cd::CROSS_SECTION_KEY, Value::Text("50".into())),
        ];
        let (pdp, ch) = place_on_line(&s.doc, page, at, 2.0, &data)
            .unwrap()
            .unwrap();
        s.commit("pdp", ch).unwrap();
        run(&mut s);
        run(&mut s);
        let conns = by_top_line(&s);
        let text = |s: &Session, c: ObjectId, k: &str| s.doc.get(c).unwrap().text(k).to_string();
        assert_eq!(text(&s, conns[1], cd::CROSS_SECTION_KEY), "50");
        s.commit(
            "own class",
            vec![Change::set(
                conns[1],
                PIPE_CLASS_KEY,
                Value::Text("B".into()),
            )],
        )
        .unwrap();
        s.commit(
            "class",
            vec![Change::set(pdp, PIPE_CLASS_KEY, Value::Text("C".into()))],
        )
        .unwrap();
        run(&mut s);
        assert_eq!(text(&s, conns[0], PIPE_CLASS_KEY), "C");
        assert_eq!(text(&s, conns[1], PIPE_CLASS_KEY), "B", "entered");
        s.commit(
            "clear",
            vec![Change::SetProp {
                id: conns[1],
                key: PIPE_CLASS_KEY.into(),
                slot: 0,
                value: None,
            }],
        )
        .unwrap();
        run(&mut s);
        assert_eq!(text(&s, conns[1], PIPE_CLASS_KEY), "C");
    }

    #[test]
    fn a_planned_diameter_goes_to_the_point_with_its_unit() {
        // PRE-048: the planning object's diameter is a length, a connection's a text.
        use crate::units::{Quantity, UnitGroup};
        let mut seg = Object::new(crate::segments::CLASS);
        let q = Quantity::parse(UnitGroup::Length, "2 in", None).unwrap();
        seg.props
            .insert_raw(cd::CROSS_SECTION_KEY, 0, Value::Quantity(q));
        assert_eq!(
            planned(&seg, cd::CROSS_SECTION_KEY),
            Some(Value::Text("50.8".into()))
        );
        assert_eq!(
            planning_data(&seg).len(),
            3,
            "the link, the diameter, its unit"
        );
        assert_eq!(planned(&seg, PIPE_CLASS_KEY), None);
    }

    #[test]
    fn connections_are_numbered_by_the_data_of_their_piping() {
        // PRE-048: the format element "piping data".
        use crate::connection_numbering as cn;
        let (mut s, _, page) = setup();
        column(&mut s, page);
        run(&mut s);
        let at = line_middles(&s, page)[0];
        let (id, ch) = place_on_line(&s.doc, page, at, 2.0, &[]).unwrap().unwrap();
        s.commit("pdp", ch).unwrap();
        s.commit(
            "name",
            vec![Change::set(id, NAME_KEY, Value::Text("L7".into()))],
        )
        .unwrap();
        run(&mut s);
        let scheme = cn::Scheme {
            groups: vec![cn::FormatGroup {
                group: cn::Group::General,
                extent: cn::Extent::Connection,
                elements: vec![
                    cn::Element::Property {
                        owner: cn::Owner::Piping,
                        key: NAME_KEY.into(),
                        padding: Default::default(),
                        suppress_empty: false,
                        individual: false,
                    },
                    cn::Element::Separator { text: ".".into() },
                    cn::Element::Counter(cn::Counter::default()),
                ],
                overwrite_terminals: false,
                overwrite_interruption_points: false,
                overwrite_bundle_points: false,
            }],
            ..cn::Scheme::default()
        };
        let new = cn::tests::proposals(&s, &scheme, &cn::Options::default());
        assert!(!new.is_empty());
        assert!(new.iter().any(|p| p.new == "L7.1"), "{:?}", new.len());
    }

    #[test]
    fn a_junction_starts_a_connection_of_its_own() {
        // PRE-050: A to B stays one connection, the branch leads from the junction to C; the
        // branch carries the main line's substance unless it is kept apart.
        let (mut s, _, page) = setup();
        let a = put(&mut s, page, pt(40.0, 100.0), VariantName::D, None);
        let b = put(&mut s, page, pt(120.0, 100.0), VariantName::B, None);
        let c = put(&mut s, page, pt(80.0, 60.0), VariantName::A, None);
        let line = connection::page_lines(&s.doc, page)[0];
        let at = pt(80.0, line.0.y);
        let p = cs::Placement {
            number: cs::PIPING_JUNCTION,
            variant: VariantName::D,
            target_variant: 1,
            specify_targets: true,
            draw_as_point: false,
        };
        let (j, ch) = cs::place(&s.doc, page, &p, at).unwrap();
        s.commit("junction", ch).unwrap();
        run(&mut s);
        let mut ends: Vec<BTreeSet<ObjectId>> = connection::connections(&s.doc)
            .map(|c| {
                [c.source().unwrap().function, c.target().unwrap().function]
                    .into_iter()
                    .collect()
            })
            .collect();
        ends.sort();
        let mut wanted = [BTreeSet::from([a, b]), BTreeSet::from([j, c])];
        wanted.sort();
        assert_eq!(ends, wanted);
        let data = [(SUBSTANCE_KEY, Value::Text("Water".into()))];
        let on = pt(60.0, at.y);
        let (_, ch) = place_on_line(&s.doc, page, on, 2.0, &data)
            .unwrap()
            .unwrap();
        s.commit("pdp", ch).unwrap();
        run(&mut s);
        let branch = |s: &Session| {
            connection::connections(&s.doc)
                .find(|k| {
                    k.key()
                        .is_some_and(|(x, y)| x.function == c || y.function == c)
                })
                .unwrap()
                .0
                .text(SUBSTANCE_KEY)
                .to_string()
        };
        assert_eq!(branch(&s), "Water");
        s.commit(
            "separate",
            vec![Change::set(j, SEPARATE_KEY, Value::Bool(true))],
        )
        .unwrap();
        run(&mut s);
        assert_eq!(branch(&s), "");
        let options = s.connections.clone();
        assert_eq!(flows(&s.doc, &options).direction.len(), 2, "it still flows");
    }

    #[test]
    fn a_route_is_taken_past_a_component_that_does_not_pass() {
        // PRE-047: with Shift a line beyond a component joins, through its connection point
        // logic; taking it out again changes the logic back.
        let (mut s, _, page) = setup();
        let ids = [
            coil(&mut s, page, 190.0),
            coil(&mut s, page, 150.0),
            coil(&mut s, page, 110.0),
        ];
        run(&mut s);
        let at = line_middles(&s, page)[0];
        let (pdp, ch) = place_on_line(&s.doc, page, at, 2.0, &[]).unwrap().unwrap();
        s.commit("pdp", ch).unwrap();
        run(&mut s);
        let conns = by_top_line(&s);
        let options = s.connections.clone();
        assert!(route_edit(&s.doc, pdp, conns[0], false, &options).is_none());
        assert!(route_edit(&s.doc, pdp, conns[1], false, &options).is_none());
        assert_eq!(route_candidates(&s.doc, page, pdp, true, &options).len(), 1);
        let (what, ch) = route_edit(&s.doc, pdp, conns[1], true, &options).unwrap();
        assert_eq!(what, RouteEdit::Add);
        s.commit("route", ch).unwrap();
        run(&mut s);
        assert_eq!(members(&s.doc, pdp, &options).len(), 2);
        let logic = |s: &Session| {
            let f = Function(s.doc.get(ids[1]).unwrap());
            f.logic().iter().any(|l| !l.transfer_to.is_empty())
        };
        assert!(logic(&s));
        let (what, ch) = route_edit(&s.doc, pdp, conns[1], false, &options).unwrap();
        assert_eq!(what, RouteEdit::Remove);
        s.commit("route", ch).unwrap();
        run(&mut s);
        assert_eq!(members(&s.doc, pdp, &options), [conns[0]]);
        assert!(!logic(&s));
    }
}
