//! Cable ducts (T10.49; spec HWS-027): straight library parts of a fixed width and height
//! placed between two points (the second defaulting to the delivery length along X),
//! routed into as organizers; ducts close to each other connected for auto-routing (an
//! end within the average of the width and height plus 50 mm of another duct's axis, or
//! only of its ends when that duct is solid) and marked connected once a route crosses
//! them; minimum and maximum fill ratios.

use std::collections::BTreeMap;

use seized_geom::harness_path::Interpolation;
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::harness_routing::{self as hr, Segment};
use crate::harness_special as hs;
use crate::object::{Document, Object, ObjectId};
use crate::parts::Part;
use crate::routing3d::{Edge, Entry, Network};
use crate::value::Value;

/// The ducts a duct is connected to (HWS-027), ids one per line.
pub const CONNECTED_KEY: &str = "harness_path.connected_ducts";
/// What is added to the average of width and height to reach a neighbour, mm (HWS-027).
pub const REACH_EXTRA: f64 = 50.0;
/// The length of a duct placed by one point when its part gives none, mm.
pub const DEFAULT_LENGTH: f64 = 1000.0;

/// Whether path `o` is a cable duct.
pub fn is_duct(o: &Object) -> bool {
    o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == PathKind::Duct.key()
}

fn dec(o: &Object, k: &str) -> Option<f64> {
    o.get(k)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

/// Duct `o`'s library part in the project's parts copy.
fn part<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    crate::part_reference::stored(doc, o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))
}

/// A duct's width and height, mm, from its library part: never changed in the document
/// (HWS-027).
pub fn dimensions(doc: &Document, o: &Object) -> (f64, f64) {
    let p = part(doc, o);
    let get = |k| p.and_then(|p| dec(p, k)).unwrap_or(0.0);
    (
        get(crate::part_data::WIDTH_KEY),
        get(crate::part_data::HEIGHT_KEY),
    )
}

/// Whether duct `o` is solid: conductors enter at its ends only (HWS-027).
pub fn solid(doc: &Document, o: &Object) -> bool {
    part(doc, o)
        .and_then(|p| p.get(hs::SOLID_KEY))
        .and_then(Value::as_bool)
        == Some(true)
}

/// How near another duct's end must come to connect to duct `o` (HWS-027).
pub fn reach(doc: &Document, o: &Object) -> f64 {
    let (w, h) = dimensions(doc, o);
    (w + h) / 2.0 + REACH_EXTRA
}

/// Place a cable duct (HWS-027) of library part `part` from `a` to `b`, or along X by its
/// delivery length.
pub fn place(
    doc: &Document,
    document: ObjectId,
    part: &Object,
    a: [f64; 3],
    b: Option<[f64; 3]>,
) -> Result<(ObjectId, Vec<Change>), String> {
    if hl::item_type(part) != Some(ItemType::CableDuct) {
        return Err(format!("{} is no cable duct", Part(part).number()));
    }
    let b = b.unwrap_or_else(|| {
        let l = dec(part, hs::DELIVERY_LENGTH_KEY).unwrap_or(DEFAULT_LENGTH);
        [a[0] + l, a[1], a[2]]
    });
    let mut d = Draft::new(PathKind::Duct, Interpolation::RoundedCorners);
    d.start = Some(End::Free(a));
    hpa::finish(
        doc,
        document,
        &d,
        End::Free(b),
        Some((Part(part).number(), Part(part).variant())),
    )
}

/// The ducts duct `o` is marked connected to.
pub fn connected(o: &Object) -> Vec<ObjectId> {
    o.text(CONNECTED_KEY)
        .lines()
        .filter_map(ObjectId::parse)
        .collect()
}

