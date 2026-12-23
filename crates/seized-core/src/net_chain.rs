//! Net optimisation (T8.19, ADR-0135; spec RTE-029, RTE-030): the nets of the 3D wiring
//! rebuilt as shortest daisy chains, automatically or in clicked order. The schematic stays
//! as drawn: the chain is unplaced connections flagged as a net chain, and the connections
//! it replaces are flagged superseded, which takes them out of routing.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End};
use crate::device_tag::Completion;
use crate::object::{Document, Object, ObjectId};
use crate::potential::Nets;
use crate::value::Value;
use seized_geom::view3d::Vec3;

/// On a connection a daisy chain replaced: left out of routing (ADR-0135).
pub const SUPERSEDED_KEY: &str = "routing3d_net_superseded";
/// On an unplaced connection: part of a daisy chain net optimisation made.
pub const CHAIN_KEY: &str = "routing3d_net_chain";

/// The largest net solved exactly; larger ones are solved heuristically.
const EXACT_LIMIT: usize = 10;

fn flag(o: &Object, key: &str) -> bool {
    matches!(o.get(key), Some(Value::Bool(true)))
}

/// Whether connection `o` was replaced by a daisy chain.
pub fn superseded(o: &Object) -> bool {
    flag(o, SUPERSEDED_KEY)
}

/// Whether connection `o` belongs to a daisy chain net optimisation made.
pub fn is_chain(o: &Object) -> bool {
    flag(o, CHAIN_KEY)
}

/// The options dialog (RTE-029).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Apply to nets from this number of connections (at least 2).
    pub min: usize,
    /// … up to this number (at most 2000); larger nets are skipped and counted.
    pub max: usize,
    /// Also optimise nets only some of whose connections are selected.
    pub partial: bool,
    /// Close daisy chains into a ring.
    pub ring: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            min: 2,
            max: 2000,
            partial: false,
            ring: false,
        }
    }
}

/// A net of the 3D wiring (ADR-0135).
#[derive(Debug, Clone, PartialEq)]
pub struct Net {
    /// Its connection points, ordered.
    pub points: Vec<End>,
    /// Its connections now, in document order.
    pub connections: Vec<ObjectId>,
    /// The points' 3D positions; none when a point is not placed in the net's layout space.
    pub positions: Option<Vec<Vec3>>,
}

/// The preview status (RTE-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The net gets a new track.
    New,
    /// Incomplete or already optimal.
    CannotBeOptimized,
}

/// The result for one net.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub net: Net,
    pub status: Status,
    /// The new connections' ends, in chain order.
    pub pairs: Vec<(End, End)>,
    /// The straight-line length of the net now and with the chain, mm.
    pub before: f64,
    pub after: f64,
}

/// What a run proposes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preview {
    pub plans: Vec<Plan>,
    /// Nets above the maximum, skipped (RTE-029: logged in the system messages).
    pub skipped: usize,
}

/// Whether `k` is a connection of the 3D wiring: routed, not single-line, not superseded.
fn wired(k: &ConnectionRef<'_>) -> bool {
    crate::route3d::routable(k)
}

/// The nets of the 3D wiring: its connections joined at their end points.
pub fn nets(doc: &Document, c: &Completion) -> Vec<Net> {
    let mut joined = Nets::new();
    let mut members: Vec<(ObjectId, End, End)> = Vec::new();
    for k in connection::connections(doc).filter(wired) {
        if let (Some(s), Some(t)) = (k.source(), k.target()) {
            joined.union(s, t);
            members.push((k.0.id, s, t));
        }
    }
    let mut by_root: BTreeMap<End, (BTreeSet<End>, Vec<ObjectId>)> = BTreeMap::new();
    for (id, s, t) in members {
        let root = joined.find(s);
        let e = by_root.entry(root).or_default();
        e.0.insert(s);
        e.0.insert(t);
        e.1.push(id);
    }
    by_root
        .into_values()
        .map(|(points, connections)| {
            let points: Vec<End> = points.into_iter().collect();
            let positions = positions(doc, &points, c);
            Net {
                points,
                connections,
                positions,
            }
        })
        .collect()
}

