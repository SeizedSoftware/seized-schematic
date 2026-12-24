//! Cable drawings (T10.72, T14.24, ADR-0283; spec HDOC-001, HDOC-003, HDOC-008, HDOC-014): a
//! 2D document of the cable units of workspaces and workdesks together, laid out
//! schematically.
//!
//! Each unit's longest way runs straight across the sheet; whatever branches off it leaves
//! at a slant and then runs straight in a row of its own below, so rows never cross. The
//! drawn lengths are the drawing's own: they keep the segments' proportions roughly and can
//! be stretched by dragging, while every dimension shows the true length. In the connector
//! mode "with", dimensions that end at a connector add its length. In "without" they do not.
//!
//! The document, page, sources, signature and Update are the nailboard's (ADR-0158); only
//! the layout and the automatic dimensions differ.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_drawing_layout::{self as hl, Graph, Layout, Unit};
use crate::harness_nailboard::{self as nb, Source};
use crate::harness_spot::Spot;
use crate::harness_tasks::Said;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// "with" or "without" connectors (HDOC-014's auto dimensions).
pub const MODE_KEY: &str = "harness_cable_drawing.connector_mode";
/// The drawn lengths the user gave: `point mm` per line, for the segment ending at a point.
pub const DRAWN_KEY: &str = "harness_cable_drawing.drawn";
/// Moved units and sub-units (HDOC-043): `point dx dy` per line.
pub const OFFSETS_KEY: &str = crate::harness_board_segments::OFFSETS_KEY;
/// A connectable object's length along the cable: its part's depth (mm).
pub const CONNECTOR_LENGTH_KEY: &str = "part.depth";
/// The drawn length of the longest segment and of the shortest, the distance between rows,
/// and the slant a branch leaves by (mm).
const LONGEST: f64 = 120.0;
const SHORTEST: f64 = 35.0;
const ROW: f64 = 40.0;
const SLANT: f64 = 12.0;
const MARGIN: f64 = 40.0;
/// The shortest a segment can be dragged to, beyond its slant (mm).
const LEAST: f64 = 5.0;

/// Whether the dimensions include the connectors.
pub fn with_connectors(cd: &Object) -> bool {
    cd.text(MODE_KEY) != "without"
}

/// The length placement `pl` adds to a dimension ending at it: its part's depth (mm).
pub fn connector_length(doc: &Document, pl: ObjectId) -> f64 {
    doc.get(pl)
        .and_then(|o| {
            crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
        })
        .and_then(|p| p.get(CONNECTOR_LENGTH_KEY))
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
        .unwrap_or(0.0)
}

/// What cable unit `s` holds for a drawing: its content and the wires of its cables.
pub fn members(doc: &Document, s: &Source) -> Vec<ObjectId> {
    let Some(u) = doc.get(s.harness) else {
        return Vec::new();
    };
    let content = crate::harness_cable_units::content(u);
    let ids = content.into_iter().map(|i| i.object).collect();
    with_wires(doc, s.document, ids)
}

/// `out` with the wires of its cables.
pub(crate) fn with_wires(
    doc: &Document,
    document: ObjectId,
    mut out: Vec<ObjectId>,
) -> Vec<ObjectId> {
    for c in out.clone() {
        for w in crate::harness_cable_place::content(doc, document, c) {
            if !out.contains(&w.id) {
                out.push(w.id);
            }
        }
    }
    out
}

/// Why cable unit `s` is not valid (HDOC-003), empty when it is or `s` is none.
pub fn problems(doc: &Document, s: &Source) -> Vec<Said> {
    doc.get(s.harness)
        .filter(|u| u.class == crate::harness_cable_units::CLASS)
        .map(|u| crate::harness_cable_units::problems(doc, s.document, u))
        .unwrap_or_default()
}

/// The objects Update leaves as they are drawn (HDOC-050): what only cable units of drawing
/// `cd` hold that are not valid now.
pub fn skipped(doc: &Document, cd: &Object) -> BTreeSet<ObjectId> {
    let (valid, not): (Vec<Source>, Vec<Source>) = nb::sources(cd)
        .into_iter()
        .partition(|s| problems(doc, s).is_empty());
    let of =
        |v: &[Source]| -> BTreeSet<ObjectId> { v.iter().flat_map(|s| members(doc, s)).collect() };
    let drawn = of(&valid);
    of(&not)
        .into_iter()
        .filter(|o| !drawn.contains(o))
        .collect()
}

