//! Net optimisation (T8.19, ADR-0135; spec RTE-029, RTE-030): the nets of the 3D wiring
//! rebuilt as shortest daisy chains, automatically or in clicked order. Points that a
//! net-connecting function, potential transmission or a fixed connection (a jumper, a direct
//! or internal connection, a phase busbar) joins stay joined and are wired once (ADR-0243).
//! The schematic stays
//! as drawn: the chain is unplaced connections flagged as a net chain, and the connections
//! it replaces are flagged superseded, which takes them out of routing.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End};
use crate::device_tag::Completion;
use crate::function::{Flag, Function};
use crate::object::{Document, Object, ObjectId};
use crate::potential::Nets;
use crate::route3d;
use crate::value::Value;
use seized_geom::view3d::Vec3;

/// On a connection a daisy chain replaced: left out of routing (ADR-0135).
pub const SUPERSEDED_KEY: &str = "routing3d_net_superseded";
/// On an unplaced connection: part of a daisy chain net optimisation made.
pub const CHAIN_KEY: &str = "routing3d_net_chain";

/// The largest net whose lengths are those of the routed tracks; between the points of a
/// larger one the straight distances count.
const ROUTED_LIMIT: usize = 40;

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
    /// The block each point is in: those of one block are joined without a wire of the net.
    pub blocks: Vec<usize>,
}

impl Net {
    /// The block point `e` is in; none when it is not in the net.
    pub fn block_of(&self, e: &End) -> Option<usize> {
        let k = self.points.iter().position(|p| p == e)?;
        Some(self.blocks[k])
    }

    /// How many blocks its wires have to join.
    fn block_count(&self) -> usize {
        self.blocks.iter().max().map_or(0, |b| b + 1)
    }
}

/// The wire lengths between the points of a net: the routed ones where a track joins them.
struct Lengths(Vec<Vec<f64>>);

impl Lengths {
    fn of(doc: &Document, net: &Net, o: &route3d::Options, c: &Completion) -> Option<Lengths> {
        let at = net.positions.as_ref()?;
        let like = net.connections.first().and_then(|id| doc.get(*id))?;
        let n = at.len();
        let mut networks = BTreeMap::new();
        let mut out = vec![vec![0.0; n]; n];
        for a in 0..n {
            for b in a + 1..n {
                let ends = [net.points[a], net.points[b]];
                let length = (n <= ROUTED_LIMIT && net.blocks[a] != net.blocks[b])
                    .then(|| route3d::length_between(doc, like, ends, &mut networks, o, c))
                    .flatten()
                    .unwrap_or_else(|| (at[a] - at[b]).length());
                out[a][b] = length;
                out[b][a] = length;
            }
        }
        Some(Lengths(out))
    }

    fn between(&self, net: &Net, a: &End, b: &End) -> f64 {
        let at = |e: &End| net.points.iter().position(|p| p == e);
        at(a).zip(at(b)).map_or(0.0, |(a, b)| self.0[a][b])
    }

    fn total(&self, net: &Net, pairs: &[(End, End)]) -> f64 {
        pairs.iter().map(|(a, b)| self.between(net, a, b)).sum()
    }

    /// The nearest points of blocks `a` and `b`.
    fn nearest(&self, net: &Net, a: usize, b: usize) -> (usize, usize) {
        let of = |block: usize| (0..net.points.len()).filter(move |k| net.blocks[*k] == block);
        of(a)
            .flat_map(|x| of(b).map(move |y| (x, y)))
            .min_by(|p, q| self.0[p.0][p.1].total_cmp(&self.0[q.0][q.1]))
            .expect("a block has a point")
    }

