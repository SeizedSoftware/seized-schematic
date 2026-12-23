//! Nets and net definition points (T7.23, T14.18, ADR-0112, ADR-0267; spec CON-045…047):
//! nets of connection points joined by lines, connections and net-connecting functions, the
//! net IDs of their points, and the net definition points that give a net its data and store
//! its net-based connections as daisy chains of IDs.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End, Wiring};
use crate::function::{Flag, Function};
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::PointKind;
use crate::potential::Nets;
use crate::symbol::VariantName;
use crate::value::Value;

/// A net definition point (CON-047).
pub const CLASS: &str = "net_definition_point";
/// Its net name, unique in the project; connections show their net's.
pub const NAME_KEY: &str = "net_name";
/// Its daisy chains: chains of net IDs, `1,2,3;4,5` (CON-047).
pub const CHAINS_KEY: &str = "net_daisy_chains";
/// The points of its net as the last project-wide update found them, `function:point` pairs
/// separated by spaces: a page's own update reads from it which lines the point manages,
/// without looking at the net's other pages.
pub const MEMBERS_KEY: &str = "net_members";
/// The data of its net-based connections themselves, by their two IDs (JSON). They outrank
/// the net's data, survive the net's update and are copied with the point (CON-046).
pub const DATA_KEY: &str = "net_connection_data";
/// The order of the targets at points with several, `3:5,1;4:2,6` (CON-047).
pub const TARGET_ORDER_KEY: &str = "net_target_order";
/// A function's net IDs, `point:id` pairs separated by semicolons (CON-045).
pub const IDS_KEY: &str = "net_point_ids";
/// A connection's net definition point, whose data it takes (CON-028 layer).
pub const NDP_KEY: &str = "net_definition_point";
/// A net-based connection's net definition point, which made it.
pub const MANAGED_BY_KEY: &str = "net_managed_by";
/// The number of a connection within its net, and its place in its daisy chain (CON-045).
pub const INDEX_KEY: &str = "net_index";
pub const CHAIN_INDEX_KEY: &str = "daisy_chain_index";
/// Which of the targets at its source's and its target's connection point it is (CON-047).
pub const SOURCE_NUMBER_KEY: &str = "source_target_number";
pub const TARGET_NUMBER_KEY: &str = "target_target_number";

/// CON-043: also the straight lines of a net are left to its net definition point.
pub const MANAGE_ALL_SETTING: &str = "project.connections.net.manage_all";
/// CON-043: the net's saddle jumper points are listed at its net definition point.
pub const MANAGE_SADDLE_SETTING: &str = "project.connections.net.manage_saddle_jumpers";
/// CON-009: the junctions of a net lose their targets when a net definition point is placed.
pub const DEACTIVATE_TARGETS_SETTING: &str =
    "user.connection_symbols.net_point_deactivates_targets";
/// CON-050: the palette colour a tracked net is highlighted in.
pub const TRACKING_COLOR_SETTING: &str = "user.graphics.net_tracking_color";

pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// The net definition points of `page`.
pub fn on_page(doc: &Document, page: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(page).filter(|o| is(o))
}