/// The cable units of every workspace and workdesk (HDOC-003~: they mix).
pub fn offered(doc: &Document, cd: &Object) -> Vec<Source> {
    let have = nb::sources(cd);
    doc.of_class(crate::harness_project::DOCUMENT_CLASS)
        .filter(|d| crate::harness_project::kind(d).is_some_and(|k| k.is_3d()))
        .flat_map(|d| {
            crate::harness_cable_units::units(doc, d.id)
                .into_iter()
                .map(move |u| Source {
                    document: d.id,
                    harness: u.id,
                })
        })
        .filter(|s| !have.contains(s))
        .collect()
}

/// Whether every one of `want` is a cable unit of a 3D document.
pub fn check_sources(doc: &Document, want: &[Source]) -> Result<(), String> {
    for s in want {
        let ok = doc.get(s.harness).is_some_and(|u| {
            u.class == crate::harness_cable_units::CLASS && u.parent == Some(s.document)
        }) && doc
            .get(s.document)
            .and_then(crate::harness_project::kind)
            .is_some_and(|k| k.is_3d());
        if !ok {
            return Err("A cable drawing takes cable units of workspaces and workdesks".into());
        }
    }
    Ok(())
}

/// The signature of source `s` for a cable drawing: what its unit reads.
pub(crate) fn signature(doc: &Document, s: &Source) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    doc.get(s.harness)
        .map(|u| u.text(hd::NAME_KEY))
        .hash(&mut h);
    let g = hl::graph(doc, &members(doc, s), None, true);
    hl::hash_graph(doc, &g, &mut h);
    for (pl, ..) in &g.symbols {
        connector_length(doc, *pl).to_bits().hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

fn drawn_lengths(cd: &Object) -> BTreeMap<Spot, f64> {
    cd.text(DRAWN_KEY)
        .lines()
        .filter_map(|l| {
            let (id, v) = l.split_once(' ')?;
            Some((Spot::parse(id)?, v.trim().parse().ok()?))
        })
        .collect()
}

/// Shorten or extend (HDOC-001): the drawn segment ending at point `cp` `by` mm longer, with
/// all that lies beyond following. The dimensions keep the true lengths.
pub fn stretch(doc: &Document, cd: &Object, cp: Spot, by: f64) -> Result<Change, String> {
    let l = layout(doc, cd);
    let n = l
        .node_of(cp)
        .ok_or("The control point is not on this drawing")?;
    let s = l.from[n]
        .map(|k| &l.segments[k])
        .ok_or("The first point of a cable unit stays; move the unit instead")?;
    let least = LEAST + if s.via.is_some() { SLANT } else { 0.0 };
    let len = ((l.nodes[s.b][0] - l.nodes[s.a][0]).abs() + by).max(least);
    let mut all = drawn_lengths(cd);
    all.insert(cp, len);
    let lines: Vec<String> = all.iter().map(|(k, v)| format!("{k} {v}")).collect();
    Ok(Change::set(cd.id, DRAWN_KEY, Value::Text(lines.join("\n"))))
}

/// The wires of one connectable object leaving one point as one path (HDOC-014): their ends
/// become one node, their segments the longest of them. Each such end gets the object's
/// symbol.
fn merge_wires(g: &mut Graph) {
    let mut first: BTreeMap<(usize, ObjectId), usize> = BTreeMap::new();
    let mut gone = BTreeSet::new();
    for p in 0..g.pins.len() {
        let (n, Some(pl)) = (g.pins[p].node, g.pins[p].placement) else {
            continue;
        };
        let at: Vec<usize> = (0..g.segments.len())
            .filter(|k| g.segments[*k].a == n || g.segments[*k].b == n)
            .collect();
        let [k] = at[..] else { continue };
        let from = {
            let s = &g.segments[k];
            if s.a == n { s.b } else { s.a }
        };
        match first.get(&(from, pl)).copied() {
            Some(j) if j != k && !gone.contains(&k) => {
                let s = &g.segments[j];
                let keep = if s.a == from { s.b } else { s.a };
                g.segments[j].length = g.segments[j].length.max(g.segments[k].length);
                g.pins[p].node = keep;
                for x in g.points.iter_mut().filter(|x| x.0 == n) {
                    x.0 = keep;
                }
                gone.insert(k);
            }
            Some(_) => {}
            None => {
                first.insert((from, pl), k);
            }
        }
    }
    // Several wires straight from one object to another: one path as long as the longest.
    for k in 0..g.segments.len() {
        let same =
            |a: &hl::Segment, b: &hl::Segment| (a.a, a.b) == (b.a, b.b) || (a.a, a.b) == (b.b, b.a);
        if let Some(j) = (0..k).find(|j| !gone.contains(j) && same(&g.segments[*j], &g.segments[k]))
        {
            g.segments[j].length = g.segments[j].length.max(g.segments[k].length);
            gone.insert(k);
        }
    }
    let mut k = 0;
    g.segments.retain(|_| {
        k += 1;
        !gone.contains(&(k - 1))
    });
    let mut symbols = BTreeSet::new();
    for p in &g.pins {
        let from = g.segments.iter().find_map(|s| {
            if s.a == p.node {
                Some(s.b)
            } else {
                (s.b == p.node).then_some(s.a)
            }
        });
        if let (Some(pl), Some(from)) = (p.placement, from) {
            symbols.insert((pl, p.node, from));
        }
    }
    g.symbols = symbols.into_iter().collect();
}

/// The schematic placing of one topology: rows from `top` down.
struct Placing<'a> {
    g: &'a Graph,
    drawn: Vec<f64>,
    pos: Vec<Option<[f64; 2]>>,
    via: Vec<Option<[f64; 2]>>,
    from: Vec<Option<usize>>,
    row: f64,
}

