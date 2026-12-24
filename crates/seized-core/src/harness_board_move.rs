//! Moving, turning, flipping and scaling what stands on a nailboard or cable drawing (T14.24,
//! ADR-0285; spec HDOC-001, HDOC-030, HDOC-032, HDOC-034, HDOC-035, HDOC-040, HDOC-042,
//! HDOC-043).
//!
//! What the user drew is the page editor's to move. What is derived is drawn again by every
//! Update, so moving it means changing what it is derived from:
//! * lines and control points of the harness move their **segment** (HDOC-043), or, when a
//!   whole part is chosen, the **part**; on a cable drawing they lengthen their segment or
//!   move the unit;
//! * symbols, names, notes, tags, loops and dimensions keep a **displacement** of their own
//!   ([`MOVED_KEY`]), which Update applies again to what it draws in their place;
//! * tables, raster, spider diagrams, fan points and annotations change their stored place.
//!
//! [`transform`] sorts a selection into these and returns the changes, and which elements
//! are left for the page editor.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::harness_board as hb;
use crate::harness_board_bound as bb;
use crate::harness_board_dims as bd;
use crate::harness_board_fans as bf;
use crate::harness_board_layers as bl;
use crate::harness_board_segments::{self as bs, Adjust, GridMode};
use crate::harness_display as hdi;
use crate::harness_nailboard::{self as nb, Layout};
use crate::harness_spot::Spot;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// How a derived element was moved by hand: the transform `a b c d x y` about the point `px
/// py` Update puts it at. The point is stored so that the next move can be added to it.
pub const MOVED_KEY: &str = "harness_board.moved";

/// What Update alone places: these follow their path or connectable object.
const FOLLOWS: [&str; 5] = ["pin", "gap", "coating", "shrink", "protection"];

/// The displacement element `e` has: the transform about its place, and that place.
pub(crate) fn moved(e: &Object) -> Option<(Transform, Point)> {
    let v: Vec<f64> = e
        .text(MOVED_KEY)
        .split(' ')
        .filter_map(|x| x.parse().ok())
        .collect();
    let [a, b, c, d, x, y, px, py] = v[..] else {
        return None;
    };
    Some((Transform::of_parts([[a, b], [c, d]], pt(x, y)), pt(px, py)))
}

/// How element `e` was moved, turned, flipped or scaled by hand, about where Update draws it.
pub fn displacement(e: &Object) -> Option<Transform> {
    moved(e).map(|(t, _)| t)
}

/// The value of [`MOVED_KEY`] for displacement `t` about `at`.
pub(crate) fn moved_value(t: &Transform, at: Point) -> Value {
    let ([[a, b], [c, d]], s) = t.parts();
    Value::Text(format!("{a} {b} {c} {d} {} {} {} {}", s.x, s.y, at.x, at.y))
}

/// Displacement `t` as it acts on the page about `at`.
pub(crate) fn about(t: &Transform, at: Point) -> Transform {
    Transform::translate(at * -1.0)
        .then(*t)
        .then(Transform::translate(at))
}

/// The point a derived element is moved about: a text's insertion point, else the middle.
fn place_of(s: &Shape) -> Point {
    match s {
        Shape::Point { at } => *at,
        s => {
            let r = s.bounds();
            r.min.mid(r.max)
        }
    }
}

/// Derived element `o`, just drawn, moved as the user moved the one it replaces.
pub(crate) fn apply(o: &mut Object, t: &Transform, layers: &crate::layers::Layers) {
    let Some(shape) = crate::graphics::shape_of(o).cloned() else {
        return;
    };
    let at = place_of(&shape);
    let on_page = about(t, at);
    let new = match shape {
        // A dimension's points are the harness's; what moves is its line.
        Shape::Dimension(mut d) => {
            if let [a, b] = d.points[..] {
                let l = (b - a).length().max(1e-9);
                let n = pt(-(b.y - a.y) / l, (b.x - a.x) / l);
                d.offset += t.parts().1.dot(n);
            }
            Shape::Dimension(d)
        }
        s => s.transform(&on_page),
    };
    for (k, v) in crate::text::transform_props(o, layers.of_element(o), &on_page) {
        o.props.insert_raw(k, 0, v);
    }
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(new));
    o.props.insert_raw(MOVED_KEY, 0, moved_value(t, at));
}

/// The displacements of the derived elements of `page`, by slot.
pub(crate) fn all_moved(doc: &Document, page: ObjectId) -> BTreeMap<hdi::Slot, Transform> {
    let elements = crate::graphics::elements(doc, page);
    hdi::slots(elements.iter().copied())
        .into_iter()
        .filter_map(|(id, slot)| Some((slot, moved(doc.get(id)?)?.0)))
        .collect()
}

/// The displacement the user gave what object `of` is drawn as in `role`.
pub(crate) fn moved_of(
    doc: &Document,
    page: ObjectId,
    of: ObjectId,
    role: &str,
) -> Option<Transform> {
    let key = of.to_string();
    doc.children(page)
        .filter(|e| e.text(nb::OF_KEY) == key && e.text(hdi::ROLE_KEY) == role)
        .find_map(|e| moved(e).map(|(t, _)| t))
}