/// The routing graph's links between ducts (HWS-027): each end of a duct within reach of
/// another duct's axis (of its ends, when solid) joined to the nearest point there, which
/// splits that duct's edge.
pub(crate) fn link(
    doc: &Document,
    net: &mut Network,
    segs: &mut BTreeMap<(usize, usize), Segment>,
) {
    let ducts: Vec<(ObjectId, usize, usize)> = segs
        .iter()
        .filter(|((a, b), s)| a < b && doc.get(s.organizer).is_some_and(is_duct))
        .map(|((a, b), s)| (s.organizer, *a, *b))
        .collect();
    for &(d1, a1, b1) in &ducts {
        let Some(o1) = doc.get(d1) else { continue };
        let r = reach(doc, o1);
        let is_solid = solid(doc, o1);
        for &(d2, a2, b2) in &ducts {
            if d1 == d2 {
                continue;
            }
            for e in [a2, b2] {
                if [a1, b1].contains(&e) {
                    continue;
                }
                let p = net.nodes[e];
                let (pa, pb) = (net.nodes[a1], net.nodes[b1]);
                let at = if is_solid {
                    [a1, b1]
                        .into_iter()
                        .find(|n| (net.nodes[*n] - p).length() <= r)
                } else {
                    let d = pb - pa;
                    let len2 = d.dot(d);
                    if len2 < 1e-12 {
                        continue;
                    }
                    let t = ((p - pa).dot(d) / len2).clamp(0.0, 1.0);
                    let q = pa + d * t;
                    if (q - p).length() > r {
                        None
                    } else if t <= 1e-9 {
                        Some(a1)
                    } else if t >= 1.0 - 1e-9 {
                        Some(b1)
                    } else {
                        // A point inside the duct: its edge split there.
                        net.nodes.push(q);
                        let n = net.nodes.len() - 1;
                        let s = Segment {
                            organizer: d1,
                            index: 0,
                        };
                        for (x, y) in [(a1, n), (n, b1)] {
                            net.edges.push(Edge {
                                a: x,
                                b: y,
                                length: (net.nodes[x] - net.nodes[y]).length(),
                                source: d1,
                                entry: Entry::Ends,
                            });
                            segs.insert((x, y), s);
                            segs.insert((y, x), s);
                        }
                        Some(n)
                    }
                };
                if let Some(n) = at {
                    // The step between the ducts belongs to neither.
                    net.edges.push(Edge {
                        a: e,
                        b: n,
                        length: (net.nodes[n] - p).length(),
                        source: d2,
                        entry: Entry::Ends,
                    });
                }
            }
        }
    }
}

/// The changes marking connected each two ducts a route crosses one after the other
/// (HWS-027).
pub(crate) fn mark_connected(doc: &Document, route: &[Segment]) -> Vec<Change> {
    let mut add: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for w in route.windows(2) {
        let (x, y) = (w[0].organizer, w[1].organizer);
        if x == y {
            continue;
        }
        let (Some(ox), Some(oy)) = (doc.get(x), doc.get(y)) else {
            continue;
        };
        if is_duct(ox) && is_duct(oy) {
            add.entry(x).or_default().push(y);
            add.entry(y).or_default().push(x);
        }
    }
    let mut out = Vec::new();
    for (d, new) in add {
        let Some(o) = doc.get(d) else { continue };
        let mut all = connected(o);
        let before = all.len();
        for n in new {
            if !all.contains(&n) {
                all.push(n);
            }
        }
        if all.len() != before {
            let text: Vec<String> = all.iter().map(|x| x.0.to_string()).collect();
            out.push(Change::set(d, CONNECTED_KEY, Value::Text(text.join("\n"))));
        }
    }
    out
}

/// Minimum and maximum fill ratio (HWS-027), percent: the conductors' summed
/// cross-sections over the duct's, spacing ignored, where the fewest and the most of them
/// meet. Every routed path is taken to run the duct's whole length, so the two agree.
pub fn fill(doc: &Document, document: ObjectId, o: &Object) -> Option<(f64, f64)> {
    let (w, h) = dimensions(doc, o);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let content: f64 = hr::content(doc, document, o.id)
        .iter()
        .filter_map(|c| doc.get(*c))
        .map(|c| {
            let d = hr::outside(doc, c);
            std::f64::consts::PI * d * d / 4.0
        })
        .fold(0.0, |s, x| s + x);
    let f = 100.0 * content / (w * h);
    Some((f, f))
}

/// A duct's axis as two points.
pub fn axis(doc: &Document, o: &Object) -> Option<(Vec3, Vec3)> {
    let pts = hpa::points(doc, o);
    Some((pts.first()?.at, pts.last()?.at))
}