impl Placing<'_> {
    /// The way to the farthest node still to be placed, from `start`.
    fn longest(&self, start: usize) -> Vec<usize> {
        let (d, by) = hl::distances(&self.g.segments, start, &|n| self.pos[n].is_none());
        let far = d
            .iter()
            .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
            .map_or(start, |(n, _)| *n);
        hl::trace(&self.g.segments, &by, start, far)
    }

    /// The segment between two nodes of a way.
    fn between(&self, a: usize, b: usize) -> usize {
        self.g
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| (s.a, s.b) == (a, b) || (s.a, s.b) == (b, a))
            .min_by(|x, y| x.1.length.total_cmp(&y.1.length))
            .map(|(k, _)| k)
            .expect("a way follows segments")
    }

    /// Lays `way` along the current row, its first node placed already, then what branches
    /// off it: the farthest branch gets the nearest row, so a slant never crosses a row.
    fn lay(&mut self, way: &[usize]) {
        let y = self.row;
        for (i, w) in way.windows(2).enumerate() {
            let k = self.between(w[0], w[1]);
            let p = self.pos[w[0]].expect("placed");
            if i == 0 && (p[1] - y).abs() > 1e-9 {
                self.via[k] = Some([p[0] + SLANT, y]);
                self.drawn[k] = self.drawn[k].max(SLANT + LEAST);
            }
            self.pos[w[1]] = Some([p[0] + self.drawn[k], y]);
            self.from[w[1]] = Some(k);
        }
        for n in way.iter().rev() {
            loop {
                let next = self.g.segments.iter().find_map(|s| {
                    let to = if s.a == *n {
                        s.b
                    } else if s.b == *n {
                        s.a
                    } else {
                        return None;
                    };
                    self.pos[to].is_none().then_some(to)
                });
                if next.is_none() {
                    break;
                }
                self.row -= ROW;
                let way = self.longest(*n);
                self.lay(&way);
            }
        }
    }
}

