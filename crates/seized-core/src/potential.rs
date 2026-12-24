//! Potentials and signals (T4.7, ADR-0046; spec CON-012, CON-013, CON-048…051).
//!
//! A *potential definition point* lies on a line like a connection definition point; a
//! *potential connection point* ends a line with a point of its own. Both are dynamic symbols
//! of the special library placed as objects of class [`CLASS`]; they name a potential and/or
//! a signal and give it data (type, value, frequency, counter potentials) and connection
//! property defaults for the connections of the potential (CON-028: between the project
//! defaults and the connection definition points).
//!
//! A potential is a net of connection points: joined by connections (placed and unplaced),
//! through functions that pass it on (net-connecting definitions such as terminals and
//! splicers, the potential transfer of their connection point logic) and through the
//! functions of a busbar device. A signal is the part of a potential not cut by functions
//! with signal isolation. The project-wide assignment ([`assign`]) runs with a full update
//! (CON-050: potential data reach connections only through a project-wide update); between
//! updates connections keep the names they were given.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End, Options};
use crate::connection_data as cd;
use crate::function::{Flag, Function};
use crate::object::{Document, Object, ObjectId};
use crate::page::PageStructure;
use crate::point_logic::Potential;
use crate::symbol::VariantName;
use crate::value::Value;
use seized_geom::{Point, Shape};

pub const CLASS: &str = "potential_definition_point";
pub const NAME_KEY: &str = "name_of_potential";
pub const SIGNAL_KEY: &str = "signal_name";
pub const TYPE_KEY: &str = "potential_type";
pub const VALUE_KEY: &str = "potential_value";
/// User settings (CON-050): the palette colours potential and signal tracking highlight in.
pub const POTENTIAL_TRACKING_COLOR_SETTING: &str = "user.graphics.potential_tracking_color";
pub const SIGNAL_TRACKING_COLOR_SETTING: &str = "user.graphics.signal_tracking_color";
pub const FREQUENCY_KEY: &str = "frequency";
pub const COUNTER_KEY: &str = "possible_counter_potentials";

/// What a potential gives its connections (CON-048), on definition points and connections.
pub const DATA_KEYS: [&str; 6] = [
    NAME_KEY,
    SIGNAL_KEY,
    TYPE_KEY,
    VALUE_KEY,
    FREQUENCY_KEY,
    COUNTER_KEY,
];

/// Whether `o` is a potential definition or connection point.
pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// Whether `o` is a potential connection point: one with a connection point of its own.
pub fn is_connection_point(o: &Object) -> bool {
    is(o)
        && crate::component::SymbolRef::of(o)
            .is_some_and(|r| r.number == crate::connection_symbol::POTENTIAL_CONNECTION_POINT)
}

/// The potential definition and connection points of `page`.
pub fn on_page(doc: &Document, page: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(page).filter(|o| is(o))
}

/// The potential a point defines (CON-049): its potential name, or its signal name when that
/// is all it has (then the signal is itself a potential).
pub fn potential_name(o: &Object) -> &str {
    match o.text(NAME_KEY) {
        "" => o.text(SIGNAL_KEY),
        n => n,
    }
}

/// The signal a point defines: its signal name when it names a potential too.
pub fn signal_name(o: &Object) -> &str {
    if o.text(NAME_KEY).is_empty() {
        ""
    } else {
        o.text(SIGNAL_KEY)
    }
}

pub fn potential_type(o: &Object) -> Potential {
    o.get(TYPE_KEY)
        .and_then(Value::as_int)
        .and_then(Potential::from_code)
        .unwrap_or_default()
}

/// A new potential definition point (on a line) or connection point (`at` its point).
fn new_object(
    page: ObjectId,
    at: Point,
    number: u32,
    variant: VariantName,
    data: &[(&str, Value)],
) -> Object {
    use crate::component::{LIBRARY_KEY, NUMBER_KEY, VARIANT_KEY};
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props.insert_raw(
        LIBRARY_KEY,
        0,
        Value::Text(crate::connection_symbol::LIBRARY.into()),
    );
    o.props
        .insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(number)));
    o.props
        .insert_raw(VARIANT_KEY, 0, Value::Text(variant.label().into()));
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    for (k, v) in data {
        o.props.insert_raw(k, 0, v.clone());
    }
    o
}

