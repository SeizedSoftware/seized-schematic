//! The topology of harness 2D documents (T10.12, T14.24; ADR-0158, ADR-0283): the paths of a
//! drawing's sources as nodes and segments with their true lengths, what sits on them, and
//! the places a drawing gives them. A nailboard places the nodes by its best-fit plane
//! ([`crate::harness_nailboard`]), a cable drawing schematically
//! ([`crate::harness_cable_drawing`]); everything after that is shared.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::view3d::{Vec3, v3};
use seized_geom::{Point, pt};

use crate::harness_doc as hd;
use crate::harness_library::ItemType;
use crate::harness_nailboard::Source;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_routing as hr;
use crate::harness_spot::Spot;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A control point the user added in a 2D document (HDOC-030), under the document.
pub const USER_POINT_CLASS: &str = "harness_board_point";
/// The path it is on, the path's segment, and how far along that segment, mm.
pub const USER_PATH_KEY: &str = "harness_board_point.path";
pub const USER_SEGMENT_KEY: &str = "harness_board_point.segment";
pub const USER_AT_KEY: &str = "harness_board_point.at";

/// One segment of a drawing: two nodes, its true length and the path it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub a: usize,
    pub b: usize,
    pub length: f64,
    pub source: ObjectId,
    /// Which segment of its path it is, or a piece of.
    pub index: usize,
    /// Where a slanted start ends and the straight run begins (cable drawings).
    pub via: Option<[f64; 2]>,
}

/// A wire end on a drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub node: usize,
    pub wire: ObjectId,
    pub side: EndSide,
    /// The object and the pin it ends at.
    pub placement: Option<ObjectId>,
    /// That pin, in the object's part.
    pub of: Option<ObjectId>,
    pub object: String,
    pub pin: String,
}

impl Pin {
    /// `X1:2`; the name alone for an auxiliary pin.
    pub fn label(&self) -> String {
        if self.placement.is_some() {
            crate::harness_prefs::device_pin(&self.object, &self.pin)
        } else {
            self.object.clone()
        }
    }
}

/// The topology before it is placed.
#[derive(Debug, Clone, Default)]
pub struct Graph {
    pub nodes: Vec<Vec3>,
    pub segments: Vec<Segment>,
    pub pins: Vec<Pin>,
    /// The points of the paths, each with its node.
    pub points: Vec<(usize, Spot)>,
    /// Ties, labels, clips and special components on the paths, with their node.
    pub marks: Vec<(ObjectId, usize)>,
    /// Per placement with wires: its longest wire's end node, and the node that wire comes
    /// from.
    pub symbols: Vec<(ObjectId, usize, usize)>,
}

/// A drawing's layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// Node positions on the sheet, mm.
    pub nodes: Vec<[f64; 2]>,
    pub segments: Vec<Segment>,
    pub pins: Vec<Pin>,
    pub points: Vec<(usize, Spot)>,
    pub marks: Vec<(ObjectId, usize)>,
    pub symbols: Vec<(ObjectId, usize, usize)>,
    /// The shrunk stretches (HDOC-046): their two nodes, the shrink, and the length drawn.
    pub gaps: Vec<(usize, usize, crate::harness_board_segments::Shrink, f64)>,
    /// The segment each node was placed from; none for the first of a part.
    pub from: Vec<Option<usize>>,
    /// Rounded bends (HDOC-012, HDOC-031): the node, its radius, and how much of each side
    /// the arc takes.
    pub bends: BTreeMap<usize, (f64, f64)>,
    /// How much larger the part each node is in is drawn (HDOC-042); empty: 1.
    pub scale: Vec<f64>,
    /// A cable drawing's units.
    pub units: Vec<Unit>,
}

/// A cable unit on a cable drawing: its name, where its title stands, and the right end of
/// its rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub unit: ObjectId,
    pub name: String,
    pub at: [f64; 2],
    pub right: f64,
    /// Its nodes.
    pub nodes: Vec<usize>,
}

impl Layout {
    pub fn point(&self, node: usize) -> Point {
        pt(self.nodes[node][0], self.nodes[node][1])
    }

    /// How much larger the part of `node` is drawn.
    pub fn scale_at(&self, node: usize) -> f64 {
        self.scale.get(node).copied().unwrap_or(1.0)
    }