/// The layout of cable drawing `cd`: its units below each other, the first on top.
pub fn layout(doc: &Document, cd: &Object) -> Layout {
    let drawn = drawn_lengths(cd);
    let offsets = crate::harness_board_segments::Adjust::of(cd).offsets;
    let mut out = Layout::default();
    let mut row = 0.0;
    for s in nb::sources(cd) {
        let Some(u) = doc.get(s.harness) else {
            continue;
        };
        let mut g = hl::graph(doc, &members(doc, &s), Some(cd.id), true);
        merge_wires(&mut g);
        let top = row;
        let longest = g.segments.iter().map(|s| s.length).fold(0.0, f64::max);
        let own = |k: usize| {
            let s = &g.segments[k];
            g.points
                .iter()
                .filter(|(n, _)| *n == s.a || *n == s.b)
                .find_map(|(n, c)| Some((*n, *drawn.get(c)?)))
        };
        let lengths: Vec<f64> = (0..g.segments.len())
            .map(|k| SHORTEST + (LONGEST - SHORTEST) * g.segments[k].length / longest.max(1e-9))
            .collect();
        let n = g.nodes.len();
        let mut p = Placing {
            drawn: lengths,
            pos: vec![None; n],
            via: vec![None; g.segments.len()],
            from: vec![None; n],
            row: top - ROW,
            g: &g,
        };
        // The user's drawn lengths belong to the segment a point is placed by, which is
        // known only once it is placed: place, take them over, place again.
        for pass in 0..2 {
            p.pos = vec![None; n];
            p.via = vec![None; g.segments.len()];
            p.row = top - ROW;
            for start in 0..n {
                if p.pos[start].is_some() || hl::degree(&g.segments, start) == 0 {
                    continue;
                }
                // The longest way through the part, from its end nearer the first node.
                let (d, _) = hl::distances(&g.segments, start, &|_| true);
                let end = d
                    .iter()
                    .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
                    .map_or(start, |(n, _)| *n);
                let far = p.longest(end);
                let first = far[0].min(far[far.len() - 1]);
                let way = if first == far[0] {
                    far
                } else {
                    far.into_iter().rev().collect()
                };
                p.pos[way[0]] = Some([MARGIN, p.row]);
                p.lay(&way);
                p.row -= ROW;
            }
            if pass == 0 {
                if (0..g.segments.len()).all(|k| own(k).is_none()) {
                    break;
                }
                for n in 0..n {
                    if let Some(k) = p.from[n]
                        && let Some(v) = g
                            .points
                            .iter()
                            .filter(|(m, _)| *m == n)
                            .find_map(|(_, c)| drawn.get(c))
                    {
                        p.drawn[k] = *v;
                    }
                }
            }
        }
        row = p.row;
        let base = out.nodes.len();
        let seg_base = out.segments.len();
        let (pos, via, from) = (p.pos, p.via, p.from);
        out.nodes
            .extend(pos.iter().map(|p| p.unwrap_or([MARGIN, top])));
        out.from
            .extend(from.iter().map(|f| f.map(|k| k + seg_base)));
        // A segment runs the way it was placed.
        for (k, s) in g.segments.iter().enumerate() {
            let mut s = s.clone();
            if from[s.a] == Some(k) {
                std::mem::swap(&mut s.a, &mut s.b);
            }
            s.a += base;
            s.b += base;
            s.via = via[k];
            out.segments.push(s);
        }
        out.pins.extend(g.pins.iter().map(|p| {
            let mut p = p.clone();
            p.node += base;
            p
        }));
        out.points
            .extend(g.points.iter().map(|(n, c)| (n + base, *c)));
        out.marks
            .extend(g.marks.iter().map(|(o, n)| (*o, n + base)));
        out.symbols
            .extend(g.symbols.iter().map(|(o, n, f)| (*o, n + base, f + base)));
        let placed: Vec<usize> = (base..out.nodes.len())
            .filter(|n| out.degree(*n) > 0)
            .collect();
        out.units.push(Unit {
            unit: u.id,
            name: u.text(hd::NAME_KEY).to_string(),
            at: [MARGIN, top - ROW / 2.0],
            right: placed
                .iter()
                .map(|n| out.nodes[*n][0])
                .fold(MARGIN, f64::max),
            nodes: placed,
        });
        row -= ROW / 2.0;
    }
    // Onto the sheet: the lowest row a row's height above its edge. Before the
    // moves, so moving one unit never shifts the others.
    let low = out.nodes.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    if low.is_finite() {
        let up = ROW - low;
        for p in &mut out.nodes {
            p[1] += up;
        }
        for v in out.segments.iter_mut().filter_map(|s| s.via.as_mut()) {
            v[1] += up;
        }
        for u in &mut out.units {
            u.at[1] += up;
        }
    }
    // HDOC-043: a moved unit or sub-unit.
    for (cp, d) in &offsets {
        let Some(n) = out.node_of(*cp) else { continue };
        let part = out.part_of(n);
        for m in &part {
            out.nodes[*m][0] += d[0];
            out.nodes[*m][1] += d[1];
        }
        for s in &mut out.segments {
            if part.contains(&s.a)
                && let Some(v) = &mut s.via
            {
                v[0] += d[0];
                v[1] += d[1];
            }
        }
        for u in &mut out.units {
            if !u.nodes.is_empty() && u.nodes.iter().all(|m| part.contains(m)) {
                u.at = [u.at[0] + d[0], u.at[1] + d[1]];
                u.right += d[0];
            }
        }
    }
    out
}

