//! Surface protections (T10.48; spec HWS-028 … HWS-030, HPRJ-084, HPRJ-090): looms, wrap
//! tapes, braided sleeves, flexible tubing, shrink tubing and generic protections covering
//! bundle segments; placed on a bundle (between its end points) or freely through points
//! snapped to the bundles' key points (a bundle made with them); stretched onto an adjacent
//! bundle sharing a point and shrunk off an end one; flexible tubing's fill; and
//! non-graphical shrink tubing on a part with its overlaps.

use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::harness_routing::{self as hr, Segment};
use crate::harness_special as hs;
use crate::object::{Document, Object, ObjectId};
use crate::parts::Part;
use crate::value::Value;

/// A surface protection, under its document.
pub const CLASS: &str = "harness_protection";
pub const PART_KEY: &str = "harness_protection.part";
pub const VARIANT_KEY: &str = "harness_protection.variant";
/// The bundle segments it covers, in order (the routed-segment format).
pub const COVERS_KEY: &str = "harness_protection.covers";
/// Non-graphical shrink tubing on a part (HWS-030).
pub const SHRINK_CLASS: &str = "harness_shrink_tubing";
pub const HOST_KEY: &str = "harness_shrink_tubing.host";
pub const LENGTH_KEY: &str = "harness_shrink_tubing.length";
pub const OVERLAPPING_KEY: &str = "harness_shrink_tubing.overlapping";
pub const OUTER_KEY: &str = "harness_shrink_tubing.outer_overlap";
pub const INNER_KEY: &str = "harness_shrink_tubing.inner_overlap";
/// The longest overlap a cable drawing draws, mm (HWS-030).
pub const DRAWN_OVERLAP_MAX: f64 = 20.0;
/// How near a point snaps to a key point in Free mode, mm (HPRJ-090).
pub const SNAP: f64 = 10.0;

/// The item types that are surface protections (HWS-028).
pub fn is_protection(t: ItemType) -> bool {
    matches!(
        t,
        ItemType::SurfaceProtection
            | ItemType::Loom
            | ItemType::WrapTape
            | ItemType::FlexibleTubing
            | ItemType::BraidedSleeve
            | ItemType::ShrinkTubing
    )
}

/// The segments protection `o` covers.
pub fn covers(o: &Object) -> Vec<Segment> {
    hr::segments(o.text(COVERS_KEY))
}

fn set_covers(id: ObjectId, segs: &[Segment]) -> Change {
    Change::set(id, COVERS_KEY, Value::Text(hr::segments_text(segs)))
}

/// The bundles protection `o` covers, in order, each once.
pub fn bundles(o: &Object) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for s in covers(o) {
        if out.last() != Some(&s.organizer) {
            out.push(s.organizer);
        }
    }
    out
}

fn all_segments(doc: &Document, bundle: &Object) -> Vec<Segment> {
    (0..hpa::points(doc, bundle).len().saturating_sub(1))
        .map(|index| Segment {
            organizer: bundle.id,
            index,
        })
        .collect()
}

fn bundle(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle")
        .ok_or_else(|| "Choose a bundle".to_string())
}

/// Place a surface protection on bundle `on` (HPRJ-090): part `part` (the project's copy)
/// covering it between its end points, of its wire harness.
pub fn place(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    on: ObjectId,
) -> Result<(ObjectId, Change), String> {
    if !hl::item_type(part).is_some_and(is_protection) {
        return Err(format!("{} is no surface protection", Part(part).number()));
    }
    let b = bundle(doc, on)?;
    let mut o = Object::new(CLASS);
    o.parent = Some(document);
    o.props
        .insert_raw(PART_KEY, 0, Value::Text(Part(part).number().into()));
    o.props
        .insert_raw(VARIANT_KEY, 0, Value::Text(Part(part).variant().into()));
    o.props.insert_raw(
        COVERS_KEY,
        0,
        Value::Text(hr::segments_text(&all_segments(doc, b))),
    );
    if let Some(h) = b.get(hg::MEMBER_KEY) {
        o.props.insert_raw(hg::MEMBER_KEY, 0, h.clone());
    }
    Ok((o.id, Change::Insert(o)))
}

/// The key points a Free mode point snaps to (HPRJ-090): the bundles' points.
fn snap(doc: &Document, document: ObjectId, p: [f64; 3]) -> [f64; 3] {
    let q = v3(p[0], p[1], p[2]);
    doc.children(document)
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "bundle")
        .flat_map(|o| hpa::points(doc, o).into_iter().map(|c| c.at))
        .map(|k: Vec3| (k, (k - q).length()))
        .filter(|(_, d)| *d <= SNAP)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(p, |(k, _)| [k.x, k.y, k.z])
}