    /// The node of point `s`.
    pub fn node_of(&self, s: impl Into<Spot>) -> Option<usize> {
        let s = s.into().on_path();
        self.points.iter().find(|(_, c)| *c == s).map(|(n, _)| *n)
    }

    /// What is at `node`, a control point or part before the end of a path.
    pub fn spots(&self, node: usize) -> Vec<Spot> {
        let mut out: Vec<Spot> = self
            .points
            .iter()
            .filter(|(n, _)| *n == node)
            .map(|(_, s)| *s)
            .collect();
        out.sort();
        out
    }

    /// Where every point is on the sheet.
    pub fn positions(&self) -> BTreeMap<Spot, Point> {
        self.points
            .iter()
            .map(|(n, s)| (*s, self.point(*n)))
            .collect()
    }

    /// Where segment `s` runs, a bend's part of it cut off: its points, the straight run
    /// last.
    pub fn run(&self, s: &Segment) -> Vec<Point> {
        let (mut a, mut b) = (self.point(s.a), self.point(s.b));
        let via = s.via.map(|v| pt(v[0], v[1]));
        let toward = |p: Point, q: Point, t: f64| {
            let d = q - p;
            let l = d.length();
            if l > t { p + d * (t / l) } else { q }
        };
        let (next, before) = (via.unwrap_or(b), via.unwrap_or(a));
        if let Some((_, t)) = self.bends.get(&s.a) {
            a = toward(a, next, *t);
        }
        if let Some((_, t)) = self.bends.get(&s.b) {
            b = toward(b, before, *t);
        }
        match via {
            Some(v) => vec![a, v, b],
            None => vec![a, b],
        }
    }

    /// Where along its way a drawing reaches `node`, as a direction in degrees: that of the
    /// segment it was placed from; at the first node of a part, out of the segment leaving
    /// it.
    pub fn direction(&self, node: usize) -> f64 {
        let placed = self
            .from
            .get(node)
            .copied()
            .flatten()
            .map(|k| &self.segments[k]);
        let any = || self.segments.iter().find(|s| s.a == node || s.b == node);
        let Some(s) = placed.or_else(any) else {
            return 0.0;
        };
        let r = self.run(s);
        let d = if s.a == node {
            r[0] - r[1]
        } else {
            r[r.len() - 1] - r[r.len() - 2]
        };
        d.y.atan2(d.x).to_degrees()
    }

    pub fn degree(&self, node: usize) -> usize {
        degree(&self.segments, node)
    }

    /// Every node connected with `node`.
    pub fn part_of(&self, node: usize) -> BTreeSet<usize> {
        part_of(&self.segments, node)
    }

    /// The shortest true lengths from `from`, and the segment each node is reached by, going
    /// only where `open` lets.
    pub fn distances(
        &self,
        from: usize,
        open: &dyn Fn(usize) -> bool,
    ) -> (BTreeMap<usize, f64>, BTreeMap<usize, usize>) {
        distances(&self.segments, from, open)
    }

    /// The nodes of the shortest way from `a` to `b`, both included.
    pub fn way(&self, a: usize, b: usize) -> Option<(f64, Vec<usize>)> {
        let (d, by) = self.distances(a, &|_| true);
        Some((*d.get(&b)?, trace(&self.segments, &by, a, b)))
    }
}

pub(crate) fn degree(segments: &[Segment], node: usize) -> usize {
    segments
        .iter()
        .filter(|s| s.a == node || s.b == node)
        .count()
}

pub(crate) fn part_of(segments: &[Segment], node: usize) -> BTreeSet<usize> {
    let mut seen = BTreeSet::from([node]);
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        for s in segments {
            let to = if s.a == n {
                s.b
            } else if s.b == n {
                s.a
            } else {
                continue;
            };
            if seen.insert(to) {
                stack.push(to);
            }
        }
    }
    seen
}