    /// The wires along the shortest chain (or ring) through the blocks of `net`.
    fn chain(&self, net: &Net, ring: bool) -> Vec<(End, End)> {
        let n = net.block_count();
        let nearest = |a: usize, b: usize| {
            let (x, y) = self.nearest(net, a, b);
            self.0[x][y]
        };
        let dist: Vec<Vec<f64>> = (0..n)
            .map(|a| {
                (0..n)
                    .map(|b| if a == b { 0.0 } else { nearest(a, b) })
                    .collect()
            })
            .collect();
        pairs_of(&shortest_order(&dist, ring), ring)
            .into_iter()
            .map(|(a, b)| {
                let (x, y) = self.nearest(net, a, b);
                (net.points[x], net.points[y])
            })
            .collect()
    }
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
    /// The wire length of the net now and with the chain, mm.
    pub before: f64,
    pub after: f64,
}

/// What a run proposes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preview {
    pub plans: Vec<Plan>,
    /// Nets above the maximum, skipped (RTE-029): a point of each and its number of
    /// connections.
    pub skipped: Vec<(End, usize)>,
}

/// Whether `k` is a connection of the 3D wiring: routed, not single-line, not superseded.
fn wired(k: &ConnectionRef<'_>) -> bool {
    route3d::routable(k)
}

/// What joins points without a wire of the 3D wiring (RTE-030).
fn bridges(doc: &Document) -> Nets {
    let mut out = Nets::new();
    let fixed = |k: &ConnectionRef<'_>| {
        !wired(k)
            && !superseded(k.0)
            && k.representation() != connection::ConnectionRepresentation::SingleLine
    };
    let mut functions = BTreeSet::new();
    for k in connection::connections(doc) {
        let ends = k.source().zip(k.target());
        functions.extend(ends.iter().flat_map(|(s, t)| [s.function, t.function]));
        if let Some((s, t)) = ends.filter(|_| fixed(&k)) {
            out.union(s, t);
        }
    }
    for function in functions {
        // What isolates the signal (a contact, a fuse) may be open: its sides stay apart.
        let Some(o) = doc
            .get(function)
            .filter(|o| !Function(o).flag(Flag::SignalIsolation))
        else {
            continue;
        };
        for (a, b) in crate::potential::internal_links(o) {
            out.union(End { function, point: a }, End { function, point: b });
        }
    }
    out
}

/// The nets of the 3D wiring: its connections joined at their end points and over what
/// bridges them.
pub fn nets(doc: &Document, c: &Completion) -> Vec<Net> {
    let mut bridged = bridges(doc);
    let mut joined = bridged.clone();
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
            let mut roots: Vec<End> = Vec::new();
            let mut block = |e: &End| {
                let root = bridged.find(*e);
                roots.iter().position(|r| *r == root).unwrap_or_else(|| {
                    roots.push(root);
                    roots.len() - 1
                })
            };
            let blocks = points.iter().map(&mut block).collect();
            Net {
                points,
                connections,
                positions,
                blocks,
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
        let (item, s) = route3d::placement_of(doc, e.function, c)?;
        if space.is_some_and(|x| x != s) {
            return None;
        }
        space = Some(s);
        let designation = crate::routing::designation(f, e.point);
        out.push(route3d::end_point(doc, item, &designation, c).position);
    }
    Some(out)
}

/// Whether `pairs` make one daisy chain of `net` (or ring, when `ring`): every point in at
/// most two pairs, all blocks joined, no cycle unless a ring.
fn is_chain_of(net: &Net, pairs: &[(End, End)], ring: bool) -> bool {
    let n = net.block_count();
    let expected = if ring && n > 2 { n } else { n - 1 };
    let mut degree: BTreeMap<End, usize> = BTreeMap::new();
    for e in pairs.iter().flat_map(|(a, b)| [*a, *b]) {
        *degree.entry(e).or_default() += 1;
    }
    pairs.len() == expected && degree.values().all(|d| *d <= 2) && is_joined(net, pairs)
}

