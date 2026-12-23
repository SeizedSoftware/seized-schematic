//! Nailboards (T10.12, ADR-0158; spec HDOC-001, HDOC-003, HDOC-008, HDOC-031): a 2D document
//! of the harness project owning a 1:1 graphics page; its sources (harnesses of one kind of
//! 3D document); the harness topology flattened with true segment lengths and directions
//! from the best-fit plane; the source signature; and the nailboard's own bending radii,
//! never below the original. What is drawn from the layout is [`crate::harness_drawing`]'s.

use std::collections::BTreeMap;

use seized_geom::Point;
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
pub use crate::harness_drawing::update;
use crate::harness_drawing_layout as hl;
pub use crate::harness_drawing_layout::{Layout, Pin, Segment};
use crate::harness_groups as hg;
use crate::harness_options as opt;
use crate::harness_paths as hpa;
use crate::harness_project::{self as hpj, DocKind};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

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

/// The members of source `s`: its harness's, or its cable unit's content with the wires of
/// its cables.
pub fn source_members(doc: &Document, s: &Source) -> Vec<ObjectId> {
    let unit = doc
        .get(s.harness)
        .is_some_and(|h| h.class == crate::harness_cable_units::CLASS);
    if unit {
        crate::harness_cable_drawing::members(doc, s)
    } else {
        hg::members(doc, s.document, s.harness)
    }
}

/// The objects of `sources`' harnesses with their accessories, each once, by id: what a
/// drawing's tables and a report count. Of electrical configuration `config` when there is
/// one: what it leaves out is not among them.
pub fn source_objects<'d>(
    doc: &'d Document,
    sources: &[Source],
    config: Option<&Object>,
) -> Vec<&'d Object> {
    let mut out: Vec<&Object> = Vec::new();
    for s in sources {
        for m in source_members(doc, s) {
            if let Some(o) = doc.get(m) {
                out.push(o);
                out.extend(crate::harness_accessories::of_host(doc, s.document, m));
            }
        }
    }
    out.sort_by_key(|o| o.id);
    out.dedup_by_key(|o| o.id);
    out.retain(|o| opt::shown(o, config));
    out
}

/// The objects drawing `board` is of ([`source_objects`]), as the electrical configuration
/// it was derived with has them (HDOC-008).
pub fn objects<'d>(doc: &'d Document, board: &Object) -> Vec<&'d Object> {
    source_objects(doc, &sources(board), opt::selected(doc, board))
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

/// A bend's arc (HDOC-031): for a turn of `turn` radians with radius `r`, how much of each
/// side it takes.
fn tangent(r: f64, turn: f64) -> f64 {
    r * (turn / 2.0).tan()
}

/// The harness topology of `sources` flattened at 1:1 (ADR-0158): segments with their true
/// lengths, directions from the best-fit plane (a workdesk's XY as is), each part beside the
/// ones before. The board's own edits `adjust` (T10.65) then turn segments, shorten shrunk
/// ones and shift moved parts. Control points in `radii` are rounded, their sides set
/// further apart so that the way along the arc keeps its true length. `board` adds the
/// user points of that nailboard (HDOC-030).
pub fn flatten(
    doc: &Document,
    sources: &[Source],
    adjust: &crate::harness_board_segments::Adjust,
    radii: &BTreeMap<ObjectId, f64>,
    board: Option<ObjectId>,
) -> Layout {
    let config = board
        .and_then(|b| doc.get(b))
        .and_then(|b| opt::selected(doc, b));
    let members = hl::harness_members(doc, sources, config);
    let g = hl::graph(doc, &members, board, false);
    let workdesk = sources
        .first()
        .is_some_and(|s| kind_of(doc, s.document) == Some(DocKind::Workdesk));
    let (_, u, v) = if workdesk {
        (v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))
    } else {
        best_fit(&g.nodes)
    };
    // HDOC-046: the lengths drawn: a shrunk stretch's segments give up the shrinking in
    // proportion to their length.
    let mut drawn: Vec<f64> = g.segments.iter().map(|s| s.length).collect();
    let mut gaps = Vec::new();
    let node_of = |id: ObjectId| g.points.iter().find(|(_, c)| *c == id).map(|(n, _)| *n);
    for s in &adjust.shrinks {
        let (Some(a), Some(b)) = (node_of(s.a), node_of(s.b)) else {
            continue;
        };
        let (dist, by) = hl::distances(&g.segments, a, &|_| true);
        let Some(length) = dist.get(&b).copied().filter(|l| *l > s.shrinking) else {
            continue;
        };
        let way = hl::trace(&g.segments, &by, a, b);
        for n in &way[1..] {
            let k = by[n];
            drawn[k] *= (length - s.shrinking) / length;
        }
        gaps.push((a, b, s.clone(), length - s.shrinking));
    }
    let (nodes, from) = place(&g, &drawn, adjust, u, v);
    // Rounded bends: only where two segments of paths meet, and never larger than fits.
    let mut bends = BTreeMap::new();
    let mut longer = drawn.clone();
    for (n, cp) in &g.points {
        let Some(r) = radii.get(cp).copied().filter(|r| *r > 0.0) else {
            continue;
        };
        let at: Vec<usize> = (0..g.segments.len())
            .filter(|k| g.segments[*k].a == *n || g.segments[*k].b == *n)
            .collect();
        let [k, j] = at[..] else { continue };
        if gaps.iter().any(|(a, b, ..)| a == n || b == n) {
            continue;
        }
        let away = |k: usize| {
            let s = &g.segments[k];
            let o = if s.a == *n { s.b } else { s.a };
            pt(nodes[o]) - pt(nodes[*n])
        };
        let (d, e) = (away(k), away(j));
        let turn = std::f64::consts::PI
            - ((d.x * e.x + d.y * e.y) / (d.length() * e.length()).max(1e-12))
                .clamp(-1.0, 1.0)
                .acos();
        if turn < 1e-3 {
            continue;
        }
        let most = drawn[k].min(drawn[j]) * 0.45;
        let r = r.min(most / (turn / 2.0).tan().max(1e-9));
        let t = tangent(r, turn);
        bends.insert(*n, (r, t));
        for x in [k, j] {
            longer[x] += t - r * turn / 2.0;
        }
    }
    let (nodes, from) = if bends.is_empty() {
        (nodes, from)
    } else {
        place(&g, &longer, adjust, u, v)
    };
    Layout {
        nodes,
        segments: g.segments,
        pins: g.pins,
        points: g.points,
        marks: g.marks,
        symbols: g.symbols,
        gaps,
        from,
        bends,
        units: Vec::new(),
    }
}