pub(crate) fn distances(
    segments: &[Segment],
    from: usize,
    open: &dyn Fn(usize) -> bool,
) -> (BTreeMap<usize, f64>, BTreeMap<usize, usize>) {
    let mut dist = BTreeMap::from([(from, 0.0)]);
    let mut by = BTreeMap::new();
    let mut done = BTreeSet::new();
    while let Some((n, d)) = dist
        .iter()
        .filter(|(n, _)| !done.contains(*n))
        .min_by(|x: &(&usize, &f64), y| x.1.total_cmp(y.1))
        .map(|(n, d)| (*n, *d))
    {
        done.insert(n);
        for (k, s) in segments.iter().enumerate() {
            let to = if s.a == n {
                s.b
            } else if s.b == n {
                s.a
            } else {
                continue;
            };
            if !open(to) {
                continue;
            }
            let nd = d + s.length;
            if dist.get(&to).is_none_or(|x| nd < *x) {
                dist.insert(to, nd);
                by.insert(to, k);
            }
        }
    }
    (dist, by)
}

/// The nodes from `a` to `b` by the segments `by` they were reached by.
pub(crate) fn trace(
    segments: &[Segment],
    by: &BTreeMap<usize, usize>,
    a: usize,
    b: usize,
) -> Vec<usize> {
    let mut out = vec![b];
    let mut n = b;
    while n != a {
        let Some(s) = by.get(&n).map(|k| &segments[*k]) else {
            break;
        };
        n = if s.a == n { s.b } else { s.a };
        out.push(n);
    }
    out.reverse();
    out
}

fn dec(o: &Object, key: &str) -> f64 {
    o.get(key).and_then(Value::as_dec).unwrap_or(0.0)
}

fn kind(o: &Object) -> &str {
    o.text(hd::PATH_KIND_KEY)
}

/// The true lengths of path `o`'s segments.
fn spans(doc: &Document, o: &Object) -> Vec<f64> {
    let pts = hpa::points(doc, o);
    let r = o
        .get(hpa::RADIUS_KEY)
        .and_then(Value::as_dec)
        .unwrap_or(0.0);
    (0..pts.len().saturating_sub(1))
        .map(|k| seized_geom::harness_path::span_length(&pts, hpa::interpolation(o), r, k, k + 1))
        .collect()
}

/// A cut to make in a path's segment: what sits there, and how far along the segment.
struct Cut {
    path: ObjectId,
    index: usize,
    at: f64,
    id: ObjectId,
    mark: bool,
}

/// The cuts of the parts on `members`' paths (ties and labels sit at a length along one) and
/// of the user points of drawing `board`.
fn cuts(doc: &Document, members: &[&Object], board: Option<ObjectId>) -> Vec<Cut> {
    let paths: BTreeMap<ObjectId, &Object> = members
        .iter()
        .filter(|o| o.class == hd::PATH_CLASS)
        .map(|o| (o.id, *o))
        .collect();
    let mut out = Vec::new();
    for o in members.iter().filter(|o| o.class == hd::PLACEMENT_CLASS) {
        let Some(path) =
            ObjectId::parse(o.text(crate::harness_ties::ON_PATH_KEY)).and_then(|p| paths.get(&p))
        else {
            continue;
        };
        let mut left = dec(o, crate::harness_ties::AT_LENGTH_KEY);
        for (index, len) in spans(doc, path).into_iter().enumerate() {
            if left <= len {
                out.push(Cut {
                    path: path.id,
                    index,
                    at: left,
                    id: o.id,
                    mark: true,
                });
                break;
            }
            left -= len;
        }
    }
    for p in board
        .into_iter()
        .flat_map(|b| doc.children(b))
        .filter(|o| o.class == USER_POINT_CLASS)
    {
        if let Some(path) = ObjectId::parse(p.text(USER_PATH_KEY)) {
            out.push(Cut {
                path,
                index: p.get(USER_SEGMENT_KEY).and_then(Value::as_int).unwrap_or(0) as usize,
                at: dec(p, USER_AT_KEY),
                id: p.id,
                mark: false,
            });
        }
    }
    out.sort_by(|a, b| {
        (a.path, a.index)
            .cmp(&(b.path, b.index))
            .then(a.at.total_cmp(&b.at))
            .then(a.id.cmp(&b.id))
    });
    out
}

