//! Organizer edits in harness 3D documents (T10.42; spec HPRJ-076, HPRJ-077): splitting a
//! bundle at an inner control point and merging two bundles at a common point, the paths
//! routed through them following their segments; merging one organizer point onto another
//! (connecting two bundles); and the shared points, common to two or more organizers.

use seized_geom::view3d::Vec3;

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, End, EndSide, PathKind};
use crate::harness_routing::{self as hr, Segment};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The colour shared points are drawn in (HPRJ-077), `#rrggbb`, on the document.
pub const SHARED_COLOR_KEY: &str = "harness_document.shared_point_color";
/// Shared points' colour when the document names none.
pub const DEFAULT_SHARED_COLOR: [u8; 3] = [0xe0, 0x30, 0xa0];

/// Document `document`'s shared point colour.
pub fn shared_color(doc: &Document, document: ObjectId) -> [u8; 3] {
    let t = doc
        .get(document)
        .map(|d| d.text(SHARED_COLOR_KEY).trim().to_string())
        .unwrap_or_default();
    let h = t.strip_prefix('#').unwrap_or(&t);
    let b = |k: usize| h.get(k..k + 2).and_then(|x| u8::from_str_radix(x, 16).ok());
    match (h.len(), b(0), b(2), b(4)) {
        (6, Some(r), Some(g), Some(bl)) => [r, g, bl],
        _ => DEFAULT_SHARED_COLOR,
    }
}

/// How near two points must be to be one shared point, mm.
const SAME: f64 = 1e-6;

/// A bundle, or for Split a cable tray too (HWS-026).
fn splittable(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| {
            o.class == hd::PATH_CLASS && matches!(o.text(hd::PATH_KIND_KEY), "bundle" | "tray")
        })
        .ok_or_else(|| "Choose a bundle or a cable tray".to_string())
}

fn bundle(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle")
        .ok_or_else(|| "Choose a bundle".to_string())
}

fn position(c: &Object) -> [f64; 3] {
    hpa::CP_POSITION_KEYS.map(|k| c.get(k).and_then(Value::as_dec).unwrap_or(0.0))
}

fn order(id: ObjectId, k: usize) -> Change {
    Change::set(id, hpa::CP_ORDER_KEY, Value::Int(k as i64))
}

/// The changes giving every path of `document` routed through organizers `from` the
/// segments `map` gives them instead.
fn remap_routes(
    doc: &Document,
    document: ObjectId,
    from: &[ObjectId],
    map: &dyn Fn(Segment) -> Segment,
) -> Vec<Change> {
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS)
        .filter_map(|o| {
            let before = hr::routed(o);
            if !before.iter().any(|s| from.contains(&s.organizer)) {
                return None;
            }
            let after: Vec<Segment> = before
                .into_iter()
                .map(|s| {
                    if from.contains(&s.organizer) {
                        map(s)
                    } else {
                        s
                    }
                })
                .collect();
            Some(hr::set_routed(o.id, &after))
        })
        .collect()
}

/// Split bundle (HPRJ-076): bundle `id` split at its inner control point `cp`, which
/// becomes the common point of the bundle (up to it) and a new bundle (from it on); the
/// paths routed through the later segments run through the new bundle's.
pub fn split(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    cp: ObjectId,
) -> Result<(ObjectId, Vec<Change>), String> {
    let o = splittable(doc, id)?;
    let cps = hpa::control_points(doc, id);
    let k = cps
        .iter()
        .position(|c| c.id == cp)
        .ok_or("Choose an inner control point of the bundle")?;
    // The split point becomes two ends, which hold no loop (HPRJ-082).
    if doc.children(document).any(|l| {
        l.class == crate::harness_loops::CLASS
            && l.text(crate::harness_loops::AT_KEY) == cp.0.to_string()
    }) {
        return Err("Remove the loop on the point first".into());
    }
    let at = position(cps[k]);
    // The new bundle: the old one's own data, its own name, from the split point to the
    // old end.
    let mut new = Object::new(hd::PATH_CLASS);
    new.parent = Some(document);
    for (key, slot, v) in o.props.iter() {
        if key != hr::ROUTED_KEY {
            new.props.insert_raw(key, slot, v.clone());
        }
    }
    new.props.insert_raw(
        hd::NAME_KEY,
        0,
        Value::Text(hpa::next_name(
            doc,
            document,
            if crate::harness_trays::is_tray(o) {
                PathKind::Tray
            } else {
                PathKind::Bundle
            },
        )),
    );
    let new_id = new.id;
    let mut out = vec![Change::Insert(new)];
    out.extend(hpa::end_changes(new_id, EndSide::A, End::Free(at)));
    out.extend(hpa::end_changes(id, EndSide::B, End::Free(at)));
    out.push(Change::Remove(cp));
    for (n, c) in cps[k + 1..].iter().enumerate() {
        out.push(Change::SetParent {
            id: c.id,
            parent: Some(new_id),
        });
        out.push(order(c.id, n));
    }
    // Segments 0..=k stay; segment j > k is the new bundle's j - k - 1.
    out.extend(remap_routes(doc, document, &[id], &|s| {
        if s.index <= k {
            s
        } else {
            Segment {
                organizer: new_id,
                index: s.index - k - 1,
            }
        }
    }));
    Ok((new_id, out))
}