/// The up direction ducts are drawn with (HWS-027: from the application's settings).
pub fn up() -> Vec3 {
    v3(0.0, 0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_paths::EndSide;

    struct F {
        doc: Document,
        document: ObjectId,
    }

    fn fixture(solid: bool) -> F {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut p = Object::new(crate::parts::CLASS);
        p.parent = Some(sid);
        p.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("DUCT".into()));
        p.props.insert_raw(
            hl::TYPE_KEY,
            0,
            Value::Text(ItemType::CableDuct.key().into()),
        );
        for (k, v) in [
            (crate::part_data::WIDTH_KEY, 40.0),
            (crate::part_data::HEIGHT_KEY, 60.0),
            (hs::DELIVERY_LENGTH_KEY, 500.0),
        ] {
            p.props.insert_raw(k, 0, Value::Dec(v));
        }
        p.props.insert_raw(hs::SOLID_KEY, 0, Value::Bool(solid));
        doc.insert(p);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        F { doc, document }
    }

    fn duct(f: &mut F, a: [f64; 3], b: Option<[f64; 3]>) -> ObjectId {
        let part = crate::part_reference::stored(&f.doc, "DUCT", "")
            .unwrap()
            .clone();
        let (id, cs) = place(&f.doc, f.document, &part, a, b).unwrap();
        apply_raw(&mut f.doc, cs);
        id
    }

    fn bundle(f: &mut F, a: [f64; 3], b: [f64; 3]) -> ObjectId {
        let mut d = Draft::new(PathKind::Bundle, Interpolation::Spline);
        d.start = Some(End::Free(a));
        let (id, cs) = hpa::finish(&f.doc, f.document, &d, End::Free(b), None).unwrap();
        apply_raw(&mut f.doc, cs);
        id
    }

    const DUCTS: hr::Targets = hr::Targets {
        into_bundles: false,
        into_cables: false,
        into_trays: false,
        into_ducts: true,
        control_points: false,
    };

    #[test]
    fn two_ducts_end_to_end_are_marked_connected_by_auto_routing_across_them() {
        let mut f = fixture(false);
        // One by its delivery length, the next starting 30 mm on (within 50 + 50 mm).
        let d1 = duct(&mut f, [0.0; 3], None);
        let d2 = duct(&mut f, [530.0, 0.0, 0.0], Some([1030.0, 0.0, 0.0]));
        let o = f.doc.get(d1).unwrap();
        assert_eq!(hpa::points(&f.doc, o)[1].at, v3(500.0, 0.0, 0.0));
        assert_eq!(dimensions(&f.doc, o), (40.0, 60.0));
        assert_eq!(reach(&f.doc, o), 100.0);
        let b = bundle(&mut f, [0.0, 0.0, 10.0], [1030.0, 0.0, 10.0]);
        let cs = hr::auto_route(&f.doc, f.document, b, &DUCTS).unwrap();
        apply_raw(&mut f.doc, cs);
        let route = hr::routed(f.doc.get(b).unwrap());
        assert_eq!(
            route.iter().map(|s| s.organizer).collect::<Vec<_>>(),
            vec![d1, d2]
        );
        assert_eq!(connected(f.doc.get(d1).unwrap()), vec![d2]);
        assert_eq!(connected(f.doc.get(d2).unwrap()), vec![d1]);
        // A 10 mm bundle in 40 x 60.
        let (lo, hi) = fill(&f.doc, f.document, f.doc.get(d1).unwrap()).unwrap();
        assert!((hi - 2500.0 * std::f64::consts::PI / 2400.0).abs() < 1e-9);
        assert_eq!(lo, hi);
    }

    #[test]
    fn a_duct_end_beside_another_s_middle_connects_unless_that_one_is_solid() {
        for (is_solid, joined) in [(false, true), (true, false)] {
            let mut f = fixture(is_solid);
            let d1 = duct(&mut f, [0.0; 3], Some([1000.0, 0.0, 0.0]));
            // Upright from 80 mm beside the middle of the first.
            let d2 = duct(&mut f, [500.0, 80.0, 0.0], Some([500.0, 600.0, 0.0]));
            let b = bundle(&mut f, [0.0, 0.0, 10.0], [500.0, 600.0, 10.0]);
            let r = hr::auto_route(&f.doc, f.document, b, &DUCTS);
            assert_eq!(r.is_ok(), joined, "solid {is_solid}");
            if let Ok(cs) = r {
                apply_raw(&mut f.doc, cs);
                assert_eq!(connected(f.doc.get(d1).unwrap()), vec![d2]);
                // The first duct appears once in the route though its edge was split.
                assert_eq!(hr::routed(f.doc.get(b).unwrap()).len(), 2);
            }
        }
    }

    #[test]
    fn a_duct_is_straight_and_of_a_duct_part() {
        let mut f = fixture(false);
        let d = duct(&mut f, [0.0; 3], None);
        let o = f.doc.get(d).unwrap();
        assert!(hpa::control_points(&f.doc, d).is_empty());
        assert_eq!(o.text(hpa::PART_KEY), "DUCT");
        assert!(matches!(hpa::end(o, EndSide::A), End::Free(_)));
        let mut c = crate::part_reference::stored(&f.doc, "DUCT", "")
            .unwrap()
            .clone();
        c.props.insert_raw(
            hl::TYPE_KEY,
            0,
            Value::Text(ItemType::Connector.key().into()),
        );
        assert!(place(&f.doc, f.document, &c, [0.0; 3], None).is_err());
    }
}
