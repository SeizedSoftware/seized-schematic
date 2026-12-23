//! Nailboards (T10.12, ADR-0158; spec HDOC-001, HDOC-003, HDOC-008, HDOC-031): a 2D document
//! of the harness project owning a 1:1 graphics page; its sources (harnesses of one kind of
//! 3D document); the harness topology flattened with true segment lengths and directions
//! from the best-fit plane; the generated page content with its source signature; and the
//! nailboard's own bending radii, never below the original.

use std::collections::BTreeMap;

use seized_geom::view3d::{Vec3, v3};
use seized_geom::{Dim, DimKind, Point, Shape};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_project::{self as hpj, DocKind};
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::value::{Lang, MlText, Value};

/// The nailboard's page (ADR-0158).
pub const PAGE_KEY: &str = "harness_nailboard.page";
/// Its sources: `document-id harness-id` per line (HDOC-003).
pub const SOURCES_KEY: &str = "harness_nailboard.sources";
/// The signature of the sources when last derived (ADR-0158).
pub const SIGNATURE_KEY: &str = "harness_nailboard.signature";
/// When it was last derived (HDOC-003's Last drawing update).
pub const UPDATED_KEY: &str = "harness_nailboard.updated";
/// The nailboard's own bending radii: `control-point-id radius` per line (HDOC-031).
pub const RADII_KEY: &str = "harness_nailboard.radii";
/// A generated page element's source object (ADR-0158).
pub const OF_KEY: &str = "nailboard_of";
/// The margin round the drawing, mm.
const MARGIN: f64 = 20.0;
/// The size of drawn control points and pins, mm.
const POINT_RADIUS: f64 = 2.0;
const PIN_RADIUS: f64 = 3.0;
/// How far dimensions stand off their segment, mm.
const DIM_OFFSET: f64 = 8.0;
/// How far stacked decorations stand apart, mm (HDOC-016).
const DECORATION_STEP: f64 = 5.0;
/// Half the length of a gap's strokes across its segment, mm (HDOC-046).
const GAP_STROKE: f64 = 4.0;

/// One source: a harness and its 3D document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    pub document: ObjectId,
    pub harness: ObjectId,
}

pub fn sources(nb: &Object) -> Vec<Source> {
    nb.text(SOURCES_KEY)
        .lines()
        .filter_map(|l| {
            let (d, h) = l.trim().split_once(' ')?;
            Some(Source {
                document: ObjectId::parse(d)?,
                harness: ObjectId::parse(h)?,
            })
        })
        .collect()
}

/// The objects of `sources`' harnesses with their accessories, each once, by id: what a
/// drawing's tables and a report count.
pub fn source_objects<'d>(doc: &'d Document, sources: &[Source]) -> Vec<&'d Object> {
    let mut out: Vec<&Object> = Vec::new();
    for s in sources {
        for m in hg::members(doc, s.document, s.harness) {
            if let Some(o) = doc.get(m) {
                out.push(o);
                out.extend(crate::harness_accessories::of_host(doc, s.document, m));
            }
        }
    }
    out.sort_by_key(|o| o.id);
    out.dedup_by_key(|o| o.id);
    out
}