/// Place a potential definition point on the line of `page` nearest `at` within `capture` mm
/// (CON-049), in `variant`, or the one matching the line (CON-044). None when no line is
/// that close.
pub fn place_on_line(
    doc: &Document,
    page: ObjectId,
    at: Point,
    capture: f64,
    variant: Option<VariantName>,
    data: &[(&str, Value)],
) -> Result<Option<(ObjectId, Vec<Change>)>, String> {
    use crate::connection_symbol as cs;
    let near = connection::page_lines(doc, page)
        .into_iter()
        .map(|(a, b)| ((a, b), cs::nearest_on_segment(a, b, at)))
        .filter(|(_, on)| on.distance(at) <= capture)
        .min_by(|(_, p), (_, q)| p.distance(at).total_cmp(&q.distance(at)));
    let Some(((a, b), on)) = near else {
        return Ok(None);
    };
    let mut changes = cs::ensure_symbol(doc, cs::POTENTIAL_DEFINITION_POINT)?;
    let o = new_object(
        page,
        on,
        cs::POTENTIAL_DEFINITION_POINT,
        variant.unwrap_or_else(|| crate::definition_point::variant_for(a, b)),
        data,
    );
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok(Some((id, changes)))
}

/// Place a potential connection point at `at` (CON-049) in `variant`: its point is an open
/// end that gives the net reaching it its potential.
pub fn place_point(
    doc: &Document,
    page: ObjectId,
    at: Point,
    variant: VariantName,
    data: &[(&str, Value)],
) -> Result<(ObjectId, Vec<Change>), String> {
    use crate::connection_symbol as cs;
    let mut changes = cs::ensure_symbol(doc, cs::POTENTIAL_CONNECTION_POINT)?;
    let o = new_object(page, at, cs::POTENTIAL_CONNECTION_POINT, variant, data);
    let id = o.id;
    changes.push(Change::Insert(o));
    Ok((id, changes))
}

/// Union-find over connection ends.
/// A union-find over connection points (CON-048; ADR-0112 nets).
#[derive(Clone)]
pub(crate) struct Nets {
    parent: HashMap<End, End>,
}

impl Nets {
    pub(crate) fn new() -> Self {
        Nets {
            parent: HashMap::new(),
        }
    }

    pub(crate) fn find(&mut self, e: End) -> End {
        let mut r = e;
        while let Some(p) = self.parent.get(&r).copied() {
            if p == r {
                break;
            }
            r = p;
        }
        // Path compression.
        let mut k = e;
        while let Some(p) = self.parent.get(&k).copied() {
            if p == r {
                break;
            }
            self.parent.insert(k, r);
            k = p;
        }
        self.parent.entry(r).or_insert(r);
        r
    }

    pub(crate) fn union(&mut self, a: End, b: End) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
            self.parent.insert(hi, lo);
        }
    }
}

fn end(function: ObjectId, point: usize) -> End {
    End { function, point }
}

/// The points of function `o` that pass a potential to each other (CON-048, CON-012): every
/// point of a net-connecting function, else those its point logic transfers to (FUN-008, by
/// designation within the function).
pub(crate) fn internal_links(o: &Object) -> Vec<(usize, usize)> {
    let f = Function(o);
    let n = f.point_count();
    // TRM-014: an opened isolating terminal passes nothing from side to side.
    if n < 2 || crate::jumper::is_opened(o) {
        return Vec::new();
    }
    if f.flag(Flag::NetConnecting) {
        return (2..=n).map(|k| (1, k)).collect();
    }
    let designation = |k: usize| {
        o.props
            .get(crate::symbol::POINT_DESIGNATION, k as u16)
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string()
    };
    let mut out = Vec::new();
    for (k, logic) in f.logic().iter().enumerate() {
        let Ok(refs) = crate::point_logic::parse_refs(&logic.transfer_to, false) else {
            continue;
        };
        for r in refs.iter().filter(|r| r.plug.is_none()) {
            if let Some(j) = (1..=n).find(|j| designation(*j) == r.designation) {
                out.push((k + 1, j));
            }
        }
    }
    out
}

/// What the assignment found for one connection.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NetData {
    pub potential: String,
    pub signal: String,
    pub kind: Potential,
    pub value: String,
    pub frequency: String,
    pub counter: String,
    /// ADR-0112: the net definition point of its net, and the net's name.
    pub net: Option<ObjectId>,
    pub net_name: String,
}