/// One bundle's part in a merge: its ends, its control points and how its segments are
/// numbered in the merged bundle.
struct Part<'a> {
    id: ObjectId,
    reversed: bool,
    start: End,
    end: End,
    cps: Vec<&'a Object>,
}

impl<'a> Part<'a> {
    fn of(doc: &'a Document, o: &'a Object, reversed: bool) -> Part<'a> {
        let mut cps = hpa::control_points(doc, o.id);
        let (mut start, mut end) = (hpa::end(o, EndSide::A), hpa::end(o, EndSide::B));
        if reversed {
            cps.reverse();
            std::mem::swap(&mut start, &mut end);
        }
        Part {
            id: o.id,
            reversed,
            start,
            end,
            cps,
        }
    }

    fn segments(&self) -> usize {
        self.cps.len() + 1
    }

    /// Its segment `s` in the merged bundle, which numbers it from `offset`.
    fn index(&self, s: usize, offset: usize) -> usize {
        offset
            + if self.reversed {
                self.segments() - 1 - s
            } else {
                s
            }
    }
}

/// Merge bundles (HPRJ-076): bundles `a` and `b`, which have an end in common (within the
/// connection threshold), become bundle `a`; the common point becomes one of its control
/// points, `b` goes, and the paths routed through either run through `a`'s segments.
pub fn merge(
    doc: &Document,
    document: ObjectId,
    a: ObjectId,
    b: ObjectId,
) -> Result<Vec<Change>, String> {
    if a == b {
        return Err("Choose two bundles".into());
    }
    let (oa, ob) = (bundle(doc, a)?, bundle(doc, b)?);
    let tol = hr::threshold(doc, document);
    let at = |o: &Object, s: EndSide| {
        hpa::end_position(doc, hpa::end(o, s)).map(|p| seized_geom::view3d::v3(p[0], p[1], p[2]))
    };
    let meet = |sa: EndSide, sb: EndSide| match (at(oa, sa), at(ob, sb)) {
        (Some(p), Some(q)) => (p - q).length() <= tol,
        _ => false,
    };
    // The merged bundle runs through `first`, then `second`.
    let (first, second) = if meet(EndSide::B, EndSide::A) {
        (Part::of(doc, oa, false), Part::of(doc, ob, false))
    } else if meet(EndSide::B, EndSide::B) {
        (Part::of(doc, oa, false), Part::of(doc, ob, true))
    } else if meet(EndSide::A, EndSide::B) {
        (Part::of(doc, ob, false), Part::of(doc, oa, false))
    } else if meet(EndSide::A, EndSide::A) {
        (Part::of(doc, ob, true), Part::of(doc, oa, false))
    } else {
        return Err("The bundles have no end in common".into());
    };
    let junction = hpa::end_position(doc, first.end).ok_or("The common end has no place")?;
    let mut out = hpa::end_changes(a, EndSide::A, first.start);
    out.extend(hpa::end_changes(a, EndSide::B, second.end));
    // Control points: the first part's, the common point, the second part's.
    let mut n = 0;
    for c in &first.cps {
        if c.parent != Some(a) {
            out.push(Change::SetParent {
                id: c.id,
                parent: Some(a),
            });
        }
        out.push(order(c.id, n));
        n += 1;
    }
    let mut common = Object::new(hpa::CONTROL_POINT_CLASS);
    common.parent = Some(a);
    for (k, v) in hpa::CP_POSITION_KEYS.iter().zip(junction) {
        common.props.insert_raw(k, 0, Value::Dec(v));
    }
    common
        .props
        .insert_raw(hpa::CP_ORDER_KEY, 0, Value::Int(n as i64));
    out.push(Change::Insert(common));
    n += 1;
    for c in &second.cps {
        if c.parent != Some(a) {
            out.push(Change::SetParent {
                id: c.id,
                parent: Some(a),
            });
        }
        out.push(order(c.id, n));
        n += 1;
    }
    let offset = first.segments();
    out.extend(remap_routes(doc, document, &[a, b], &|s| {
        let index = if s.organizer == first.id {
            first.index(s.index, 0)
        } else {
            second.index(s.index, offset)
        };
        Segment {
            organizer: a,
            index,
        }
    }));
    out.push(Change::Remove(b));
    Ok(out)
}