fn sources_text(s: &[Source]) -> String {
    s.iter()
        .map(|x| format!("{} {}", x.document.0, x.harness.0))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The kind of 3D document `document` is, if it is one.
fn kind_of(doc: &Document, document: ObjectId) -> Option<DocKind> {
    doc.get(document).and_then(hpj::kind).filter(|k| k.is_3d())
}

/// The harnesses nailboard `nb` may add (HDOC-003): those of 3D documents of the kind its
/// sources have (any kind while it has none), not yet sources.
pub fn offered(doc: &Document, nb: &Object) -> Vec<Source> {
    if is_cable_drawing(nb) {
        return crate::harness_cable_drawing::offered(doc, nb);
    }
    let have = sources(nb);
    let kind = have.first().and_then(|s| kind_of(doc, s.document));
    let mut out = Vec::new();
    for d in doc.of_class(hpj::DOCUMENT_CLASS) {
        let Some(k) = kind_of(doc, d.id) else {
            continue;
        };
        if kind.is_some_and(|want| want != k) {
            continue;
        }
        for h in hg::harnesses(doc, d.id) {
            let s = Source {
                document: d.id,
                harness: h.id,
            };
            if !have.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// The change setting nailboard `nb`'s sources to `want` (HDOC-003): refused when they mix
/// workspace and workdesk harnesses.
pub fn set_sources(doc: &Document, nb: &Object, want: &[Source]) -> Result<Change, String> {
    if is_cable_drawing(nb) {
        crate::harness_cable_drawing::check_sources(doc, want)?;
        return Ok(Change::set(
            nb.id,
            SOURCES_KEY,
            Value::Text(sources_text(want)),
        ));
    }
    let mut kinds: Vec<DocKind> = want
        .iter()
        .map(|s| kind_of(doc, s.document).ok_or("A source is no workspace or workdesk"))
        .collect::<Result<_, _>>()?;
    kinds.dedup();
    if kinds.len() > 1 {
        return Err("A nailboard takes workspace or workdesk harnesses, not both".into());
    }
    Ok(Change::set(
        nb.id,
        SOURCES_KEY,
        Value::Text(sources_text(want)),
    ))
}

/// The nailboard topology flattened (ADR-0158).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// Node positions on the board, mm.
    pub nodes: Vec<[f64; 2]>,
    pub segments: Vec<Segment>,
    /// Wire ends: the node and their label (`X1:2`).
    pub pins: Vec<(usize, String)>,
    /// Bundle control points: the node and the control point's id.
    pub points: Vec<(usize, ObjectId)>,
    /// Where each connectable object's symbol goes (HPRT-042): the placement, the node its
    /// longest wire ends at, and the node that wire comes from.
    pub symbols: Vec<(ObjectId, usize, usize)>,
    /// The shrunk segments (HDOC-046): their two nodes, the shrink, and the length drawn.
    pub gaps: Vec<(usize, usize, crate::harness_board_segments::Shrink, f64)>,
}

/// One segment of the board: two nodes, its true length and the path it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub a: usize,
    pub b: usize,
    pub length: f64,
    pub source: ObjectId,
}

/// The members of `sources` that are paths of `kind`.
fn paths<'a>(doc: &'a Document, sources: &[Source], kind: &str) -> Vec<&'a Object> {
    sources
        .iter()
        .flat_map(|s| hg::members(doc, s.document, s.harness))
        .filter_map(|m| doc.get(m))
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == kind)
        .collect()
}

/// The unit normal of the best-fit plane through `pts` (the direction of least spread),
/// with the two in-plane axes, largest spread first.
fn best_fit(pts: &[Vec3]) -> (Vec3, Vec3, Vec3) {
    let n = pts.len().max(1) as f64;
    let c = pts.iter().fold(v3(0.0, 0.0, 0.0), |a, p| a + *p) * (1.0 / n);
    let mut m = [[0.0f64; 3]; 3];
    for p in pts {
        let d = [p.x - c.x, p.y - c.y, p.z - c.z];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += d[i] * d[j];
            }
        }
    }
    // Jacobi rotations on the symmetric covariance.
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let (mut p, mut q, mut big) = (0, 1, 0.0);
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if m[i][j].abs() > big {
                (p, q, big) = (i, j, m[i][j].abs());
            }
        }
        if big < 1e-12 {
            break;
        }
        let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
        let t = if theta == 0.0 {
            1.0
        } else {
            theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt())
        };
        let cs = 1.0 / (t * t + 1.0).sqrt();
        let sn = t * cs;
        // Columns p and q, then rows p and q.
        for row in &mut m {
            let (mkp, mkq) = (row[p], row[q]);
            row[p] = cs * mkp - sn * mkq;
            row[q] = sn * mkp + cs * mkq;
        }
        let (rp, rq) = (m[p], m[q]);
        m[p] = std::array::from_fn(|k| cs * rp[k] - sn * rq[k]);
        m[q] = std::array::from_fn(|k| sn * rp[k] + cs * rq[k]);
        for row in &mut v {
            let (vp, vq) = (row[p], row[q]);
            row[p] = cs * vp - sn * vq;
            row[q] = sn * vp + cs * vq;
        }
    }
    let mut ev: Vec<(f64, Vec3)> = (0..3)
        .map(|k| (m[k][k], v3(v[0][k], v[1][k], v[2][k]).normalized()))
        .collect();
    ev.sort_by(|a, b| b.0.total_cmp(&a.0));
    (ev[2].1, ev[0].1, ev[1].1)
}