/// One automatic dimension (HDOC-014): the nodes it runs between, how far below its row it
/// stands, its value, and the object it is of.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoDim {
    pub points: [seized_geom::Point; 2],
    pub level: u32,
    pub value: f64,
    pub of: ObjectId,
}

/// A stretch of drawing `l` between two nodes where it ends, branches or changes its path.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub segments: Vec<usize>,
    pub ends: [usize; 2],
}

/// The branches of `l`: its segments in runs through nodes where nothing branches off.
pub fn branches(l: &Layout) -> Vec<Branch> {
    let mut taken = vec![false; l.segments.len()];
    let stop = |n: usize| l.degree(n) != 2;
    let mut out = Vec::new();
    let from_ends = (0..l.nodes.len()).filter(|n| stop(*n));
    // What is left after all ends are loops, begun anywhere.
    for start in from_ends.chain(0..l.nodes.len()) {
        while let Some(k) = (0..l.segments.len())
            .find(|k| !taken[*k] && (l.segments[*k].a == start || l.segments[*k].b == start))
        {
            let mut b = Branch {
                segments: Vec::new(),
                ends: [start, start],
            };
            let mut next = Some(k);
            while let Some(k) = next {
                taken[k] = true;
                b.segments.push(k);
                let s = &l.segments[k];
                b.ends[1] = if s.a == b.ends[1] { s.b } else { s.a };
                let n = b.ends[1];
                next = if stop(n) {
                    None
                } else {
                    (0..l.segments.len())
                        .find(|k| !taken[*k] && (l.segments[*k].a == n || l.segments[*k].b == n))
                };
            }
            out.push(b);
        }
    }
    out
}

/// The connector at `node` of `l`, if it is the end of one.
fn connector_at(l: &Layout, node: usize) -> Option<ObjectId> {
    l.symbols
        .iter()
        .find(|(_, n, _)| *n == node)
        .map(|(o, ..)| *o)
}