/// What moving a selection does.
#[derive(Debug, Clone, Default)]
pub struct Moved {
    /// The elements the page editor moves itself.
    pub rest: Vec<ObjectId>,
    pub changes: Vec<Change>,
    /// The drawing is to be derived again after them.
    pub derive: bool,
}

/// The segment of `l` drawn nearest to `p`, of path `of` when it has one there.
pub fn segment_near(l: &Layout, of: Option<ObjectId>, p: Point) -> Option<usize> {
    let own = of.filter(|o| l.segments.iter().any(|s| s.source == *o));
    (0..l.segments.len())
        .filter(|k| own.is_none_or(|o| l.segments[*k].source == o))
        .min_by(|a, b| distance(l, *a, p).total_cmp(&distance(l, *b, p)))
}

/// How far `p` is from segment `k` as drawn.
pub fn distance(l: &Layout, k: usize, p: Point) -> f64 {
    l.run(&l.segments[k])
        .windows(2)
        .map(|w| seized_geom::segment_nearest(p, w[0], w[1]).1.distance(p))
        .fold(f64::INFINITY, f64::min)
}

/// The harness's own elements in a selection, as segments.
fn chosen_segments(doc: &Document, l: &Layout, elements: &[&Object]) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for e in elements {
        let (Some(of), Some(s)) = (hb::source_of(e), crate::graphics::shape_of(e)) else {
            continue;
        };
        match e.text(hdi::ROLE_KEY) {
            "bundle" | "cable" | "wire" => {
                let is_path = doc
                    .get(of)
                    .is_some_and(|o| o.class == crate::harness_doc::PATH_CLASS);
                if is_path {
                    out.extend(segment_near(l, Some(of), place_of(s)));
                }
            }
            "control_point" => {
                let at = Spot::parse(e.text(bb::SPOTS_KEY).split(' ').next().unwrap_or(""));
                if let Some(n) = at.and_then(|s| l.node_of(s)) {
                    let first = || l.segments.iter().position(|s| s.a == n || s.b == n);
                    out.extend(l.from.get(n).copied().flatten().or_else(first));
                }
            }
            _ => {}
        }
    }
    out
}

/// A segment's far node, its near one, and the point it is stored by: at the end it was
/// placed towards.
pub fn ends(l: &Layout, k: usize) -> Option<(usize, usize, Spot)> {
    let s = l.segments.get(k)?;
    let (far, near) = if l.from.get(s.b).copied().flatten() == Some(k) {
        (s.b, s.a)
    } else {
        (s.a, s.b)
    };
    Some((far, near, *l.spots(far).first()?))
}

/// Part `part` of drawing `board`, laid out as `l`, moved, turned, flipped or scaled by `t`
/// (HDOC-042, HDOC-043).
pub fn transform_part(
    board: &Object,
    l: &Layout,
    part: &BTreeSet<usize>,
    t: &Transform,
) -> Result<Vec<Change>, String> {
    let cp = part
        .iter()
        .flat_map(|n| l.spots(*n))
        .min()
        .ok_or("This part of the harness has no point to move it by")?;
    let mut a = Adjust::of(board);
    // One entry per part, whatever point an earlier one was stored by.
    let node = |c: &Spot| l.node_of(*c).is_some_and(|n| part.contains(&n));
    let had: Vec<Spot> = a.offsets.keys().filter(|c| node(c)).copied().collect();
    let mut offset = [0.0; 2];
    for c in had {
        let o = a.offsets.remove(&c).unwrap_or_default();
        offset = [offset[0] + o[0], offset[1] + o[1]];
    }
    let (m, _) = t.parts();
    if m != [[1.0, 0.0], [0.0, 1.0]] {
        if nb::is_cable_drawing(board) {
            return Err("A cable unit is not turned, flipped or scaled".into());
        }
        let had: Vec<Spot> = a.turns.keys().filter(|c| node(c)).copied().collect();
        let mut old = Transform::IDENTITY;
        for c in had {
            if let Some([p, q, r, s]) = a.turns.remove(&c) {
                old = old.then(Transform::of_parts([[p, q], [r, s]], Point::ORIGIN));
            }
        }
        let ([[p, q], [r, s]], _) = old.then(t.linear()).parts();
        a.turns.insert(cp, [p, q, r, s]);
        // The turn is about the part's first node; the offset makes up for any other centre.
        let first = *part
            .iter()
            .find(|n| l.from.get(**n).copied().flatten().is_none())
            .ok_or("This part of the harness has no first point")?;
        let at = l.point(first);
        let by = t.apply(at) - at;
        offset = [offset[0] + by.x, offset[1] + by.y];
    } else {
        let by = t.parts().1;
        offset = [offset[0] + by.x, offset[1] + by.y];
    }
    a.offsets.insert(cp, offset);
    Ok(a.store(board.id))
}

/// `board` with what `changes` set on it, for the next change to add to.
fn carry(board: &mut Object, changes: &[Change]) {
    for c in changes {
        if let Change::SetProp {
            id,
            key,
            value: Some(v),
            ..
        } = c
            && *id == board.id
        {
            board.props.insert_raw(key, 0, v.clone());
        }
    }
}