/// The topology of `members` (ADR-0158, ADR-0283): the points of bundles, twists and cables
/// as nodes joined within the connection threshold; a path running through others leads from
/// the nearest node to its ends; wires through nothing are segments of their own, with their
/// control points when `wire_points`; wire ends are pins. The parts on the paths and the
/// user points of drawing `board` are nodes too, so whatever can be done at a control point
/// can be done at them.
pub fn graph(
    doc: &Document,
    members: &[ObjectId],
    board: Option<ObjectId>,
    wire_points: bool,
) -> Graph {
    let tol = hr::DEFAULT_THRESHOLD;
    let members: Vec<&Object> = members.iter().filter_map(|m| doc.get(*m)).collect();
    let cuts = cuts(doc, &members, board);
    let mut g = Graph::default();
    let node = |g: &mut Graph, p: Vec3| -> usize {
        match g.nodes.iter().position(|n| (*n - p).length() <= tol) {
            Some(i) => i,
            None => {
                g.nodes.push(p);
                g.nodes.len() - 1
            }
        }
    };
    // Path `o`'s own points as nodes and segments, cut where something sits on it.
    let whole = |g: &mut Graph, o: &Object, ends: Option<[usize; 2]>| -> Vec<usize> {
        let pts = hpa::points(doc, o);
        let last = pts.len().saturating_sub(1);
        let ids: Vec<usize> = pts
            .iter()
            .enumerate()
            .map(|(k, p)| match ends {
                Some([a, _]) if k == 0 => a,
                Some([_, b]) if k == last => b,
                _ => node(g, p.at),
            })
            .collect();
        for (k, c) in hpa::control_points(doc, o.id).iter().enumerate() {
            // Point k + 1 of the path is control point k: the start is point 0.
            if let Some(n) = ids.get(k + 1) {
                g.points.push((*n, Spot::At(c.id)));
            }
        }
        for (k, side) in [(0, EndSide::A), (last, EndSide::B)] {
            if let Some(n) = ids.get(k) {
                g.points.push((*n, Spot::End(o.id, side)));
            }
        }
        for (index, len) in spans(doc, o).into_iter().enumerate() {
            let (a, b) = (ids[index], ids[index + 1]);
            if a == b {
                continue;
            }
            let mut at = (a, 0.0);
            for c in cuts
                .iter()
                .filter(|c| c.path == o.id && c.index == index && c.at <= len)
            {
                // At a segment's very end it is the control point's node.
                let n = if c.at - at.1 < 1e-6 {
                    at.0
                } else if len - c.at < 1e-6 {
                    b
                } else {
                    let (p, q) = (pts[index].at, pts[index + 1].at);
                    g.nodes.push(p + (q - p) * (c.at / len));
                    let n = g.nodes.len() - 1;
                    g.segments.push(Segment {
                        a: at.0,
                        b: n,
                        length: c.at - at.1,
                        source: o.id,
                        index,
                        via: None,
                    });
                    at = (n, c.at);
                    n
                };
                g.points.push((n, Spot::At(c.id)));
                if c.mark {
                    g.marks.push((c.id, n));
                }
            }
            if at.0 != b {
                g.segments.push(Segment {
                    a: at.0,
                    b,
                    length: len - at.1,
                    source: o.id,
                    index,
                    via: None,
                });
            }
        }
        ids
    };
    let paths = |k: &'static str| {
        members
            .iter()
            .copied()
            .filter(move |o| o.class == hd::PATH_CLASS && kind(o) == k)
    };
    let organizers: Vec<&Object> = paths("bundle")
        .chain(paths("twist"))
        .chain(paths("cable"))
        .collect();
    // Trays, ducts and leading parts are not drawn: what runs through nothing else is drawn
    // by its own points.
    let route = |o: &Object| -> Vec<hr::Segment> {
        let mut segs = hr::routed(o);
        segs.retain(|s| {
            doc.get(s.organizer)
                .is_some_and(|x| x.class == hd::PATH_CLASS && !matches!(kind(x), "tray" | "duct"))
        });
        segs
    };
    // The nodes of each organizer's own points.
    let mut on: BTreeMap<ObjectId, Vec<usize>> = BTreeMap::new();
    for o in organizers.iter().filter(|o| route(o).is_empty()) {
        on.insert(o.id, whole(&mut g, o, None));
    }
    // What runs through others leaves the nearest node of what it runs through for its own
    // ends, not one of something else that happens to be nearer.
    let lead = |g: &mut Graph, p: Vec3, o: &Object, index: usize| -> (usize, Option<usize>) {
        let source = o.id;
        let mut through = BTreeSet::new();
        let mut stack = route(o);
        let mut seen = BTreeSet::new();
        while let Some(s) = stack.pop() {
            match on.get(&s.organizer) {
                Some(ids) => through.extend([s.index, s.index + 1].map(|k| ids.get(k).copied())),
                // One running through another in turn.
                None if seen.insert(s.organizer) => {
                    stack.extend(doc.get(s.organizer).map(route).unwrap_or_default());
                }
                None => {}
            }
        }
        let through: Vec<usize> = through.into_iter().flatten().collect();
        let near = through
            .into_iter()
            .map(|i| (i, (g.nodes[i] - p).length()))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((i, d)) if d <= tol => (i, None),
            Some((i, d)) => {
                // On a nailboard, what ends in one place ends at one node.
                let there = (!wire_points)
                    .then(|| g.nodes.iter().position(|n| (*n - p).length() <= tol))
                    .flatten();
                let n = there.unwrap_or_else(|| {
                    g.nodes.push(p);
                    g.nodes.len() - 1
                });
                if g.segments
                    .iter()
                    .any(|s| (s.a, s.b) == (i, n) || (s.b, s.a) == (i, n))
                {
                    return (n, Some(i));
                }
                g.segments.push(Segment {
                    a: i,
                    b: n,
                    length: d,
                    source,
                    index,
                    via: None,
                });
                (n, Some(i))
            }
            None => {
                g.nodes.push(p);
                (g.nodes.len() - 1, None)
            }
        }
    };
    for o in organizers.iter().filter(|o| !route(o).is_empty()) {
        let pts = hpa::points(doc, o);
        for (k, p) in [pts.first(), pts.last()].into_iter().flatten().enumerate() {
            let (n, _) = lead(&mut g, p.at, o, k);
            let side = [EndSide::A, EndSide::B][k];
            g.points.push((n, Spot::End(o.id, side)));
        }
    }
    // Per placement: its longest wire's end node, where that wire comes from, its length.
    let mut longest: BTreeMap<ObjectId, (usize, Option<usize>, f64)> = BTreeMap::new();
    let mut pairs: BTreeMap<[Option<ObjectId>; 2], [usize; 2]> = BTreeMap::new();
    for w in paths("wire") {
        let routed = !route(w).is_empty();
        let mut ends: Vec<(usize, EndSide, End, Option<usize>)> = Vec::new();
        // A cable drawing shows a connectable object once per path that ends at it: its wires
        // to another one with nothing between are one path, all others start on their own.
        let own = (!routed && wire_points).then(|| {
            let mut placed = [hpa::end(w, EndSide::A), hpa::end(w, EndSide::B)].map(|e| match e {
                End::Pin { placement, .. } => Some(placement),
                _ => None,
            });
            placed.sort();
            let direct = hpa::control_points(doc, w.id).is_empty();
            let pair = placed.iter().all(Option::is_some) && direct;
            let known = pairs.get(&placed).filter(|_| pair).copied();
            let ends = known.unwrap_or_else(|| {
                let pts = hpa::points(doc, w);
                [pts.first(), pts.last()].map(|p| {
                    g.nodes.push(p.map_or(v3(0.0, 0.0, 0.0), |p| p.at));
                    g.nodes.len() - 1
                })
            });
            let first = match hpa::end(w, EndSide::A) {
                End::Pin { placement, .. } => Some(placement),
                _ => None,
            };
            // The pair's nodes stand in the order of its placements.
            let turned = pair && first != placed[0];
            if pair && known.is_none() {
                let [a, b] = ends;
                pairs.insert(placed, if turned { [b, a] } else { [a, b] });
                return whole(&mut g, w, Some(ends));
            }
            let [a, b] = ends;
            whole(&mut g, w, Some(if turned { [b, a] } else { [a, b] }))
        });
        for side in [EndSide::A, EndSide::B] {
            let e = hpa::end(w, side);
            let Some(p) = hpa::end_position(doc, e).map(|p| v3(p[0], p[1], p[2])) else {
                continue;
            };
            let (n, from) = match &own {
                Some(ids) if ids.len() >= 2 => match side {
                    EndSide::A => (ids[0], Some(ids[1])),
                    EndSide::B => (ids[ids.len() - 1], Some(ids[ids.len() - 2])),
                },
                _ if routed => lead(&mut g, p, w, side.index()),
                _ => (node(&mut g, p), None),
            };
            ends.push((n, side, e, from));
        }
        let len = hr::raw_length(doc, w);
        for (n, side, e, from) in &ends {
            let (placement, object, pin) = match e {
                End::Pin { placement, pin } => (
                    Some(*placement),
                    doc.get(*placement)
                        .map(|x| x.text(hd::NAME_KEY).to_string())
                        .unwrap_or_default(),
                    doc.get(*pin)
                        .map(|x| x.text(crate::harness_pins::DESIGNATION_KEY).to_string())
                        .unwrap_or_default(),
                ),
                End::Aux(a) => (
                    None,
                    doc.get(*a)
                        .map(|x| x.text(hd::NAME_KEY).to_string())
                        .unwrap_or_default(),
                    String::new(),
                ),
                End::Free(_) => (None, String::new(), String::new()),
            };
            if let Some(pl) = placement
                && longest.get(&pl).is_none_or(|l| len > l.2)
            {
                // Unless it leaves a bundle, the wire comes from its other end.
                let from = from.or_else(|| ends.iter().map(|x| x.0).find(|x| x != n));
                longest.insert(pl, (*n, from, len));
            }
            let end = Spot::End(w.id, *side);
            if !g.points.contains(&(*n, end)) {
                g.points.push((*n, end));
            }
            g.pins.push(Pin {
                node: *n,
                wire: w.id,
                side: *side,
                placement,
                of: match e {
                    End::Pin { pin, .. } => Some(*pin),
                    _ => None,
                },
                object,
                pin,
            });
        }
        if !routed
            && !wire_points
            && let [(a, ..), (b, ..)] = ends[..]
            && a != b
        {
            g.segments.push(Segment {
                a,
                b,
                length: len,
                source: w.id,
                index: 0,
                via: None,
            });
        }
    }
    g.symbols = longest
        .into_iter()
        .filter_map(|(pl, (n, from, _))| Some((pl, n, from?)))
        .collect();
    // Special components on a control point of a path (HWS-008).
    for o in members.iter().filter(|o| o.class == hd::PLACEMENT_CLASS) {
        if let Some(n) = crate::harness_path_parts::on_point(o).and_then(|cp| {
            g.points
                .iter()
                .find(|(_, c)| *c == Spot::At(cp))
                .map(|(n, _)| *n)
        }) {
            g.marks.push((o.id, n));
            g.points.push((n, Spot::At(o.id)));
        }
    }
    g
}