/// A point of an organizer: its place in the path's points (0 the start, the last one the
/// end, the others its control points in order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointRef {
    pub path: ObjectId,
    pub index: usize,
}

/// Whether `p` is an end of its path.
fn is_end(doc: &Document, p: PointRef) -> bool {
    doc.get(p.path)
        .is_some_and(|o| p.index == 0 || p.index + 1 == hpa::points(doc, o).len())
}

fn point_at(doc: &Document, p: PointRef) -> Option<Vec3> {
    hpa::points(doc, doc.get(p.path)?)
        .get(p.index)
        .map(|c| c.at)
}

/// The organizer points of `document` common to two or more organizers (HPRJ-077), drawn
/// in the shared point colour.
pub fn shared_points(doc: &Document, document: ObjectId) -> Vec<Vec3> {
    let organizers: Vec<(ObjectId, Vec<Vec3>)> = doc
        .children(document)
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle")
        .map(|o| (o.id, hpa::points(doc, o).iter().map(|p| p.at).collect()))
        .collect();
    let mut out: Vec<Vec3> = Vec::new();
    for (id, pts) in &organizers {
        for p in pts {
            let elsewhere = organizers
                .iter()
                .any(|(other, q)| other != id && q.iter().any(|x| (*x - *p).length() <= SAME));
            if elsewhere && !out.iter().any(|x| (*x - *p).length() <= SAME) {
                out.push(*p);
            }
        }
    }
    out
}