/// The 3D positions of `points`, when all are placed in one layout space.
fn positions(doc: &Document, points: &[End], c: &Completion) -> Option<Vec<Vec3>> {
    let mut space = None;
    let mut out = Vec::new();
    for e in points {
        let f = doc.get(e.function)?;
        let (item, s) = crate::route3d::placement_of(doc, e.function, c)?;
        if space.is_some_and(|x| x != s) {
            return None;
        }
        space = Some(s);
        let designation = crate::routing::designation(f, e.point);
        out.push(crate::route3d::end_point(doc, item, &designation, c).position);
    }
    Some(out)
}

fn length(net: &Net, pairs: &[(End, End)]) -> f64 {
    let Some(pos) = &net.positions else {
        return 0.0;
    };
    let at = |e: &End| net.points.iter().position(|p| p == e).map(|i| pos[i]);
    pairs
        .iter()
        .filter_map(|(a, b)| Some((at(a)? - at(b)?).length()))
        .sum()
}

/// Whether `pairs` over `n` points form one daisy chain (or ring, when `ring`): every point
/// in at most two pairs, all joined, no cycle unless a ring.
fn is_chain_of(points: &[End], pairs: &[(End, End)], ring: bool) -> bool {
    let n = points.len();
    let expected = if ring && n > 2 { n } else { n - 1 };
    if pairs.len() != expected {
        return false;
    }
    let mut degree: BTreeMap<End, usize> = BTreeMap::new();
    let mut joined = Nets::new();
    for (a, b) in pairs {
        *degree.entry(*a).or_default() += 1;
        *degree.entry(*b).or_default() += 1;
        joined.union(*a, *b);
    }
    let root = joined.find(points[0]);
    degree.values().all(|d| *d <= 2) && points.iter().all(|p| joined.find(*p) == root)
}

/// The order of the shortest path (or ring) through the points of `dist`.
fn shortest_order(dist: &[Vec<f64>], ring: bool) -> Vec<usize> {
    let n = dist.len();
    if n <= 2 {
        return (0..n).collect();
    }
    if n <= EXACT_LIMIT {
        return held_karp(dist, ring);
    }
    let cost = |order: &[usize]| -> f64 {
        let mut c: f64 = order.windows(2).map(|w| dist[w[0]][w[1]]).sum();
        if ring {
            c += dist[order[n - 1]][order[0]];
        }
        c
    };
    let mut best: Option<(f64, Vec<usize>)> = None;
    for start in 0..n {
        let mut order = vec![start];
        let mut left: BTreeSet<usize> = (0..n).filter(|i| *i != start).collect();
        while let Some(&next) = left.iter().min_by(|a, b| {
            let last = order[order.len() - 1];
            dist[last][**a].total_cmp(&dist[last][**b])
        }) {
            left.remove(&next);
            order.push(next);
        }
        two_opt(&mut order, &cost);
        let c = cost(&order);
        if best.as_ref().is_none_or(|(b, _)| c < *b - 1e-9) {
            best = Some((c, order));
        }
    }
    best.map(|(_, o)| o).unwrap_or_default()
}

/// 2-opt: reverse segments while that shortens the order.
fn two_opt(order: &mut [usize], cost: &dyn Fn(&[usize]) -> f64) {
    let n = order.len();
    let mut improved = true;
    while improved {
        improved = false;
        for i in 0..n - 1 {
            for j in i + 1..n {
                let before = cost(order);
                order[i..=j].reverse();
                if cost(order) < before - 1e-9 {
                    improved = true;
                } else {
                    order[i..=j].reverse();
                }
            }
        }
    }
}

