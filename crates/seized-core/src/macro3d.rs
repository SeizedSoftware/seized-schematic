//! 3D macros (T8.14, ADR-0131; spec P3D-044): items of a layout space stored as a macro
//! variant relative to a handle, and placed onto a mounting surface at a point in one of
//! four 90° steps.

use std::collections::HashSet;

use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::macros;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// The representation of 3D macro variants: "3D mounting layout".
pub fn representation() -> i64 {
    crate::function::Representation::MountingLayout3d.code()
}

/// The elements of a 3D macro variant (P3D-044): items `ids` of one layout space with
/// everything below them, the top-level ones placed relative to `handle` (a frame in the
/// layout space). An item below another chosen one comes along with it, not on its own. The
/// routing paths among `ids` become part of the first item (RTE-007: a clamp's 3D macro holds
/// the path that wires take through it). They
/// are copies with ids of their own, so the same items can be saved as several variants.
pub fn elements(doc: &Document, ids: &[ObjectId], handle: &Rigid) -> Result<Vec<Object>, String> {
    let chosen: HashSet<ObjectId> = ids.iter().copied().collect();
    let below_chosen = |o: &Object| {
        let mut at = o.parent;
        let mut depth = 0;
        while let Some(p) = at.filter(|_| depth < 256) {
            if chosen.contains(&p) {
                return true;
            }
            at = doc.get(p).and_then(|x| x.parent);
            depth += 1;
        }
        false
    };
    let tops: Vec<&Object> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| p3::is_item(o) && !below_chosen(o))
        .collect();
    let first = *tops.first().ok_or("Select the items the macro holds")?;
    let to_handle = handle.inverse();
    let mut out = Vec::new();
    for top in tops {
        let mut t = top.clone();
        p3::put(&mut t, &to_handle.then_inner(&p3::world(doc, top)));
        let below: Vec<Object> = doc
            .subtree(t.id)
            .into_iter()
            .skip(1)
            .filter_map(|id| doc.get(id).cloned())
            .collect();
        out.push(t);
        out.extend(below);
    }
    let paths = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == crate::routing3d::PATH_CLASS && !below_chosen(o));
    out.extend(paths.map(|o| crate::routing3d::path_on(doc, o, first)));
    let ids: HashSet<ObjectId> = out.iter().map(|o| o.id).collect();
    let tops: Vec<bool> = out
        .iter()
        .map(|o| o.parent.is_none_or(|p| !ids.contains(&p)))
        .collect();
    let mut copies = crate::layout_space::clone_objects(doc, &out, ObjectId::new());
    for (o, top) in copies.iter_mut().zip(tops) {
        if top {
            o.parent = None;
        }
    }
    Ok(copies)
}

/// A turn of `steps` × 90° counter-clockwise about Z (P3D-044: Change rotation angle).
pub fn quarter_turns(steps: u8) -> Rigid {
    let (s, c) = match steps % 4 {
        0 => (0.0, 1.0),
        1 => (1.0, 0.0),
        2 => (0.0, -1.0),
        _ => (-1.0, 0.0),
    };
    Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: Quat::from_axes(v3(c, s, 0.0), v3(-s, c, 0.0), v3(0.0, 0.0, 1.0)),
    }
}

/// Places a variant's `objects` (as loaded, parents before children) onto mounting surface
/// `surface` with the handle at `(x, y)` of the surface, turned by `steps` × 90° (P3D-044):
/// fresh ids, top-level items marked with the insertion. Returns the top-level items.
pub fn place(
    doc: &Document,
    objects: &[Object],
    surface: &Object,
    (x, y): (f64, f64),
    steps: u8,
    source: (&str, char),
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let frame = Rigid {
        translation: v3(x, y, 0.0),
        rotation: Quat::IDENTITY,
    }
    .then_inner(&quarter_turns(steps));
    place_at(doc, objects, surface, &frame, source)
}

/// [`place`] with the handle at `frame`, in the surface's coordinates, turned any way
/// (ADR-0186: generated macros take any angle).
pub fn place_at(
    doc: &Document,
    objects: &[Object],
    surface: &Object,
    frame: &Rigid,
    source: (&str, char),
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    if crate::logic3d::kind(surface) != Some(crate::logic3d::Kind::MountingSurface) {
        return Err("Place 3D macros on a mounting surface".into());
    }
    let parent = surface
        .parent
        .ok_or("the mounting surface belongs to no item")?;
    let at = p3::placement(surface).then_inner(frame);
    Ok(place_in(doc, objects, parent, &at, source))
}