/// The harness topology of `sources` flattened at 1:1 (ADR-0158): bundle points as nodes
/// joined within the connection threshold, segments with their true lengths, directions
/// from the best-fit plane (a workdesk's XY as is); wires through no bundle are segments of
/// their own; wire ends are pins at the nearest node, or nodes of their own beyond it. The
/// board's own edits `adjust` (T10.65) then turn segments, shorten shrunk ones and shift
/// moved parts.
pub fn flatten(
    doc: &Document,
    sources: &[Source],
    adjust: &crate::harness_board_segments::Adjust,
) -> Layout {
    let tol = hr::DEFAULT_THRESHOLD;
    let mut nodes3: Vec<Vec3> = Vec::new();
    let node = |p: Vec3, nodes3: &mut Vec<Vec3>| -> usize {
        match nodes3.iter().position(|n| (*n - p).length() <= tol) {
            Some(i) => i,
            None => {
                nodes3.push(p);
                nodes3.len() - 1
            }
        }
    };
    let mut edges: Vec<(usize, usize, f64, ObjectId)> = Vec::new();
    let mut points = Vec::new();
    for b in paths(doc, sources, "bundle") {
        let pts = hpa::points(doc, b);
        let ids: Vec<usize> = pts.iter().map(|p| node(p.at, &mut nodes3)).collect();
        let cps = hpa::control_points(doc, b.id);
        for (k, c) in cps.iter().enumerate() {
            // Point k + 1 of the path is control point k: the start is point 0.
            if let Some(n) = ids.get(k + 1) {
                points.push((*n, c.id));
            }
        }
        let r = b
            .get(hpa::RADIUS_KEY)
            .and_then(Value::as_dec)
            .unwrap_or(0.0);
        for (k, w) in ids.windows(2).enumerate() {
            if w[0] != w[1] {
                let len = seized_geom::harness_path::span_length(
                    &pts,
                    hpa::interpolation(b),
                    r,
                    k,
                    k + 1,
                );
                edges.push((w[0], w[1], len, b.id));
            }
        }
    }
    let mut pins = Vec::new();
    // Per placement: its longest wire's end node, where that wire comes from, its length.
    let mut longest: std::collections::BTreeMap<ObjectId, (usize, Option<usize>, f64)> =
        std::collections::BTreeMap::new();
    for w in paths(doc, sources, "wire") {
        let routed = !hr::routed(w).is_empty();
        let mut ends = Vec::new();
        let mut at_pin: Vec<(ObjectId, usize, Option<usize>)> = Vec::new();
        for side in [EndSide::A, EndSide::B] {
            let e = hpa::end(w, side);
            let Some(p) = hpa::end_position(doc, e).map(|p| v3(p[0], p[1], p[2])) else {
                continue;
            };
            let label = match e {
                End::Pin { placement, pin } => {
                    let pl = doc.get(placement);
                    let name = pl.map(|x| x.text(hd::NAME_KEY)).unwrap_or("");
                    let pin = doc
                        .get(pin)
                        .map(|x| x.text(crate::harness_pins::DESIGNATION_KEY))
                        .unwrap_or("");
                    format!("{name}:{pin}")
                }
                End::Aux(a) => doc
                    .get(a)
                    .map(|x| x.text(hd::NAME_KEY).to_string())
                    .unwrap_or_default(),
                End::Free(_) => String::new(),
            };
            let near = nodes3
                .iter()
                .enumerate()
                .min_by(|a, b| (*a.1 - p).length().total_cmp(&(*b.1 - p).length()))
                .map(|(i, n)| (i, (*n - p).length()));
            let n = match near {
                Some((i, d)) if d <= tol => i,
                Some((i, d)) if routed => {
                    // The wire leaves its bundle's nearest point for its pin.
                    nodes3.push(p);
                    let n = nodes3.len() - 1;
                    edges.push((i, n, d, w.id));
                    if let End::Pin { placement, .. } = e {
                        at_pin.push((placement, n, Some(i)));
                    }
                    pins.push((n, label));
                    ends.push(n);
                    continue;
                }
                _ => node(p, &mut nodes3),
            };
            if let End::Pin { placement, .. } = e {
                at_pin.push((placement, n, None));
            }
            pins.push((n, label));
            ends.push(n);
        }
        let len = hr::raw_length(doc, w);
        for (pl, n, from) in at_pin {
            // Unless it leaves a bundle, the wire comes from its other end.
            let from = from.or_else(|| ends.iter().copied().find(|x| *x != n));
            if longest.get(&pl).is_none_or(|l| len > l.2) {
                longest.insert(pl, (n, from, len));
            }
        }
        if !routed && let [a, b] = ends[..] {
            edges.push((a, b, hr::raw_length(doc, w), w.id));
        }
    }
    // Directions: the best-fit plane, or a workdesk's XY.
    let workdesk = sources
        .first()
        .is_some_and(|s| kind_of(doc, s.document) == Some(DocKind::Workdesk));
    let (_, u, v) = if workdesk {
        (v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))
    } else {
        best_fit(&nodes3)
    };
    let cp_of: BTreeMap<usize, ObjectId> = points.iter().map(|(n, c)| (*n, *c)).collect();
    let mut gaps = Vec::new();
    let mut component: Vec<usize> = vec![usize::MAX; nodes3.len()];
    let mut pos: Vec<Option<[f64; 2]>> = vec![None; nodes3.len()];
    let mut origin_x = 0.0;
    for start in 0..nodes3.len() {
        if pos[start].is_some() {
            continue;
        }
        // A new component, beside the ones before.
        pos[start] = Some([origin_x, 0.0]);
        component[start] = start;
        let mut queue = std::collections::VecDeque::from([start]);
        let mut max_x: f64 = origin_x;
        while let Some(a) = queue.pop_front() {
            let pa = pos[a].expect("placed");
            for (x, y, len, _) in &edges {
                let (from, to) = if *x == a {
                    (*x, *y)
                } else if *y == a {
                    (*y, *x)
                } else {
                    continue;
                };
                if pos[to].is_some() {
                    continue;
                }
                let d = nodes3[to] - nodes3[from];
                let (du, dv) = (d.dot(u), d.dot(v));
                let l2 = (du * du + dv * dv).sqrt();
                // HDOC-043: a moved segment points where it was moved to.
                let dir = match cp_of.get(&to).and_then(|c| adjust.angles.get(c)) {
                    Some(a) => [a.to_radians().cos(), a.to_radians().sin()],
                    None if l2 < 1e-9 => [1.0, 0.0],
                    None => [du / l2, dv / l2],
                };
                // HDOC-046: a shrunk segment is drawn shorter.
                let shrink = cp_of
                    .get(&from)
                    .zip(cp_of.get(&to))
                    .and_then(|(a, b)| adjust.shrink_between(*a, *b));
                let len = match shrink {
                    Some(s) => {
                        gaps.push((from, to, s.clone(), len - s.shrinking));
                        len - s.shrinking
                    }
                    None => *len,
                };
                let p = [pa[0] + dir[0] * len, pa[1] + dir[1] * len];
                component[to] = start;
                max_x = max_x.max(p[0]);
                pos[to] = Some(p);
                queue.push_back(to);
            }
        }
        origin_x = max_x + 2.0 * MARGIN;
    }
    let mut nodes: Vec<[f64; 2]> = pos.into_iter().map(|p| p.unwrap_or([0.0; 2])).collect();
    // Onto the sheet: the lower left corner at the margin.
    let min_x = nodes.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let min_y = nodes.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    if min_x.is_finite() {
        for p in &mut nodes {
            p[0] += MARGIN - min_x;
            p[1] += MARGIN - min_y;
        }
    }
    // HDOC-043: a moved harness or sub-harness, after the placing on the sheet, so moving
    // one part never shifts the others.
    for (cp, d) in &adjust.offsets {
        let Some(c) = points
            .iter()
            .find(|(_, x)| x == cp)
            .map(|(n, _)| component[*n])
        else {
            continue;
        };
        for (n, p) in nodes.iter_mut().enumerate() {
            if component[n] == c {
                p[0] += d[0];
                p[1] += d[1];
            }
        }
    }
    Layout {
        nodes,
        segments: edges
            .into_iter()
            .map(|(a, b, length, source)| Segment {
                a,
                b,
                length,
                source,
            })
            .collect(),
        pins,
        points,
        symbols: longest
            .into_iter()
            .filter_map(|(pl, (n, from, _))| Some((pl, n, from?)))
            .collect(),
        gaps,
    }
}

