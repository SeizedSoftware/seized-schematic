//! The network routes are found in (T7.18, T14.18, ADR-0110, ADR-0265; spec CAB-046,
//! CAB-047, CAB-052, CAB-054, CAB-056): routing paths between their ends, pairs of partial
//! routing paths between levels and interruption points continuing a path on another page.

use std::collections::{BTreeMap, BTreeSet};

use crate::device_tag::Completion;
use crate::function;
use crate::object::{Document, Object, ObjectId};
use crate::routing::{FILTER_KEY, FILTER_OFF_KEY, is_partial};
use crate::topology as tp;

/// One edge of the network.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edge {
    /// The routing path passed; none for the link between two interruption points, which
    /// is no path of its own.
    pub path: Option<ObjectId>,
    a: ObjectId,
    b: ObjectId,
    pub length: f64,
    /// The criterion values allowed (CAB-054); empty: every connection.
    pub filter: Vec<String>,
}

impl Edge {
    fn other(&self, end: ObjectId) -> ObjectId {
        if self.a == end { self.b } else { self.a }
    }
}

/// The allowed values of path `o`'s connection filter (CAB-054, RTE-018), kept in property
/// `key`; none while its general switch, property `off`, is off.
pub fn filter_values(o: &Object, key: &str, off: &str) -> Vec<String> {
    if o.get(off) == Some(&crate::value::Value::Bool(true)) {
        return Vec::new();
    }
    chosen_filter_values(o, key)
}

/// The values chosen on path `o`, its filter active or not.
pub fn chosen_filter_values(o: &Object, key: &str) -> Vec<String> {
    o.text(key)
        .split(';')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}

/// A way through the network: its edges in order and the objects they join, one more.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Way {
    pub edges: Vec<usize>,
    pub nodes: Vec<ObjectId>,
}

/// The project's network.
#[derive(Debug, Clone, Default)]
pub(crate) struct Network {
    pub edges: Vec<Edge>,
    at: BTreeMap<ObjectId, Vec<usize>>,
    /// The routing points with a length of their own (CAB-049: passed paths and points).
    points: BTreeMap<ObjectId, f64>,
}

impl Network {
    pub fn of(doc: &Document, c: &Completion) -> Network {
        let mut n = Network::default();
        for o in doc.of_class(function::CLASS) {
            if is_partial(o) {
                n.add_partial(doc, o, c);
            } else if tp::is_path(o) {
                if let Some((a, b)) = tp::ends(o) {
                    n.edges.push(Edge {
                        path: Some(o.id),
                        a,
                        b,
                        length: tp::length(o).unwrap_or(0.0),
                        filter: filter_values(o, FILTER_KEY, FILTER_OFF_KEY),
                    });
                }
            } else if tp::is_routing_point(o)
                && let Some(l) = tp::manual_length(o)
            {
                n.points.insert(o.id, l);
            }
        }
        n.link_interruptions(doc);
        for (k, e) in n.edges.iter().enumerate() {
            for end in [e.a, e.b] {
                n.at.entry(end).or_default().push(k);
            }
        }
        n
    }

    /// A pair of partial paths is one edge between the routing points they sit on, at the
    /// main one's routing length (CAB-047); it is added at the main one.
    fn add_partial(&mut self, doc: &Document, o: &Object, c: &Completion) {
        let Some(partner) = tp::partial_partner(doc, o, c) else {
            return;
        };
        let main = |p: &Object| crate::function::Function(p).is_main();
        if !main(o) || (main(partner) && partner.id < o.id) {
            return;
        }
        let (Some(a), Some(b)) = (tp::point_under(doc, o), tp::point_under(doc, partner)) else {
            return;
        };
        self.edges.push(Edge {
            path: Some(o.id),
            a,
            b,
            length: tp::length(o).unwrap_or(0.0).abs(),
            filter: filter_values(o, FILTER_KEY, FILTER_OFF_KEY),
        });
    }

    /// CAB-043: a path ending at an interruption point continues at its counterpart.
    fn link_interruptions(&mut self, doc: &Document) {
        let ends: BTreeSet<ObjectId> = self
            .edges
            .iter()
            .flat_map(|e| [e.a, e.b])
            .filter(|id| doc.get(*id).is_some_and(crate::interruption::is))
            .collect();
        let mut links = BTreeSet::new();
        for id in &ends {
            let Some(o) = doc.get(*id) else { continue };
            for p in crate::interruption::partners(doc, o) {
                if ends.contains(&p.id) {
                    links.insert((p.id.min(*id), p.id.max(*id)));
                }
            }
        }
        self.edges.extend(links.into_iter().map(|(a, b)| Edge {
            path: None,
            a,
            b,
            length: 0.0,
            filter: Vec::new(),
        }));
    }