/// Merge control points (HPRJ-077: connect two bundles): point `from` moves onto point
/// `to`, which shares it from then on. An inner point moves only onto an end or a shared
/// point; an end moves onto any point. An end on a pin does not move.
pub fn merge_points(
    doc: &Document,
    document: ObjectId,
    from: PointRef,
    to: PointRef,
) -> Result<Vec<Change>, String> {
    if from.path == to.path {
        return Err("Choose points of two organizers".into());
    }
    let target = point_at(doc, to).ok_or("No such target point")?;
    point_at(doc, from).ok_or("No such point")?;
    let shared = shared_points(doc, document)
        .iter()
        .any(|p| (*p - target).length() <= SAME);
    if !is_end(doc, from) && !is_end(doc, to) && !shared {
        return Err("An inner point merges only with an end or a shared point".into());
    }
    let o = doc.get(from.path).ok_or("No such path")?;
    let at = [target.x, target.y, target.z];
    let n = hpa::points(doc, o).len();
    if from.index == 0 || from.index + 1 == n {
        let side = if from.index == 0 {
            EndSide::A
        } else {
            EndSide::B
        };
        if !matches!(hpa::end(o, side), End::Free(_)) {
            return Err("An end on a pin does not move".into());
        }
        return Ok(hpa::end_changes(o.id, side, End::Free(at)));
    }
    let cp = hpa::control_points(doc, o.id)[from.index - 1];
    Ok(hpa::CP_POSITION_KEYS
        .iter()
        .zip(at)
        .map(|(k, v)| Change::set(cp.id, k, Value::Dec(v)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::Draft;
    use seized_geom::harness_path::Interpolation;
    use seized_geom::view3d::v3;

    fn document() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let id = d.id;
        doc.insert(d);
        (doc, id)
    }

    fn bundle_through(doc: &mut Document, document: ObjectId, pts: &[[f64; 3]]) -> ObjectId {
        let mut d = Draft::new(PathKind::Bundle, Interpolation::Spline);
        d.start = Some(End::Free(pts[0]));
        d.points = pts[1..pts.len() - 1].to_vec();
        let (id, cs) = hpa::finish(doc, document, &d, End::Free(pts[pts.len() - 1]), None).unwrap();
        apply_raw(doc, cs);
        id
    }

    fn segments(doc: &Document, id: ObjectId) -> usize {
        hpa::points(doc, doc.get(id).unwrap()).len() - 1
    }

    #[test]
    fn a_bundle_split_and_merged_keeps_its_segments_and_its_content() {
        let (mut doc, document) = document();
        let b = bundle_through(
            &mut doc,
            document,
            &[
                [0.0; 3],
                [50.0, 0.0, 0.0],
                [100.0, 0.0, 0.0],
                [150.0, 0.0, 0.0],
                [200.0, 0.0, 0.0],
            ],
        );
        assert_eq!(segments(&doc, b), 4);
        // A wire routed through all four segments.
        let w = bundle_through(&mut doc, document, &[[0.0, 1.0, 0.0], [200.0, 1.0, 0.0]]);
        let all: Vec<Segment> = (0..4)
            .map(|index| Segment {
                organizer: b,
                index,
            })
            .collect();
        apply_raw(&mut doc, vec![hr::set_routed(w, &all)]);
        // HPRJ-076: split at the point at 100.
        let cp = hpa::control_points(&doc, b)[1].id;
        let (n, cs) = split(&doc, document, b, cp).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!((segments(&doc, b), segments(&doc, n)), (2, 2));
        let at = |id| hpa::points(&doc, doc.get(id).unwrap())[0].at;
        assert_eq!(at(n), v3(100.0, 0.0, 0.0));
        let through: Vec<(ObjectId, usize)> = hr::routed(doc.get(w).unwrap())
            .iter()
            .map(|s| (s.organizer, s.index))
            .collect();
        assert_eq!(through, vec![(b, 0), (b, 1), (n, 0), (n, 1)]);
        assert!(split(&doc, document, b, n).is_err());
        // Merged again: the original segment count and the wire's route.
        let cs = merge(&doc, document, n, b).unwrap();
        apply_raw(&mut doc, cs);
        assert!(doc.get(b).is_none());
        assert_eq!(segments(&doc, n), 4);
        let through: Vec<(ObjectId, usize)> = hr::routed(doc.get(w).unwrap())
            .iter()
            .map(|s| (s.organizer, s.index))
            .collect();
        assert_eq!(through, vec![(n, 0), (n, 1), (n, 2), (n, 3)]);
        let xs: Vec<f64> = hpa::points(&doc, doc.get(n).unwrap())
            .iter()
            .map(|p| p.at.x)
            .collect();
        assert_eq!(xs, vec![0.0, 50.0, 100.0, 150.0, 200.0]);
        // Bundles apart do not merge.
        let far = bundle_through(&mut doc, document, &[[500.0, 0.0, 0.0], [600.0, 0.0, 0.0]]);
        assert!(merge(&doc, document, n, far).is_err());
    }

    #[test]
    fn an_inner_point_merged_with_an_end_is_shared() {
        let (mut doc, document) = document();
        let a = bundle_through(
            &mut doc,
            document,
            &[[0.0; 3], [50.0, 0.0, 0.0], [100.0, 0.0, 0.0]],
        );
        let b = bundle_through(
            &mut doc,
            document,
            &[[50.0, 50.0, 0.0], [50.0, 80.0, 0.0], [50.0, 100.0, 0.0]],
        );
        assert!(shared_points(&doc, document).is_empty());
        let inner = PointRef { path: a, index: 1 };
        // Inner onto inner is refused.
        assert!(merge_points(&doc, document, inner, PointRef { path: b, index: 1 }).is_err());
        // HPRJ-077 AC: a's inner point onto b's end: shared, in the shared colour.
        let cs = merge_points(&doc, document, inner, PointRef { path: b, index: 0 }).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(shared_points(&doc, document), vec![v3(50.0, 50.0, 0.0)]);
        assert_eq!(shared_color(&doc, document), DEFAULT_SHARED_COLOR);
        apply_raw(
            &mut doc,
            vec![Change::set(
                document,
                SHARED_COLOR_KEY,
                Value::Text("#102030".into()),
            )],
        );
        assert_eq!(shared_color(&doc, document), [0x10, 0x20, 0x30]);
        // An end moves onto an inner point.
        let cs = merge_points(
            &doc,
            document,
            PointRef { path: b, index: 2 },
            PointRef { path: a, index: 2 },
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(shared_points(&doc, document).len(), 2);
    }

    #[test]
    fn a_loop_of_two_turns_adds_its_length_to_the_host() {
        use crate::harness_loops as lp;
        let (mut doc, document) = document();
        let b = bundle_through(
            &mut doc,
            document,
            &[[0.0; 3], [50.0, 0.0, 0.0], [100.0, 0.0, 0.0]],
        );
        let before = hr::length(&doc, doc.get(b).unwrap());
        let cp = hpa::control_points(&doc, b)[0].id;
        // HPRJ-082 AC: two turns of 10 mm.
        let (l, c) = lp::add(&doc, document, cp, 10.0, 2).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(split(&doc, document, b, cp).is_err());
        let added = hr::length(&doc, doc.get(b).unwrap()) - before;
        assert!((added - lp::turns_length(10.0, 2)).abs() < 1e-9);
        assert!((added - 20.0 * std::f64::consts::PI).abs() < 1e-9);
        assert_eq!(lp::host(&doc, doc.get(l).unwrap()), Some(b));
        assert!(lp::add(&doc, document, cp, 10.0, 0).is_err());
        assert!(lp::add(&doc, document, b, 10.0, 1).is_err());
        let cs = lp::set_turns(doc.get(l).unwrap(), 10.0, 3).unwrap();
        apply_raw(&mut doc, cs);
        assert!(
            (lp::embedded(&doc, doc.get(b).unwrap()) - 30.0 * std::f64::consts::PI).abs() < 1e-9
        );
    }
}