/// The members of nailboard sources: the harnesses', of electrical configuration `config`
/// when there is one.
pub fn harness_members(
    doc: &Document,
    sources: &[Source],
    config: Option<&Object>,
) -> Vec<ObjectId> {
    sources
        .iter()
        .flat_map(|s| crate::harness_groups::members(doc, s.document, s.harness))
        .filter(|m| {
            doc.get(*m)
                .is_some_and(|o| crate::harness_options::shown(o, config))
        })
        .collect()
}

/// What a part on a path is drawn as (HDOC-014): the display kind of placement `o`.
pub fn mark_kind(o: &Object) -> &'static str {
    match hd::item_type(o) {
        Some(ItemType::CableTie) => "cable_tie",
        Some(ItemType::Label) => "label",
        Some(ItemType::Clip | ItemType::Grommet) => "clip",
        Some(t) if t.is_special_component() => "special",
        _ => "part",
    }
}

/// Adds what a drawing reads of `g` to hash `h`: its shape, its wires' ends, the parts on it
/// and the names and colours shown.
pub(crate) fn hash_graph(doc: &Document, g: &Graph, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    for p in &g.nodes {
        [p.x, p.y, p.z].map(f64::to_bits).hash(h);
    }
    for s in &g.segments {
        (s.a, s.b, s.length.to_bits(), s.source, s.index).hash(h);
        if let Some(o) = doc.get(s.source) {
            (
                o.text(hd::NAME_KEY),
                o.text(hpa::COLOR_KEY),
                o.text(hpa::PART_KEY),
            )
                .hash(h);
        }
    }
    for p in &g.pins {
        (p.node, p.wire, &p.object, &p.pin).hash(h);
        if let Some(w) = doc.get(p.wire) {
            (w.text(hd::NAME_KEY), w.text(hpa::COLOR_KEY)).hash(h);
        }
    }
    for (o, n) in &g.marks {
        (o, n).hash(h);
    }
    for (pl, ..) in &g.symbols {
        if let Some(o) = doc.get(*pl) {
            (o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY)).hash(h);
        }
    }
}