/// The first node of each part of layout `l` that harness `s` has paths in, with how much
/// larger the part is drawn.
fn scaled_parts(doc: &Document, l: &Layout, s: &nb::Source) -> Vec<(BTreeSet<usize>, f64)> {
    let members = nb::source_members(doc, s);
    let mut parts: Vec<(BTreeSet<usize>, f64)> = Vec::new();
    for g in l.segments.iter().filter(|g| members.contains(&g.source)) {
        if !parts.iter().any(|(p, _)| p.contains(&g.a)) {
            parts.push((l.part_of(g.a), l.scale_at(g.a)));
        }
    }
    parts
}

/// The scale harness `s` is drawn in on nailboard `board` (HDOC-031), drawn to real; none
/// when its parts have several.
pub fn harness_scale(doc: &Document, board: &Object, s: &nb::Source) -> Option<[u32; 2]> {
    let parts = scaled_parts(doc, &nb::layout(doc, board), s);
    let (_, k) = parts.first()?;
    parts
        .iter()
        .all(|(_, x)| (x - k).abs() < 1e-6 * k)
        .then(|| ratio(*k))
}

/// The ratio of two whole numbers nearest to `k`, the smaller ones first.
fn ratio(k: f64) -> [u32; 2] {
    let off = |b: u32| {
        let a = (k * f64::from(b)).round().max(1.0);
        (a, (a / f64::from(b) - k).abs())
    };
    let good = (1..=1000).find(|b| off(*b).1 < 1e-6 * k);
    let b = good.unwrap_or_else(|| {
        (1..=1000)
            .min_by(|x, y| off(*x).1.total_cmp(&off(*y).1))
            .unwrap_or(1)
    });
    [off(b).0 as u32, b]
}

/// Draws harness `s` of nailboard `board` in the scale `to`, drawn to real, each part about
/// its first point; its dimensions keep showing true lengths.
pub fn scale_harness(
    doc: &Document,
    board: &Object,
    s: &nb::Source,
    to: [u32; 2],
) -> Result<Vec<Change>, String> {
    if to.contains(&0) {
        return Err("A scale is two whole numbers above zero".into());
    }
    let l = nb::layout(doc, board);
    let mut now = board.clone();
    let mut out = Vec::new();
    for (part, k) in scaled_parts(doc, &l, s) {
        let at = part
            .iter()
            .find(|n| l.from.get(**n).copied().flatten().is_none())
            .map_or(Point::ORIGIN, |n| l.point(*n));
        let t = Transform::scale(f64::from(to[0]) / f64::from(to[1]) / k, at);
        let changes = transform_part(&now, &l, &part, &t)?;
        carry(&mut now, &changes);
        out.extend(changes);
    }
    Ok(out)
}

/// Segment `k` of nailboard `board` moved by `t` (HDOC-043): it turns about its near end
/// towards where `t` puts it, its length stays.
fn transform_segment(
    doc: &Document,
    board: &Object,
    l: &Layout,
    k: usize,
    grabbed: Point,
    t: &Transform,
) -> Result<Vec<Change>, String> {
    let (_, near, id) = ends(l, k).ok_or("This segment has no point to move it by")?;
    if nb::is_cable_drawing(board) {
        let right = l.nodes[l.segments[k].b][0] >= l.nodes[l.segments[k].a][0];
        let by = (t.apply(grabbed) - grabbed).x * if right { 1.0 } else { -1.0 };
        return Ok(vec![crate::harness_cable_drawing::stretch(
            doc, board, id, by,
        )?]);
    }
    let at = l.point(near);
    let to = t.apply(grabbed) - at;
    if to.length() < 1e-6 {
        return Err("Drag the segment away from its base point".into());
    }
    move_segment_to(doc, board, l, id, near, to.angle())
}

/// Move segment (HDOC-043): the segment ending at `id`, based at node `near`, points at
/// `angle` degrees on the sheet, snapped as the drawing's rotation grid says.
pub fn move_segment_to(
    doc: &Document,
    board: &Object,
    l: &Layout,
    id: Spot,
    near: usize,
    angle: f64,
) -> Result<Vec<Change>, String> {
    if nb::workdesk(doc, board) {
        return Err("The segments of a nailboard made from a workdesk keep their shape".into());
    }
    let mode = GridMode::of(board);
    let angle = bs::snap(angle, bl::environment(board, bl::ROTATION_STEP_KEY), mode);
    // The angles are stored as the part is before it is turned as a whole.
    let a = Adjust::of(board);
    let part = l.part_of(near);
    let turned = a
        .turns
        .iter()
        .find(|(c, _)| l.node_of(**c).is_some_and(|n| part.contains(&n)));
    let angle = match turned {
        Some((_, [p, q, r, s])) => {
            let det = (p * s - q * r).abs().max(1e-12);
            let sign = (p * s - q * r).signum();
            let back = Transform::of_parts(
                [
                    [s * sign / det, -q * sign / det],
                    [-r * sign / det, p * sign / det],
                ],
                Point::ORIGIN,
            );
            back.angle_of(angle)
        }
        None => angle,
    };
    Ok(bs::set_angle(board, id, angle))
}