/// Place a net definition point on the line of `page` nearest `at` within `capture` mm
/// (CON-047), as potential definition points are placed; without `variant`, the one matching
/// the line (CON-044). [`insert`] also takes the net over.
pub fn place_on_line(
    doc: &Document,
    page: ObjectId,
    at: Point,
    capture: f64,
    variant: Option<VariantName>,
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
    let mut changes = cs::ensure_symbol(doc, cs::NET_DEFINITION_POINT)?;
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    let variant = variant.unwrap_or_else(|| crate::definition_point::variant_for(a, b));
    for (k, v) in [
        (LIBRARY_KEY, Value::Text(cs::LIBRARY.into())),
        (NUMBER_KEY, Value::Int(i64::from(cs::NET_DEFINITION_POINT))),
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

/// Places a net definition point on the line at `at` and takes the net over (CON-009,
/// CON-045): with `end_targets` the net's junctions lose their targets, and the connections
/// that no longer come from the lines then become the point's daisy chains, so that placing
/// it changes no wiring. A net another point manages already keeps its chains there.
#[allow(clippy::too_many_arguments)]
pub fn insert(
    doc: &Document,
    page: ObjectId,
    at: Point,
    capture: f64,
    variant: Option<VariantName>,
    end_targets: bool,
    options: &connection::Options,
) -> Result<Option<(ObjectId, Vec<Change>)>, String> {
    let Some((id, mut changes)) = place_on_line(doc, page, at, capture, variant, &[])? else {
        return Ok(None);
    };
    let mut scratch = doc.clone();
    crate::compress::apply_all(&mut scratch, &changes);
    let more = sync(&scratch, options);
    crate::compress::apply_all(&mut scratch, &more);
    changes.extend(more);
    let ids = members(&scratch, id);
    let taken = Managed::of(&scratch);
    if ids.values().any(|e| taken.members.contains_key(e)) {
        return Ok(Some((id, changes)));
    }
    let Some(first) = ids.keys().next() else {
        return Ok(Some((id, changes)));
    };
    let by_end: HashMap<End, u32> = ids.iter().map(|(n, e)| (*e, *n)).collect();
    let pages: BTreeSet<ObjectId> = ids
        .values()
        .filter_map(|e| connection::page_of(&scratch, *e))
        .chain([page])
        .collect();
    let wired = |doc: &Document| -> Vec<(u32, u32)> {
        connection::derive(doc, &pages, options)
            .iter()
            .filter(|w| !w.lines.is_empty())
            .filter_map(|w| Some((*by_end.get(&w.source)?, *by_end.get(&w.target)?)))
            .collect()
    };
    let before = wired(&scratch);
    if end_targets {
        let off: Vec<Change> = pages
            .iter()
            .flat_map(|p| connection::graphical_nets(&scratch, *p))
            .filter(|n| n.ends.iter().any(|e| by_end.contains_key(e)))
            .flat_map(|n| n.specified)
            .map(|s| {
                Change::set(
                    s,
                    crate::connection_symbol::SPECIFY_TARGETS_KEY,
                    Value::Bool(false),
                )
            })
            .collect();
        crate::compress::apply_all(&mut scratch, &off);
        changes.extend(off);
    }
    // A chain of one point makes no connection, but the point manages the net with it.
    crate::compress::apply_all(&mut scratch, &[set_chains(id, &[vec![*first]])]);
    let after: BTreeSet<(u32, u32)> = wired(&scratch).into_iter().map(ordered).collect();
    let taken_over: Vec<(u32, u32)> = before
        .into_iter()
        .filter(|p| !after.contains(&ordered(*p)))
        .collect();
    if !taken_over.is_empty() {
        changes.push(set_chains(id, &chains_through(&taken_over)));
    }
    Ok(Some((id, changes)))
}

/// [`insert`] on every line the drag from `from` to `to` crosses (CON-047).
pub fn insert_across(
    doc: &Document,
    page: ObjectId,
    from: Point,
    to: Point,
    variant: Option<VariantName>,
    end_targets: bool,
    options: &connection::Options,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let mut scratch = doc.clone();
    let (mut ids, mut changes) = (Vec::new(), Vec::new());
    for (at, _, _) in crate::cable::crossings(doc, page, from, to) {
        if let Some((id, c)) = insert(&scratch, page, at, 1e-3, variant, end_targets, options)? {
            crate::compress::apply_all(&mut scratch, &c);
            ids.push(id);
            changes.extend(c);
        }
    }
    Ok((ids, changes))
}

fn ordered((a, b): (u32, u32)) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Daisy chains running through `pairs`, each pair once: from the points with an odd number
/// of connections first, so that a line of points gives one chain.
pub fn chains_through(pairs: &[(u32, u32)]) -> Vec<Vec<u32>> {
    let mut left: Vec<(u32, u32)> = Vec::new();
    for p in pairs {
        if p.0 != p.1 && !left.iter().any(|x| ordered(*x) == ordered(*p)) {
            left.push(*p);
        }
    }
    let mut out = Vec::new();
    while let Some(first) = left.first().copied() {
        let odd = |n: u32| left.iter().filter(|(a, b)| *a == n || *b == n).count() % 2 == 1;
        let mut at = left
            .iter()
            .flat_map(|(a, b)| [*a, *b])
            .find(|n| odd(*n))
            .unwrap_or(first.0);
        let mut chain = vec![at];
        while let Some(k) = left.iter().position(|(a, b)| *a == at || *b == at) {
            let (a, b) = left.remove(k);
            at = if a == at { b } else { a };
            chain.push(at);
        }
        out.push(chain);
    }
    out
}

/// The daisy chains of net definition point `o` (CON-047).
pub fn chains(o: &Object) -> Vec<Vec<u32>> {
    o.text(CHAINS_KEY)
        .split(';')
        .map(|c| {
            c.split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect::<Vec<u32>>()
        })
        .filter(|c| !c.is_empty())
        .collect()
}

/// The change storing `chains` on net definition point `id`.
pub fn set_chains(id: ObjectId, chains: &[Vec<u32>]) -> Change {
    let text = chains
        .iter()
        .map(|c| c.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
        .collect::<Vec<_>>()
        .join(";");
    Change::set(id, CHAINS_KEY, Value::Text(text))
}

/// The connections chains make (CON-047): each point with its neighbours; A-B-C gives A-B
/// and B-C.
pub fn pairs(chains: &[Vec<u32>]) -> Vec<(u32, u32)> {
    chains
        .iter()
        .flat_map(|c| c.windows(2).map(|w| (w[0], w[1])))
        .collect()
}

/// The order of the targets at points of net definition point `o`, by ID (CON-047).
pub fn target_order(o: &Object) -> BTreeMap<u32, Vec<u32>> {
    o.text(TARGET_ORDER_KEY)
        .split(';')
        .filter_map(|p| {
            let (id, targets) = p.split_once(':')?;
            Some((
                id.trim().parse().ok()?,
                targets
                    .split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .collect(),
            ))
        })
        .collect()
}

/// The change storing target orders on net definition point `id`.
pub fn set_target_order(id: ObjectId, order: &BTreeMap<u32, Vec<u32>>) -> Change {
    let text = order
        .iter()
        .filter(|(_, t)| !t.is_empty())
        .map(|(n, t)| {
            let t: Vec<String> = t.iter().map(u32::to_string).collect();
            format!("{n}:{}", t.join(","))
        })
        .collect::<Vec<_>>()
        .join(";");
    Change::set(id, TARGET_ORDER_KEY, Value::Text(text))
}

/// The targets of point `id` in `chains`, in the order `order` gives; those it does not name
/// follow as the chains come.
pub fn targets(chains: &[Vec<u32>], order: &BTreeMap<u32, Vec<u32>>, id: u32) -> Vec<u32> {
    let mut found: Vec<u32> = Vec::new();
    for (a, b) in pairs(chains) {
        let other = match (a == id, b == id) {
            (true, false) => b,
            (false, true) => a,
            _ => continue,
        };
        if !found.contains(&other) {
            found.push(other);
        }
    }
    if let Some(wanted) = order.get(&id) {
        let place = |n: &u32| wanted.iter().position(|w| w == n).unwrap_or(usize::MAX);
        found.sort_by_key(place);
    }
    found
}

/// The own data of one net-based connection, by its two IDs in either order.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Own {
    pub ids: (u32, u32),
    pub values: BTreeMap<String, Value>,
}

/// The own data net definition point `o` holds of its connections.
pub fn own_data(o: &Object) -> Vec<Own> {
    serde_json::from_str(o.text(DATA_KEY)).unwrap_or_default()
}

/// The change storing `data` on net definition point `id`.
pub fn set_own_data(id: ObjectId, data: &[Own]) -> Change {
    let data: Vec<&Own> = data.iter().filter(|d| !d.values.is_empty()).collect();
    let value = (!data.is_empty())
        .then(|| Value::Text(serde_json::to_string(&data).expect("values serialize")));
    Change::SetProp {
        id,
        key: DATA_KEY.into(),
        slot: 0,
        value,
    }
}

fn ids_between(doc: &Document, a: End, b: End) -> Option<(u32, u32)> {
    let id = |e: End| ids_of(doc.get(e.function)?).get(&e.point).copied();
    Some(ordered((id(a)?, id(b)?)))
}

/// The own data of the connection net definition point `ndp` makes between `a` and `b`, as a
/// definition point: the data layers read it below the points on the connection's lines.
pub(crate) fn own_point(doc: &Document, ndp: ObjectId, a: End, b: End) -> Option<Object> {
    let ids = ids_between(doc, a, b)?;
    let own = own_data(doc.get(ndp)?)
        .into_iter()
        .find(|d| ordered(d.ids) == ids)?;
    let mut o = Object::new(crate::definition_point::CLASS);
    for (k, v) in own.values {
        o.props.insert_raw(&k, 0, v);
    }
    Some(o)
}

/// The own data of net-based connection `c`, as [`own_point`] gives them.
pub(crate) fn own_point_of(doc: &Document, c: ConnectionRef<'_>) -> Option<Object> {
    let (a, b) = c.key()?;
    own_point(doc, manager(doc, c.0)?.id, a, b)
}

/// The net definition point that made connection `c`; none for one that is not net-based.
pub fn manager<'a>(doc: &'a Document, c: &Object) -> Option<&'a Object> {
    ObjectId::parse(c.text(MANAGED_BY_KEY))
        .and_then(|id| doc.get(id))
        .filter(|o| is(o))
}