impl NetData {
    /// The connection properties it sets (CON-048), `None` for empty ones.
    pub fn props(&self) -> [(&'static str, Option<Value>); 8] {
        let text = |s: &str| (!s.is_empty()).then(|| Value::Text(s.to_string()));
        [
            (
                crate::net::NDP_KEY,
                self.net.map(|id| Value::Text(id.to_string())),
            ),
            (crate::net::NAME_KEY, text(&self.net_name)),
            (NAME_KEY, text(&self.potential)),
            (SIGNAL_KEY, text(&self.signal)),
            (
                TYPE_KEY,
                (self.kind != Potential::Undefined).then(|| Value::Int(self.kind.code())),
            ),
            (VALUE_KEY, text(&self.value)),
            (FREQUENCY_KEY, text(&self.frequency)),
            (COUNTER_KEY, text(&self.counter)),
        ]
    }
}

/// Graphical order of definition points across pages (CON-048: "the graphically first wins"):
/// page order, then higher, then further left.
fn graphical(doc: &Document, points: &mut [&Object]) {
    let mut pages: Vec<crate::page::PageRef<'_>> = points
        .iter()
        .filter_map(|o| o.parent.and_then(|p| doc.get(p)))
        .map(crate::page::PageRef)
        .collect();
    pages.sort_by_key(|p| p.id());
    pages.dedup_by_key(|p| p.id());
    crate::page::sort_pages(doc, &mut pages, &PageStructure::default());
    let rank = |o: &Object| {
        o.parent
            .and_then(|p| pages.iter().position(|q| q.id() == p))
            .unwrap_or(usize::MAX)
    };
    let at = |o: &Object| crate::component::insertion_point(o).unwrap_or_default();
    points.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then(at(b).y.total_cmp(&at(a).y))
            .then(at(a).x.total_cmp(&at(b).x))
            .then(a.id.cmp(&b.id))
    });
}

/// The result of the project-wide assignment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Assignment {
    /// Per connection, what it receives.
    pub data: BTreeMap<ObjectId, NetData>,
    /// Contradictions the check run reports (CON-048): two definitions of one potential
    /// with different data, at the second definition.
    pub conflicts: Vec<crate::check::Issue>,
}