/// Move segment about its other end (HPRJ-004, *set base point*): the segment points at
/// `angle` degrees, measured from its near end as in [`move_segment_to`], while its far end
/// `id` and what lies beyond stay where they are.
pub fn move_segment_about(
    doc: &Document,
    board: &Object,
    l: &Layout,
    id: Spot,
    near: usize,
    angle: f64,
) -> Result<Vec<Change>, String> {
    let gone = "This segment has no point to move it by";
    let stays = l.point(l.node_of(id).ok_or(gone)?);
    let mut out = move_segment_to(doc, board, l, id, near, angle)?;
    let mut now = board.clone();
    carry(&mut now, &out);
    let l = nb::layout(doc, &now);
    let far = l.node_of(id).ok_or(gone)?;
    let back = Transform::translate(stays - l.point(far));
    out.extend(transform_part(&now, &l, &l.part_of(far), &back)?);
    Ok(out)
}

/// Transform `t` of the elements `ids` of `board`'s page (HDOC-042).
pub fn transform(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    ids: &[ObjectId],
    t: &Transform,
) -> Result<Moved, String> {
    let l = nb::layout(doc, board);
    let elements: Vec<&Object> = ids.iter().filter_map(|i| doc.get(*i)).collect();
    let mut out = Moved::default();
    let plain_move = !t.turns() && (t.scale_factor() - 1.0).abs() < 1e-12;
    let shift = t.parts().1;
    // HDOC-030: a point of the user's own slides along its path.
    if let [e] = elements[..]
        && let Some(o) = hb::source_of(e)
            .and_then(|o| doc.get(o))
            .filter(|o| o.class == crate::harness_drawing_layout::USER_POINT_CLASS)
        && plain_move
    {
        let to = l.node_of(o.id).map(|n| t.apply(l.point(n)));
        out.changes = to
            .and_then(|p| crate::harness_board_points::slide(doc, &l, o, p))
            .ok_or("Keep the control point on its path")?;
        out.derive = true;
        return Ok(out);
    }
    // The harness's own lines and points.
    let chosen = chosen_segments(doc, &l, &elements);
    let mut parts: Vec<BTreeSet<usize>> = Vec::new();
    for k in &chosen {
        let n = l.segments[*k].a;
        if !parts.iter().any(|p| p.contains(&n)) {
            parts.push(l.part_of(n));
        }
    }
    let mut whole: Vec<BTreeSet<usize>> = Vec::new();
    let mut within: Vec<BTreeSet<usize>> = Vec::new();
    let mut now = board.clone();
    for part in parts {
        let all: BTreeSet<usize> = (0..l.segments.len())
            .filter(|k| part.contains(&l.segments[*k].a))
            .collect();
        let changes = if all.is_subset(&chosen) && (all.len() > 1 || !plain_move) {
            let c = transform_part(&now, &l, &part, t)?;
            whole.push(part);
            c
        } else {
            let mine: Vec<usize> = chosen.intersection(&all).copied().collect();
            let [k] = roots(&l, &mine)[..] else {
                return Err(
                    "Move one segment at a time, or the whole harness with Move component".into(),
                );
            };
            if !plain_move && !t.turns() {
                return Err("Scale a whole harness, not one segment of it".into());
            }
            let grabbed = elements
                .iter()
                .filter(|e| chosen_segments(doc, &l, &[e]).contains(&k))
                .find_map(|e| grabbed(&l, k, e))
                .unwrap_or_else(|| l.point(l.segments[k].b));
            within.push(part);
            transform_segment(doc, &now, &l, k, grabbed, t)?
        };
        // Several parts at once: each adds to what the ones before stored.
        carry(&mut now, &changes);
        out.changes.extend(changes);
        out.derive = true;
    }
    let mut done: BTreeSet<ObjectId> = BTreeSet::new();
    let mut displaced: BTreeSet<(ObjectId, &str)> = BTreeSet::new();
    for e in &elements {
        let role = e.text(hdi::ROLE_KEY);
        // A table moves as one.
        if let Some(g) = crate::groups::group_of(e)
            .and_then(|g| doc.get(g))
            .filter(|g| !g.text(crate::harness_board_tables::KIND_KEY).is_empty())
        {
            if done.insert(g.id) {
                out.changes
                    .extend(crate::harness_board_tables::transform(doc, board, g.id, t)?);
            }
            continue;
        }
        let Some(of) = hb::source_of(e) else {
            free(doc, page, e, t, &mut out);
            continue;
        };
        let Some(source) = doc.get(of) else { continue };
        match source.class.as_str() {
            crate::harness_board_raster::CLASS => {
                if done.insert(of) {
                    out.changes
                        .extend(crate::harness_board_raster::transform(doc, board, t)?);
                }
                continue;
            }
            crate::harness_board_sheet::CLASS => {
                if done.insert(of) {
                    out.changes
                        .push(crate::harness_board_sheet::transform(source, t)?);
                }
                continue;
            }
            crate::harness_board_print::CLASS => {
                if done.insert(of) {
                    out.changes
                        .extend(crate::harness_board_print::transform(doc, board, of, t)?);
                }
                continue;
            }
            bd::SPIDER_CLASS => {
                // A leg's text moves its leg; anything else the whole diagram.
                let leg = e.class == crate::props::class::TEXT;
                let all = elements
                    .iter()
                    .any(|x| hb::source_of(x) == Some(of) && x.class != e.class);
                if leg && !all {
                    out.changes.extend(bd::move_leg(
                        doc,
                        source,
                        e,
                        shift,
                        &hdi::active(doc, board),
                    ));
                } else if done.insert(of) {
                    out.changes.extend(bd::transform_spider(source, t));
                }
                out.derive = true;
                continue;
            }
            bf::CLASS => {
                if done.insert(of) {
                    out.changes.extend(bf::turn(doc, page, source, e, t));
                }
                out.derive = true;
                continue;
            }
            crate::harness_board_annotations::CLASS => {
                let alone = !elements
                    .iter()
                    .any(|x| hb::source_of(x) == Some(of) && x.class != e.class);
                if done.insert(of) {
                    out.changes
                        .extend(crate::harness_board_annotations::transform(
                            source,
                            t,
                            alone && e.class == crate::props::class::TEXT,
                        ));
                }
                out.derive = true;
                continue;
            }
            _ => {}
        }
        if matches!(role, "bundle" | "cable" | "wire" | "control_point") {
            continue;
        }
        if FOLLOWS.contains(&role) {
            if chosen.is_empty() && done.is_empty() && displaced.is_empty() && elements.len() == 1 {
                return Err("This follows the path it is on; move the path instead".into());
            }
            continue;
        }
        // What a moved part carries has moved already.
        let Some(shape) = crate::graphics::shape_of(e) else {
            continue;
        };
        let at = place_of(shape);
        let carried = segment_near(&l, None, at)
            .map(|k| l.segments[k].a)
            .is_some_and(|n| whole.iter().chain(&within).any(|p| p.contains(&n)));
        if carried {
            continue;
        }
        displace(doc, board, page, &l, e, t, &mut displaced, &mut out)?;
    }
    Ok(out)
}

