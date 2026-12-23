//! Nets and net definition points (T7.23, ADR-0112; spec CON-045…047): nets of connection
//! points joined by connections and net-connecting functions, the net IDs of their points,
//! the net definition points that give a net its data and store its net-based connections
//! as daisy chains of IDs.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::{Point, Shape};

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End};
use crate::connection_data as cd;
use crate::format::Choice;
use crate::function::{Flag, Function};
use crate::object::{Document, Object, ObjectId};
use crate::potential::Nets;
use crate::symbol::VariantName;
use crate::value::Value;

/// A net definition point (CON-047).
pub const CLASS: &str = "net_definition_point";
/// Its net name, unique in the project; connections show their net's.
pub const NAME_KEY: &str = "net_name";
/// Its daisy chains: chains of net IDs, `1,2,3;4,5` (CON-047).
pub const CHAINS_KEY: &str = "net_daisy_chains";
/// A function's net IDs, `point:id` pairs separated by semicolons (CON-045).
pub const IDS_KEY: &str = "net_point_ids";
/// A connection's net definition point, whose data it takes (CON-028 layer).
pub const NDP_KEY: &str = "net_definition_point";
/// A net-based connection's net definition point, which made it.
pub const MANAGED_BY_KEY: &str = "net_managed_by";

pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// The net definition points of `page`.
pub fn on_page(doc: &Document, page: ObjectId) -> impl Iterator<Item = &Object> {
    doc.children(page).filter(|o| is(o))
}

/// Place a net definition point on the line of `page` nearest `at` within `capture` mm
/// (CON-047), as potential definition points are placed.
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
    let mut changes = cs::ensure_symbol(doc, cs::NET_DEFINITION_POINT)?;
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    let variant: VariantName = crate::definition_point::variant_for(a, b);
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

/// The nets of the project (CON-045): connections join their ends; a net-connecting
/// function joins all its points. Every other function isolates.
pub(crate) fn nets(doc: &Document) -> Nets {
    let mut nets = Nets::new();
    for k in connection::connections(doc) {
        if let (Some(s), Some(t)) = (k.source(), k.target()) {
            nets.union(s, t);
        }
    }
    for o in doc.of_class(crate::function::CLASS) {
        if Function(o).flag(Flag::NetConnecting) {
            let n = Function(o).point_count();
            for k in 2..=n {
                nets.union(
                    End {
                        function: o.id,
                        point: 1,
                    },
                    End {
                        function: o.id,
                        point: k,
                    },
                );
            }
        }
    }
    nets
}

/// The function points of the net `seed` lies in (CON-045).
pub fn net_points(doc: &Document, seed: End) -> Vec<End> {
    let mut nets = nets(doc);
    let root = nets.find(seed);
    let mut all: BTreeSet<End> = BTreeSet::new();
    for k in connection::connections(doc) {
        for e in [k.source(), k.target()].into_iter().flatten() {
            all.insert(e);
        }
    }
    for o in doc.of_class(crate::function::CLASS) {
        if Function(o).flag(Flag::NetConnecting) {
            for p in 1..=Function(o).point_count() {
                all.insert(End {
                    function: o.id,
                    point: p,
                });
            }
        }
    }
    all.into_iter().filter(|e| nets.find(*e) == root).collect()
}

/// Each net definition point with a point of the net it lies on: the source of a
/// connection whose course carries it (CON-047).
pub fn seeds(doc: &Document, options: &connection::Options) -> Vec<(ObjectId, End)> {
    let pages: BTreeSet<ObjectId> = doc
        .of_class(crate::props::class::PAGE)
        .map(|p| p.id)
        .collect();
    let mut out: Vec<(ObjectId, End)> = Vec::new();
    for w in connection::derive(doc, &pages, options) {
        for p in &w.potential_points {
            if doc.get(*p).is_some_and(is) && !out.iter().any(|(x, _)| x == p) {
                out.push((*p, w.source));
            }
        }
    }
    out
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

/// The changes giving every point of `points` without a net ID the next free one of the
/// net (CON-045: auto-assigned).
pub fn assign_ids(doc: &Document, points: &[End]) -> Vec<Change> {
    let mut next = ids_in(doc, points).keys().max().copied().unwrap_or(0);
    let mut by_function: BTreeMap<ObjectId, BTreeMap<usize, u32>> = BTreeMap::new();
    for e in points {
        let Some(f) = doc.get(e.function) else {
            continue;
        };
        let ids = by_function.entry(e.function).or_insert_with(|| ids_of(f));
        if let std::collections::btree_map::Entry::Vacant(v) = ids.entry(e.point) {
            next += 1;
            v.insert(next);
        }
    }
    by_function
        .into_iter()
        .filter(|(f, ids)| doc.get(*f).is_some_and(|o| ids_of(o) != *ids))
        .map(|(f, ids)| set_ids(f, &ids))
        .collect()
}

/// What a net definition point's chains resolve to in its net (CON-046): the connections
/// whose two IDs are points of the net, and the IDs that are not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub connections: Vec<(End, End)>,
    pub invalid: Vec<u32>,
}