/// Assigns potentials and signals to every connection of the project (CON-048, CON-012,
/// CON-013): nets of connection points through connections, net-connecting functions,
/// potential transfer and busbar devices; definitions from the potential definition points on
/// the courses of placed connections and the potential connection points their function
/// points reach; per potential the graphically first definition wins for each value.
pub fn assign(doc: &Document, options: &Options) -> Assignment {
    let c = crate::device_tag::Completion::default();
    let mut potentials = Nets::new();
    let mut signals = Nets::new();
    let conns: Vec<ConnectionRef<'_>> = connection::connections(doc)
        .filter(|c| c.source().is_some() && c.target().is_some())
        .collect();
    let mut functions: BTreeSet<ObjectId> = BTreeSet::new();
    for c in &conns {
        let (s, t) = (c.source().expect("filtered"), c.target().expect("filtered"));
        potentials.union(s, t);
        signals.union(s, t);
        functions.insert(s.function);
        functions.insert(t.function);
    }
    // Through functions (CON-048): signals stop at functions with signal isolation.
    for id in &functions {
        let Some(o) = doc.get(*id) else { continue };
        for (a, b) in internal_links(o) {
            potentials.union(end(*id, a), end(*id, b));
            if !Function(o).flag(Flag::SignalIsolation) {
                signals.union(end(*id, a), end(*id, b));
            }
        }
    }
    // Busbars (CON-012): the device's first main point passes the potential to all its
    // points; the signal too, except to functions with signal isolation (all of them when the
    // main function has it).
    let mut busbars: BTreeMap<String, Vec<&Object>> = BTreeMap::new();
    for o in doc.of_class(crate::function::CLASS) {
        let busbar = Function(o).definition().is_some_and(|d| {
            d.report == crate::function_definitions::ReportRole::BusbarConnectionPoint
        });
        if busbar {
            busbars
                .entry(crate::device_tag::full(
                    &crate::device_tag::blocks_of(o),
                    &c.syntax,
                ))
                .or_default()
                .push(o);
        }
    }
    for (dt, members) in &busbars {
        if dt.is_empty() {
            continue;
        }
        let main = members
            .iter()
            .find(|o| Function(o).is_main())
            .or(members.first())
            .copied()
            .expect("a device has a function");
        let first = end(main.id, 1);
        let main_isolated = Function(main).flag(Flag::SignalIsolation);
        for o in members {
            let isolated = main_isolated || Function(o).flag(Flag::SignalIsolation);
            for k in 1..=Function(o).point_count().max(1) {
                potentials.union(first, end(o.id, k));
                if !isolated || o.id == main.id {
                    signals.union(first, end(o.id, k));
                }
            }
        }
    }
    // Definitions: on the courses of placed connections, and reached at potential connection
    // points.
    let pages: BTreeSet<ObjectId> = doc
        .of_class(crate::props::class::PAGE)
        .map(|p| p.id)
        .collect();
    let mut by_potential: HashMap<End, Vec<&Object>> = HashMap::new();
    let mut by_signal: HashMap<End, Vec<&Object>> = HashMap::new();
    let mut attach: Vec<(End, ObjectId)> = Vec::new();
    for w in connection::derive(doc, &pages, options) {
        for p in &w.potential_points {
            attach.push((w.source, *p));
        }
    }
    // ADR-0267: lines left to a net definition point make no connection of their own: their
    // potential definition points reach the net through its first point.
    let managed = crate::net::Managed::of(doc);
    if !managed.is_empty() {
        for page in &pages {
            for n in connection::graphical_nets(doc, *page) {
                let Some(first) = n.ends.iter().find(|e| managed.has(**e)) else {
                    continue;
                };
                attach.extend(
                    on_page(doc, *page)
                        .filter(|o| {
                            crate::component::insertion_point(o)
                                .is_some_and(|at| connection::on_lines(&n.lines, at))
                        })
                        .map(|o| (*first, o.id)),
                );
            }
        }
    }
    for page in &pages {
        for h in connection::page_halves(doc, *page, options) {
            if doc.get(h.open_end).is_some_and(is) {
                attach.push((h.end, h.open_end));
            }
        }
    }
    // ADR-0112: net definition points belong to nets, not to potentials.
    let mut nets = crate::net::ProjectNets::of(doc);
    let mut by_net: HashMap<End, Vec<&Object>> = HashMap::new();
    for (p, e) in nets.seeds.clone() {
        by_net.entry(nets.root(e)).or_default().extend(doc.get(p));
    }
    for (e, p) in attach {
        let Some(o) = doc.get(p).filter(|o| !crate::net::is(o)) else {
            continue;
        };
        let rp = potentials.find(e);
        let list = by_potential.entry(rp).or_default();
        if !list.iter().any(|x| x.id == o.id) {
            list.push(o);
        }
        let rs = signals.find(e);
        let list = by_signal.entry(rs).or_default();
        if !list.iter().any(|x| x.id == o.id) {
            list.push(o);
        }
    }
    for list in by_potential
        .values_mut()
        .chain(by_signal.values_mut())
        .chain(by_net.values_mut())
    {
        graphical(doc, list);
    }
    let mut out = Assignment::default();
    let first = |list: &[&Object], f: &dyn Fn(&Object) -> String| {
        list.iter()
            .map(|o| f(o))
            .find(|v| !v.is_empty())
            .unwrap_or_default()
    };
    // Conflicting definitions of one potential (CON-048): the first wins, the rest are noted.
    let mut reported: BTreeSet<String> = BTreeSet::new();
    for list in by_potential.values() {
        for key in [VALUE_KEY, FREQUENCY_KEY, COUNTER_KEY] {
            let values: BTreeSet<&str> = list
                .iter()
                .map(|o| o.text(key))
                .filter(|v| !v.is_empty())
                .collect();
            let name = first(list, &|o| potential_name(o).to_string());
            if values.len() > 1 && reported.insert(format!("{name}/{key}")) {
                // The first definition giving another value than the first given.
                let first_value = list.iter().map(|o| o.text(key)).find(|v| !v.is_empty());
                let other = list
                    .iter()
                    .find(|o| !o.text(key).is_empty() && Some(o.text(key)) != first_value)
                    .map_or(list[0].id, |o| o.id);
                out.conflicts.push(
                    crate::check::Issue::new(
                        other,
                        crate::check::numbers::POTENTIAL_CONFLICT,
                        [
                            name,
                            key.to_string(),
                            values.into_iter().collect::<Vec<_>>().join(", "),
                        ],
                    )
                    .with(
                        list.iter()
                            .filter(|o| !o.text(key).is_empty())
                            .map(|o| o.id),
                    ),
                );
            }
        }
    }
    // CON-049: a signal's potential that no point defines, or a signal named as potential.
    let defined: BTreeSet<&str> = doc
        .of_class(CLASS)
        .filter(|o| signal_name(o).is_empty())
        .map(potential_name)
        .filter(|n| !n.is_empty())
        .collect();
    let signals_named: BTreeSet<&str> = doc
        .of_class(CLASS)
        .map(signal_name)
        .filter(|n| !n.is_empty())
        .collect();
    for o in doc.of_class(CLASS) {
        let name = o.text(NAME_KEY);
        if name.is_empty() {
            continue;
        }
        if signals_named.contains(name) {
            out.conflicts.push(crate::check::Issue::new(
                o.id,
                crate::check::numbers::SIGNAL_AS_POTENTIAL,
                [name],
            ));
        } else if !signal_name(o).is_empty() && !defined.contains(name) {
            out.conflicts.push(crate::check::Issue::new(
                o.id,
                crate::check::numbers::UNKNOWN_POTENTIAL,
                [signal_name(o), name],
            ));
        }
    }
    let point_kind = |e: End| {
        doc.get(e.function)
            .and_then(|f| Function(f).logic().get(e.point - 1).map(|l| l.potential))
            .unwrap_or_default()
    };
    let mut contradicting: BTreeSet<(ObjectId, usize)> = BTreeSet::new();
    let completion = &c;
    for c in &conns {
        let s = c.source().expect("filtered");
        let pl = by_potential
            .get(&potentials.find(s))
            .cloned()
            .unwrap_or_default();
        let sl = by_signal.get(&signals.find(s)).cloned().unwrap_or_default();
        let mut d = NetData {
            potential: first(&pl, &|o| potential_name(o).to_string()),
            signal: first(&sl, &|o| signal_name(o).to_string()),
            kind: pl
                .iter()
                .map(|o| potential_type(o))
                .find(|k| *k != Potential::Undefined)
                .unwrap_or_default(),
            value: first(&pl, &|o| o.text(VALUE_KEY).to_string()),
            frequency: first(&pl, &|o| o.text(FREQUENCY_KEY).to_string()),
            counter: first(&pl, &|o| o.text(COUNTER_KEY).to_string()),
            net: None,
            net_name: String::new(),
        };
        // ADR-0112: the graphically first net definition point of its net.
        if let Some(ndp) = by_net.get(&nets.root(s)).and_then(|l| l.first()) {
            d.net = Some(ndp.id);
            d.net_name = ndp.text(crate::net::NAME_KEY).to_string();
            // CON-047: the potential and signal chosen for the net outrank those it meets.
            let potential = potential_name(ndp);
            if !potential.is_empty() && potential != d.potential {
                let p = definition(doc, potential, false);
                let text = |k| p.map(|p| p.text(k).to_string()).unwrap_or_default();
                d.potential = potential.to_string();
                d.kind = p.map(potential_type).unwrap_or_default();
                d.value = text(VALUE_KEY);
                d.frequency = text(FREQUENCY_KEY);
                d.counter = text(COUNTER_KEY);
            }
            if !signal_name(ndp).is_empty() {
                d.signal = signal_name(ndp).to_string();
            }
        }
        // CON-048: without a defined type, the connection points' (undefined matches all);
        // a point contradicting the type in force is an error, the potential's type or the
        // first point's winning.
        let ends = [s, c.target().expect("filtered")];
        if d.kind == Potential::Undefined {
            d.kind = ends
                .into_iter()
                .map(point_kind)
                .find(|k| *k != Potential::Undefined)
                .unwrap_or_default();
        }
        for e in ends {
            let k = point_kind(e);
            if k == Potential::Undefined
                || d.kind == Potential::Undefined
                || k == d.kind
                || !contradicting.insert((e.function, e.point))
            {
                continue;
            }
            let Some(f) = doc.get(e.function) else {
                continue;
            };
            let point = f
                .props
                .get(crate::symbol::POINT_DESIGNATION, e.point as u16)
                .and_then(Value::as_text)
                .filter(|t| !t.is_empty())
                .map_or_else(|| e.point.to_string(), str::to_string);
            out.conflicts.push(
                crate::check::Issue::new(
                    e.function,
                    crate::check::numbers::POINT_TYPE_CONFLICT,
                    [
                        crate::device_tag::shown(doc, f, completion),
                        point,
                        k.label(),
                        d.potential.clone(),
                        d.kind.label(),
                    ],
                )
                .with(ends.into_iter().map(|e| e.function)),
            );
        }
        out.data.insert(c.0.id, d);
    }
    out
}