/// Place a surface protection freely (HPRJ-090, Free mode): through `points`, each snapped
/// to a bundle point within reach, a bundle is made and covered.
pub fn place_free(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    points: &[[f64; 3]],
) -> Result<(ObjectId, ObjectId, Vec<Change>), String> {
    if points.len() < 2 {
        return Err("A protection needs two points".into());
    }
    let pts: Vec<[f64; 3]> = points.iter().map(|p| snap(doc, document, *p)).collect();
    let mut d = Draft::new(PathKind::Bundle, Default::default());
    d.start = Some(End::Free(pts[0]));
    d.points = pts[1..pts.len() - 1].to_vec();
    let (b, mut out) = hpa::finish(doc, document, &d, End::Free(pts[pts.len() - 1]), None)?;
    let mut work = doc.clone();
    crate::command::apply_raw(&mut work, out.clone());
    let (p, c) = place(&work, document, part, b)?;
    out.push(c);
    Ok((b, p, out))
}

fn ends_of(doc: &Document, b: &Object) -> Option<(Vec3, Vec3)> {
    let pts = hpa::points(doc, b);
    Some((pts.first()?.at, pts.last()?.at))
}

fn segment_points(doc: &Document, s: Segment) -> Option<(Vec3, Vec3)> {
    let pts = hpa::points(doc, doc.get(s.organizer)?);
    Some((pts.get(s.index)?.at, pts.get(s.index + 1)?.at))
}

fn same(p: Vec3, q: Vec3) -> bool {
    (p - q).length() <= 1e-6
}

/// The open ends of a run of segments: where its first segment starts and its last one
/// ends, read from their neighbours (a single segment: either end).
fn run_ends(doc: &Document, segs: &[Segment]) -> Option<(Vec<Vec3>, Vec<Vec3>)> {
    let (a0, b0) = segment_points(doc, *segs.first()?)?;
    let (al, bl) = segment_points(doc, *segs.last()?)?;
    if segs.len() == 1 {
        return Some((vec![a0, b0], vec![a0, b0]));
    }
    let (a1, b1) = segment_points(doc, segs[1])?;
    let start = if same(a0, a1) || same(a0, b1) { b0 } else { a0 };
    let (ap, bp) = segment_points(doc, segs[segs.len() - 2])?;
    let end = if same(al, ap) || same(al, bp) { bl } else { al };
    Some((vec![start], vec![end]))
}

/// Whether protection `o` covers one connected run (HWS-038: the surface protection check):
/// each segment shares a point with the next.
pub fn connected(doc: &Document, o: &Object) -> bool {
    covers(o).windows(2).all(
        |w| match (segment_points(doc, w[0]), segment_points(doc, w[1])) {
            (Some((a, b)), Some((c, d))) => same(a, c) || same(a, d) || same(b, c) || same(b, d),
            _ => false,
        },
    )
}

/// Stretch surface protection (HPRJ-084): protection `id` onto bundle `onto`, which shares
/// a point with an open end of what it covers; a single path only.
pub fn stretch(doc: &Document, id: ObjectId, onto: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("Choose a surface protection")?;
    let b = bundle(doc, onto)?;
    if bundles(o).contains(&onto) {
        return Err("The protection covers that bundle already".into());
    }
    let mut segs = covers(o);
    let (starts, ends) = run_ends(doc, &segs).ok_or("The protection covers nothing")?;
    let (ba, bb) = ends_of(doc, b).ok_or("No such bundle")?;
    let mut add = all_segments(doc, b);
    let at = |pts: &[Vec3], p: Vec3| pts.iter().any(|q| same(*q, p));
    if at(&ends, ba) {
        segs.extend(add);
    } else if at(&ends, bb) {
        add.reverse();
        segs.extend(add);
    } else if at(&starts, bb) {
        add.extend(segs);
        segs = add;
    } else if at(&starts, ba) {
        add.reverse();
        add.extend(segs);
        segs = add;
    } else {
        return Err("The bundle shares no point with an end of the protection".into());
    }
    Ok(vec![set_covers(id, &segs)])
}