/// [`place_at`] below `parent`, a layout space or an item, with the handle at `at` there.
pub(crate) fn place_in(
    doc: &Document,
    objects: &[Object],
    parent: ObjectId,
    at: &Rigid,
    source: (&str, char),
) -> (Vec<ObjectId>, Vec<Change>) {
    let ids: HashSet<ObjectId> = objects.iter().map(|o| o.id).collect();
    let is_top = |o: &Object| o.parent.is_none_or(|p| !ids.contains(&p));
    let tops: Vec<bool> = objects.iter().map(is_top).collect();
    let mut clones = crate::layout_space::clone_objects(doc, objects, parent);
    let instance = ObjectId::new().to_string();
    let mut out_ids = Vec::new();
    for (o, top) in clones.iter_mut().zip(tops) {
        if !top {
            continue;
        }
        let local = at.then_inner(&p3::placement(o));
        p3::put(o, &local);
        o.props
            .insert_raw(macros::INSTANCE_KEY, 0, Value::Text(instance.clone()));
        o.props.insert_raw(
            macros::SOURCE_FILE_KEY,
            0,
            Value::Text(format!("{}\n{}", source.0, source.1)),
        );
        out_ids.push(o.id);
    }
    (out_ids, clones.into_iter().map(Change::Insert).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::mechanics3d as m3;
    use crate::props::{PropertyRegistry, class};

    fn store() -> impl FnMut(&seized_geom::model3d::Model) -> Result<String, String> {
        |_m| Ok("0".repeat(64))
    }

    #[test]
    fn variant_b_placed_and_rotated_twice_ends_at_the_computed_position() {
        // P3D-044 AC (the core part): two variants of a rail; B placed at (100, 200) of a
        // panel's surface, turned twice, lies 180° round the handle.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (600.0, 800.0, 3.0),
            &mut store(),
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        // Variant A: a rail from (0,0) to (300,0); variant B: one from (0,0) to (0,150),
        // both handled at the surface point (0,0).
        let mut stored = Vec::new();
        for (end, _) in [((300.0, 0.0), 'A'), ((0.0, 150.0), 'B')] {
            let (rail, c) = m3::length_item(
                &surface,
                m3::LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 0.0), end),
                m3::LengthHandle::Center,
                &mut store(),
            )
            .unwrap();
            s.commit("rail", c).unwrap();
            let handle = p3::world(&s.doc, &surface);
            stored.push(elements(&s.doc, &[rail], &handle).unwrap());
            s.commit(
                "del",
                crate::devices3d::delete_with_subordinates(&s.doc, rail),
            )
            .unwrap();
        }
        assert_eq!(p3::models(&stored[1]).len(), 1);
        let world = |s: &Session, id: ObjectId| p3::world(&s.doc, s.doc.get(id).unwrap());
        let surface_world = p3::world(&s.doc, &surface);
        let stored_b = p3::placement(&stored[1][0]);
        let expect = |steps: u8| {
            surface_world
                .then_inner(&Rigid {
                    translation: v3(100.0, 200.0, 0.0),
                    rotation: Quat::IDENTITY,
                })
                .then_inner(&quarter_turns(steps))
                .then_inner(&stored_b)
        };
        let close = |a: &Rigid, b: &Rigid| {
            (a.translation - b.translation).length() < 1e-6
                && (a.apply_direction(v3(1.0, 0.0, 0.0)) - b.apply_direction(v3(1.0, 0.0, 0.0)))
                    .length()
                    < 1e-9
        };
        let (top, c) = place(&s.doc, &stored[1], &surface, (100.0, 200.0), 0, ("R", 'B')).unwrap();
        s.commit("place", c).unwrap();
        assert!(close(&world(&s, top[0]), &expect(0)));
        // Turned twice: half a turn round the handle point.
        let (top2, c) = place(&s.doc, &stored[1], &surface, (100.0, 200.0), 2, ("R", 'B')).unwrap();
        s.commit("place", c).unwrap();
        let w2 = world(&s, top2[0]);
        assert!(close(&w2, &expect(2)));
        let handle = surface_world.apply(v3(100.0, 200.0, 0.0));
        let a = world(&s, top[0]).translation - handle;
        let b = w2.translation - handle;
        assert!(
            (a + b).length() < 1e-6,
            "mirrored round the handle: {a:?} {b:?}"
        );
        let o = s.doc.get(top2[0]).unwrap();
        assert_eq!(o.text(macros::SOURCE_FILE_KEY), "R\nB");
        assert_ne!(
            o.text(macros::INSTANCE_KEY),
            s.doc.get(top[0]).unwrap().text(macros::INSTANCE_KEY)
        );
        // The rail's logic came along with it.
        assert!(!crate::logic3d::of_item(&s.doc, top2[0]).is_empty());
        // Only on mounting surfaces.
        let p = s.doc.get(panel).unwrap().clone();
        assert!(place(&s.doc, &stored[1], &p, (0.0, 0.0), 0, ("R", 'B')).is_err());
    }
}