/// The change storing `values` as own data of net-based connection `c` (CON-045: its
/// properties are edited like any other's).
pub fn set_connection_data(
    doc: &Document,
    c: ConnectionRef<'_>,
    values: &[(&str, Option<Value>)],
) -> Result<Change, String> {
    let ndp = manager(doc, c.0).ok_or("The connection's net definition point is gone")?;
    let ids = c
        .key()
        .and_then(|(a, b)| ids_between(doc, a, b))
        .ok_or("The connection's points have no net IDs: update the connections")?;
    let mut data = own_data(ndp);
    let k = match data.iter().position(|d| ordered(d.ids) == ids) {
        Some(k) => k,
        None => {
            data.push(Own {
                ids,
                values: BTreeMap::new(),
            });
            data.len() - 1
        }
    };
    for (key, v) in values {
        match v {
            Some(v) => data[k].values.insert((*key).to_string(), v.clone()),
            None => data[k].values.remove(*key),
        };
    }
    Ok(set_own_data(ndp.id, &data))
}

/// Function `o`'s net IDs by point.
pub fn ids_of(o: &Object) -> BTreeMap<usize, u32> {
    o.text(IDS_KEY)
        .split(';')
        .filter_map(|p| {
            let (point, id) = p.split_once(':')?;
            Some((point.trim().parse().ok()?, id.trim().parse().ok()?))
        })
        .collect()
}

/// The change storing `ids` on function `id`.
pub fn set_ids(id: ObjectId, ids: &BTreeMap<usize, u32>) -> Change {
    let text = ids
        .iter()
        .map(|(p, n)| format!("{p}:{n}"))
        .collect::<Vec<_>>()
        .join(";");
    Change::set(id, IDS_KEY, Value::Text(text))
}

/// The points of net definition point `o`'s net as the last update stored them.
fn member_ends(o: &Object) -> Vec<End> {
    o.text(MEMBERS_KEY)
        .split_whitespace()
        .filter_map(|t| {
            let (f, p) = t.rsplit_once(':')?;
            Some(End {
                function: ObjectId::parse(f)?,
                point: p.parse().ok()?,
            })
        })
        .collect()
}

/// The points of net definition point `ndp`'s net by net ID, as the last update left them.
pub fn members(doc: &Document, ndp: ObjectId) -> BTreeMap<u32, End> {
    doc.get(ndp)
        .map(|o| ids_in(doc, &member_ends(o)))
        .unwrap_or_default()
}

/// What the project's net definition points manage, for the pages' connection updates.
#[derive(Debug, Clone, Default)]
pub struct Managed {
    /// The points of the nets whose definition point stores its connections, with that point.
    members: HashMap<End, ObjectId>,
    /// The connections the chains make, with their definition point.
    pub pairs: Vec<(End, End, ObjectId)>,
}