/// Shrink surface protection (HPRJ-084): protection `id` off bundle `off`, the first or the
/// last it covers; the last one left removes the protection.
pub fn shrink(doc: &Document, id: ObjectId, off: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("Choose a surface protection")?;
    let covered = bundles(o);
    if covered.first() != Some(&off) && covered.last() != Some(&off) {
        return Err("Shrink takes the protection off its first or last bundle".into());
    }
    if covered.len() == 1 {
        return Ok(vec![Change::Remove(id)]);
    }
    let segs: Vec<Segment> = covers(o)
        .into_iter()
        .filter(|s| s.organizer != off)
        .collect();
    Ok(vec![set_covers(id, &segs)])
}

fn dec(o: &Object, k: &str) -> Option<f64> {
    o.get(k)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

/// Flexible tubing's Currently filled (HWS-029), percent: the largest diameter of what it
/// covers over its inside diameter times its fill ratio.
pub fn filled(doc: &Document, o: &Object) -> Option<f64> {
    let part = crate::part_reference::stored(doc, o.text(PART_KEY), o.text(VARIANT_KEY))?;
    if hl::item_type(part) != Some(ItemType::FlexibleTubing) {
        return None;
    }
    let inside = dec(part, hs::INSIDE_DIAMETER_KEY)?;
    let ratio = dec(part, hs::FILL_RATIO_KEY).unwrap_or(100.0) / 100.0;
    let content = bundles(o)
        .iter()
        .filter_map(|b| doc.get(*b))
        .filter_map(|b| dec(b, hpa::DIAMETER_KEY))
        .fold(0.0, f64::max);
    Some(100.0 * content / (inside * ratio))
}

/// Non-graphical shrink tubing's data (HWS-030): its length overall, whether it covers
/// the part or is tucked inside, and its outer and inner overlaps, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shrink {
    pub length: f64,
    pub overlapping: bool,
    pub outer: f64,
    pub inner: f64,
}