pub fn status(doc: &Document, ndp: &Object, points: &[End]) -> Status {
    let ids = ids_in(doc, points);
    let mut out = Status::default();
    for (a, b) in pairs(&chains(ndp)) {
        match (ids.get(&a), ids.get(&b)) {
            (Some(x), Some(y)) => out.connections.push((*x, *y)),
            _ => {
                for id in [a, b] {
                    if !ids.contains_key(&id) && !out.invalid.contains(&id) {
                        out.invalid.push(id);
                    }
                }
            }
        }
    }
    out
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

/// The net sync (CON-045…047): IDs for every net point of each net definition point, its
/// chains as net-based connections with its data, and the connections of deleted points or
/// pairs removed.
pub fn sync(doc: &Document, options: &connection::Options) -> Vec<Change> {
    let mut out = Vec::new();
    let mut scratch = doc.clone();
    let mut wanted: Vec<(ObjectId, End, End)> = Vec::new();
    for (ndp, seed) in seeds(doc, options) {
        let points = net_points(&scratch, seed);
        let ids = assign_ids(&scratch, &points);
        for c in &ids {
            crate::compress::apply_to(&mut scratch, c);
        }
        out.extend(ids);
        let Some(o) = scratch.get(ndp) else { continue };
        for (a, b) in status(&scratch, o, &points).connections {
            wanted.push((ndp, a, b));
        }
    }
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id);
    // Existing net-based connections by their point and pair.
    let mut existing: BTreeMap<(ObjectId, End, End), &Object> = BTreeMap::new();
    for k in connection::connections(doc) {
        let Some(ndp) = k.0.text(MANAGED_BY_KEY).parse().ok().map(ObjectId) else {
            continue;
        };
        match (k.source(), k.target()) {
            (Some(s), Some(t)) if doc.get(ndp).is_some_and(is) => {
                let key = if s <= t { (ndp, s, t) } else { (ndp, t, s) };
                existing.insert(key, k.0);
            }
            _ => out.push(Change::Remove(k.0.id)),
        }
    }
    let mut kept: BTreeSet<ObjectId> = BTreeSet::new();
    for (ndp, a, b) in wanted {
        let key = if a <= b { (ndp, a, b) } else { (ndp, b, a) };
        let Some(point) = doc.get(ndp) else { continue };
        let data: Vec<(&str, Value)> = {
            let resolved = cd::resolve_layers(&options.defaults, &[point], &[], false);
            let mut v: Vec<(&str, Value)> = resolved.into_iter().collect();
            v.extend(cd::derived(
                &cd::resolve_layers(&options.defaults, &[point], &[], false),
                &options.colors,
                &options.source,
                options.length_unit,
            ));
            v
        };
        match existing.get(&key) {
            Some(o) => {
                kept.insert(o.id);
                for (k, v) in &data {
                    if o.get(k) != Some(v) {
                        out.push(Change::set(o.id, k, v.clone()));
                    }
                }
            }
            None => {
                let mut o = Object::new(connection::CLASS);
                o.parent = root;
                let kind = doc
                    .get(a.function)
                    .and_then(|f| Function(f).logic().get(a.point - 1).map(|l| l.kind))
                    .unwrap_or_default();
                for (k, v) in [
                    (
                        connection::SOURCE_FUNCTION_KEY,
                        Value::Text(a.function.to_string()),
                    ),
                    (connection::SOURCE_POINT_KEY, Value::Int(a.point as i64)),
                    (
                        connection::TARGET_FUNCTION_KEY,
                        Value::Text(b.function.to_string()),
                    ),
                    (connection::TARGET_POINT_KEY, Value::Int(b.point as i64)),
                    (connection::KIND_KEY, Value::Int(kind.code())),
                    (
                        connection::DEFINITION_KEY,
                        Value::Text(connection::definition_for(kind)),
                    ),
                    (
                        connection::ADMINISTRATION_KEY,
                        Value::Int(connection::Administration::NetBased.code()),
                    ),
                    (MANAGED_BY_KEY, Value::Text(ndp.to_string())),
                ] {
                    o.props.insert_raw(k, 0, v);
                }
                for (k, v) in data {
                    o.props.insert_raw(k, 0, v);
                }
                out.push(Change::Insert(o));
            }
        }
    }
    for o in existing.values() {
        if !kept.contains(&o.id) {
            out.push(Change::Remove(o.id));
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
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

    #[test]
    fn a_net_connecting_function_joins_both_sides_into_one_net() {
        // CON-045 acceptance: lamps on opposite sides of a net-connecting terminal are in
        // one net; without the flag they are not.
        let (mut s, page) = setup();
        let [k1, _, k3] = column(&mut s, page, true);
        let points = net_points(&s.doc, end(k1, 2));
        assert!(points.iter().any(|e| e.function == k3), "{points:?}");
        let (mut s, page) = setup();
        let [k1, _, k3] = column(&mut s, page, false);
        let points = net_points(&s.doc, end(k1, 2));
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
        let seed = seeds(&s.doc, &s.connections)[0];
        assert_eq!(seed.0, ndp);
        let points = net_points(&s.doc, seed.1);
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
        let (ndp, ch) = place_on_line(&s.doc, page, at, 1.0, &[]).unwrap().unwrap();
        s.commit("ndp", ch).unwrap();
        run(&mut s);
        let seed = seeds(&s.doc, &s.connections)[0].1;
        let points = net_points(&s.doc, seed);
        let ids: Vec<u32> = ids_in(&s.doc, &points).keys().copied().collect();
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
        let st = status(&s.doc, s.doc.get(ndp).unwrap(), &points);
        assert_eq!(st.connections.len(), 2);
        assert_eq!(st.invalid, [98, 99]);
        // Deleting the point deletes its connections.
        s.commit("delete", vec![Change::Remove(ndp)]).unwrap();
        run(&mut s);
        assert_eq!(managed(&s.doc, ndp).count(), 0);
        assert_eq!(pairs(&[chain]), [(ids[0], ids[1]), (ids[1], ids[2])]);
    }
}
