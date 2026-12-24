//! Paths through leading parts, clips and grommets (T14.23; spec HWS-010, HPRJ-052 … HPRJ-055):
//! a placed leading part is an organizer whose segments are its leading paths, each from end
//! point to end point, and after them its clip points, which a path only touches.

use seized_geom::design::Aux;
use seized_geom::view3d::Vec3;

use crate::harness_doc as hd;
use crate::harness_library::ItemType;
use crate::harness_part_logic as lg;
use crate::harness_window3d as w3;
use crate::object::{Document, Object};

/// What the routing rules call a leading part, and a clip.
pub const LEADING: &str = "leading";
pub const CLIP: &str = "clip";

/// The kind of organizer placed part `o` is.
pub fn kind(o: &Object) -> Option<&'static str> {
    if o.class != hd::PLACEMENT_CLASS {
        return None;
    }
    match hd::item_type(o)? {
        ItemType::Clip => Some(CLIP),
        t if t.is_leading() => Some(LEADING),
        _ => None,
    }
}

/// The ways through placed leading part `o` in document coordinates: its leading paths, then
/// its clip points, each as a way from the point to itself.
pub fn ways(doc: &Document, o: &Object) -> Vec<Vec<Vec3>> {
    if kind(o).is_none() {
        return Vec::new();
    }
    let Some(part) =
        crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
    else {
        return Vec::new();
    };
    let at = lg::window_frame(doc, o);
    let (mut paths, mut clips) = (Vec::new(), Vec::new());
    for x in w3::objects(doc, part.id) {
        let own = w3::world(doc, x);
        match w3::aux(x) {
            Some(Aux::LeadingPath { points, .. }) if points.len() > 1 => {
                let line = points.into_iter().map(|p| at.apply(own.apply(p)));
                paths.push(line.collect());
            }
            Some(Aux::ClipPoint { .. }) => clips.push(vec![at.apply(own.t); 2]),
            _ => {}
        }
    }
    paths.append(&mut clips);
    paths
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_course as hc;
    use crate::harness_paths::{self as hpa, Draft, End, PathKind};
    use crate::harness_routing::{self as hr, Segment, Targets};
    use crate::object::ObjectId;
    use crate::value::Value;
    use seized_geom::harness_path::Interpolation;
    use seized_geom::primitives::Placement;
    use seized_geom::view3d::v3;

    /// A document with a clip CLIP holding 10 mm above its origin, a leading part LEAD with a
    /// way of 40 mm along X bent once, and a fuse FUSE.
    pub(crate) fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let clip = Aux::ClipPoint {
            radius: 5.0,
            max_bundle: 0.0,
            min_bundle: 0.0,
        };
        let way = Aux::LeadingPath {
            points: vec![v3(0.0, 0.0, 0.0), v3(20.0, 10.0, 0.0), v3(40.0, 0.0, 0.0)],
            diameter: 4.0,
            min_radius: 0.0,
            max_bundle: 0.0,
            min_bundle: 0.0,
        };
        for (n, t, aux) in [
            ("CLIP", ItemType::Clip, Some((clip, 10.0))),
            ("LEAD", ItemType::LeadingPart, Some((way, 0.0))),
            ("FUSE", ItemType::Fuse, None),
        ] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            let id = p.id;
            for (k, v) in [
                (crate::parts::NUMBER_KEY, n),
                (crate::harness_library::TYPE_KEY, t.key()),
            ] {
                p.props.insert_raw(k, 0, Value::Text(v.into()));
            }
            doc.insert(p);
            if let Some((a, z)) = aux {
                let at = Placement {
                    t: v3(0.0, 0.0, z),
                    ..Default::default()
                };
                let (_, cs) = w3::add_aux(&doc, id, &a, &at, "X1").unwrap();
                apply_raw(&mut doc, cs);
            }
        }
        (doc, document)
    }

    pub(crate) fn placed(
        doc: &mut Document,
        d: ObjectId,
        n: &str,
        t: ItemType,
        at: [f64; 3],
    ) -> ObjectId {
        let (id, c) = hd::new_placement(d, n, "", t, n, at);
        apply_raw(doc, vec![c]);
        id
    }

    pub(crate) fn path(
        doc: &mut Document,
        d: ObjectId,
        kind: PathKind,
        points: &[[f64; 3]],
    ) -> ObjectId {
        let mut dr = Draft::new(kind, Interpolation::RoundedCorners);
        dr.start = Some(End::Free(points[0]));
        dr.points = points[1..points.len() - 1].to_vec();
        let end = End::Free(points[points.len() - 1]);
        let (id, cs) = hpa::finish(doc, d, &dr, end, None).unwrap();
        apply_raw(doc, cs);
        id
    }

    #[test]
    fn bundles_run_through_leading_parts_and_clips() {
        let (mut doc, d) = fixture();
        let lead = placed(
            &mut doc,
            d,
            "LEAD",
            ItemType::LeadingPart,
            [100.0, 0.0, 0.0],
        );
        let clip = placed(&mut doc, d, "CLIP", ItemType::Clip, [200.0, 0.0, 0.0]);
        let b = path(
            &mut doc,
            d,
            PathKind::Bundle,
            &[[0.0; 3], [300.0, 0.0, 0.0]],
        );
        let into_leading = Targets {
            into_leading: true,
            ..Targets::default()
        };
        assert!(into_leading.enabled());
        let s = |organizer| Segment {
            organizer,
            index: 0,
        };
        let cs = hr::auto_route(&doc, d, b, &into_leading).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hr::routed(doc.get(b).unwrap()), vec![s(lead)]);
        // In at one end point and out at the other, along the part's own way between.
        let long = 100.0 + 2.0 * 500.0f64.sqrt() + 160.0;
        let o = doc.get(b).unwrap();
        assert!((hr::raw_length(&doc, o) - long).abs() < 1e-6);
        assert!(hc::course(&doc, o).contains(&v3(120.0, 10.0, 0.0)));
        // The part does not hide it.
        let seen = hc::drawn(&doc, d, &|_| true);
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0].within, None);
        // On by hand through the clip, which it only touches.
        let both = Targets {
            into_clips: true,
            ..into_leading
        };
        let cs = hr::manual_route(&doc, d, b, &[s(lead), s(clip)], &both).unwrap();
        apply_raw(&mut doc, cs);
        assert!(hc::course(&doc, doc.get(b).unwrap()).contains(&v3(200.0, 0.0, 10.0)));
        // Only the clip is left where only leading parts are cleared.
        let cs = hr::unroute(&doc, d, b, &into_leading).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hr::routed(doc.get(b).unwrap()), vec![s(clip)]);
        // Clicked from above.
        let hit = hr::pick_segment(&doc, d, v3(200.0, 2.0, 500.0), v3(0.0, 0.0, -1.0));
        assert_eq!(hit, Some(s(clip)));
    }

    #[test]
    fn a_path_segment_keeps_the_points_around_it() {
        // HPRJ-055: the stretch between two control points goes through the target, the
        // points stay where they are.
        let (mut doc, d) = fixture();
        let far = [
            [0.0, 0.0, 0.0],
            [0.0, 80.0, 0.0],
            [300.0, 80.0, 0.0],
            [300.0, 0.0, 0.0],
        ];
        let w = path(&mut doc, d, PathKind::Bundle, &far);
        let b = path(
            &mut doc,
            d,
            PathKind::Bundle,
            &[[100.0, 60.0, 0.0], [200.0, 60.0, 0.0]],
        );
        let into = Targets {
            into_bundles: true,
            ..Targets::default()
        };
        let s = Segment {
            organizer: b,
            index: 0,
        };
        assert_eq!(
            hr::pick_stretch(&doc, w, v3(150.0, 80.0, 500.0), v3(0.0, 0.0, -1.0)),
            Some(1)
        );
        let cs = hr::route_segment(&doc, d, w, None, s, &into).unwrap();
        apply_raw(&mut doc, cs);
        let o = doc.get(w).unwrap();
        let [before, behind] = hc::leads(&doc, o);
        assert_eq!((before.len(), behind.len()), (2, 2));
        let long = 80.0 + 2.0 * (100.0f64 * 100.0 + 20.0 * 20.0).sqrt() + 100.0 + 80.0;
        assert!((hr::raw_length(&doc, o) - long).abs() < 1e-6);
        // Another stretch when that is asked for.
        let cs = hr::unroute_segment(&doc, d, w, s).unwrap();
        apply_raw(&mut doc, cs);
        let cs = hr::route_segment(&doc, d, w, Some(0), s, &into).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hc::leads(&doc, doc.get(w).unwrap())[0].len(), 1);
        // With the Control points option auto routing takes the longest stretch.
        let keep = Targets {
            control_points: true,
            ..into
        };
        let cs = hr::unroute(&doc, d, w, &into).unwrap();
        apply_raw(&mut doc, cs);
        let cs = hr::auto_route(&doc, d, w, &keep).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hc::leads(&doc, doc.get(w).unwrap())[0].len(), 2);
    }
}