/// The exact shortest Hamiltonian path (or cycle) by dynamic programming over subsets.
fn held_karp(dist: &[Vec<f64>], ring: bool) -> Vec<usize> {
    let n = dist.len();
    let full = (1usize << n) - 1;
    let mut best = vec![vec![f64::INFINITY; n]; 1 << n];
    let mut from = vec![vec![usize::MAX; n]; 1 << n];
    // A ring may start anywhere: fix point 0. A path starts at every point.
    for j in 0..n {
        if !ring || j == 0 {
            best[1 << j][j] = 0.0;
        }
    }
    for mask in 1..=full {
        for j in 0..n {
            let here = best[mask][j];
            if mask & (1 << j) == 0 || here.is_infinite() {
                continue;
            }
            for k in 0..n {
                if mask & (1 << k) != 0 {
                    continue;
                }
                let next = mask | (1 << k);
                let c = here + dist[j][k];
                if c < best[next][k] {
                    best[next][k] = c;
                    from[next][k] = j;
                }
            }
        }
    }
    let close = |j: usize| if ring { dist[j][0] } else { 0.0 };
    let mut j = (0..n)
        .min_by(|a, b| (best[full][*a] + close(*a)).total_cmp(&(best[full][*b] + close(*b))))
        .unwrap_or(0);
    let mut mask = full;
    let mut order = Vec::with_capacity(n);
    while j != usize::MAX {
        order.push(j);
        let prev = from[mask][j];
        mask &= !(1 << j);
        j = prev;
    }
    order.reverse();
    order
}

fn pairs_of(chain: &[End], ring: bool) -> Vec<(End, End)> {
    let mut out: Vec<(End, End)> = chain.windows(2).map(|w| (w[0], w[1])).collect();
    if ring && chain.len() > 2 {
        out.push((chain[chain.len() - 1], chain[0]));
    }
    out
}

fn pairs_now(doc: &Document, net: &Net) -> Vec<(End, End)> {
    net.connections
        .iter()
        .filter_map(|id| {
            let k = ConnectionRef(doc.get(*id)?);
            Some((k.source()?, k.target()?))
        })
        .collect()
}

/// Automatic net optimisation (RTE-029): the nets with a connection among `only` (all when
/// none; with `partial` off, only nets all of whose connections are among them), sized
/// within the options, with their shortest daisy chains.
pub fn optimise(
    doc: &Document,
    only: Option<&[ObjectId]>,
    options: &Options,
    c: &Completion,
) -> Preview {
    let mut out = Preview::default();
    for net in nets(doc, c) {
        if let Some(ids) = only {
            let selected = net.connections.iter().filter(|k| ids.contains(k)).count();
            if selected == 0 || (!options.partial && selected < net.connections.len()) {
                continue;
            }
        }
        let count = net.connections.len();
        if count < options.min.max(2) {
            continue;
        }
        if count > options.max.min(2000) {
            out.skipped += 1;
            continue;
        }
        let now = pairs_now(doc, &net);
        let before = length(&net, &now);
        let Some(pos) = net.positions.clone() else {
            out.plans.push(Plan {
                net,
                status: Status::CannotBeOptimized,
                pairs: Vec::new(),
                before,
                after: before,
            });
            continue;
        };
        let dist: Vec<Vec<f64>> = pos
            .iter()
            .map(|a| pos.iter().map(|b| (*a - *b).length()).collect())
            .collect();
        let chain: Vec<End> = shortest_order(&dist, options.ring)
            .into_iter()
            .map(|i| net.points[i])
            .collect();
        let pairs = pairs_of(&chain, options.ring);
        let after = length(&net, &pairs);
        let optimal = is_chain_of(&net.points, &now, options.ring) && before <= after + 1e-6;
        out.plans.push(Plan {
            net,
            status: if optimal {
                Status::CannotBeOptimized
            } else {
                Status::New
            },
            pairs,
            before,
            after,
        });
    }
    out
}

