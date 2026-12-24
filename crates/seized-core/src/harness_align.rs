//! Alignment and shape copying in harness 3D documents (T10.36; spec HPRJ-070, HPRJ-072):
//! what was picked on an object, a coordinate system, an edge, a surface or a point, brought
//! onto the same of another (N flips it, an axis may be locked); Copy shape gives a path the
//! shape of another from a chosen end.

use seized_geom::design::{self, Picked};
use seized_geom::primitives::Placement;
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::harness_auxiliary as ax;
use crate::harness_manipulate as hm;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The motion bringing `from` onto `to` (HPRJ-070), the same way round when `flip` (N). Along
/// a locked axis the source stays where it is.
pub fn motion(
    from: Picked,
    to: Picked,
    flip: bool,
    locked: [bool; 3],
) -> Result<Placement, String> {
    let mut m = design::align(from, to, 0.0, flip).ok_or("Pick the same kind of element")?;
    let d = m.apply(from.at()) - from.at();
    let held = |k: usize, v: f64| if locked[k] { v } else { 0.0 };
    m.t = m.t - v3(held(0, d.x), held(1, d.y), held(2, d.z));
    Ok(m)
}

/// Aligns `source` by `m` with what was picked, `to`, on `target`. The two stay separate
/// objects; where either is an auxiliary object, the source snaps to it and follows it from
/// then on (HWS-020).
pub fn align(
    doc: &Document,
    document: ObjectId,
    source: ObjectId,
    m: &Placement,
    target: Option<(ObjectId, Picked)>,
) -> Result<Vec<Change>, String> {
    let at = |[x, y, z]: [f64; 3]| {
        let p = m.apply(v3(x, y, z));
        [p.x, p.y, p.z]
    };
    let mut out = hm::transform_checked(doc, document, &[source], &at, Some(m.q))?;
    let auxiliary = |id| doc.get(id).is_some_and(|o| o.class == ax::CLASS);
    let Some((target, to)) = target.filter(|(t, _)| auxiliary(source) || auxiliary(*t)) else {
        return Ok(out);
    };
    // Where the target already follows the source, the other way round goes in a circle.
    let tied = hm::slaves(doc, document, target).contains(&source)
        || hm::with_slaves(doc, document, &[source]).contains(&target);
    if !tied {
        let mut c = hm::new_constraint(document, target, source, hm::OFFSET, 0.0);
        if let (Picked::Face(f), Some(master)) = (to, doc.get(target)) {
            hm::set_normal(&mut c, master, f.normal);
        }
        out.push(Change::Insert(c));
    }
    Ok(out)
}

/// Path `o`'s points from its start, or from its end when `reversed`.
fn points_from(doc: &Document, o: &Object, reversed: bool) -> Vec<[f64; 3]> {
    let mut v: Vec<[f64; 3]> = hpa::points(doc, o)
        .iter()
        .map(|p| [p.at.x, p.at.y, p.at.z])
        .collect();
    if reversed {
        v.reverse();
    }
    v
}

/// Copy and paste shape (HPRJ-072): path `target` takes the shape of path `source`, each
/// read from its chosen end: its control points become the source's, moved so the source's
/// first point falls on the target's; a free far end goes to the source's far end, an end
/// on a pin stays.
pub fn copy_shape(
    doc: &Document,
    source: ObjectId,
    source_reversed: bool,
    target: ObjectId,
    target_reversed: bool,
) -> Result<Vec<Change>, String> {
    let s = doc.get(source).ok_or("No such source path")?;
    let t = doc.get(target).ok_or("No such target path")?;
    let sp = points_from(doc, s, source_reversed);
    if sp.len() < 3 {
        return Err("The source needs at least three points".into());
    }
    let tp = points_from(doc, t, target_reversed);
    let start = *tp.first().ok_or("The target has no points")?;
    let shift = |p: [f64; 3]| [0, 1, 2].map(|k| start[k] + p[k] - sp[0][k]);
    let mut inner: Vec<[f64; 3]> = sp[1..sp.len() - 1].iter().map(|p| shift(*p)).collect();
    if target_reversed {
        inner.reverse();
    }
    let mut out: Vec<Change> = hpa::control_points(doc, target)
        .into_iter()
        .map(|c| Change::Remove(c.id))
        .collect();
    for (k, p) in inner.into_iter().enumerate() {
        let mut c = Object::new(hpa::CONTROL_POINT_CLASS);
        c.parent = Some(target);
        c.props
            .insert_raw(hpa::CP_ORDER_KEY, 0, Value::Int(k as i64));
        for (key, v) in hpa::CP_POSITION_KEYS.iter().zip(p) {
            c.props.insert_raw(key, 0, Value::Dec(v));
        }
        out.push(Change::Insert(c));
    }
    // The far end, when it is free.
    let far = if target_reversed {
        EndSide::A
    } else {
        EndSide::B
    };
    if let End::Free(_) = hpa::end(t, far) {
        let p = shift(*sp.last().expect("three points"));
        let key = hpa::END_AT_KEYS[far.index()];
        out.push(Change::set(
            target,
            key,
            Value::Text(format!("{} {} {}", p[0], p[1], p[2])),
        ));
    }
    Ok(out)
}