/// The segments of `chosen` no other of them leads to.
fn roots(l: &Layout, chosen: &[usize]) -> Vec<usize> {
    let before = |k: usize| ends(l, k).and_then(|(_, near, _)| l.from[near]);
    chosen
        .iter()
        .copied()
        .filter(|k| {
            let mut at = before(*k);
            while let Some(p) = at {
                if chosen.contains(&p) {
                    return false;
                }
                at = before(p);
            }
            true
        })
        .collect()
}

/// Where element `e` takes hold of segment `k`: a control point at itself, a line at its
/// middle.
fn grabbed(l: &Layout, k: usize, e: &Object) -> Option<Point> {
    let p = place_of(crate::graphics::shape_of(e)?);
    let r = l.run(&l.segments[k]);
    Some(seized_geom::segment_nearest(p, r[r.len() - 2], r[r.len() - 1]).1)
}

/// The user's own element `e`: the page editor moves it, and what holds it follows.
fn free(doc: &Document, page: ObjectId, e: &Object, t: &Transform, out: &mut Moved) {
    if !e.text(bd::DIM_A_KEY).is_empty() {
        // HDOC-032: the points are the harness's; the dimension's line moves.
        if let Some(Shape::Dimension(d)) = crate::graphics::shape_of(e)
            && let [a, b] = d.points[..]
        {
            let l = (b - a).length().max(1e-9);
            let n = pt(-(b.y - a.y) / l, (b.x - a.x) / l);
            let middle = a.mid(b);
            let by = (t.apply(middle) - middle).dot(n);
            let mut d = d.clone();
            d.offset += by;
            out.changes
                .push(Change::set(e.id, bd::DIM_OFFSET_KEY, Value::Dec(d.offset)));
            out.changes
                .push(crate::graphics::set_shape(e.id, Shape::Dimension(d)));
        }
        return;
    }
    out.rest.push(e.id);
    // HDOC-024: a bound element keeps its new offset.
    if let Some(at) = bb::bound_to(e).and_then(|cp| bb::point_on_page(doc, page, cp))
        && let Some(s) = crate::graphics::shape_of(e)
    {
        let a = s.transform(t).bounds().min;
        out.changes
            .extend(bb::offset_changes(e.id, pt(a.x - at.x, a.y - at.y)));
    }
}