/// The automatic dimensions of cable drawing `cd` (HDOC-014), as its display set asks for
/// them, and each unit's total lengths as text.
pub fn auto_dimensions(
    doc: &Document,
    cd: &Object,
    l: &Layout,
) -> (Vec<AutoDim>, Vec<(ObjectId, String)>) {
    let set = crate::harness_display::active(doc, cd);
    let with = with_connectors(cd);
    let at_end = |n: usize, with: bool| {
        connector_at(l, n)
            .filter(|_| with)
            .map_or(0.0, |c| connector_length(doc, c))
    };
    let along = |segments: &[usize]| segments.iter().map(|k| l.segments[*k].length).sum::<f64>();
    // Where a run of segments is dimensioned: on its row, from its slant's end.
    let ends = |segments: &[usize]| -> Option<[seized_geom::Point; 2]> {
        let run = |k: usize| l.run(&l.segments[k]);
        let mut pts: Vec<seized_geom::Point> = segments
            .iter()
            .flat_map(|k| {
                let r = run(*k);
                r[r.len() - 2..].to_vec()
            })
            .collect();
        pts.sort_by(|a, b| a.x.total_cmp(&b.x));
        Some([*pts.first()?, *pts.last()?])
    };
    let mut out = Vec::new();
    let mut push = |segments: &[usize], level: u32, value: f64, of: ObjectId| {
        if let Some(points) = ends(segments) {
            out.push(AutoDim {
                points,
                level,
                value,
                of,
            });
        }
    };
    let branches = branches(l);
    if set.flag("auto.branches") {
        for b in &branches {
            let value = along(&b.segments) + at_end(b.ends[0], with) + at_end(b.ends[1], with);
            push(&b.segments, 1, value, l.segments[b.segments[0]].source);
        }
    }
    if set.flag("auto.exposed") {
        // HDOC-057: the wire between the cable's end and its connector.
        for (k, s) in l.segments.iter().enumerate() {
            let wire = doc
                .get(s.source)
                .is_some_and(|o| o.text(hd::PATH_KIND_KEY) == "wire");
            if wire && !crate::harness_routing::routed(doc.get(s.source).expect("found")).is_empty()
            {
                push(&[k], 2, s.length, s.source);
            }
        }
    }
    if set.flag("auto.cables") {
        let mut of: BTreeMap<ObjectId, Vec<usize>> = BTreeMap::new();
        for (k, s) in l.segments.iter().enumerate() {
            if doc
                .get(s.source)
                .is_some_and(|o| o.text(hd::PATH_KIND_KEY) == "cable")
            {
                of.entry(s.source).or_default().push(k);
            }
        }
        for (c, segments) in of {
            push(&segments, 2, along(&segments), c);
        }
    }
    if set.flag("auto.protections") {
        for (p, segments) in crate::harness_drawing::protections(doc, l, &sources_documents(cd)) {
            push(&segments, 3, along(&segments), p);
        }
    }
    if set.flag("auto.marks") {
        // A chain along each branch from its left end: every mark from the one before.
        let half = |m: ObjectId| match set.text("auto.attach").as_str() {
            "Left edge" => -crate::harness_drawing::mark_width(doc, m, &set) / 2.0,
            "Right edge" => crate::harness_drawing::mark_width(doc, m, &set) / 2.0,
            _ => 0.0,
        };
        for b in &branches {
            let mut way = b.segments.clone();
            let mut at = b.ends[0];
            if l.nodes[b.ends[1]][0] < l.nodes[at][0] {
                way.reverse();
                at = b.ends[1];
            }
            let mut value = at_end(at, with);
            let mut run = Vec::new();
            let mut left = 0.0;
            for k in way {
                let s = &l.segments[k];
                at = if s.a == at { s.b } else { s.a };
                value += s.length;
                run.push(k);
                let Some((m, _)) = l.marks.iter().find(|(_, n)| *n == at) else {
                    continue;
                };
                let edge = half(*m);
                if let Some(mut points) = ends(&run) {
                    points[0].x += left;
                    points[1].x += edge;
                    out.push(AutoDim {
                        points,
                        level: 4,
                        value: value + edge - left,
                        of: *m,
                    });
                }
                (value, left) = (0.0, edge);
                run.clear();
            }
        }
    }
    // The longest way through each unit, with or without the connectors at its ends.
    let mut totals = Vec::new();
    for u in &l.units {
        let longest = |with: bool| {
            u.nodes
                .iter()
                .flat_map(|a| {
                    let (d, _) = l.distances(*a, &|_| true);
                    d.into_iter()
                        .map(|(b, d)| d + at_end(*a, with) + at_end(b, with))
                        .collect::<Vec<_>>()
                })
                .fold(0.0, f64::max)
        };
        let mut text = Vec::new();
        if set.flag("auto.total") {
            text.push(format!("Total: {} mm", mm(longest(with))));
        }
        if set.flag("auto.total_other") {
            text.push(format!(
                "{}: {} mm",
                if with {
                    "Without connectors"
                } else {
                    "With connectors"
                },
                mm(longest(!with))
            ));
        }
        if !text.is_empty() {
            totals.push((u.unit, text.join("\n")));
        }
    }
    (out, totals)
}