/// The signature of `sources` (ADR-0158): what the derivation reads, hashed.
pub fn signature(doc: &Document, sources: &[Source]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // The source alone: the board's own edits do not make it out of date.
    let l = flatten(
        doc,
        sources,
        &crate::harness_board_segments::Adjust::default(),
    );
    for p in &l.nodes {
        p.map(f64::to_bits).hash(&mut h);
    }
    for s in &l.segments {
        (s.a, s.b, s.length.to_bits(), s.source).hash(&mut h);
    }
    l.pins.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Whether nailboard `nb` is out of date (HDOC-003): its sources changed since it was
/// derived.
pub fn outdated(doc: &Document, nb: &Object) -> bool {
    nb.text(SIGNATURE_KEY) != current_signature(doc, nb)
}

/// The signature drawing `nb`'s sources have now.
pub fn current_signature(doc: &Document, nb: &Object) -> String {
    if is_cable_drawing(nb) {
        crate::harness_cable_drawing::signature(doc, &sources(nb))
    } else {
        signature(doc, &sources(nb))
    }
}

/// Whether 2D document `o` is a cable drawing (T10.72): its own layout, the rest shared.
pub fn is_cable_drawing(o: &Object) -> bool {
    hpj::kind(o) == Some(DocKind::CableDrawing)
}

fn pt(p: [f64; 2]) -> Point {
    seized_geom::pt(p[0], p[1])
}

/// [`tagged`] with its role (T10.70) and the display set's style for it; a value the
/// element has already (the radius check's red) stays.
fn tagged_as(
    c: Change,
    of: ObjectId,
    role: &str,
    set: &crate::harness_display::DisplaySet,
) -> Change {
    match tagged(c, of) {
        Change::Insert(mut o) => {
            o.props.insert_raw(
                crate::harness_display::ROLE_KEY,
                0,
                Value::Text(role.into()),
            );
            for (k, v) in crate::harness_display::style(set, role) {
                if o.get(k).is_none() {
                    o.props.insert_raw(k, 0, v);
                }
            }
            Change::Insert(o)
        }
        other => other,
    }
}

fn tagged(c: Change, of: ObjectId) -> Change {
    match c {
        Change::Insert(mut o) => {
            o.props.insert_raw(OF_KEY, 0, Value::Text(of.0.to_string()));
            Change::Insert(o)
        }
        other => other,
    }
}

/// Update (ADR-0158): the changes replacing nailboard `nb`'s generated page content with
/// the current derivation, its signature and time stamped.
pub fn update(
    doc: &Document,
    nb: &Object,
    settings: &crate::settings::Settings,
    now: i64,
) -> Result<Vec<Change>, String> {
    if is_cable_drawing(nb) {
        return crate::harness_cable_drawing::update(doc, nb, settings, now);
    }
    let page = ObjectId::parse(nb.text(PAGE_KEY)).ok_or("The nailboard has no page")?;
    doc.get(page).ok_or("The nailboard's page is gone")?;
    let src = sources(nb);
    let l = flatten(doc, &src, &crate::harness_board_segments::Adjust::of(nb));
    // HDOC-050: what the user hid, made unselectable or highlighted stays so.
    let kept = crate::harness_board::kept_states(doc, page);
    // HDOC-018: the drawing's display set, and what avoids it keeps its look.
    let set = crate::harness_display::active(doc, nb);
    let avoided = crate::harness_display::avoided(doc, page);
    let mut out: Vec<Change> = doc
        .children(page)
        .filter(|o| !o.text(OF_KEY).is_empty())
        .map(|o| Change::Remove(o.id))
        .collect();
    // HDOC-038: with the check on, segments at an undersized bend red and dashed.
    let undersized: Vec<usize> = if crate::harness_board_segments::checking(nb) {
        let bad = crate::harness_board_segments::undersized(doc, nb);
        l.points
            .iter()
            .filter(|(_, cp)| bad.contains(cp))
            .map(|(n, _)| *n)
            .collect()
    } else {
        Vec::new()
    };
    for s in &l.segments {
        let (a, b) = (l.nodes[s.a], l.nodes[s.b]);
        let (_, mut c) = crate::graphics::new_element(page, Shape::Line { a: pt(a), b: pt(b) });
        if (undersized.contains(&s.a) || undersized.contains(&s.b))
            && let Change::Insert(o) = &mut c
        {
            use crate::harness_board_segments as bs;
            o.props
                .insert_raw(crate::format::COLOR_KEY, 0, Value::Int(bs::CHECK_COLOR));
            o.props.insert_raw(
                crate::format::LINE_TYPE_KEY,
                0,
                Value::Int(bs::CHECK_LINE_TYPE),
            );
        }
        out.push(tagged_as(c, s.source, "segment", &set));
        let dim = Dim {
            kind: DimKind::Aligned,
            chain: Default::default(),
            points: vec![pt(a), pt(b)],
            angle: (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees(),
            offset: DIM_OFFSET,
            radius: 0.0,
            value_at: None,
        };
        let (_, c) = crate::dimension::new_dimension(page, dim, settings);
        out.push(tagged_as(c, s.source, "dimension", &set));
    }
    // HDOC-012: control points as large as the set says. Not shown, they are drawn with no
    // size rather than hidden: what is bound to them reads their place, and the user's own
    // Hide stays the user's.
    let cp_radius = match set.number("control_point.size") {
        _ if !set.flag("control_point.show") => 0.0,
        r if r > 0.0 => r,
        _ => POINT_RADIUS,
    };
    for (n, cp) in &l.points {
        let (_, c) = crate::graphics::new_element(
            page,
            Shape::Circle {
                center: pt(l.nodes[*n]),
                radius: cp_radius,
            },
        );
        out.push(tagged_as(c, *cp, "control_point", &set));
    }
    let pin_radius = match set.number("pin.size") {
        r if r > 0.0 => r,
        _ => PIN_RADIUS,
    };
    for (n, label) in &l.pins {
        let at = l.nodes[*n];
        let (_, c) = crate::graphics::new_element(
            page,
            Shape::Circle {
                center: pt(at),
                radius: pin_radius,
            },
        );
        out.push(tagged_as(c, nb.id, "pin", &set));
        let (_, c) = crate::text::new_text(
            page,
            pt([at[0] + pin_radius + 1.0, at[1] + pin_radius + 1.0]),
            [(
                crate::text::CONTENT_KEY,
                Value::MlText(MlText::single(Lang::new("en"), label)),
            )],
        );
        out.push(tagged_as(c, nb.id, "pin_label", &set));
    }
    // HPRT-042: each connectable object's symbol from its part's 2D window, its connecting
    // point on the longest wire's end, turned to the direction that wire comes in.
    // HDOC-013: unless the set leaves connectable object symbols out.
    let symbols: &[(ObjectId, usize, usize)] = if set.flag("connectable_symbol.place") {
        &l.symbols
    } else {
        &[]
    };
    for (pl, n, from) in symbols {
        let Some(part) = doc.get(*pl).and_then(|o| {
            crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
        }) else {
            continue;
        };
        let (a, b) = (l.nodes[*from], l.nodes[*n]);
        let dir = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
        for s in crate::harness_window2d::symbol_shapes(doc, part.id, pt(b), dir) {
            let (_, c) = crate::graphics::new_element(page, s);
            out.push(tagged_as(c, *pl, "symbol", &set));
        }
    }
    // HDOC-016: the set's connector decorations beside each connector whose conditions
    // hold, stacked per orientation, the highest priority nearest.
    if set.decorations.contains_key("connector") {
        let fmt = crate::value::DisplayFormat::from_settings(settings, Lang::new("en"));
        let project = doc
            .of_class(crate::props::class::PROJECT)
            .find(|o| o.parent.is_none());
        for (pl, n, _) in &l.symbols {
            let Some(o) = doc.get(*pl) else { continue };
            let env = crate::formula::Env {
                doc,
                object: Some(o),
                part: crate::part_reference::stored(
                    doc,
                    o.text(hd::PART_KEY),
                    o.text(hd::VARIANT_KEY),
                ),
                document: o.parent.and_then(|d| doc.get(d)),
                project,
                format: &fmt,
            };
            let at = l.nodes[*n];
            let mut stacked: BTreeMap<crate::harness_display::Orientation, usize> = BTreeMap::new();
            for (d, text) in set.decorate("connector", &env) {
                let k = stacked.entry(d.orientation).or_insert(0);
                let (dx, dy) = d.orientation.direction();
                let off = d.margin + DECORATION_STEP * *k as f64;
                *k += 1;
                let (_, c) = crate::text::new_text(
                    page,
                    pt([at[0] + dx * off, at[1] + dy * off]),
                    [
                        (crate::text::CONTENT_KEY, Value::Text(text)),
                        (crate::format::COLOR_KEY, Value::Int(d.color)),
                    ],
                );
                out.push(tagged_as(c, *pl, "decoration", &set));
            }
        }
    }
    // HDOC-046: each gap as two strokes across its segment, the gap length apart, with its
    // label.
    for (a, b, s, drawn) in &l.gaps {
        let (pa, pb) = (l.nodes[*a], l.nodes[*b]);
        let len = ((pb[0] - pa[0]).powi(2) + (pb[1] - pa[1]).powi(2))
            .sqrt()
            .max(1e-9);
        let d = [(pb[0] - pa[0]) / len, (pb[1] - pa[1]) / len];
        let n = [-d[1], d[0]];
        let mid = [(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0];
        let half = (s.gap / 2.0).min(len / 2.0);
        for k in [-half, half] {
            let c = [mid[0] + d[0] * k, mid[1] + d[1] * k];
            let shape = Shape::Line {
                a: pt([c[0] - n[0] * GAP_STROKE, c[1] - n[1] * GAP_STROKE]),
                b: pt([c[0] + n[0] * GAP_STROKE, c[1] + n[1] * GAP_STROKE]),
            };
            let (_, ch) = crate::graphics::new_element(page, shape);
            out.push(tagged_as(ch, nb.id, "gap", &set));
        }
        if let Some(text) = s.label.text(s, *drawn) {
            let at = [
                mid[0] + n[0] * (GAP_STROKE + 2.0),
                mid[1] + n[1] * (GAP_STROKE + 2.0),
            ];
            let (_, ch) = crate::text::new_text(
                page,
                pt(at),
                [(
                    crate::text::CONTENT_KEY,
                    Value::MlText(MlText::single(Lang::new("en"), &text)),
                )],
            );
            out.push(tagged(ch, nb.id));
        }
    }
    // HDOC-032, HDOC-050: board dimensions measured again; HDOC-035: spider diagrams drawn
    // again (their old lines went with the derived content).
    out.extend(crate::harness_board_dims::refresh_dimensions(doc, page, &l));
    // HDOC-034: the raster drawn again (its old drawing went with the derived content).
    if let Some(r) = crate::harness_board_raster::of_board(doc, nb.id) {
        out.extend(crate::harness_board_raster::draw(
            page,
            r.id,
            &crate::harness_board_raster::Raster::of(r),
        ));
    }
    // HDOC-050: board tables filled again from the harnesses.
    out.extend(crate::harness_board_tables::refresh(doc, nb, page));
    out.extend(crate::harness_board_dims::draw_spiders(
        doc, nb.id, page, false,
    ));
    // HDOC-024, HDOC-040: what is bound to a control point follows it; fan points are drawn
    // at theirs. The old fan lines went with the other derived content above.
    let positions: BTreeMap<ObjectId, seized_geom::Point> = l
        .points
        .iter()
        .map(|(n, cp)| (*cp, pt(l.nodes[*n])))
        .collect();
    out.extend(crate::harness_board_bound::follow(doc, page, &positions));
    out.extend(
        crate::harness_board_bound::draw_fans(doc, nb.id, page, &positions)
            .into_iter()
            .filter(|c| !matches!(c, Change::Remove(_))),
    );
    // Each new element's slot, counted in the order they are made, which is their drawing
    // order.
    let new_slots: BTreeMap<ObjectId, crate::harness_display::Slot> =
        crate::harness_display::slots(out.iter().filter_map(|c| match c {
            Change::Insert(o) => Some(o),
            _ => None,
        }))
        .into_iter()
        .collect();
    for c in &mut out {
        let Change::Insert(o) = c else { continue };
        let Some(src) = crate::harness_board::source_of(o) else {
            continue;
        };
        if let Some(states) = kept.get(&src) {
            for k in states {
                o.props.insert_raw(k, 0, Value::Bool(true));
            }
        }
        if let Some(keep) = new_slots.get(&o.id).and_then(|slot| avoided.get(slot)) {
            for (k, v) in keep {
                o.props.insert_raw(k, 0, v.clone());
            }
        }
    }
    out.push(Change::set(
        nb.id,
        SIGNATURE_KEY,
        Value::Text(signature(doc, &src)),
    ));
    out.push(Change::set(nb.id, UPDATED_KEY, Value::Int(now)));
    Ok(out)
}

/// The original bending radius of control point `cp` (HDOC-031): its actual radius in the
/// source.
pub fn original_radius(doc: &Document, cp: ObjectId) -> f64 {
    let Some(path) = doc.get(cp).and_then(|c| c.parent).and_then(|p| doc.get(p)) else {
        return 0.0;
    };
    let e = hpa::evaluate(doc, path);
    hpa::control_points(doc, path.id)
        .iter()
        .position(|c| c.id == cp)
        .and_then(|k| e.actual_radius.get(k + 1).copied())
        .unwrap_or(0.0)
}

/// Nailboard `nb`'s own bending radii, by control point.
pub fn radii(nb: &Object) -> BTreeMap<ObjectId, f64> {
    nb.text(RADII_KEY)
        .lines()
        .filter_map(|l| {
            let (id, r) = l.trim().split_once(' ')?;
            Some((ObjectId::parse(id)?, r.parse().ok()?))
        })
        .collect()
}

/// The change setting the bending radius of control point `cp` on nailboard `nb` (HDOC-031):
/// 0 for a pointed bend, else at least the original; refused on a workdesk nailboard
/// (HDOC-008).
pub fn set_radius(doc: &Document, nb: &Object, cp: ObjectId, r: f64) -> Result<Change, String> {
    if sources(nb)
        .first()
        .is_some_and(|s| kind_of(doc, s.document) == Some(DocKind::Workdesk))
    {
        return Err("A nailboard derived from a workdesk keeps the source's bending radii".into());
    }
    if r != 0.0 && !crate::harness_board_segments::radius_allowed(nb, cp) {
        return Err("A shrink segment's control point cannot take a bending radius".into());
    }
    let original = original_radius(doc, cp);
    if r != 0.0 && r < original - 1e-9 {
        return Err(format!(
            "The bending radius must be 0 or at least the original {original:.1} mm"
        ));
    }
    if r < 0.0 {
        return Err("The bending radius cannot be negative".into());
    }
    let mut all = radii(nb);
    all.insert(cp, r);
    let text: Vec<String> = all.iter().map(|(k, v)| format!("{} {v}", k.0)).collect();
    Ok(Change::set(nb.id, RADII_KEY, Value::Text(text.join("\n"))))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::{Draft, PathKind};
    use seized_geom::harness_path::Interpolation;

    pub(crate) fn document(doc: &mut Document, kind: DocKind) -> ObjectId {
        let mut d = Object::new(hpj::DOCUMENT_CLASS);
        d.props
            .insert_raw(hpj::KIND_KEY, 0, Value::Text(kind.key().into()));
        let id = d.id;
        doc.insert(d);
        id
    }

    /// A workspace with harness WH1: a bundle of 500 mm along a slanted line in 3D, a branch
    /// of 300 mm, and a wire through neither.
    pub(crate) fn workspace(doc: &mut Document) -> (ObjectId, ObjectId, ObjectId) {
        let ws = document(doc, DocKind::Workspace);
        let mut d = Draft::new(PathKind::Bundle, Interpolation::RoundedCorners);
        // 500 mm in 3D: (300, 0, 400) from the origin.
        d.start = Some(End::Free([0.0; 3]));
        d.points = vec![[300.0, 0.0, 400.0]];
        let (b, cs) = hpa::finish(doc, ws, &d, End::Free([300.0, 300.0, 400.0]), None).unwrap();
        apply_raw(doc, cs);
        let (h, c) = hg::create(doc, ws, None).unwrap();
        apply_raw(doc, vec![c]);
        let cs = hg::assign(doc, ws, b, Some(h), false);
        apply_raw(doc, cs);
        (ws, h, b)
    }

    #[test]
    fn a_segment_keeps_its_true_length() {
        let mut doc = Document::new();
        let (ws, h, _) = workspace(&mut doc);
        let l = flatten(
            &doc,
            &[Source {
                document: ws,
                harness: h,
            }],
            &crate::harness_board_segments::Adjust::default(),
        );
        assert_eq!(l.nodes.len(), 3);
        let len = |s: &Segment| {
            let (a, b) = (l.nodes[s.a], l.nodes[s.b]);
            ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
        };
        // T10.12 AC: a 500 mm segment measures 500 mm on the board.
        assert!((len(&l.segments[0]) - 500.0).abs() < 1e-6, "{l:?}");
        assert!((len(&l.segments[1]) - 300.0).abs() < 1e-6);
        // The two segments are square in 3D, and on the best-fit plane too.
        let (a, b, c) = (l.nodes[0], l.nodes[1], l.nodes[2]);
        let dot = (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]);
        assert!(dot.abs() < 1e-6);
        assert!(
            l.nodes
                .iter()
                .all(|p| p[0] >= MARGIN - 1e-9 && p[1] >= MARGIN - 1e-9)
        );
    }

    #[test]
    fn sources_of_one_kind_and_staleness() {
        let mut doc = Document::new();
        let (ws, h, b) = workspace(&mut doc);
        let (h2, c) = hg::create(&doc, ws, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let wd = document(&mut doc, DocKind::Workdesk);
        let (h3, c) = hg::create(&doc, wd, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let mut nb = Object::new(hpj::DOCUMENT_CLASS);
        nb.props.insert_raw(
            hpj::KIND_KEY,
            0,
            Value::Text(DocKind::Nailboard.key().into()),
        );
        let nid = nb.id;
        doc.insert(nb);
        let one = Source {
            document: ws,
            harness: h,
        };
        let c = set_sources(&doc, doc.get(nid).unwrap(), &[one]).unwrap();
        apply_raw(&mut doc, vec![c]);
        // T10.12 AC: a second harness of the same workspace is offered; a workdesk one not.
        let off = offered(&doc, doc.get(nid).unwrap());
        assert!(off.contains(&Source {
            document: ws,
            harness: h2
        }));
        assert!(!off.iter().any(|s| s.harness == h3));
        assert!(
            set_sources(
                &doc,
                doc.get(nid).unwrap(),
                &[
                    one,
                    Source {
                        document: wd,
                        harness: h3
                    }
                ]
            )
            .is_err()
        );
        // T10.12 AC: editing the workspace turns the nailboard out of date.
        let sig = signature(&doc, &[one]);
        doc.get_mut(nid)
            .unwrap()
            .props
            .insert_raw(SIGNATURE_KEY, 0, Value::Text(sig));
        assert!(!outdated(&doc, doc.get(nid).unwrap()));
        let cp = hpa::control_points(&doc, b)[0].id;
        doc.get_mut(cp)
            .unwrap()
            .props
            .insert_raw(hpa::CP_POSITION_KEYS[0], 0, Value::Dec(350.0));
        assert!(outdated(&doc, doc.get(nid).unwrap()));
    }

    #[test]
    fn a_bending_radius_below_the_original_is_refused() {
        let mut doc = Document::new();
        let (ws, h, b) = workspace(&mut doc);
        doc.get_mut(b)
            .unwrap()
            .props
            .insert_raw(hpa::RADIUS_KEY, 0, Value::Dec(25.0));
        let mut nb = Object::new(hpj::DOCUMENT_CLASS);
        nb.props.insert_raw(
            SOURCES_KEY,
            0,
            Value::Text(sources_text(&[Source {
                document: ws,
                harness: h,
            }])),
        );
        let cp = hpa::control_points(&doc, b)[0].id;
        assert!((original_radius(&doc, cp) - 25.0).abs() < 1e-9);
        // T10.12 AC: below the original is refused; 0 and above are taken.
        assert!(set_radius(&doc, &nb, cp, 10.0).is_err());
        let Change::SetProp { value, .. } = set_radius(&doc, &nb, cp, 0.0).unwrap() else {
            unreachable!()
        };
        nb.props.insert_raw(RADII_KEY, 0, value.unwrap());
        assert!(set_radius(&doc, &nb, cp, 30.0).is_ok());
        assert_eq!(radii(&nb).get(&cp), Some(&0.0));
    }
}