/// Derived element `e` moved by hand; a symbol with all its lines.
#[allow(clippy::too_many_arguments)]
fn displace<'d>(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    l: &Layout,
    e: &'d Object,
    t: &Transform,
    done: &mut BTreeSet<(ObjectId, &'d str)>,
    out: &mut Moved,
) -> Result<(), String> {
    let of = hb::source_of(e).ok_or("Nothing derived")?;
    let role = e.text(hdi::ROLE_KEY);
    // A label's text is in its frame, a tag's at its leader, a symbol's among its lines: they
    // move together.
    let one = role.ends_with("_tag")
        || role.ends_with(hdi::VIEW)
        || matches!(
            role,
            "symbol" | "label" | "cable_tie" | "clip" | "special" | "part"
        );
    let is_text = |x: &Object| x.class == crate::props::class::TEXT && !one;
    let about_node = |of: ObjectId| {
        l.symbols
            .iter()
            .map(|(o, n, _)| (*o, *n))
            .chain(l.marks.iter().copied())
            .find(|(o, _)| *o == of)
            .map(|(_, n)| l.point(n))
    };
    // A symbol, and everything else drawn with several lines, moves as one.
    let together: Vec<&Object> = if is_text(e) {
        vec![e]
    } else {
        if !done.insert((of, role)) {
            return Ok(());
        }
        crate::graphics::elements(doc, page)
            .into_iter()
            .filter(|x| {
                hb::source_of(x) == Some(of) && x.text(hdi::ROLE_KEY) == role && !is_text(x)
            })
            .collect()
    };
    if nb::is_cable_drawing(board) && role == "symbol" && (t.scale_factor() - 1.0).abs() > 1e-9 {
        return Err("The symbols of a cable drawing keep their size".into());
    }
    let layers = crate::layers::Layers::of(doc);
    // One dimension of a path has nothing to do with the next.
    let alone = e.class == crate::props::class::DIMENSION;
    for x in together {
        if alone && x.id != e.id {
            continue;
        }
        let Some(shape) = crate::graphics::shape_of(x) else {
            continue;
        };
        let (old, at) = moved(x).unwrap_or_else(|| {
            let own = place_of(shape);
            let node = (!is_text(x)).then(|| about_node(of)).flatten();
            (Transform::IDENTITY, node.unwrap_or(own))
        });
        let new = if alone {
            let by = t.apply(place_of(shape)) - place_of(shape);
            old.then(Transform::translate(by))
        } else {
            // As on the page, then back to its place.
            old.then(Transform::translate(at))
                .then(*t)
                .then(Transform::translate(at * -1.0))
        };
        out.changes
            .push(Change::set(x.id, MOVED_KEY, moved_value(&new, at)));
        // Its look as moved: what avoids the display configuration keeps it by itself.
        for (k, v) in crate::text::transform_props(x, layers.of_element(x), t) {
            out.changes.push(Change::set(x.id, k, v));
        }
    }
    out.derive = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_project::DocKind;
    use crate::harness_sample as sample;

    fn settings() -> crate::settings::Settings {
        crate::settings::Settings::new(crate::settings::SettingsRegistry::standard())
    }

    struct Board {
        s: sample::Sample,
        id: ObjectId,
        page: ObjectId,
    }

    impl Board {
        fn new(kind: DocKind) -> Board {
            let mut s = sample::build(Document::new());
            let (id, page) = s.drawing(kind, None, &settings());
            Board { s, id, page }
        }

        fn layout(&self) -> Layout {
            nb::layout(&self.s.doc, self.s.doc.get(self.id).unwrap())
        }

        /// The elements of `of` drawn as `role`.
        fn of(&self, of: ObjectId, role: &str) -> Vec<ObjectId> {
            crate::graphics::elements(&self.s.doc, self.page)
                .into_iter()
                .filter(|e| hb::source_of(e) == Some(of) && e.text(hdi::ROLE_KEY) == role)
                .map(|e| e.id)
                .collect()
        }

        fn middle(&self, ids: &[ObjectId]) -> Point {
            let r = ids
                .iter()
                .filter_map(|e| crate::graphics::shape_of(self.s.doc.get(*e)?))
                .map(Shape::bounds)
                .reduce(seized_geom::Rect::union)
                .unwrap();
            r.min.mid(r.max)
        }

        /// Moves as the page editor does: what is left to it by itself, then the rest.
        fn transform(&mut self, ids: &[ObjectId], t: &Transform) -> Result<(), String> {
            let board = self.s.doc.get(self.id).unwrap();
            let m = transform(&self.s.doc, board, self.page, ids, t)?;
            let mut changes: Vec<Change> = m
                .rest
                .iter()
                .map(|e| {
                    let s = crate::graphics::shape_of(self.s.doc.get(*e).unwrap()).unwrap();
                    crate::graphics::set_shape(*e, s.transform(t))
                })
                .collect();
            changes.extend(m.changes);
            apply_raw(&mut self.s.doc, changes);
            if m.derive {
                self.s.update(self.id, &settings());
            }
            Ok(())
        }
    }

    #[test]
    fn a_moved_symbol_stays_where_it_was_put_through_update() {
        // HDOC-042, HDOC-050: a connector's symbol dragged, then turned and enlarged, is drawn
        // so by every Update.
        let mut b = Board::new(DocKind::Nailboard);
        let x = b.s.connectors[0];
        let was = b.middle(&b.of(x, "symbol"));
        let one = b.of(x, "symbol")[0];
        b.transform(&[one], &Transform::translate(pt(12.0, 30.0)))
            .unwrap();
        let now = b.middle(&b.of(x, "symbol"));
        assert!(now.approx_eq(was + pt(12.0, 30.0)), "{was:?} {now:?}");
        b.s.update(b.id, &settings());
        assert!(b.middle(&b.of(x, "symbol")).approx_eq(now));
        // Turned about its middle and doubled: the middle stays, the size does not.
        let one = b.of(x, "symbol")[0];
        let turn = Transform::rotate(90.0, now).then(Transform::scale(2.0, now));
        let size = |b: &Board| {
            b.of(x, "symbol")
                .iter()
                .filter_map(|e| crate::graphics::shape_of(b.s.doc.get(*e).unwrap()))
                .map(Shape::bounds)
                .reduce(seized_geom::Rect::union)
                .map(|r| (r.width(), r.height()))
                .unwrap()
        };
        let before = size(&b);
        b.transform(&[one], &turn).unwrap();
        b.s.update(b.id, &settings());
        let after = size(&b);
        assert!(
            (after.0 - 2.0 * before.1).abs() < 1e-6,
            "{before:?} {after:?}"
        );
        assert!((after.1 - 2.0 * before.0).abs() < 1e-6);
        assert!(b.middle(&b.of(x, "symbol")).approx_eq(now));
    }

    #[test]
    fn dragging_one_line_turns_its_segment_and_keeps_every_length() {
        // HDOC-043: the segment turns about its base point, snapped to the rotation grid; what
        // lies beyond follows, the rest stays.
        let mut b = Board::new(DocKind::Nailboard);
        let before = b.layout();
        let k = (0..before.segments.len())
            .find(|k| {
                let s = &before.segments[*k];
                s.source == b.s.bundles[1] && before.from[s.b.max(s.a)].is_some()
            })
            .unwrap();
        let (far, near, _) = ends(&before, k).unwrap();
        let line = b
            .of(b.s.bundles[1], "bundle")
            .into_iter()
            .find(|e| {
                let s = crate::graphics::shape_of(b.s.doc.get(*e).unwrap()).unwrap();
                segment_near(&before, Some(b.s.bundles[1]), place_of(s)) == Some(k)
            })
            .unwrap();
        let (p, q) = (before.point(near), before.point(far));
        let hold = p.mid(q);
        let want = (q - p).angle() + 47.0;
        let to = p + pt(want.to_radians().cos(), want.to_radians().sin()) * 100.0;
        b.transform(&[line], &Transform::translate(to - hold))
            .unwrap();
        let after = b.layout();
        let d = after.point(far) - after.point(near);
        assert!((d.length() - (q - p).length()).abs() < 1e-6);
        let off = (d.angle() / 15.0 - (d.angle() / 15.0).round()).abs();
        assert!(off < 1e-6, "{} is on the grid", d.angle());
        assert!(after.point(near).approx_eq(p), "the base point stays");
        // HPRJ-004: with the base point set to the other end that one stays instead.
        let (p, q) = (after.point(near), after.point(far));
        let board = b.s.doc.get(b.id).unwrap();
        let id = ends(&after, k).unwrap().2;
        let cs = move_segment_about(&b.s.doc, board, &after, id, near, (q - p).angle() + 90.0);
        apply_raw(&mut b.s.doc, cs.unwrap());
        let now = b.layout();
        assert!(now.point(far).approx_eq(q), "{:?} {q:?}", now.point(far));
        let turned = now.point(far) - now.point(near);
        assert!((turned.length() - (q - p).length()).abs() < 1e-6);
        assert!(!now.point(near).approx_eq(p));
    }

    #[test]
    fn a_harness_has_a_scale_of_two_whole_numbers() {
        // HDOC-031: the harness as a whole, its dimensions and its first point kept.
        let mut b = Board::new(DocKind::Nailboard);
        let source = nb::sources(b.s.doc.get(b.id).unwrap())[0];
        let of = |b: &Board| harness_scale(&b.s.doc, b.s.doc.get(b.id).unwrap(), &source);
        assert_eq!(of(&b), Some([1, 1]));
        let before = b.layout();
        for (to, k) in [([2, 3], 2.0 / 3.0), ([1, 4], 0.25), ([1, 1], 1.0)] {
            let c = scale_harness(&b.s.doc, b.s.doc.get(b.id).unwrap(), &source, to).unwrap();
            apply_raw(&mut b.s.doc, c);
            assert_eq!(of(&b), Some(to));
            let l = b.layout();
            for (x, y) in l.segments.iter().zip(&before.segments) {
                let drawn = |l: &Layout, s: &crate::harness_drawing_layout::Segment| {
                    l.point(s.a).distance(l.point(s.b))
                };
                assert!((drawn(&l, x) - k * drawn(&before, y)).abs() < 1e-6);
                assert!((x.length - y.length).abs() < 1e-6);
            }
        }
        let board = b.s.doc.get(b.id).unwrap();
        assert!(scale_harness(&b.s.doc, board, &source, [0, 1]).is_err());
        assert_eq!(ratio(1.5), [3, 2]);
        assert_eq!(ratio(1.0 / 7.0), [1, 7]);
    }

    #[test]
    fn a_whole_harness_turns_and_grows_and_its_dimensions_stay_true() {
        // HDOC-042: nailboards scale entire harnesses.
        let mut b = Board::new(DocKind::Nailboard);
        let values = |b: &Board| -> Vec<String> {
            let mut v: Vec<String> = crate::graphics::elements(&b.s.doc, b.page)
                .into_iter()
                .filter(|e| e.text(hdi::ROLE_KEY) == "dimension")
                .map(|e| e.text(crate::dimension::MANUAL_KEY).to_string())
                .collect();
            v.sort();
            v
        };
        let (l, shown) = (b.layout(), values(&b));
        let all: Vec<ObjectId> = crate::graphics::elements(&b.s.doc, b.page)
            .into_iter()
            .map(|e| e.id)
            .collect();
        let c = pt(100.0, 100.0);
        let t = Transform::rotate(30.0, c).then(Transform::scale(1.5, c));
        b.transform(&all, &t).unwrap();
        let after = b.layout();
        for n in 0..l.nodes.len() {
            assert!(
                after.point(n).approx_eq(t.apply(l.point(n))),
                "{n}: {:?} {:?}",
                after.point(n),
                t.apply(l.point(n))
            );
        }
        assert_eq!(values(&b), shown);
        // Back again by the opposite.
        let all: Vec<ObjectId> = crate::graphics::elements(&b.s.doc, b.page)
            .into_iter()
            .map(|e| e.id)
            .collect();
        let back = Transform::scale(1.0 / 1.5, c).then(Transform::rotate(-30.0, c));
        b.transform(&all, &back).unwrap();
        let after = b.layout();
        for n in 0..l.nodes.len() {
            assert!(after.point(n).distance(l.point(n)) < 1e-6);
        }
    }

    #[test]
    fn a_bound_element_and_a_tag_keep_the_place_they_were_dragged_to() {
        // HDOC-024: a bound element moved by hand keeps its new distance from its point.
        let mut b = Board::new(DocKind::Nailboard);
        let at = bb::choices_on_page(&b.s.doc, b.page)[0];
        let to = bb::nail_places(&b.s.doc, b.page, at, 5.0, bb::NAIL_SIZE).unwrap()[0];
        let (nail, cs) = bb::nail(&b.s.doc, b.page, at, to, bb::NAIL_SIZE).unwrap();
        apply_raw(&mut b.s.doc, cs);
        let was = b.middle(&[nail]);
        b.transform(&[nail], &Transform::translate(pt(7.0, -4.0)))
            .unwrap();
        b.s.update(b.id, &settings());
        assert!(b.middle(&[nail]).approx_eq(was + pt(7.0, -4.0)));
        // HDOC-013: a bundle's name takes the end of its leader along.
        let of = b.s.bundles[0];
        let mut set = hdi::named(&b.s.doc, hdi::STANDARD).unwrap();
        set.set("bundle.place", hdi::Setting::Bool(true)).unwrap();
        let cs = hdi::put(&b.s.doc, set).unwrap();
        apply_raw(&mut b.s.doc, cs);
        b.s.update(b.id, &settings());
        let text = |b: &Board| {
            b.of(of, "bundle_tag")
                .into_iter()
                .find(|e| b.s.doc.get(*e).unwrap().class == crate::props::class::TEXT)
        };
        let Some(t) = text(&b) else {
            panic!("the bundle has a tag")
        };
        let was = b.middle(&[t]);
        b.transform(&[t], &Transform::translate(pt(3.0, 40.0)))
            .unwrap();
        b.s.update(b.id, &settings());
        let now = b.middle(&[text(&b).unwrap()]);
        assert!(now.approx_eq(was + pt(3.0, 40.0)), "{was:?} {now:?}");
    }

    #[test]
    fn a_cable_unit_moves_alone_and_is_not_turned() {
        // HDOC-043: cable units and sub-units move; nothing else does.
        let mut b = Board::new(DocKind::CableDrawing);
        let l = b.layout();
        let part = l.part_of(l.segments[0].a);
        let mut now = b.s.doc.get(b.id).unwrap().clone();
        assert!(transform_part(&now, &l, &part, &Transform::rotate(90.0, pt(0.0, 0.0))).is_err());
        let cs = transform_part(&now, &l, &part, &Transform::translate(pt(0.0, -300.0))).unwrap();
        apply_raw(&mut b.s.doc, cs);
        now = b.s.doc.get(b.id).unwrap().clone();
        let after = nb::layout(&b.s.doc, &now);
        for n in 0..l.nodes.len() {
            let by = if part.contains(&n) { -300.0 } else { 0.0 };
            assert!(after.point(n).approx_eq(l.point(n) + pt(0.0, by)), "{n}");
        }
    }

    #[test]
    fn a_table_grows_with_its_texts_and_stays_so() {
        // HDOC-042 AC: a table scaled twice; its factor changes and Update keeps it.
        let mut b = Board::new(DocKind::Nailboard);
        use crate::harness_board_tables as bt;
        let board = b.s.doc.get(b.id).unwrap();
        let cs = bt::place(
            &b.s.doc,
            board,
            &bt::Spec::new(bt::Kind::Bom),
            pt(400.0, 400.0),
        )
        .unwrap();
        apply_raw(&mut b.s.doc, cs);
        let g = bt::tables(&b.s.doc, b.page)[0].id;
        let size = |b: &Board| {
            let r = crate::harness_table::bounds(&b.s.doc, g).unwrap();
            (r.width(), r.height())
        };
        let was = size(&b);
        for _ in 0..2 {
            let one = crate::groups::members(&b.s.doc, g)[0];
            b.transform(&[one], &Transform::scale(1.25, pt(400.0, 400.0)))
                .unwrap();
        }
        let spec = bt::Spec::of(b.s.doc.get(g).unwrap()).unwrap();
        assert_eq!(spec.scale, Some(1.5625));
        let now = size(&b);
        assert!(
            now.0 > was.0 * 1.4 && now.1 > was.1 * 1.2,
            "{was:?} {now:?}"
        );
        b.s.update(b.id, &settings());
        let kept = size(&b);
        assert!((kept.0 - now.0).abs() < 1e-6 && (kept.1 - now.1).abs() < 1e-6);
    }
}