/// Manual net optimisation (RTE-030): the net of connection `seed` rewired as `chains`, the
/// points in click order (each further chain begun with N), closed into rings when `ring`.
/// Refused unless every point of the net is clicked and the chains join them into one
/// block.
pub fn manual(
    doc: &Document,
    seed: ObjectId,
    chains: &[Vec<End>],
    ring: bool,
    c: &Completion,
) -> Result<Plan, String> {
    let net = nets(doc, c)
        .into_iter()
        .find(|n| n.connections.contains(&seed))
        .ok_or("Select a connection of a complete net")?;
    let clicked: BTreeSet<End> = chains.iter().flatten().copied().collect();
    if let Some(e) = clicked.iter().find(|e| !net.points.contains(e)) {
        return Err(format!(
            "Point {} of {} is not in the net",
            e.point, e.function
        ));
    }
    if clicked.len() < net.points.len() {
        return Err("Click every point of the net".into());
    }
    let mut pairs: Vec<(End, End)> = Vec::new();
    for chain in chains {
        for p in pairs_of(chain, ring) {
            if p.0 == p.1 || pairs.iter().any(|q| *q == p || (q.1, q.0) == p) {
                return Err("A point is joined to itself or a pair twice".into());
            }
            pairs.push(p);
        }
    }
    let mut joined = Nets::new();
    for (a, b) in &pairs {
        joined.union(*a, *b);
    }
    let root = joined.find(net.points[0]);
    if !net.points.iter().all(|p| joined.find(*p) == root) {
        return Err("The chains do not join the net into one block".into());
    }
    let before = length(&net, &pairs_now(doc, &net));
    let after = length(&net, &pairs);
    Ok(Plan {
        net,
        status: Status::New,
        pairs,
        before,
        after,
    })
}

/// The changes applying the plans marked New (RTE-029 OK): earlier chain connections of
/// each net removed, the others flagged superseded, and the chain inserted as unplaced
/// connections with the data of the net's first connection. Returns the new connections.
pub fn apply(
    doc: &Document,
    plans: &[Plan],
    options: &connection::Options,
) -> Result<(Vec<Change>, Vec<ObjectId>), String> {
    let mut out = Vec::new();
    let mut new = Vec::new();
    for plan in plans.iter().filter(|p| p.status == Status::New) {
        let template = plan
            .net
            .connections
            .first()
            .and_then(|id| doc.get(*id))
            .ok_or("The net has no connections")?;
        let mut data: Vec<(&str, Value)> = crate::connection_data::INHERITED
            .into_iter()
            .chain([connection::DEFINITION_KEY])
            .filter_map(|k| Some((k, template.get(k)?.clone())))
            .collect();
        data.push((CHAIN_KEY, Value::Bool(true)));
        for id in &plan.net.connections {
            let Some(o) = doc.get(*id) else { continue };
            if is_chain(o) {
                out.extend(crate::route3d::delete_routes(doc, &[*id]));
                out.push(Change::Remove(*id));
            } else if !superseded(o) {
                out.push(Change::set(*id, SUPERSEDED_KEY, Value::Bool(true)));
            }
        }
        for (a, b) in &plan.pairs {
            let mut o = crate::unplaced::new_object(doc, Some(*a), Some(*b), None, options)?;
            for (k, v) in &data {
                o.props.insert_raw(k, 0, v.clone());
            }
            new.push(o.id);
            out.push(Change::Insert(o));
        }
    }
    Ok((out, new))
}