/// The node positions of `g` with segments `drawn` long, and the segment each was placed
/// from.
fn place(
    g: &hl::Graph,
    drawn: &[f64],
    adjust: &crate::harness_board_segments::Adjust,
    u: Vec3,
    v: Vec3,
) -> (Vec<[f64; 2]>, Vec<Option<usize>>) {
    let count = g.nodes.len();
    let mut angle_at: BTreeMap<usize, f64> = BTreeMap::new();
    for (n, c) in &g.points {
        if let Some(a) = adjust.angles.get(c) {
            angle_at.insert(*n, *a);
        }
    }
    let mut component = vec![usize::MAX; count];
    let mut from = vec![None; count];
    let mut pos: Vec<Option<[f64; 2]>> = vec![None; count];
    let mut origin_x = 0.0;
    for start in 0..count {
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
            for (k, s) in g.segments.iter().enumerate() {
                let to = if s.a == a {
                    s.b
                } else if s.b == a {
                    s.a
                } else {
                    continue;
                };
                if pos[to].is_some() {
                    continue;
                }
                let d = g.nodes[to] - g.nodes[a];
                let (du, dv) = (d.dot(u), d.dot(v));
                let l2 = (du * du + dv * dv).sqrt();
                // HDOC-043: a moved segment points where it was moved to.
                let dir = match angle_at.get(&to) {
                    Some(a) => [a.to_radians().cos(), a.to_radians().sin()],
                    None if l2 < 1e-9 => [1.0, 0.0],
                    None => [du / l2, dv / l2],
                };
                let p = [pa[0] + dir[0] * drawn[k], pa[1] + dir[1] * drawn[k]];
                component[to] = start;
                from[to] = Some(k);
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
        let Some(c) = g
            .points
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
    (nodes, from)
}

/// The bending radii nailboard `nb`'s control points are drawn with (HDOC-012, HDOC-031):
/// its own, else, with Round bending radii on, the source's; a workdesk's always round.
fn drawn_radii(doc: &Document, nb: &Object) -> BTreeMap<ObjectId, f64> {
    let own = radii(nb);
    let src = sources(nb);
    let workdesk = src
        .first()
        .is_some_and(|s| kind_of(doc, s.document) == Some(DocKind::Workdesk));
    if !workdesk && !crate::harness_display::active(doc, nb).flag("control_point.round_radii") {
        return own;
    }
    let mut out = BTreeMap::new();
    for m in hl::harness_members(doc, &src, opt::selected(doc, nb)) {
        for c in hpa::control_points(doc, m) {
            out.insert(c.id, original_radius(doc, c.id));
        }
    }
    out.extend(own);
    out
}

/// The layout of drawing `board` as it is drawn: a nailboard flattened with its own edits, a
/// cable drawing schematic.
pub fn layout(doc: &Document, board: &Object) -> Layout {
    if is_cable_drawing(board) {
        crate::harness_cable_drawing::layout(doc, board)
    } else {
        flatten(
            doc,
            &sources(board),
            &crate::harness_board_segments::Adjust::of(board),
            &drawn_radii(doc, board),
            Some(board.id),
        )
    }
}

/// The signature of `sources` (ADR-0158): what the derivation reads, hashed. The source
/// alone, as electrical configuration `config` has it: the board's own edits do not make it
/// out of date.
pub fn signature(doc: &Document, sources: &[Source], config: Option<&Object>) -> String {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let g = hl::graph(doc, &hl::harness_members(doc, sources, config), None, false);
    hl::hash_graph(doc, &g, &mut h);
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
        signature(doc, &sources(nb), opt::selected(doc, nb))
    }
}

/// Whether 2D document `o` is a cable drawing (T10.72): its own layout, the rest shared.
pub fn is_cable_drawing(o: &Object) -> bool {
    hpj::kind(o) == Some(DocKind::CableDrawing)
}

fn pt(p: [f64; 2]) -> Point {
    seized_geom::pt(p[0], p[1])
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
    use crate::harness_paths::{Draft, End, PathKind};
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
            &BTreeMap::new(),
            None,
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
        let sig = signature(&doc, &[one], None);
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