    /// The cheapest way from `from` to `to` (Dijkstra), `cost` giving an edge's cost and
    /// none for an edge that must not be passed; routing points cost their length.
    pub fn way(
        &self,
        from: ObjectId,
        to: ObjectId,
        cost: &dyn Fn(&Edge) -> Option<f64>,
    ) -> Option<Way> {
        let mut dist: BTreeMap<ObjectId, f64> = BTreeMap::from([(from, 0.0)]);
        let mut prev: BTreeMap<ObjectId, (ObjectId, usize)> = BTreeMap::new();
        let mut done: BTreeSet<ObjectId> = BTreeSet::new();
        loop {
            let (node, d) = dist
                .iter()
                .filter(|(n, _)| !done.contains(n))
                .min_by(|a, b| a.1.total_cmp(b.1))
                .map(|(n, d)| (*n, *d))?;
            if node == to {
                break;
            }
            done.insert(node);
            for k in self.at.get(&node).into_iter().flatten() {
                let e = &self.edges[*k];
                let Some(step) = cost(e) else { continue };
                let next = e.other(node);
                let nd = d + step + self.points.get(&next).copied().unwrap_or(0.0);
                if dist.get(&next).is_none_or(|old| nd < *old) {
                    dist.insert(next, nd);
                    prev.insert(next, (node, *k));
                }
            }
        }
        let mut way = Way {
            edges: Vec::new(),
            nodes: vec![to],
        };
        let mut at = to;
        while at != from {
            let (p, k) = *prev.get(&at)?;
            way.edges.push(k);
            way.nodes.push(p);
            at = p;
        }
        way.edges.reverse();
        way.nodes.reverse();
        Some(way)
    }

    /// The shortest way from `from` to `to` passing the paths of `via` in order (CAB-056),
    /// each entered from whichever end makes the shorter way. No filter counts.
    pub fn through(&self, from: ObjectId, to: ObjectId, via: &[ObjectId]) -> Option<Way> {
        // The cheapest way so far to either end of the path passed last.
        let mut reached: Vec<Way> = vec![Way {
            edges: Vec::new(),
            nodes: vec![from],
        }];
        let extend = |ways: &[Way], to: ObjectId| {
            ways.iter()
                .filter_map(|w| {
                    let more = self.way(*w.nodes.last()?, to, &|e| Some(e.length))?;
                    let mut w = w.clone();
                    w.edges.extend(more.edges);
                    w.nodes.extend(&more.nodes[1..]);
                    Some(w)
                })
                .min_by(|a, b| self.length(a).total_cmp(&self.length(b)))
        };
        for p in via {
            let k = self.edges.iter().position(|e| e.path == Some(*p))?;
            let e = &self.edges[k];
            reached = [(e.a, e.b), (e.b, e.a)]
                .into_iter()
                .filter_map(|(enter, leave)| {
                    let mut w = extend(&reached, enter)?;
                    w.edges.push(k);
                    w.nodes.push(leave);
                    Some(w)
                })
                .collect();
        }
        extend(&reached, to)
    }

    /// The length of a way: its paths, and each routing point it passes once.
    pub fn length(&self, w: &Way) -> f64 {
        let points: BTreeSet<ObjectId> = w.nodes.iter().copied().collect();
        w.edges.iter().map(|k| self.edges[*k].length).sum::<f64>()
            + points
                .iter()
                .filter_map(|n| self.points.get(n))
                .sum::<f64>()
    }

    /// The paths of a way, in order.
    pub fn track(&self, w: &Way) -> Vec<ObjectId> {
        w.edges.iter().filter_map(|k| self.edges[*k].path).collect()
    }

    /// Way `w` led through the splicers beside it (CAB-052), and those splicers with their
    /// distances from its start: at each routing point, every object `is_splicer` accepts
    /// that one path joins to it is passed there and back.
    pub fn through_splicers(
        &self,
        w: &Way,
        is_splicer: &dyn Fn(ObjectId) -> bool,
    ) -> (Way, Vec<(ObjectId, f64)>) {
        let mut out = Way {
            edges: Vec::new(),
            nodes: vec![w.nodes[0]],
        };
        let mut passed = Vec::new();
        for (k, node) in w.nodes.iter().enumerate() {
            if k > 0 {
                out.edges.push(w.edges[k - 1]);
                out.nodes.push(*node);
            }
            // The way's own ends are not beside it.
            if k == 0 || k + 1 == w.nodes.len() {
                continue;
            }
            for side in self.at.get(node).into_iter().flatten() {
                let beside = self.edges[*side].other(*node);
                if w.nodes.contains(&beside) || !is_splicer(beside) {
                    continue;
                }
                out.edges.push(*side);
                out.nodes.push(beside);
                passed.push((beside, self.length(&out)));
                out.edges.push(*side);
                out.nodes.push(*node);
            }
        }
        (out, passed)
    }
}