/// Undo net optimisation (ADR-0135): every chain connection removed and every superseded
/// connection routed again.
pub fn undo(doc: &Document) -> Vec<Change> {
    let mut out = Vec::new();
    for k in connection::connections(doc) {
        if is_chain(k.0) {
            out.extend(crate::route3d::delete_routes(doc, &[k.0.id]));
            out.push(Change::Remove(k.0.id));
        } else if superseded(k.0) {
            out.push(Change::SetProp {
                id: k.0.id,
                key: SUPERSEDED_KEY.into(),
                slot: 0,
                value: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phase_busbar::tests::{coils_page, unplaced};
    use crate::route3d::tests::P;

    /// The fixture's devices along y = 600 with unplaced conductors from the first to each
    /// other: a star.
    fn star(p: &mut P, xs: &[f64]) -> (Vec<ObjectId>, Vec<ObjectId>) {
        let devices: Vec<ObjectId> = xs
            .iter()
            .enumerate()
            .map(|(n, x)| p.device(&format!("-K{}", n + 1), (*x, 600.0)))
            .collect();
        let wires: Vec<ObjectId> = devices[1..]
            .iter()
            .map(|d| {
                let k = p.wire(devices[0], *d, "BK");
                unplaced(p, k);
                k
            })
            .collect();
        (devices, wires)
    }

    fn end(f: ObjectId) -> End {
        End {
            function: f,
            point: 1,
        }
    }

    fn joined(pairs: &[(End, End)]) -> BTreeSet<End> {
        let mut nets = Nets::new();
        for (a, b) in pairs {
            nets.union(*a, *b);
        }
        let all: BTreeSet<End> = pairs.iter().flat_map(|(a, b)| [*a, *b]).collect();
        let root = nets.find(*all.iter().next().unwrap());
        all.into_iter().filter(|e| nets.find(*e) == root).collect()
    }

    #[test]
    fn a_star_net_becomes_a_shorter_daisy_chain_with_the_same_connectivity() {
        // RTE-029 AC.
        let mut p = P::new();
        p.duct((0.0, 500.0), (900.0, 500.0));
        let (devices, wires) = star(&mut p, &[100.0, 300.0, 500.0, 700.0]);
        let (c, co) = (Completion::default(), connection::Options::default());
        let o3 = crate::route3d::Options::default();
        assert_eq!(p.route(None, &o3).routed, 3);
        let preview = optimise(&p.s.doc, None, &Options::default(), &c);
        assert_eq!(preview.plans.len(), 1);
        let plan = &preview.plans[0];
        assert_eq!(plan.status, Status::New);
        assert!(plan.after < plan.before, "{} < {}", plan.after, plan.before);
        assert_eq!(plan.pairs.len(), 3);
        let points: BTreeSet<End> = devices.iter().map(|d| end(*d)).collect();
        assert_eq!(joined(&plan.pairs), points, "the same connectivity");
        assert!(is_chain_of(&plan.net.points, &plan.pairs, false));
        // The chain runs along the row: K1-K2-K3-K4.
        let mut degree: BTreeMap<End, usize> = BTreeMap::new();
        for (a, b) in &plan.pairs {
            *degree.entry(*a).or_default() += 1;
            *degree.entry(*b).or_default() += 1;
        }
        assert_eq!(degree[&end(devices[0])], 1);
        assert_eq!(degree[&end(devices[3])], 1);
        // Only nets of 4 connections and more: none.
        let few = Options {
            min: 4,
            ..Options::default()
        };
        assert!(optimise(&p.s.doc, None, &few, &c).plans.is_empty());
        let (ch, new) = apply(&p.s.doc, &preview.plans, &co).unwrap();
        p.s.commit_system("optimise", ch).unwrap();
        assert_eq!(new.len(), 3);
        for k in &wires {
            assert!(superseded(p.s.doc.get(*k).unwrap()));
        }
        for k in &new {
            let o = p.s.doc.get(*k).unwrap();
            assert!(is_chain(o));
            assert_eq!(
                o.text(crate::connection_data::COLOR_KEY),
                "BK",
                "first's data"
            );
        }
        // Rerouting drops the superseded wires' routes and routes the chain.
        assert_eq!(p.route(None, &o3).routed, 3);
        for k in &wires {
            assert!(crate::routing::routing_connection_of(&p.s.doc, *k).is_none());
        }
        // Optimal now; as a ring it is not.
        let again = optimise(&p.s.doc, None, &Options::default(), &c);
        assert_eq!(again.plans[0].status, Status::CannotBeOptimized);
        let ring = Options {
            ring: true,
            ..Options::default()
        };
        let as_ring = optimise(&p.s.doc, None, &ring, &c);
        assert_eq!(as_ring.plans[0].status, Status::New);
        assert_eq!(as_ring.plans[0].pairs.len(), 4);
        // Undo: the chain goes, the wires are routed again.
        p.s.commit_system("undo", undo(&p.s.doc)).unwrap();
        assert!(connection::connections(&p.s.doc).all(|k| !is_chain(k.0) && !superseded(k.0)));
        assert_eq!(p.route(None, &o3).routed, 3);
    }

    #[test]
    fn partially_selected_and_incomplete_nets() {
        // RTE-029: a partially selected net only with the option; an end not placed in 3D
        // makes the net incomplete.
        let mut p = P::new();
        let (_, wires) = star(&mut p, &[100.0, 300.0, 500.0]);
        let c = Completion::default();
        let partial = Options {
            partial: true,
            ..Options::default()
        };
        assert!(
            optimise(&p.s.doc, Some(&wires[..1]), &Options::default(), &c)
                .plans
                .is_empty()
        );
        assert_eq!(
            optimise(&p.s.doc, Some(&wires[..1]), &partial, &c)
                .plans
                .len(),
            1
        );
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(p.root);
        f.props.insert_raw(
            crate::identifier::Block::Device.key(),
            0,
            Value::Text("-X9".into()),
        );
        let fid = f.id;
        p.s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        let first = ConnectionRef(p.s.doc.get(wires[0]).unwrap())
            .source()
            .unwrap();
        let k = p.wire(first.function, fid, "BK");
        unplaced(&mut p, k);
        let plans = optimise(&p.s.doc, None, &Options::default(), &c).plans;
        assert_eq!(plans[0].status, Status::CannotBeOptimized);
        assert!(plans[0].net.positions.is_none());
    }

    #[test]
    fn clicking_a_c_b_gives_a_c_and_c_b() {
        // RTE-030 AC.
        let mut p = P::new();
        let (d, wires) = star(&mut p, &[100.0, 300.0, 500.0]);
        let c = Completion::default();
        let (a, b, cc) = (end(d[0]), end(d[1]), end(d[2]));
        let plan = manual(&p.s.doc, wires[0], &[vec![a, cc, b]], false, &c).unwrap();
        assert_eq!(plan.pairs, [(a, cc), (cc, b)]);
        assert!(
            manual(&p.s.doc, wires[0], &[vec![a, cc]], false, &c).is_err(),
            "B missing"
        );
        assert!(
            manual(&p.s.doc, wires[0], &[vec![a, cc], vec![b]], false, &c).is_err(),
            "two blocks"
        );
        // N starts a new chain at a clicked point: one block again.
        let branched = manual(&p.s.doc, wires[0], &[vec![a, cc], vec![a, b]], false, &c).unwrap();
        assert_eq!(branched.pairs, [(a, cc), (a, b)]);
        let (ch, new) = apply(&p.s.doc, &[plan], &connection::Options::default()).unwrap();
        p.s.commit_system("manual", ch).unwrap();
        assert_eq!(new.len(), 2);
    }

    #[test]
    fn large_nets_are_chained_heuristically() {
        // ADR-0135: above the exact limit, nearest neighbour and 2-opt; points on a line
        // chain along it.
        let xs: Vec<f64> = [7, 3, 11, 0, 5, 9, 1, 12, 4, 8, 2, 10, 6]
            .iter()
            .map(|x| f64::from(*x) * 10.0)
            .collect();
        let dist: Vec<Vec<f64>> = xs
            .iter()
            .map(|a| xs.iter().map(|b| (a - b).abs()).collect())
            .collect();
        let order = shortest_order(&dist, false);
        let cost: f64 = order.windows(2).map(|w| dist[w[0]][w[1]]).sum();
        assert_eq!(order.len(), xs.len());
        assert!((cost - 120.0).abs() < 1e-9, "{cost}");
        // Exact on a small set, ring included.
        let small = &dist[..6];
        let small: Vec<Vec<f64>> = small.iter().map(|r| r[..6].to_vec()).collect();
        let ring = shortest_order(&small, true);
        let span = 110.0 - 0.0;
        let cost: f64 =
            ring.windows(2).map(|w| small[w[0]][w[1]]).sum::<f64>() + small[ring[5]][ring[0]];
        assert!((cost - 2.0 * span).abs() < 1e-9, "{cost}");
    }

    #[test]
    fn the_connection_update_keeps_the_superseded_flag() {
        // ADR-0135: the update sets only the keys it derives.
        let (mut s, page) = coils_page();
        let k = connection::connections(&s.doc).next().unwrap().0.id;
        s.commit(
            "supersede",
            vec![Change::set(k, SUPERSEDED_KEY, Value::Bool(true))],
        )
        .unwrap();
        let options = connection::Options::default();
        let pages = BTreeSet::from([page]);
        let ch = connection::update_pages(&s.doc, &pages, &options);
        s.commit_system("update", ch).unwrap();
        assert!(superseded(s.doc.get(k).unwrap()));
    }
}
