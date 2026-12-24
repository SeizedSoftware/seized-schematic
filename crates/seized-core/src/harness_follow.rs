//! What sits on something else goes with it (HWS-012, HWS-013, HWS-018): a tie or label keeps
//! its length along the path however the path is changed, and slides along it when it is
//! moved itself; the placed part of a graphical attached part stays at its pin or wire end; a tray junction
//! (HWS-026) and the ends of its trays stay together, and so do a special component and the
//! control point or the bundle ends it sits on (HWS-008).

use crate::command::{Change, apply_raw};
use crate::harness_attached as at;
use crate::harness_doc as hd;
use crate::harness_manipulate as hm;
use crate::harness_ties as ti;
use crate::harness_trays as ct;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::view3d::v3;

/// Closer than this, mm, is where it was.
const SAME: f64 = 1e-6;

fn put(o: &Object, to: [f64; 3], out: &mut Vec<Change>) {
    let now = hd::position(o);
    for ((key, v), was) in hd::TRANSFORM_KEYS[..3].iter().zip(to).zip(now) {
        if (v - was).abs() > SAME {
            out.push(Change::set(o.id, key, Value::Dec(v)));
        }
    }
}

/// `changes` with what has to follow them, and the tasks about cable units they make or leave
/// not valid (HWS-040).
pub fn settled(doc: &Document, changes: Vec<Change>) -> Vec<Change> {
    let mut changes = followed(doc, changes);
    let units = |o: &Object| o.class == crate::harness_cable_units::CLASS;
    let new = changes
        .iter()
        .any(|c| matches!(c, Change::Insert(o) if units(o)));
    if new
        || doc
            .of_class(crate::harness_cable_units::CLASS)
            .next()
            .is_some()
    {
        let mut after = doc.clone();
        apply_raw(&mut after, changes.clone());
        changes.extend(crate::harness_tasks::unit_tasks(&after));
    }
    changes
}

fn followed(doc: &Document, mut changes: Vec<Change>) -> Vec<Change> {
    let follows = |o: &Object| {
        o.class == hd::PLACEMENT_CLASS && !o.text(ti::ON_PATH_KEY).is_empty()
            || o.class == at::CLASS && !o.text(at::SHOWN_KEY).is_empty()
    };
    let on_paths = |o: &Object| {
        !o.text(crate::harness_path_parts::ON_POINT_KEY).is_empty()
            || !o.text(crate::harness_merge::JOINS_KEY).is_empty()
    };
    let special = doc.of_class(hd::PLACEMENT_CLASS).any(on_paths);
    let any = [hd::PLACEMENT_CLASS, at::CLASS]
        .iter()
        .any(|c| doc.of_class(c).any(follows));
    let junctions = doc.of_class(ct::JUNCTION_CLASS).next().is_some();
    if !any && !junctions && !special {
        return changes;
    }
    let set = |id: ObjectId, keys: &[&str]| {
        changes.iter().any(
            |c| matches!(c, Change::SetProp { id: x, key, .. } if *x == id && keys.contains(&key.as_str())),
        )
    };
    let mut after = doc.clone();
    apply_raw(&mut after, changes.clone());
    let mut out = ct::follow(doc, &after);
    out.extend(crate::harness_merge::follow(doc, &after));
    apply_raw(&mut after, out.clone());
    for o in after.of_class(hd::PLACEMENT_CLASS).filter(|o| follows(o)) {
        let Some(path) = ObjectId::parse(o.text(ti::ON_PATH_KEY)).and_then(|p| after.get(p)) else {
            continue;
        };
        let stored = o
            .get(ti::AT_LENGTH_KEY)
            .and_then(Value::as_dec)
            .unwrap_or(0.0);
        let dragged = set(o.id, &hd::TRANSFORM_KEYS[..3]) && !set(o.id, &[ti::AT_LENGTH_KEY]);
        let along = if dragged {
            let [x, y, z] = hd::position(o);
            ti::length_at(&after, path, v3(x, y, z))
        } else {
            stored.min(ti::length(&after, path))
        };
        if (along - stored).abs() > SAME {
            out.push(Change::set(o.id, ti::AT_LENGTH_KEY, Value::Dec(along)));
        }
        if let Some(p) = ti::point_at(&after, path, along) {
            put(o, p, &mut out);
        }
    }
    for a in after.of_class(at::CLASS).filter(|o| follows(o)) {
        let shown = ObjectId::parse(a.text(at::SHOWN_KEY)).and_then(|s| after.get(s));
        if let (Some(s), Some((p, q))) = (shown, at::place(&after, a)) {
            put(s, p, &mut out);
            let was = hm::orientation(s);
            for ((key, v), w) in hd::TRANSFORM_KEYS[3..]
                .iter()
                .zip([q.w, q.x, q.y, q.z])
                .zip([was.w, was.x, was.y, was.z])
            {
                if (v - w).abs() > SAME {
                    out.push(Change::set(s.id, key, Value::Dec(v)));
                }
            }
        }
    }
    changes.extend(out);
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_library::ItemType;
    use crate::harness_paths::{self as hpa, Draft, End, PathKind};
    use seized_geom::harness_path::Interpolation;

    #[test]
    fn a_tie_keeps_its_length_along_a_bundle_and_slides_along_it() {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let mut dr = Draft::new(PathKind::Bundle, Interpolation::RoundedCorners);
        dr.start = Some(End::Free([0.0; 3]));
        dr.points = vec![[100.0, 0.0, 0.0]];
        let (b, cs) = hpa::finish(&doc, document, &dr, End::Free([200.0, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        let (tie, c) = hd::new_placement(
            document,
            "T",
            "",
            ItemType::CableTie,
            "CT1",
            [50.0, 0.0, 0.0],
        );
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(tie, ti::ON_PATH_KEY, Value::Text(b.0.to_string())),
                Change::set(tie, ti::AT_LENGTH_KEY, Value::Dec(50.0)),
            ],
        );
        let mut commit = |cs: Vec<Change>| {
            let cs = settled(&doc, cs);
            apply_raw(&mut doc, cs);
            let t = doc.get(tie).unwrap();
            let along = t.get(ti::AT_LENGTH_KEY).and_then(Value::as_dec).unwrap();
            (hd::position(t), along)
        };
        // The bundle turned to run along Y: the tie is 50 mm along it still.
        let ends = hpa::END_AT_KEYS;
        let (at, along) = commit(vec![Change::set(
            b,
            ends[0],
            Value::Text("100 100 0".into()),
        )]);
        assert_eq!((at, along), ([100.0, 50.0, 0.0], 50.0));
        // Moved itself, it slides to the nearest place.
        let (at, along) = commit(vec![Change::set(
            tie,
            hd::TRANSFORM_KEYS[1],
            Value::Dec(20.0),
        )]);
        assert_eq!((at, along), ([100.0, 20.0, 0.0], 80.0));
        // A bundle grown shorter keeps it at its end.
        let (at, along) = commit(vec![
            Change::set(b, ends[0], Value::Text("100 5 0".into())),
            Change::set(b, ends[1], Value::Text("110 0 0".into())),
        ]);
        assert!(along <= 15.0 + 1e-9 && at[0] >= 100.0, "{at:?} {along}");
    }
}