/// Whether `pairs` join `net` into one block.
fn is_joined(net: &Net, pairs: &[(End, End)]) -> bool {
    let mut joined = Nets::new();
    let first = |block: usize| net.points[net.blocks.iter().position(|b| *b == block).unwrap()];
    for (e, block) in net.points.iter().zip(&net.blocks) {
        joined.union(first(*block), *e);
    }
    for (a, b) in pairs {
        joined.union(*a, *b);
    }
    let root = joined.find(net.points[0]);
    net.points.iter().all(|p| joined.find(*p) == root)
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

fn pairs_of<T: Copy>(chain: &[T], ring: bool) -> Vec<(T, T)> {
    let mut out: Vec<(T, T)> = chain.windows(2).map(|w| (w[0], w[1])).collect();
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
    routing: &route3d::Options,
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
            out.skipped.push((net.points[0], count));
            continue;
        }
        let now = pairs_now(doc, &net);
        let lengths = Lengths::of(doc, &net, routing, c).filter(|_| net.block_count() > 1);
        let Some(lengths) = lengths else {
            out.plans.push(Plan {
                net,
                status: Status::CannotBeOptimized,
                pairs: Vec::new(),
                before: 0.0,
                after: 0.0,
            });
            continue;
        };
        let before = lengths.total(&net, &now);
        let pairs = lengths.chain(&net, options.ring);
        let after = lengths.total(&net, &pairs);
        let optimal = is_chain_of(&net, &now, options.ring) && before <= after + 1e-6;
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
/// points in click order (each further chain begun with N), the last one closed into a ring
/// when `ring`. Refused unless the chains join the net into one block.
pub fn manual(
    doc: &Document,
    seed: ObjectId,
    chains: &[Vec<End>],
    ring: bool,
    routing: &route3d::Options,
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
    let mut pairs: Vec<(End, End)> = Vec::new();
    for (k, chain) in chains.iter().enumerate() {
        for p in pairs_of(chain, ring && k + 1 == chains.len()) {
            if net.block_of(&p.0) == net.block_of(&p.1)
                || pairs.iter().any(|q| *q == p || (q.1, q.0) == p)
            {
                return Err("A point is joined to itself or a pair twice".into());
            }
            pairs.push(p);
        }
    }
    if !is_joined(&net, &pairs) {
        return Err("The chains do not join the net into one block".into());
    }
    let lengths = Lengths::of(doc, &net, routing, c);
    let total = |pairs: &[(End, End)]| lengths.as_ref().map_or(0.0, |l| l.total(&net, pairs));
    let (before, after) = (total(&pairs_now(doc, &net)), total(&pairs));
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
                out.extend(route3d::delete_routes(doc, &[*id]));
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

/// Whether daisy chains through `chains`' points join the whole of `net` (RTE-030).
pub fn is_complete(net: &Net, chains: &[Vec<End>]) -> bool {
    let pairs: Vec<(End, End)> = chains.iter().flat_map(|c| pairs_of(c, false)).collect();
    is_joined(net, &pairs)
}

/// Undo net optimisation (ADR-0135): every chain connection removed and every superseded
/// connection routed again.
pub fn undo(doc: &Document) -> Vec<Change> {
    let mut out = Vec::new();
    for k in connection::connections(doc) {
        if is_chain(k.0) {
            out.extend(route3d::delete_routes(doc, &[k.0.id]));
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
    use crate::route3d::Options as R;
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
        let o3 = route3d::Options::default();
        assert_eq!(p.route(None, &o3).routed, 3);
        let preview = optimise(&p.s.doc, None, &Options::default(), &R::default(), &c);
        assert_eq!(preview.plans.len(), 1);
        let plan = &preview.plans[0];
        assert_eq!(plan.status, Status::New);
        assert!(plan.after < plan.before, "{} < {}", plan.after, plan.before);
        assert_eq!(plan.pairs.len(), 3);
        let points: BTreeSet<End> = devices.iter().map(|d| end(*d)).collect();
        assert_eq!(joined(&plan.pairs), points, "the same connectivity");
        assert!(is_chain_of(&plan.net, &plan.pairs, false));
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
        assert!(
            optimise(&p.s.doc, None, &few, &R::default(), &c)
                .plans
                .is_empty()
        );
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
        let again = optimise(&p.s.doc, None, &Options::default(), &R::default(), &c);
        assert_eq!(again.plans[0].status, Status::CannotBeOptimized);
        let ring = Options {
            ring: true,
            ..Options::default()
        };
        let as_ring = optimise(&p.s.doc, None, &ring, &R::default(), &c);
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
            optimise(
                &p.s.doc,
                Some(&wires[..1]),
                &Options::default(),
                &R::default(),
                &c
            )
            .plans
            .is_empty()
        );
        assert_eq!(
            optimise(&p.s.doc, Some(&wires[..1]), &partial, &R::default(), &c)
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
        let plans = optimise(&p.s.doc, None, &Options::default(), &R::default(), &c).plans;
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
        let plan = manual(
            &p.s.doc,
            wires[0],
            &[vec![a, cc, b]],
            false,
            &R::default(),
            &c,
        )
        .unwrap();
        assert_eq!(plan.pairs, [(a, cc), (cc, b)]);
        assert!(
            manual(&p.s.doc, wires[0], &[vec![a, cc]], false, &R::default(), &c).is_err(),
            "B missing"
        );
        assert!(
            manual(
                &p.s.doc,
                wires[0],
                &[vec![a, cc], vec![b]],
                false,
                &R::default(),
                &c
            )
            .is_err(),
            "two blocks"
        );
        // N starts a new chain at a clicked point: one block again.
        let branched = manual(
            &p.s.doc,
            wires[0],
            &[vec![a, cc], vec![a, b]],
            false,
            &R::default(),
            &c,
        )
        .unwrap();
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

    #[test]
    fn what_a_jumper_joins_is_wired_once_from_its_nearest_point() {
        // RTE-030: -K2 and -K3 are jumpered, the wires cross: -K1 to -K3 and -K2 to -K4.
        let mut p = P::new();
        p.duct((0.0, 500.0), (900.0, 500.0));
        let d: Vec<ObjectId> = [100.0, 300.0, 500.0, 700.0]
            .iter()
            .enumerate()
            .map(|(n, x)| p.device(&format!("-K{}", n + 1), (*x, 600.0)))
            .collect();
        for (a, b) in [(0, 2), (1, 3)] {
            let k = p.wire(d[a], d[b], "BK");
            unplaced(&mut p, k);
        }
        let jumper = p.wire(d[1], d[2], "BK");
        let c = Completion::default();
        let options = Options::default();
        // As a wire it is one more to lay.
        let plans = optimise(&p.s.doc, None, &options, &R::default(), &c).plans;
        assert_eq!(plans[0].pairs.len(), 3);
        let definition = crate::jumper::definition(crate::jumper::WIRE);
        let fixed = Change::set(jumper, connection::DEFINITION_KEY, Value::Text(definition));
        p.s.commit_system("jumper", vec![fixed]).unwrap();
        let plans = optimise(&p.s.doc, None, &options, &R::default(), &c).plans;
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].net.connections.len(), 2, "the jumper stays");
        let wanted = BTreeSet::from([(end(d[0]), end(d[1])), (end(d[2]), end(d[3]))]);
        let sorted = |(a, b): &(End, End)| (*a.min(b), *a.max(b));
        let got: BTreeSet<(End, End)> = plans[0].pairs.iter().map(sorted).collect();
        assert_eq!(got, wanted.iter().map(sorted).collect());
        assert!(plans[0].after < plans[0].before);
    }

    #[test]
    fn the_lengths_are_those_of_the_routed_tracks() {
        // RTE-029: -K2 lies nearest to -K1 in the air, but no duct leads there directly.
        let mut p = P::new();
        p.duct((0.0, 500.0), (900.0, 500.0));
        star(&mut p, &[100.0, 300.0, 500.0]);
        let c = Completion::default();
        let plan = |r: &R| {
            optimise(&p.s.doc, None, &Options::default(), r, &c)
                .plans
                .remove(0)
        };
        let short = plan(&R::default());
        let straight = 2.0 * 200.0 + 400.0;
        assert!(short.before > straight - 200.0 && short.after < short.before);
        let straight_after = 400.0;
        assert!(
            short.after > straight_after,
            "by way of the duct: {}",
            short.after
        );
    }
}