fn sources_documents(cd: &Object) -> Vec<ObjectId> {
    nb::sources(cd)
        .iter()
        .map(|s| s.document)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(crate) fn mm(v: f64) -> String {
    format!("{}", (v * 10.0).round() / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::ItemType;
    use crate::harness_nailboard::tests::document;
    use crate::harness_paths::{self as hpa, Draft, End, PathKind};
    use crate::harness_project::DocKind;
    use seized_geom::harness_path::Interpolation;

    /// Connectors X1 (part C, 20 mm deep) and X2 (part D, 15 mm deep) wired through one
    /// control point, the wire in cable unit CU1, and a cable drawing of it, updated.
    fn drawing() -> (Document, ObjectId, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(rid);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut pins = Vec::new();
        for (n, depth) in [("C", 20.0), ("D", 15.0)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props.insert_raw(
                crate::harness_library::TYPE_KEY,
                0,
                Value::Text(ItemType::Connector.key().into()),
            );
            p.props
                .insert_raw(CONNECTOR_LENGTH_KEY, 0, Value::Dec(depth));
            let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
            pin.parent = Some(p.id);
            pin.props.insert_raw(
                crate::harness_pins::DESIGNATION_KEY,
                0,
                Value::Text("1".into()),
            );
            pins.push(pin.id);
            doc.insert(p);
            doc.insert(pin);
        }
        let ws = document(&mut doc, DocKind::Workspace);
        let (x1, c) = hd::new_placement(ws, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) =
            hd::new_placement(ws, "D", "", ItemType::Connector, "X2", [300.0, 400.0, 0.0]);
        apply_raw(&mut doc, vec![c, c2]);
        let mut d = Draft::new(PathKind::Wire, Interpolation::RoundedCorners);
        d.start = Some(End::Pin {
            placement: x1,
            pin: pins[0],
        });
        d.points = vec![[300.0, 0.0, 0.0]];
        let (w, cs) = hpa::finish(
            &doc,
            ws,
            &d,
            End::Pin {
                placement: x2,
                pin: pins[1],
            },
            None,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let (u, cs) = crate::harness_cable_units::ensure(&doc, ws, "CU1");
        apply_raw(&mut doc, cs);
        let c = crate::harness_cable_units::add(&doc, ws, u, &[w]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cd = document(&mut doc, DocKind::CableDrawing);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(rid);
        let pid = page.id;
        doc.insert(page);
        let c = nb::set_sources(
            &doc,
            doc.get(cd).unwrap(),
            &[Source {
                document: ws,
                harness: u,
            }],
        )
        .unwrap();
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(cd, nb::PAGE_KEY, Value::Text(pid.0.to_string())),
            ],
        );
        update_cd(&mut doc, cd);
        (doc, cd, pid, w)
    }

    fn update_cd(doc: &mut Document, cd: ObjectId) {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let cs = nb::update(doc, doc.get(cd).unwrap(), &settings, 0).unwrap();
        apply_raw(doc, cs);
    }

    fn value(doc: &Document, page: ObjectId) -> f64 {
        crate::graphics::elements(doc, page)
            .into_iter()
            .find(|e| e.text(crate::harness_display::ROLE_KEY) == "auto_dimension")
            .and_then(|e| e.text(crate::dimension::MANUAL_KEY).parse().ok())
            .unwrap()
    }

    #[test]
    fn dragging_a_control_point_leaves_the_auto_dimensions_and_the_mode_adds_the_connectors() {
        // T10.72 AC: dragging a cable drawing control point leaves the auto dimension values
        // unchanged; switching the connector mode to "without" changes the dimensions by the
        // connector lengths.
        let (mut doc, cd, page, w) = drawing();
        let true_length = crate::harness_routing::length(&doc, doc.get(w).unwrap());
        assert!(!nb::outdated(&doc, doc.get(cd).unwrap()));
        let with = value(&doc, page);
        assert!(
            (with - (true_length + 20.0 + 15.0)).abs() < 0.06,
            "{with} {true_length}"
        );
        // Drag the control point on the sheet.
        let cp = crate::graphics::elements(&doc, page)
            .into_iter()
            .find(|e| e.text(crate::harness_display::ROLE_KEY) == "control_point")
            .unwrap();
        let moved =
            crate::graphics::shape_of(cp)
                .unwrap()
                .transform(&seized_geom::Transform::translate(seized_geom::pt(
                    40.0, 25.0,
                )));
        let c = crate::graphics::set_shape(cp.id, moved);
        apply_raw(&mut doc, vec![c]);
        assert_eq!(value(&doc, page), with);
        update_cd(&mut doc, cd);
        assert_eq!(value(&doc, page), with);
        // Without connectors: the connectors' 35 mm fewer.
        apply_raw(
            &mut doc,
            vec![Change::set(cd, MODE_KEY, Value::Text("without".into()))],
        );
        update_cd(&mut doc, cd);
        assert!((with - value(&doc, page) - 35.0).abs() < 0.11);
        // A nailboard's harness is no cable drawing source.
        let ws = doc.get(w).unwrap().parent.unwrap();
        assert!(
            check_sources(
                &doc,
                &[Source {
                    document: ws,
                    harness: w
                }]
            )
            .is_err()
        );
        assert_eq!(offered(&doc, doc.get(cd).unwrap()).len(), 0, "CU1 is taken");
    }
}