/// The definition point that gives potential (or signal) `name` its connection defaults:
/// the graphically first naming it (CON-028).
pub fn definition<'a>(doc: &'a Document, name: &str, signal: bool) -> Option<&'a Object> {
    if name.is_empty() {
        return None;
    }
    let mut v: Vec<&Object> = doc
        .of_class(CLASS)
        .filter(|o| {
            if signal {
                signal_name(o) == name
            } else {
                potential_name(o) == name
            }
        })
        .collect();
    graphical(doc, &mut v);
    v.first().copied()
}

/// The connection's layers (CON-028): the potential's and the signal's defining points, as
/// the connection's stored names say, then its net's definition point (ADR-0112).
pub fn layers<'a>(doc: &'a Document, c: &Object) -> Vec<&'a Object> {
    // ADR-0112: the net's definition point last: net data outrank signal and potential.
    let net = c
        .text(crate::net::NDP_KEY)
        .parse()
        .ok()
        .map(ObjectId)
        .and_then(|id| doc.get(id))
        .filter(|o| crate::net::is(o));
    // PRE-055: the piping's definition point gives its lines their graphic.
    let piping = ObjectId::parse(c.text(crate::piping::PDP_KEY))
        .and_then(|id| doc.get(id))
        .filter(|o| crate::piping::is(o));
    [
        definition(doc, c.text(NAME_KEY), false),
        definition(doc, c.text(SIGNAL_KEY), true),
        net,
        piping,
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The project-wide potential update (CON-050): the points of the nets first, with the
/// connections of the pages they change (ADR-0112, ADR-0267), then every connection gets its potential data, and a placed one's data are
/// resolved again with the potential, signal and net layers.
pub fn update(doc: &Document, options: &Options) -> Vec<Change> {
    let mut changes = crate::net::sync(doc, options);
    let mut scratch = doc.clone();
    crate::compress::apply_all(&mut scratch, &changes);
    let pages = connection::update_stale(&scratch, options);
    crate::compress::apply_all(&mut scratch, &pages);
    changes.extend(pages);
    // ADR-0114: the pipings' data along their routes, which the connections' data build on.
    let pipings = crate::piping::sync(&scratch, options);
    crate::compress::apply_all(&mut scratch, &pipings);
    changes.extend(pipings);
    changes.extend(update_potentials(&scratch, options));
    changes
}

/// [`update`] as it is once `changes` are made: what an edit of nets commits with them.
pub fn update_after(doc: &Document, changes: &[Change], options: &Options) -> Vec<Change> {
    let mut after = doc.clone();
    crate::compress::apply_all(&mut after, changes);
    update(&after, options)
}

fn update_potentials(doc: &Document, options: &Options) -> Vec<Change> {
    let a = assign(doc, options);
    let indexes = crate::net::indexes(doc);
    let mut changes = Vec::new();
    for (id, data) in &a.data {
        let Some(o) = doc.get(*id) else { continue };
        let mut wanted: BTreeMap<&str, Option<Value>> = data.props().into_iter().collect();
        wanted.extend(indexes.get(id).copied().unwrap_or_default().props());
        if !crate::unplaced::is_unplaced(o) {
            let own = crate::net::own_point_of(doc, ConnectionRef(o));
            let cdps: Vec<&Object> = connection::stored_definition_points(o)
                .into_iter()
                .filter_map(|p| doc.get(p))
                .chain(own.as_ref())
                .collect();
            let mut probe = o.clone();
            for (k, v) in data.props() {
                match v {
                    Some(v) => probe.props.insert_raw(k, 0, v),
                    None => probe.props.remove(k, 0),
                };
            }
            let layer_objects = layers(doc, &probe);
            let mut resolved = cd::resolve_layers(
                &options.defaults,
                &layer_objects,
                &cdps,
                options.line_by_potential,
            );
            crate::piping::add_size(doc, o, &cdps, &mut resolved);
            for key in cd::INHERITED
                .into_iter()
                .chain(cd::FORMAT)
                .chain([cd::COLOR_NAME_KEY, cd::LENGTH_FULL_KEY])
                .filter(|k| !cd::only_from_definition_points(k))
            {
                wanted.insert(key, resolved.get(key).cloned());
            }
            for (k, v) in cd::derived(
                &resolved,
                &options.colors,
                &options.source,
                options.length_unit,
            ) {
                wanted.insert(k, Some(v));
            }
        }
        for (k, v) in wanted {
            if o.get(k) != v.as_ref() {
                changes.push(Change::SetProp {
                    id: *id,
                    key: k.into(),
                    slot: 0,
                    value: v,
                });
            }
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use crate::symbol_starter;
    use seized_geom::pt;

    fn setup() -> (Session, ObjectId) {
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
        (s, page_id)
    }

    fn coil(s: &mut Session, page: ObjectId, x: f64, y: f64) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(x, y),
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        id
    }

    /// Two coils one above the other at `x`: one connection between them.
    fn pair(s: &mut Session, page: ObjectId, x: f64) -> (ObjectId, ObjectId) {
        (coil(s, page, x, 150.0), coil(s, page, x, 110.0))
    }

    fn mid_line(s: &Session, page: ObjectId, x: f64) -> Point {
        let (a, b) = connection::page_lines(&s.doc, page)
            .into_iter()
            .find(|(a, _)| (a.x - x).abs() < 1e-6)
            .unwrap();
        Point::new(a.x, (a.y + b.y) / 2.0)
    }

    fn pdp(s: &mut Session, page: ObjectId, at: Point, data: &[(&str, Value)]) -> ObjectId {
        let (id, c) = place_on_line(&s.doc, page, at, 1.0, None, data)
            .unwrap()
            .unwrap();
        s.commit("pdp", c).unwrap();
        id
    }

    fn run(s: &mut Session) {
        let options = s.connections.clone();
        let changes = update(&s.doc, &options);
        s.commit_system("potentials", changes).unwrap();
    }

    fn the_connection_of(s: &Session, f: ObjectId) -> Object {
        connection::connections(&s.doc)
            .find(|c| {
                c.source().map(|e| e.function) == Some(f)
                    || c.target().map(|e| e.function) == Some(f)
            })
            .unwrap()
            .0
            .clone()
    }

    fn text(v: &str) -> Value {
        Value::Text(v.into())
    }

    #[test]
    fn a_potential_reaches_its_connections_with_its_data_and_defaults() {
        // CON-048; CON-028 example: project 1.5, potential 0.75 gives 0.75.
        let (mut s, page) = setup();
        s.connections.defaults = cd::Defaults {
            values: vec![(cd::CROSS_SECTION_KEY, text("1.5"))],
        };
        let (k1, _) = pair(&mut s, page, 40.0);
        let at = mid_line(&s, page, 40.0);
        pdp(
            &mut s,
            page,
            at,
            &[
                (NAME_KEY, text("L1")),
                (VALUE_KEY, text("230 V")),
                (cd::CROSS_SECTION_KEY, text("0.75")),
            ],
        );
        // Before the project-wide update the connection has no potential, but its own
        // course's potential definition point already gives its defaults.
        let c = the_connection_of(&s, k1);
        assert_eq!(c.text(NAME_KEY), "");
        assert_eq!(c.text(cd::CROSS_SECTION_KEY), "0.75");
        run(&mut s);
        let c = the_connection_of(&s, k1);
        assert_eq!(c.text(NAME_KEY), "L1");
        assert_eq!(c.text(VALUE_KEY), "230 V");
        assert_eq!(c.text(cd::CROSS_SECTION_KEY), "0.75");
    }

    #[test]
    fn a_potential_gives_its_connections_a_line_format_and_takes_the_default_variant() {
        // CON-001, CON-049: line data at the potential level reach its connections;
        // CON-044: a potential definition point placed by hand takes the project's variant.
        let (mut s, page) = setup();
        let (k1, _) = pair(&mut s, page, 40.0);
        let at = mid_line(&s, page, 40.0);
        let (id, c) = place_on_line(
            &s.doc,
            page,
            at,
            1.0,
            Some(VariantName::B),
            &[(NAME_KEY, text("L1")), (cd::FORMAT[1], Value::Int(1))],
        )
        .unwrap()
        .unwrap();
        s.commit("pdp", c).unwrap();
        assert_eq!(
            crate::component::SymbolRef::of(s.doc.get(id).unwrap()).map(|r| r.variant),
            Some(VariantName::B)
        );
        run(&mut s);
        let c = the_connection_of(&s, k1);
        assert_eq!(c.get(cd::FORMAT[1]), Some(&Value::Int(1)));
    }

    #[test]
    fn conflicting_definitions_are_reported_and_the_first_wins() {
        // CON-048 acceptance: two PDPs named L1 with different values raise an error and the
        // first is used.
        let (mut s, page) = setup();
        let (k1, _) = pair(&mut s, page, 40.0);
        let at = mid_line(&s, page, 40.0);
        pdp(
            &mut s,
            page,
            Point::new(at.x, at.y + 5.0),
            &[(NAME_KEY, text("L1")), (VALUE_KEY, text("230 V"))],
        );
        pdp(
            &mut s,
            page,
            Point::new(at.x, at.y - 5.0),
            &[(NAME_KEY, text("L1")), (VALUE_KEY, text("400 V"))],
        );
        let a = assign(&s.doc, &s.connections);
        assert_eq!(a.conflicts.len(), 1, "{:?}", a.conflicts);
        run(&mut s);
        assert_eq!(the_connection_of(&s, k1).text(VALUE_KEY), "230 V");
    }

    #[test]
    fn point_types_and_potential_names_that_contradict_are_reported() {
        // CON-048: a point type contradicting its potential's; CON-049 acceptance: a signal
        // of a non-existent potential, and a signal named as potential, yield errors.
        use crate::check::numbers;
        let (mut s, page) = setup();
        let (k1, _) = pair(&mut s, page, 40.0);
        let at = mid_line(&s, page, 40.0);
        pdp(
            &mut s,
            page,
            at,
            &[
                (NAME_KEY, text("L1")),
                (SIGNAL_KEY, text("Feed")),
                (TYPE_KEY, Value::Int(Potential::L.code())),
            ],
        );
        let numbers_of = |s: &Session| -> Vec<u32> {
            assign(&s.doc, &s.connections)
                .conflicts
                .iter()
                .map(|i| i.number)
                .collect()
        };
        assert_eq!(numbers_of(&s), vec![numbers::UNKNOWN_POTENTIAL]);
        // L1 defined as a potential; "Feed" named as a potential elsewhere.
        let (_, _) = pair(&mut s, page, 80.0);
        let at2 = mid_line(&s, page, 80.0);
        pdp(&mut s, page, at2, &[(NAME_KEY, text("Feed"))]);
        let (_, _) = pair(&mut s, page, 120.0);
        let at3 = mid_line(&s, page, 120.0);
        pdp(&mut s, page, at3, &[(SIGNAL_KEY, text("L1"))]);
        assert_eq!(numbers_of(&s), vec![numbers::SIGNAL_AS_POTENTIAL]);
        // A PE point on an L potential.
        let changes = (1..=2)
            .map(|k| Change::SetProp {
                id: k1,
                key: crate::function::override_key(crate::point_logic::Field::Potential).into(),
                slot: k,
                value: Some(Value::Int(Potential::PE.code())),
            })
            .collect();
        s.commit_system("pe", changes).unwrap();
        let a = assign(&s.doc, &s.connections);
        let conflict = a
            .conflicts
            .iter()
            .find(|i| i.number == numbers::POINT_TYPE_CONFLICT)
            .expect("the point's type contradicts L");
        assert_eq!(conflict.object, k1);
        assert_eq!(conflict.args[2], "PE");
        assert_eq!(conflict.args[4], "L");
    }

    #[test]
    fn a_busbar_passes_its_potential_to_its_auxiliary_points() {
        // CON-012 acceptance: the potential of the main busbar point appears on the
        // auxiliary point's connections.
        let (mut s, page) = setup();
        let (_, main) = pair(&mut s, page, 40.0);
        let (_, aux) = pair(&mut s, page, 80.0);
        let lib = crate::function_definitions::library();
        let busbar = lib
            .definitions
            .iter()
            .find(|d| d.name() == "Busbar connection point, 2 connection points")
            .unwrap()
            .key
            .clone();
        let mut changes = Vec::new();
        for (id, is_main) in [(main, true), (aux, false)] {
            changes.push(Change::set(
                id,
                crate::function::DEFINITION_KEY,
                Value::Text(busbar.clone()),
            ));
            changes.push(Change::set(
                id,
                crate::identifier::Block::Device.key(),
                text("WB1"),
            ));
            changes.push(Change::set(
                id,
                crate::function::MAIN_KEY,
                Value::Bool(is_main),
            ));
        }
        s.commit("busbar", changes).unwrap();
        let at = mid_line(&s, page, 40.0);
        pdp(&mut s, page, at, &[(NAME_KEY, text("L2"))]);
        run(&mut s);
        let aux_connection = the_connection_of(&s, aux);
        assert_eq!(aux_connection.text(NAME_KEY), "L2");
    }

    #[test]
    fn a_splicer_with_a_continuous_pair_gives_one_connection() {
        // CON-013 acceptance: a splicer with a continuous pair yields one connection spanning
        // both outer targets; the potential still passes.
        let (mut s, page) = setup();
        let top = coil(&mut s, page, 40.0, 150.0);
        let bottom = coil(&mut s, page, 40.0, 90.0);
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 43).unwrap();
        let (splicer, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(40.0, 120.0),
            &Default::default(),
        )
        .unwrap();
        s.commit("splicer", c).unwrap();
        assert_eq!(
            connection::connections(&s.doc).count(),
            2,
            "ends at the splicer"
        );
        s.commit(
            "continue",
            vec![Change::set(
                splicer,
                connection::CONTINUOUS_KEY,
                text("1-2"),
            )],
        )
        .unwrap();
        let all: Vec<_> = connection::connections(&s.doc).collect();
        assert_eq!(all.len(), 1);
        let mut ends = [
            all[0].source().unwrap().function,
            all[0].target().unwrap().function,
        ];
        ends.sort();
        let mut want = [top, bottom];
        want.sort();
        assert_eq!(ends, want);
    }

    #[test]
    fn a_signal_stops_at_signal_isolation_while_the_potential_goes_on() {
        let (mut s, page) = setup();
        let (_, middle) = pair(&mut s, page, 40.0);
        // A third coil below the middle one: middle passes the potential on.
        let bottom = coil(&mut s, page, 40.0, 70.0);
        s.commit(
            "net-connecting",
            vec![Change::set(
                middle,
                Flag::NetConnecting.key(),
                Value::Bool(true),
            )],
        )
        .unwrap();
        // The line between top and middle: the highest line at x = 40.
        let upper = connection::page_lines(&s.doc, page)
            .into_iter()
            .filter(|(a, _)| (a.x - 40.0).abs() < 1e-6)
            .max_by(|(a, _), (b, _)| a.y.total_cmp(&b.y))
            .unwrap();
        pdp(
            &mut s,
            page,
            Point::new(40.0, (upper.0.y + upper.1.y) / 2.0),
            &[(NAME_KEY, text("L1")), (SIGNAL_KEY, text("S1"))],
        );
        run(&mut s);
        let lower = the_connection_of(&s, bottom);
        assert_eq!(lower.text(NAME_KEY), "L1");
        assert_eq!(lower.text(SIGNAL_KEY), "S1");
        s.commit(
            "isolate",
            vec![Change::set(
                middle,
                Flag::SignalIsolation.key(),
                Value::Bool(true),
            )],
        )
        .unwrap();
        run(&mut s);
        let lower = the_connection_of(&s, bottom);
        // Signal isolation implies net isolation (FUN-007): neither goes on.
        assert_eq!(lower.text(SIGNAL_KEY), "");
    }
}