/// Non-graphical shrink tubing (HWS-030) on placed part `host`.
pub fn attach_shrink(
    doc: &Document,
    document: ObjectId,
    host: ObjectId,
    part: &Object,
    s: Shrink,
) -> Result<(ObjectId, Change), String> {
    let Shrink {
        length,
        overlapping,
        outer,
        inner,
    } = s;
    if hl::item_type(part) != Some(ItemType::ShrinkTubing) {
        return Err(format!("{} is no shrink tubing", Part(part).number()));
    }
    let h = doc
        .get(host)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .ok_or("Shrink tubing goes on a placed part")?;
    if length <= 0.0 || outer < 0.0 || inner < 0.0 {
        return Err("The lengths must be positive".into());
    }
    let mut o = Object::new(SHRINK_CLASS);
    o.parent = Some(document);
    o.props
        .insert_raw(HOST_KEY, 0, Value::Text(host.0.to_string()));
    o.props
        .insert_raw(PART_KEY, 0, Value::Text(Part(part).number().into()));
    o.props
        .insert_raw(VARIANT_KEY, 0, Value::Text(Part(part).variant().into()));
    for (k, v) in [(LENGTH_KEY, length), (OUTER_KEY, outer), (INNER_KEY, inner)] {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
    o.props
        .insert_raw(OVERLAPPING_KEY, 0, Value::Bool(overlapping));
    if let Some(m) = h.get(hg::MEMBER_KEY) {
        o.props.insert_raw(hg::MEMBER_KEY, 0, m.clone());
    }
    Ok((o.id, Change::Insert(o)))
}

/// The inner and outer overlaps a cable drawing draws (HWS-030): at most 20 mm each.
pub fn drawn_overlaps(o: &Object) -> (f64, f64) {
    let v = |k| {
        o.get(k)
            .and_then(Value::as_dec)
            .unwrap_or(0.0)
            .min(DRAWN_OVERLAP_MAX)
    };
    (v(INNER_KEY), v(OUTER_KEY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use seized_geom::harness_path::Interpolation;

    /// A project document with parts LOOM, TUBE (flexible tubing, 10 mm inside, 100 %),
    /// SHRINK and C; bundles B1 0 to 100 and B2 100 to 200 (sharing the point at 100).
    fn fixture() -> (Document, ObjectId, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        for (n, t, props) in [
            ("LOOM", ItemType::Loom, vec![]),
            (
                "TUBE",
                ItemType::FlexibleTubing,
                vec![(hs::INSIDE_DIAMETER_KEY, 10.0), (hs::FILL_RATIO_KEY, 100.0)],
            ),
            ("SHRINK", ItemType::ShrinkTubing, vec![]),
            ("C", ItemType::Connector, vec![]),
        ] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
            for (k, v) in props {
                p.props.insert_raw(k, 0, Value::Dec(v));
            }
            doc.insert(p);
        }
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let mut bundle = |a: f64, b: f64| {
            let mut dr = Draft::new(PathKind::Bundle, Interpolation::Spline);
            dr.start = Some(End::Free([a, 0.0, 0.0]));
            dr.points = vec![[(a + b) / 2.0, 0.0, 0.0]];
            let (id, cs) =
                hpa::finish(&doc, document, &dr, End::Free([b, 0.0, 0.0]), None).unwrap();
            apply_raw(&mut doc, cs);
            id
        };
        let b1 = bundle(0.0, 100.0);
        let b2 = bundle(100.0, 200.0);
        (doc, document, b1, b2)
    }

    fn part<'a>(doc: &'a Document, n: &str) -> &'a Object {
        crate::part_reference::stored(doc, n, "").unwrap()
    }

    #[test]
    fn a_loom_stretched_over_two_bundles_and_shrunk_back() {
        let (mut doc, document, b1, b2) = fixture();
        assert!(place(&doc, document, part(&doc, "C"), b1).is_err());
        let (l, c) = place(&doc, document, part(&doc, "LOOM"), b1).unwrap();
        apply_raw(&mut doc, vec![c]);
        // HWS-028, HPRJ-084 ACs: one object spans both bundles, then leaves one again.
        let cs = stretch(&doc, l, b2).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(bundles(doc.get(l).unwrap()), vec![b1, b2]);
        assert_eq!(covers(doc.get(l).unwrap()).len(), 4);
        assert!(stretch(&doc, l, b2).is_err());
        let cs = shrink(&doc, l, b2).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(bundles(doc.get(l).unwrap()), vec![b1]);
        // The last bundle left: the protection goes.
        let cs = shrink(&doc, l, b1).unwrap();
        apply_raw(&mut doc, cs);
        assert!(doc.get(l).is_none());
    }

    #[test]
    fn twelve_mm_in_ten_mm_tubing_fills_120_percent() {
        let (mut doc, document, b1, _) = fixture();
        apply_raw(
            &mut doc,
            vec![Change::set(b1, hpa::DIAMETER_KEY, Value::Dec(12.0))],
        );
        let (t, c) = place(&doc, document, part(&doc, "TUBE"), b1).unwrap();
        apply_raw(&mut doc, vec![c]);
        // HWS-029 AC.
        assert!((filled(&doc, doc.get(t).unwrap()).unwrap() - 120.0).abs() < 1e-9);
        apply_raw(
            &mut doc,
            vec![Change::set(b1, hpa::DIAMETER_KEY, Value::Dec(7.0))],
        );
        assert!((filled(&doc, doc.get(t).unwrap()).unwrap() - 70.0).abs() < 1e-9);
    }

    #[test]
    fn a_free_shrink_tube_snaps_to_bundle_points_and_shrink_tubing_on_a_part() {
        let (mut doc, document, _, _) = fixture();
        // HPRJ-090 AC: clicked near the bundle's points, it lands on them.
        let (b, p, cs) = place_free(
            &doc,
            document,
            part(&doc, "SHRINK"),
            &[[1.0, 2.0, 0.0], [49.0, -3.0, 0.0]],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let pts: Vec<[f64; 3]> = hpa::points(&doc, doc.get(b).unwrap())
            .iter()
            .map(|c| [c.at.x, c.at.y, c.at.z])
            .collect();
        assert_eq!(pts, vec![[0.0, 0.0, 0.0], [50.0, 0.0, 0.0]]);
        assert_eq!(bundles(doc.get(p).unwrap()), vec![b]);
        // HWS-030 AC: a 30 mm inner overlap is drawn as 20.
        let (x1, c) = hd::new_placement(document, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        apply_raw(&mut doc, vec![c]);
        let s = Shrink {
            length: 60.0,
            overlapping: true,
            outer: 15.0,
            inner: 30.0,
        };
        let (st, c) = attach_shrink(&doc, document, x1, part(&doc, "SHRINK"), s).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(drawn_overlaps(doc.get(st).unwrap()), (20.0, 15.0));
        assert!(attach_shrink(&doc, document, x1, part(&doc, "LOOM"), s).is_err());
        // Deleting the part takes its shrink tubing.
        let cs = crate::harness_delete::delete(&doc, document, &[x1]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(st).is_none());
    }
}