impl Managed {
    pub fn of(doc: &Document) -> Managed {
        let mut out = Managed::default();
        let mut seen: BTreeSet<(End, End)> = BTreeSet::new();
        for o in doc.of_class(CLASS) {
            // A point whose chains were all deleted manages its net all the same: it has no
            // connections then (CON-045). One that never stored any leaves it to the lines.
            if o.get(CHAINS_KEY).is_none() {
                continue;
            }
            let chains = chains(o);
            let ends = member_ends(o);
            let ids = ids_in(doc, &ends);
            for e in ends {
                out.members.entry(e).or_insert(o.id);
            }
            for (a, b) in pairs(&chains) {
                if let (Some(a), Some(b)) = (ids.get(&a), ids.get(&b))
                    && a != b
                    && seen.insert((*a.min(b), *a.max(b)))
                {
                    out.pairs.push((*a, *b, o.id));
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Whether the net of `ends`, wired as `wiring`, is left to its definition point
    /// (CON-045, CON-043): its junctions name no targets, or it has none and the project
    /// leaves straight lines to the point too.
    pub(crate) fn manages(
        &self,
        ends: impl IntoIterator<Item = End>,
        wiring: Wiring,
        all: bool,
    ) -> bool {
        let left = match wiring {
            Wiring::Points => true,
            Wiring::Direct => all,
            Wiring::Targets => false,
        };
        left && !self.is_empty() && ends.into_iter().any(|e| self.members.contains_key(&e))
    }

    /// Whether `e` is a point of a net whose definition point stores its connections.
    pub(crate) fn has(&self, e: End) -> bool {
        self.members.contains_key(&e)
    }

    /// Whether `a` and `b` are points of one managed net.
    pub(crate) fn together(&self, a: End, b: End) -> bool {
        self.members
            .get(&a)
            .is_some_and(|x| self.members.get(&b) == Some(x))
    }

    /// The parts of this that touch functions of `page`: what makes its connections out of
    /// date when it changes.
    pub(crate) fn on_page(&self, doc: &Document, page: ObjectId) -> Vec<String> {
        let here = |e: End| connection::page_of(doc, e) == Some(page);
        let mut out: Vec<String> = self
            .members
            .iter()
            .filter(|(e, _)| here(**e))
            .map(|(e, p)| format!("{}:{} {p}", e.function, e.point))
            .collect();
        for (a, b, p) in &self.pairs {
            if here(*a) || here(*b) {
                let own = own_point(doc, *p, *a, *b)
                    .map(|o| format!("{:?}", o.props))
                    .unwrap_or_default();
                out.push(format!(
                    "{}:{} {}:{} {p} {own}",
                    a.function, a.point, b.function, b.point
                ));
            }
        }
        out.sort();
        out
    }
}

/// The nets of the project (CON-045): the lines of a page and paired interruption points
/// join the points they lead to, connections join their ends, and a net-connecting function
/// joins all its points. Every other function isolates.
pub struct ProjectNets {
    nets: Nets,
    /// Every function point that is in a net.
    ends: BTreeSet<End>,
    /// The paired interruption points, which carry a net over a page without functions.
    open: BTreeSet<End>,
    /// Each net definition point with a point of the net it lies on (CON-047).
    pub seeds: Vec<(ObjectId, End)>,
}

impl ProjectNets {
    /// The nets that net definition points need. The lines matter where a point keeps them
    /// from making connections: a project without one has its nets from the connections
    /// alone, and is spared reading its pages.
    pub fn of(doc: &Document) -> ProjectNets {
        Self::read(doc, doc.of_class(CLASS).next().is_some())
    }

    /// The nets with every page's lines, for showing one (CON-050).
    pub fn with_lines(doc: &Document) -> ProjectNets {
        Self::read(doc, true)
    }

    fn read(doc: &Document, lines: bool) -> ProjectNets {
        let mut out = ProjectNets {
            nets: Nets::new(),
            ends: BTreeSet::new(),
            open: BTreeSet::new(),
            seeds: Vec::new(),
        };
        for k in connection::connections(doc) {
            if let (Some(s), Some(t)) = (k.source(), k.target()) {
                out.join(s, t);
            }
        }
        for o in doc.of_class(crate::function::CLASS) {
            if Function(o).flag(Flag::NetConnecting) {
                let end = |point| End {
                    function: o.id,
                    point,
                };
                for k in 1..=Function(o).point_count() {
                    out.join(end(1), end(k));
                }
            }
        }
        if !lines {
            return out;
        }
        let mut points: Vec<&Object> = doc.of_class(CLASS).collect();
        points.sort_by_key(|o| o.id);
        for (a, b) in crate::interruption::all_pairs(doc) {
            let end = |function| End { function, point: 1 };
            out.nets.union(end(a), end(b));
            out.open.extend([end(a), end(b)]);
        }
        let pages: Vec<ObjectId> = doc
            .of_class(crate::props::class::PAGE)
            .map(|p| p.id)
            .collect();
        for page in pages {
            let here: Vec<(ObjectId, Point)> = points
                .iter()
                .filter(|o| o.parent == Some(page))
                .filter_map(|o| Some((o.id, crate::component::insertion_point(o)?)))
                .collect();
            for n in connection::graphical_nets(doc, page) {
                let all: Vec<End> = n.ends.iter().chain(&n.open).copied().collect();
                let Some(first) = all.first().copied() else {
                    continue;
                };
                for e in &all {
                    out.nets.union(first, *e);
                }
                out.ends.extend(&n.ends);
                for (id, at) in &here {
                    if connection::on_lines(&n.lines, *at)
                        && !out.seeds.iter().any(|(x, _)| x == id)
                    {
                        out.seeds.push((*id, first));
                    }
                }
            }
        }
        out.seeds.sort_by_key(|(id, _)| *id);
        out
    }

    fn join(&mut self, a: End, b: End) {
        self.nets.union(a, b);
        self.ends.extend([a, b]);
    }

    /// What names the net `e` lies in: the same for all its points.
    pub fn root(&mut self, e: End) -> End {
        self.nets.find(e)
    }

    /// The function points of the net `seed` lies in (CON-045); the saddle jumper points
    /// only when the project's nets manage them (CON-043).
    pub fn points(&mut self, doc: &Document, seed: End, options: &connection::Options) -> Vec<End> {
        let root = self.root(seed);
        let ends: Vec<End> = self.ends.iter().copied().collect();
        ends.into_iter()
            .filter(|e| self.root(*e) == root)
            .filter(|e| options.net_saddle_jumpers || !is_saddle(doc, *e))
            .collect()
    }

    /// Everything the net of `seed` joins: function points and interruption points.
    pub fn net(&mut self, seed: End) -> BTreeSet<End> {
        let root = self.root(seed);
        let all: Vec<End> = self.ends.iter().chain(&self.open).copied().collect();
        all.into_iter().filter(|e| self.root(*e) == root).collect()
    }

    /// The points of the net that net definition point `ndp` lies on; none off any net.
    pub fn points_at(
        &mut self,
        doc: &Document,
        ndp: ObjectId,
        options: &connection::Options,
    ) -> Vec<End> {
        match self.seeds.iter().find(|(id, _)| *id == ndp).copied() {
            Some((_, seed)) => self.points(doc, seed, options),
            None => Vec::new(),
        }
    }
}

fn is_saddle(doc: &Document, e: End) -> bool {
    connection::point_kind(doc, e) == PointKind::SaddleJumper
}

/// The net IDs of `points`, by ID; IDs given twice keep the first point.
pub fn ids_in(doc: &Document, points: &[End]) -> BTreeMap<u32, End> {
    let mut out = BTreeMap::new();
    for e in points {
        if let Some(id) = doc
            .get(e.function)
            .and_then(|f| ids_of(f).get(&e.point).copied())
        {
            out.entry(id).or_insert(*e);
        }
    }
    out
}

/// The changes giving every point of `points` an ID of its own in the net (CON-045): those
/// without one and those whose ID another point has already (a copied function, two nets
/// become one) take the next free one. Also what was renumbered: point and ID before.
fn assign_ids(doc: &Document, points: &[End]) -> (Vec<Change>, Vec<(End, u32, u32)>) {
    let taken = ids_in(doc, points);
    let mut next = taken.keys().max().copied().unwrap_or(0);
    let mut by_function: BTreeMap<ObjectId, BTreeMap<usize, u32>> = BTreeMap::new();
    let mut renumbered = Vec::new();
    for e in points {
        let Some(f) = doc.get(e.function) else {
            continue;
        };
        let ids = by_function.entry(e.function).or_insert_with(|| ids_of(f));
        let old = ids.get(&e.point).copied();
        if old.is_some_and(|n| taken.get(&n) == Some(e)) {
            continue;
        }
        next += 1;
        ids.insert(e.point, next);
        renumbered.extend(old.map(|n| (*e, n, next)));
    }
    let changes = by_function
        .into_iter()
        .filter(|(f, ids)| doc.get(*f).is_some_and(|o| ids_of(o) != *ids))
        .map(|(f, ids)| set_ids(f, &ids))
        .collect();
    (changes, renumbered)
}

/// The IDs in the chains of `ndp` that are no points of its net (CON-046), in chain order:
/// their connections come back when a point with the ID does.
pub fn invalid(doc: &Document, ndp: &Object) -> Vec<u32> {
    let ids = members(doc, ndp.id);
    let mut out = Vec::new();
    for id in chains(ndp).into_iter().flatten() {
        if !ids.contains_key(&id) && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// The changes removing what [`invalid`] lists (CON-046: on project compression): a chain is
/// cut at its invalid points, and data and target orders naming one go. Of the
/// definition points `which` takes; also how many IDs.
pub fn remove_invalid(doc: &Document, which: impl Fn(&Object) -> bool) -> (Vec<Change>, usize) {
    let (mut out, mut n) = (Vec::new(), 0);
    for o in doc.of_class(CLASS).filter(|o| which(o)) {
        let gone = invalid(doc, o);
        if gone.is_empty() {
            continue;
        }
        n += gone.len();
        let cut: Vec<Vec<u32>> = chains(o)
            .iter()
            .flat_map(|c| c.split(|id| gone.contains(id)))
            .filter(|c| c.len() > 1)
            .map(<[u32]>::to_vec)
            .collect();
        out.push(set_chains(o.id, &cut));
        let mut data = own_data(o);
        data.retain(|d| !gone.contains(&d.ids.0) && !gone.contains(&d.ids.1));
        out.push(set_own_data(o.id, &data));
        let mut order = target_order(o);
        order.retain(|id, _| !gone.contains(id));
        for t in order.values_mut() {
            t.retain(|id| !gone.contains(id));
        }
        out.push(set_target_order(o.id, &order));
    }
    (out, n)
}

/// The connections of the net of `points` (CON-047: the Net connections tab lists them).
pub fn connections_in<'a>(doc: &'a Document, points: &[End]) -> Vec<ConnectionRef<'a>> {
    connection::connections(doc)
        .filter(|k| {
            [k.source(), k.target()]
                .into_iter()
                .flatten()
                .any(|e| points.contains(&e))
        })
        .collect()
}

/// The net-based connections of net definition point `ndp`.
pub fn managed<'a>(doc: &'a Document, ndp: ObjectId) -> impl Iterator<Item = ConnectionRef<'a>> {
    let mark = ndp.to_string();
    connection::connections(doc).filter(move |k| k.0.text(MANAGED_BY_KEY) == mark)
}

/// The net sync (CON-045…047): the points of each net definition point's net, each with an
/// ID of its own. The pages' connection updates then make the net-based connections.
pub fn sync(doc: &Document, options: &connection::Options) -> Vec<Change> {
    let mut out = Vec::new();
    if doc.of_class(CLASS).next().is_none() {
        return out;
    }
    let mut scratch = doc.clone();
    let mut nets = ProjectNets::of(doc);
    for o in doc.of_class(CLASS) {
        let points = nets.points_at(doc, o.id, options);
        let (mut changes, renumbered) = assign_ids(&scratch, &points);
        // Two nets become one: a point that gave up its ID keeps its place in the chains of
        // the definition points that knew it.
        for ndp in doc.of_class(CLASS) {
            let knew: Vec<(u32, u32)> = renumbered
                .iter()
                .filter(|(e, old, _)| members(&scratch, ndp.id).get(old) == Some(e))
                .map(|(_, old, new)| (*old, *new))
                .collect();
            if let (false, Some(now)) = (knew.is_empty(), scratch.get(ndp.id)) {
                changes.extend(renumber(now, &knew));
            }
        }
        let members = points
            .iter()
            .map(|e| format!("{}:{}", e.function, e.point))
            .collect::<Vec<_>>()
            .join(" ");
        if o.text(MEMBERS_KEY) != members {
            changes.push(Change::set(o.id, MEMBERS_KEY, Value::Text(members)));
        }
        crate::compress::apply_all(&mut scratch, &changes);
        out.extend(changes);
    }
    out
}

/// The changes giving net definition point `o`'s chains, data and target orders new IDs.
fn renumber(o: &Object, new: &[(u32, u32)]) -> Vec<Change> {
    let id = |n: u32| new.iter().find(|(old, _)| *old == n).map_or(n, |(_, x)| *x);
    let chains: Vec<Vec<u32>> = chains(o)
        .into_iter()
        .map(|c| c.into_iter().map(id).collect())
        .collect();
    let mut data = own_data(o);
    for d in &mut data {
        d.ids = (id(d.ids.0), id(d.ids.1));
    }
    let order = target_order(o)
        .into_iter()
        .map(|(n, t)| (id(n), t.into_iter().map(id).collect()))
        .collect();
    vec![
        set_chains(o.id, &chains),
        set_own_data(o.id, &data),
        set_target_order(o.id, &order),
    ]
}

/// What tells the connections of a net apart (CON-045, CON-047).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Indexes {
    /// Its number in the net: the chains' connections first, then the others.
    pub net: usize,
    /// Its place in its daisy chain; none for a connection the lines make.
    pub chain: Option<usize>,
    /// Which target it is at its source's and its target's connection point.
    pub at_source: Option<usize>,
    pub at_target: Option<usize>,
}

impl Indexes {
    /// The connection properties that show them, `None` for what it has none of.
    pub(crate) fn props(self) -> [(&'static str, Option<Value>); 4] {
        let text = |k: usize| Value::Text(k.to_string());
        let number = |k: Option<usize>| k.map(|k| Value::Int(k as i64));
        [
            (INDEX_KEY, (self.net > 0).then(|| text(self.net))),
            (CHAIN_INDEX_KEY, self.chain.map(text)),
            (SOURCE_NUMBER_KEY, number(self.at_source)),
            (TARGET_NUMBER_KEY, number(self.at_target)),
        ]
    }
}

/// The indexes of the connections of every net with a definition point.
pub fn indexes(doc: &Document) -> BTreeMap<ObjectId, Indexes> {
    let mut out = BTreeMap::new();
    if doc.of_class(CLASS).next().is_none() {
        return out;
    }
    let mut nets = ProjectNets::of(doc);
    let mut by_net: BTreeMap<End, Vec<ConnectionRef<'_>>> = BTreeMap::new();
    for (_, seed) in nets.seeds.clone() {
        by_net.entry(nets.root(seed)).or_default();
    }
    for c in connection::connections(doc) {
        if let Some(list) = c.source().and_then(|s| by_net.get_mut(&nets.root(s))) {
            list.push(c);
        }
    }
    struct Point {
        chains: Vec<Vec<u32>>,
        order: BTreeMap<u32, Vec<u32>>,
    }
    /// Unchained, then the definition point and the place in its chains.
    type Place = (bool, Option<(ObjectId, usize)>);
    let mut points: BTreeMap<ObjectId, Point> = BTreeMap::new();
    for list in by_net.into_values() {
        let mut rows: Vec<(Place, ConnectionRef<'_>, Indexes)> = Vec::new();
        for c in list {
            let mut x = Indexes::default();
            // Behind every chained connection.
            let mut place = (true, None);
            if let (Some(ndp), Some(s), Some(t)) = (manager(doc, c.0), c.source(), c.target())
                && let Some(ids) = ids_between(doc, s, t)
            {
                let p = points.entry(ndp.id).or_insert_with(|| Point {
                    chains: chains(ndp),
                    order: target_order(ndp),
                });
                let mut before = 0;
                for chain in &p.chains {
                    if let Some(k) = chain.windows(2).position(|w| ordered((w[0], w[1])) == ids) {
                        x.chain = Some(k + 1);
                        place = (false, Some((ndp.id, before + k)));
                        break;
                    }
                    before += chain.len();
                }
                let id = |e: End| {
                    doc.get(e.function)
                        .and_then(|f| ids_of(f).get(&e.point).copied())
                };
                if let (Some(s), Some(t)) = (id(s), id(t)) {
                    let nth = |at: u32, other: u32| {
                        targets(&p.chains, &p.order, at)
                            .iter()
                            .position(|n| *n == other)
                            .map(|k| k + 1)
                    };
                    (x.at_source, x.at_target) = (nth(s, t), nth(t, s));
                }
            }
            rows.push((place, c, x));
        }
        rows.sort_by_key(|(place, c, _)| (*place, c.key(), c.0.id));
        for (k, (_, c, mut x)) in rows.into_iter().enumerate() {
            x.net = k + 1;
            out.insert(c.0.id, x);
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
    use crate::connection_data as cd;
    use crate::props::PropertyRegistry;
    use crate::symbol_starter;
    use seized_geom::pt;

    pub(crate) fn setup() -> (Session, ObjectId) {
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

    /// K1 above K2 above K3 at x 40: connections K1-K2 and K2-K3; K2 net-connecting when
    /// `connecting`.
    pub(crate) fn column(s: &mut Session, page: ObjectId, connecting: bool) -> [ObjectId; 3] {
        let ids = [
            coil(s, page, 190.0),
            coil(s, page, 150.0),
            coil(s, page, 110.0),
        ];
        s.commit(
            "flag",
            vec![Change::set(
                ids[1],
                Flag::NetConnecting.key(),
                Value::Bool(connecting),
            )],
        )
        .unwrap();
        ids
    }

    pub(crate) fn run(s: &mut Session) {
        let options = s.connections.clone();
        let changes = crate::potential::update(&s.doc, &options);
        s.commit_system("update", changes).unwrap();
    }

    pub(crate) fn top_line_middle(s: &Session, page: ObjectId) -> Point {
        let (a, b) = connection::page_lines(&s.doc, page)
            .into_iter()
            .max_by(|x, y| x.0.y.max(x.1.y).total_cmp(&y.0.y.max(y.1.y)))
            .unwrap();
        Point::new(a.x, (a.y + b.y) / 2.0)
    }

    fn end(f: ObjectId, point: usize) -> End {
        End { function: f, point }
    }

    fn points_of(s: &Session, seed: End) -> Vec<End> {
        ProjectNets::of(&s.doc).points(&s.doc, seed, &s.connections)
    }

    /// A coil above, below and right of a T-node at (40, 130), joined by the node: with
    /// `targets` as it specifies them, else drawn as a point. [`Star::ids`] are the net IDs
    /// of the coils' points there.
    struct Star {
        s: Session,
        page: ObjectId,
        coils: [ObjectId; 3],
        node: ObjectId,
    }

    fn star(targets: bool) -> Star {
        use crate::connection_symbol as cs;
        let (mut s, page) = setup();
        let above = coil(&mut s, page, 150.0);
        let below = coil(&mut s, page, 110.0);
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let (right, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::B,
            pt(70.0, 130.0),
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        let p = cs::Placement {
            number: cs::T_NODE,
            variant: VariantName::A,
            target_variant: 1,
            specify_targets: targets,
            draw_as_point: false,
        };
        let (node, c) = cs::place(&s.doc, page, &p, pt(40.0, 130.0)).unwrap();
        s.commit("node", c).unwrap();
        Star {
            s,
            page,
            coils: [above, below, right],
            node,
        }
    }

    impl Star {
        /// Places a net definition point on the line to the upper coil and updates.
        fn point(&mut self, end_targets: bool) -> ObjectId {
            let options = self.s.connections.clone();
            let (id, c) = insert(
                &self.s.doc,
                self.page,
                pt(40.0, 140.0),
                1.0,
                None,
                end_targets,
                &options,
            )
            .unwrap()
            .unwrap();
            self.s.commit("ndp", c).unwrap();
            run(&mut self.s);
            id
        }

        fn ids(&self, ndp: ObjectId) -> [u32; 3] {
            let ids = members(&self.s.doc, ndp);
            self.coils.map(|c| {
                *ids.iter()
                    .find(|(_, e)| e.function == c)
                    .expect("in the net")
                    .0
            })
        }

        fn set(&mut self, c: Change) {
            self.s.commit("edit", vec![c]).unwrap();
            run(&mut self.s);
        }

        /// The connections by their coils (0 above, 1 below, 2 right), and which are the
        /// net definition point's.
        fn wired(&self) -> Vec<(usize, usize, bool)> {
            let k = |e: Option<End>| {
                let f = e.unwrap().function;
                self.coils.iter().position(|c| *c == f).unwrap()
            };
            let mut v: Vec<(usize, usize, bool)> = connection::connections(&self.s.doc)
                .map(|c| {
                    let (a, b) = (k(c.source()), k(c.target()));
                    (a.min(b), a.max(b), manager(&self.s.doc, c.0).is_some())
                })
                .collect();
            v.sort_unstable();
            v
        }

        fn between(&self, a: usize, b: usize) -> &Object {
            connection::between(&self.s.doc, self.coils[a], self.coils[b])[0].0
        }
    }

    #[test]
    fn a_net_drawn_with_points_is_left_to_its_definition_point() {
        // CON-045: "specify targets" off, connections come from the definition point alone.
        let mut n = star(false);
        let before = n.wired();
        assert_eq!(before.len(), 2, "a chain of three");
        let ndp = n.point(false);
        let kept: Vec<_> = before.iter().map(|(a, b, _)| (*a, *b, true)).collect();
        assert_eq!(n.wired(), kept, "placing the point changes no wiring");
        let [above, below, right] = n.ids(ndp);
        n.set(set_chains(ndp, &[vec![above, right, below]]));
        assert_eq!(n.wired(), [(0, 2, true), (1, 2, true)]);
        // The connections run along the lines and are found on the page.
        assert_eq!(connection::page_courses(&n.s.doc, n.page).len(), 2);
        // One chain less: nothing takes its place.
        n.set(set_chains(ndp, &[vec![above, right]]));
        assert_eq!(n.wired(), [(0, 2, true)]);
        // Without any chain the net has no connections; without the point the lines wire it.
        n.set(set_chains(ndp, &[]));
        assert!(n.wired().is_empty());
        n.set(set_chains(ndp, &[vec![above, right]]));
        n.set(Change::Remove(ndp));
        assert_eq!(n.wired(), before);
    }

    #[test]
    fn placing_a_point_can_end_the_junctions_targets() {
        // CON-009: the setting; without it the junctions keep wiring the net.
        let mut n = star(true);
        let before = n.wired();
        let ndp = n.point(false);
        assert_eq!(n.wired(), before);
        assert!(chains(n.s.doc.get(ndp).unwrap()).is_empty());
        n.set(Change::Remove(ndp));
        let ndp = n.point(true);
        assert_eq!(
            n.wired(),
            before
                .iter()
                .map(|(a, b, _)| (*a, *b, true))
                .collect::<Vec<_>>()
        );
        assert!(!chains(n.s.doc.get(ndp).unwrap()).is_empty());
        let node = crate::connection_symbol::ConnectionSymbol(n.s.doc.get(n.node).unwrap());
        assert!(!node.specifies_targets());
    }

    #[test]
    fn a_junction_with_targets_keeps_its_connections_beside_the_chains() {
        // CON-045: both methods may coexist inside one net.
        let mut n = star(true);
        let before = n.wired();
        assert_eq!(before.len(), 2);
        let missing = [(0, 1), (0, 2), (1, 2)]
            .into_iter()
            .find(|p| !before.iter().any(|(a, b, _)| (*a, *b) == *p))
            .unwrap();
        let ndp = n.point(false);
        let ids = n.ids(ndp);
        n.set(set_chains(ndp, &[vec![ids[missing.0], ids[missing.1]]]));
        let mut all = before;
        all.push((missing.0, missing.1, true));
        all.sort_unstable();
        assert_eq!(n.wired(), all);
    }

    #[test]
    fn straight_lines_are_managed_with_the_project_option_only() {
        // CON-043: "Manage all net connections in the net definition point".
        let (mut s, page) = setup();
        let [k1, k2, k3] = column(&mut s, page, true);
        let at = top_line_middle(&s, page);
        let options = s.connections.clone();
        let (ndp, c) = insert(&s.doc, page, at, 1.0, None, false, &options)
            .unwrap()
            .unwrap();
        s.commit("ndp", c).unwrap();
        run(&mut s);
        assert!(chains(s.doc.get(ndp).unwrap()).is_empty());
        let id = |s: &Session, e: End| {
            *members(&s.doc, ndp)
                .iter()
                .find(|(_, x)| **x == e)
                .unwrap()
                .0
        };
        let chain = vec![id(&s, end(k1, 2)), id(&s, end(k3, 1))];
        s.commit("chain", vec![set_chains(ndp, &[chain])]).unwrap();
        run(&mut s);
        let count = |s: &Session, net: bool| {
            connection::connections(&s.doc)
                .filter(|c| manager(&s.doc, c.0).is_some() == net)
                .count()
        };
        assert_eq!((count(&s, false), count(&s, true)), (2, 1));
        s.connections.net_manage_all = true;
        let options = s.connections.clone();
        let c = connection::regenerate(&s.doc, &options);
        s.commit_system("all", c).unwrap();
        run(&mut s);
        assert_eq!((count(&s, false), count(&s, true)), (0, 1));
        // Through the net-connecting function: no line, but the page of its ends.
        let c = connection::connections(&s.doc).next().unwrap();
        assert_eq!(c.pages(), [page]);
        assert!(points_of(&s, end(k1, 2)).iter().any(|e| e.function == k2));
    }

    #[test]
    fn a_net_based_connection_keeps_its_own_data() {
        // CON-045, CON-047: properties set on a connection outrank the net's, survive the
        // update and a change of the chains, and source and target can be exchanged.
        let mut n = star(false);
        let ndp = n.point(false);
        let ids = n.ids(ndp);
        n.set(set_chains(ndp, &[ids.to_vec()]));
        n.set(Change::set(ndp, cd::COLOR_KEY, Value::Text("BU".into())));
        assert_eq!(n.between(0, 1).text(cd::COLOR_KEY), "BU");
        let c = n.between(0, 1).id;
        let options = n.s.connections.clone();
        let red = [(cd::COLOR_KEY, Some(Value::Text("RD".into())))];
        let ch = crate::unplaced::set_data(&n.s.doc, c, &red, &options).unwrap();
        n.s.commit("color", ch).unwrap();
        run(&mut n.s);
        assert_eq!(n.between(0, 1).text(cd::COLOR_KEY), "RD");
        assert_eq!(n.between(1, 2).text(cd::COLOR_KEY), "BU");
        n.set(set_chains(ndp, &[vec![ids[1], ids[2]]]));
        n.set(set_chains(ndp, &[vec![ids[2], ids[1], ids[0]]]));
        assert_eq!(n.between(0, 1).text(cd::COLOR_KEY), "RD", "it comes back");
        let c = n.between(0, 1).id;
        let source = ConnectionRef(n.between(0, 1)).source();
        let ch = crate::unplaced::exchange(&n.s.doc, &[c], &options).unwrap();
        n.s.commit_system("exchange", ch).unwrap();
        run(&mut n.s);
        let k = ConnectionRef(n.between(0, 1));
        assert!(k.exchanged() && k.target() == source);
        assert_eq!(k.0.text(cd::COLOR_KEY), "RD");
    }

    #[test]
    fn target_orders_and_indexes_number_the_connections() {
        // CON-047: "Change target order"; CON-045: reported by net and daisy chain index.
        let mut n = star(false);
        let ndp = n.point(false);
        let [a, b, c] = n.ids(ndp);
        n.set(set_chains(ndp, &[vec![b, a, c]]));
        let number = |n: &Star, other: usize| {
            let o = n.between(0, other);
            let at = ConnectionRef(o).source().unwrap().function == n.coils[0];
            let key = if at {
                SOURCE_NUMBER_KEY
            } else {
                TARGET_NUMBER_KEY
            };
            o.get(key).and_then(Value::as_int)
        };
        assert_eq!((number(&n, 1), number(&n, 2)), (Some(1), Some(2)));
        assert_eq!(n.between(0, 1).text(INDEX_KEY), "1");
        assert_eq!(n.between(0, 2).text(INDEX_KEY), "2");
        assert_eq!(n.between(0, 2).text(CHAIN_INDEX_KEY), "2");
        n.set(set_target_order(ndp, &BTreeMap::from([(a, vec![c, b])])));
        assert_eq!((number(&n, 1), number(&n, 2)), (Some(2), Some(1)));
        assert_eq!(targets(&[vec![b, a, c]], &BTreeMap::new(), a), [b, c]);
    }

    #[test]
    fn a_deleted_point_leaves_invalid_ids_until_compression_or_its_replacement() {
        // CON-046: a replacement with the same ID restores the connections.
        let mut n = star(false);
        let ndp = n.point(false);
        let [a, b, c] = n.ids(ndp);
        n.set(set_chains(ndp, &[vec![a, b, c]]));
        let old = n.s.doc.get(n.coils[1]).unwrap().clone();
        n.set(Change::Remove(old.id));
        assert_eq!(connection::connections(&n.s.doc).count(), 0);
        assert_eq!(invalid(&n.s.doc, n.s.doc.get(ndp).unwrap()), [b]);
        let mut new = old.clone();
        new.id = ObjectId::new();
        n.coils[1] = new.id;
        n.set(Change::Insert(new));
        assert_eq!(n.wired(), [(0, 1, true), (1, 2, true)]);
        n.set(Change::Remove(n.coils[1]));
        let (changes, gone) = remove_invalid(&n.s.doc, |_| true);
        assert_eq!(gone, 1);
        n.s.commit("compress", changes).unwrap();
        assert!(chains(n.s.doc.get(ndp).unwrap()).is_empty());
    }

    #[test]
    fn a_point_moved_to_another_net_keeps_the_ids_that_net_has() {
        // CON-046 acceptance: only IDs 2 and 3 in common keeps those two, the rest flagged.
        let (mut s, page) = setup();
        let ids: Vec<ObjectId> = [190.0, 170.0, 130.0, 110.0]
            .into_iter()
            .map(|y| coil(&mut s, page, y))
            .collect();
        // Two nets of two points each in one column: K1-K2 and K3-K4, K2-K3 between.
        s.commit(
            "ids",
            vec![
                set_ids(ids[0], &BTreeMap::from([(2, 1)])),
                set_ids(ids[1], &BTreeMap::from([(1, 2), (2, 7)])),
                set_ids(ids[2], &BTreeMap::from([(1, 8), (2, 2)])),
                set_ids(ids[3], &BTreeMap::from([(1, 3)])),
            ],
        )
        .unwrap();
        let at = top_line_middle(&s, page);
        let (ndp, c) = place_on_line(&s.doc, page, at, 1.0, None, &[])
            .unwrap()
            .unwrap();
        s.commit("ndp", c).unwrap();
        s.commit("chain", vec![set_chains(ndp, &[vec![1, 2, 3]])])
            .unwrap();
        run(&mut s);
        assert_eq!(managed(&s.doc, ndp).count(), 1);
        assert_eq!(invalid(&s.doc, s.doc.get(ndp).unwrap()), [3]);
        let lowest = connection::page_lines(&s.doc, page)
            .into_iter()
            .map(|(a, b)| pt(a.x, (a.y + b.y) / 2.0))
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        let to = |at| {
            Change::set(
                ndp,
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Point { at }),
            )
        };
        s.commit("move", vec![to(lowest)]).unwrap();
        run(&mut s);
        let made: Vec<_> = managed(&s.doc, ndp).map(|c| c.key().unwrap()).collect();
        assert_eq!(made, [(end(ids[2], 2), end(ids[3], 1))]);
        assert_eq!(invalid(&s.doc, s.doc.get(ndp).unwrap()), [1]);
        s.commit("back", vec![to(at)]).unwrap();
        run(&mut s);
        let made: Vec<_> = managed(&s.doc, ndp).map(|c| c.key().unwrap()).collect();
        assert_eq!(made, [(end(ids[0], 2), end(ids[1], 1))], "restored");
    }

    #[test]
    fn ids_stay_unique_when_nets_meet_and_the_chains_follow() {
        // CON-045: unique IDs inside the net. Two nets, each with chain 1-2, become one.
        let (mut s, page) = setup();
        let [k1, k2, k3] = column(&mut s, page, false);
        let options = s.connections.clone();
        let mut lines: Vec<Point> = connection::page_lines(&s.doc, page)
            .into_iter()
            .map(|(a, b)| pt(a.x, (a.y + b.y) / 2.0))
            .collect();
        lines.sort_by(|a, b| b.y.total_cmp(&a.y));
        let mut points = Vec::new();
        for at in lines {
            let (id, c) = insert(&s.doc, page, at, 1.0, None, false, &options)
                .unwrap()
                .unwrap();
            s.commit("ndp", c).unwrap();
            s.commit("chain", vec![set_chains(id, &[vec![1, 2]])])
                .unwrap();
            points.push(id);
        }
        run(&mut s);
        let pairs = |s: &Session| -> Vec<(End, End)> {
            let mut v: Vec<_> = points
                .iter()
                .flat_map(|p| {
                    managed(&s.doc, *p)
                        .map(|c| c.key().unwrap())
                        .collect::<Vec<_>>()
                })
                .collect();
            v.sort_unstable();
            v
        };
        let before = pairs(&s);
        assert_eq!(before, [(end(k1, 2), end(k2, 1)), (end(k2, 2), end(k3, 1))]);
        s.commit(
            "connect",
            vec![Change::set(
                k2,
                Flag::NetConnecting.key(),
                Value::Bool(true),
            )],
        )
        .unwrap();
        run(&mut s);
        assert_eq!(pairs(&s), before);
        let all = members(&s.doc, points[0]);
        assert_eq!(all.len(), 4, "{all:?}");
    }

    #[test]
    fn chains_run_through_every_pair_once() {
        assert_eq!(chains_through(&[(1, 2), (2, 3)]), [vec![1, 2, 3]]);
        assert_eq!(chains_through(&[(2, 3), (1, 2), (2, 1)]), [vec![3, 2, 1]]);
        // A star of three needs two.
        let star = chains_through(&[(1, 2), (1, 3), (1, 4)]);
        assert_eq!(pairs(&star).len(), 3);
        assert_eq!(star.len(), 2);
    }

    #[test]
    fn a_net_connecting_function_joins_both_sides_into_one_net() {
        // CON-045 acceptance: lamps on opposite sides of a net-connecting terminal are in
        // one net; without the flag they are not.
        let (mut s, page) = setup();
        let [k1, _, k3] = column(&mut s, page, true);
        let points = points_of(&s, end(k1, 2));
        assert!(points.iter().any(|e| e.function == k3), "{points:?}");
        let (mut s, page) = setup();
        let [k1, _, k3] = column(&mut s, page, false);
        let points = points_of(&s, end(k1, 2));
        assert!(!points.iter().any(|e| e.function == k3));
    }

    #[test]
    fn net_data_reach_every_member_connection_and_the_tab_lists_them() {
        // T7.23 acceptance: a net property set at the definition point reaches every
        // member connection; the point's net connections are listed.
        let (mut s, page) = setup();
        let [k1, _, k3] = column(&mut s, page, true);
        let at = top_line_middle(&s, page);
        let (ndp, ch) = place_on_line(
            &s.doc,
            page,
            at,
            1.0,
            None,
            &[
                (NAME_KEY, Value::Text("N1".into())),
                (cd::CROSS_SECTION_KEY, Value::Text("2.5".into())),
            ],
        )
        .unwrap()
        .unwrap();
        s.commit("ndp", ch).unwrap();
        run(&mut s);
        let all: Vec<&Object> = connection::connections(&s.doc).map(|k| k.0).collect();
        assert_eq!(all.len(), 2);
        for k in &all {
            assert_eq!(k.text(cd::CROSS_SECTION_KEY), "2.5", "every member");
            assert_eq!(k.text(NAME_KEY), "N1");
            assert_eq!(k.text(NDP_KEY), ndp.to_string());
        }
        let seed = ProjectNets::of(&s.doc).seeds[0];
        assert_eq!(seed.0, ndp);
        let points = points_of(&s, seed.1);
        assert_eq!(connections_in(&s.doc, &points).len(), 2);
        // Every point of the net has a net ID now.
        let ids = ids_in(&s.doc, &points);
        assert_eq!(ids.len(), points.len());
        assert!(ids.values().any(|e| e.function == k1) && ids.values().any(|e| e.function == k3));
    }

    #[test]
    fn a_chain_makes_net_based_connections_and_unknown_ids_are_invalid() {
        // CON-047 acceptance: a chain A-B-C creates A-B and B-C; CON-046: IDs the net lacks
        // are flagged, the others kept.
        let (mut s, page) = setup();
        column(&mut s, page, true);
        let at = top_line_middle(&s, page);
        let (ndp, ch) = place_on_line(&s.doc, page, at, 1.0, None, &[])
            .unwrap()
            .unwrap();
        s.commit("ndp", ch).unwrap();
        run(&mut s);
        let ids: Vec<u32> = members(&s.doc, ndp).keys().copied().collect();
        assert!(ids.len() >= 3);
        let chain = vec![ids[0], ids[1], ids[2]];
        s.commit(
            "chain",
            vec![set_chains(ndp, &[chain.clone(), vec![98, 99]])],
        )
        .unwrap();
        run(&mut s);
        let made: Vec<ConnectionRef<'_>> = managed(&s.doc, ndp).collect();
        assert_eq!(made.len(), 2, "A-B and B-C");
        assert!(
            made.iter()
                .all(|k| k.administration() == connection::Administration::NetBased)
        );
        assert_eq!(invalid(&s.doc, s.doc.get(ndp).unwrap()), [98, 99]);
        // Deleting the point deletes its connections.
        s.commit("delete", vec![Change::Remove(ndp)]).unwrap();
        run(&mut s);
        assert_eq!(managed(&s.doc, ndp).count(), 0);
        assert_eq!(pairs(&[chain]), [(ids[0], ids[1]), (ids[1], ids[2])]);
    }
}
