//! Moving and turning objects of harness 3D documents (ADR-0156; T10.35, spec HPRJ-060,
//! HPRJ-071, HPRJ-078): placed parts and imported models by their transform, paths by their
//! control points and free ends, single control points by their position; several at once
//! in global or local coordinates, imported models scaled.
//!
//! Constraints tie slaves to a master: moving or turning a master takes its slaves along
//! (and theirs), moving a slave moves only it. Anchored objects do not move: Move refuses
//! an anchored object, and a master whose slave is anchored; a slave moves even when its
//! master is anchored.

use crate::command::Change;
use crate::harness_auxiliary as ax;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pattern as pt;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::model3d::Quat;
use seized_geom::primitives::Placement;
use seized_geom::view3d::{Vec3, v3};

/// Whether an object is anchored (HPRJ-071): placements, imported models and control points.
pub const ANCHORED_KEY: &str = "harness.anchored";

/// A constraint between a master and a slave (HPRJ-060), under the document.
pub const CONSTRAINT_CLASS: &str = "harness_constraint";
pub const MASTER_KEY: &str = "harness_constraint.master";
pub const SLAVE_KEY: &str = "harness_constraint.slave";
/// [`SIMPLE`] or [`OFFSET`].
pub const CONSTRAINT_KIND_KEY: &str = "harness_constraint.kind";
pub const OFFSET_KEY: &str = "harness_constraint.offset";
/// Out of the master's surface the slave sits on, in the master's own axes, `x y z`: what
/// the offset is measured along.
pub const NORMAL_KEY: &str = "harness_constraint.normal";
pub const SIMPLE: &str = "simple";
pub const OFFSET: &str = "offset";

/// The objects that can be moved, turned and anchored (HPRJ-071, HPRJ-078).
pub fn movable(o: &Object) -> bool {
    rigid(o)
        || o.class == hd::PATH_CLASS
        || o.class == hpa::CONTROL_POINT_CLASS
        || o.class == ax::CLASS
        || o.class == ax::ANNOTATION_CLASS
        || o.class == pt::CLASS
        || o.class == crate::harness_boxes::CLASS
        || o.class == crate::harness_complex::CLASS
        || o.class == crate::harness_terminal_strips::CLASS
        || o.class == crate::harness_groups::HARNESS_CLASS
}

/// Whether `o` carries a rigid transform of its own: a placement, or an imported
/// enclosure (HWS-051), whose content follows it.
fn rigid(o: &Object) -> bool {
    o.class == hd::PLACEMENT_CLASS || crate::harness_panel_layout::is_enclosure(o)
}

pub fn anchored(o: &Object) -> bool {
    o.get(ANCHORED_KEY).and_then(Value::as_bool) == Some(true)
}

/// Anchored (HPRJ-071): object `o` fixed in place, or released.
pub fn set_anchored(o: &Object, on: bool) -> Result<Change, String> {
    if !(o.class == hd::PLACEMENT_CLASS || o.class == hpa::CONTROL_POINT_CLASS) {
        return Err("Only parts, imported models and control points are anchored".into());
    }
    Ok(Change::set(o.id, ANCHORED_KEY, Value::Bool(on)))
}

/// Document `document`'s constraints (HPRJ-060: the Constraints node).
pub fn constraints(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CONSTRAINT_CLASS)
        .collect()
}

/// A constraint's master and slave.
pub fn ends(c: &Object) -> Option<(ObjectId, ObjectId)> {
    Some((
        ObjectId::parse(c.text(MASTER_KEY))?,
        ObjectId::parse(c.text(SLAVE_KEY))?,
    ))
}

/// The slaves of `id`, direct ones only: the parts its constraints hold and its graphical
/// accessories.
pub fn slaves(doc: &Document, document: ObjectId, id: ObjectId) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = constraints(doc, document)
        .into_iter()
        .filter_map(ends)
        .filter(|(m, _)| *m == id)
        .map(|(_, s)| s)
        .collect();
    // HWS-048: a graphical accessory moves with its parent, never the other way round.
    out.extend(
        doc.children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
            .filter(|o| ObjectId::parse(o.text(crate::harness_accessories::HOST_KEY)) == Some(id))
            .map(|o| o.id),
    );
    out
}

/// `ids` with the slaves of each, and theirs, once each.
pub fn with_slaves(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = ids.to_vec();
    let mut k = 0;
    while k < out.len() {
        for s in slaves(doc, document, out[k]) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        k += 1;
    }
    out
}

/// The constraints object `id` is master or slave of (HPRJ-034's Constraints section).
pub fn constraints_of(doc: &Document, document: ObjectId, id: ObjectId) -> Vec<&Object> {
    constraints(doc, document)
        .into_iter()
        .filter(|c| ends(c).is_some_and(|(m, s)| m == id || s == id))
        .collect()
}

/// A constraint of `kind` in `document` between `master` and `slave`.
pub(crate) fn new_constraint(
    document: ObjectId,
    master: ObjectId,
    slave: ObjectId,
    kind: &str,
    offset: f64,
) -> Object {
    let mut c = Object::new(CONSTRAINT_CLASS);
    c.parent = Some(document);
    for (k, v) in [
        (MASTER_KEY, Value::Text(master.to_string())),
        (SLAVE_KEY, Value::Text(slave.to_string())),
        (CONSTRAINT_KIND_KEY, Value::Text(kind.into())),
        (OFFSET_KEY, Value::Dec(offset)),
    ] {
        c.props.insert_raw(k, 0, v);
    }
    c
}

/// Notes on constraint `c` that its slave sits on the surface of `master` facing `normal`.
pub(crate) fn set_normal(c: &mut Object, master: &Object, normal: Vec3) {
    let n = orientation(master).conjugate().rotate(normal);
    let text = format!("{} {} {}", n.x, n.y, n.z);
    c.props.insert_raw(NORMAL_KEY, 0, Value::Text(text));
}

/// The offset of constraint `c`; `None` where it has none: only a part placed on a surface
/// has a direction to be moved out in.
pub fn offset(c: &Object) -> Option<f64> {
    (!c.text(NORMAL_KEY).is_empty())
        .then(|| c.get(OFFSET_KEY).and_then(Value::as_dec).unwrap_or(0.0))
}

/// Sets offset constraint `c`'s offset (HPRJ-060): its slave moves out of the surface it
/// sits on, or towards it.
pub fn set_offset(
    doc: &Document,
    document: ObjectId,
    c: ObjectId,
    offset: f64,
) -> Result<Vec<Change>, String> {
    let c = doc.get(c).ok_or("No such constraint")?;
    let (master, slave) = ends(c).ok_or("The constraint is broken")?;
    let master = doc.get(master).ok_or("The constraint is broken")?;
    let n: Vec<f64> = c
        .text(NORMAL_KEY)
        .split_whitespace()
        .filter_map(|t| t.parse().ok())
        .collect();
    let [x, y, z] = n[..] else {
        return Err("Only a part placed on a surface has an offset".into());
    };
    let before = c.get(OFFSET_KEY).and_then(Value::as_dec).unwrap_or(0.0);
    let d = orientation(master).rotate(v3(x, y, z)) * (offset - before);
    let mut out = move_objects(doc, document, &[slave], [d.x, d.y, d.z], false)?;
    out.push(Change::set(c.id, OFFSET_KEY, Value::Dec(offset)));
    Ok(out)
}

/// Create simple constraint (HPRJ-060): master `master` with each of `slaves`; an offset
/// constraint (placing on another object's surface) carries `offset`. A constraint that
/// would make an object its own master, directly or through others, is refused.
pub fn add_constraints(
    doc: &Document,
    document: ObjectId,
    master: ObjectId,
    slaves_: &[ObjectId],
    kind: &str,
    offset: f64,
) -> Result<Vec<Change>, String> {
    if slaves_.is_empty() {
        return Err("Choose the slaves after the master".into());
    }
    let mut out = Vec::new();
    for &s in slaves_ {
        if s == master {
            return Err("An object cannot be its own master".into());
        }
        if with_slaves(doc, document, &[s]).contains(&master) {
            return Err("The constraint would go round in a circle".into());
        }
        let c = new_constraint(document, master, s, kind, offset);
        out.push(Change::Insert(c));
    }
    Ok(out)
}

/// Delete (HPRJ-060): constraint `c` goes with every other constraint of its master.
pub fn delete_constraint(doc: &Document, document: ObjectId, c: ObjectId) -> Vec<Change> {
    let master = doc.get(c).and_then(ends).map(|(m, _)| m);
    constraints(doc, document)
        .into_iter()
        .filter(|o| o.id == c || (master.is_some() && ends(o).map(|(m, _)| m) == master))
        .map(|o| Change::Remove(o.id))
        .collect()
}

/// Toggle master/slave (HPRJ-060).
pub fn toggle(c: &Object) -> Result<Vec<Change>, String> {
    let (m, s) = ends(c).ok_or("The constraint is broken")?;
    Ok(vec![
        Change::set(c.id, MASTER_KEY, Value::Text(s.to_string())),
        Change::set(c.id, SLAVE_KEY, Value::Text(m.to_string())),
    ])
}

/// Where object `o` is: a placement's origin, a control point, a path's middle point.
pub fn origin(doc: &Document, o: &Object) -> [f64; 3] {
    if rigid(o) {
        hd::position(o)
    } else if o.class == hpa::CONTROL_POINT_CLASS {
        position(o)
    } else if o.class == ax::CLASS {
        keys_point(o, ax::AT_KEYS)
    } else if o.class == ax::ANNOTATION_CLASS {
        keys_point(o, ax::TEXT_AT_KEYS)
    } else if let Some(p) = (o.class == crate::harness_terminal_strips::CLASS)
        .then(|| crate::harness_terminal_strips::position(o))
        .flatten()
    {
        // HWS-035: a strip turns its members about its own position.
        p
    } else if let Some(c) = (o.class == crate::harness_groups::HARNESS_CLASS)
        .then(|| crate::harness_groups::centre(doc, o.parent?, o.id))
        .flatten()
    {
        // HWS-032: a wire harness turns about its bounding box's centre.
        c
    } else if let Some(members) = o.parent.and_then(|d| group_members(doc, d, o)) {
        // A pattern's or a box's centre: the middle of its members' origins.
        let pts: Vec<[f64; 3]> = members
            .iter()
            .filter_map(|m| doc.get(*m))
            .map(|m| origin(doc, m))
            .collect();
        centre(&pts)
    } else {
        let pts: Vec<[f64; 3]> = hpa::points(doc, o)
            .iter()
            .map(|p| [p.at.x, p.at.y, p.at.z])
            .collect();
        centre(&pts)
    }
}

/// The middle of `pts`.
fn centre(pts: &[[f64; 3]]) -> [f64; 3] {
    let n = pts.len().max(1) as f64;
    pts.iter().fold([0.0; 3], |a, p| {
        [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]
    })
}

/// How an object is named in a refusal: its name, else its class.
fn label(o: &Object) -> String {
    let n = o.text(hd::NAME_KEY);
    if n.is_empty() {
        o.class.clone()
    } else {
        n.to_string()
    }
}

/// The objects group `o` moves as one: a pattern's members, a box's placements
/// (HWS-031), a complex entity's members (HWS-034), a terminal strip's members with the
/// strip (HWS-035); `None` for anything else.
fn group_members(doc: &Document, document: ObjectId, o: &Object) -> Option<Vec<ObjectId>> {
    if o.class == pt::CLASS {
        Some(pt::members(doc, document, o.id))
    } else if o.class == crate::harness_boxes::CLASS {
        Some(crate::harness_boxes::placements(doc, document, o.id))
    } else if o.class == crate::harness_terminal_strips::CLASS {
        // HWS-035: the strip's members, and the strip itself, their pivot.
        let mut v = crate::harness_terminal_strips::members(doc, document, o.id);
        v.push(o.id);
        Some(v)
    } else if o.class == crate::harness_complex::CLASS {
        // HWS-034: an entity moves and turns as a whole.
        Some(crate::harness_complex::members(o))
    } else if o.class == crate::harness_groups::HARNESS_CLASS {
        Some(crate::harness_groups::members(doc, document, o.id))
    } else {
        None
    }
}

/// Everything that moves when `ids` do: groups as their members, and the slaves.
pub fn moving(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Vec<ObjectId> {
    with_slaves(doc, document, &expand(doc, document, ids))
}

/// Where the handles of selection `ids` stand (HPRJ-078): the first object's own frame for
/// `local` coordinates, else the middle of the objects in the document's axes.
pub fn handle_frame(doc: &Document, ids: &[ObjectId], local: bool) -> Option<Placement> {
    let objects: Vec<&Object> = ids.iter().filter_map(|id| doc.get(*id)).collect();
    let first = *objects.first()?;
    let (at, q) = if local {
        let turned = rigid(first).then(|| orientation(first));
        (origin(doc, first), turned.unwrap_or(Quat::IDENTITY))
    } else {
        let pts: Vec<[f64; 3]> = objects.iter().map(|o| origin(doc, o)).collect();
        (centre(&pts), Quat::IDENTITY)
    };
    Some(Placement {
        t: v3(at[0], at[1], at[2]),
        q,
        scale: 1.0,
    })
}

/// The changes turning placement `o` so that it stands at `angles` (degrees about X, then Y,
/// then Z), its slaves turning with it (HPRJ-034's Position section).
pub fn set_angles(
    doc: &Document,
    document: ObjectId,
    o: &Object,
    angles: [f64; 3],
) -> Result<Vec<Change>, String> {
    let turn = (Quat::from_xyz(angles) * orientation(o).conjugate()).normalized();
    let c = origin(doc, o);
    let about = |p| rotate_about(turn, c, p);
    transform_checked(doc, document, &[o.id], &about, Some(turn))
}

/// `ids` with each group replaced by its members (HPRJ-061).
fn expand(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for &id in ids {
        let group = doc
            .get(id)
            .and_then(|o| group_members(doc, document, o))
            .unwrap_or_else(|| vec![id]);
        for m in group {
            if !out.contains(&m) {
                out.push(m);
            }
        }
    }
    out
}

/// The objects `ids` stand for, once checked: patterns as their members. A pattern member
/// moves only with its pattern (HPRJ-061); anchored objects and masters of anchored slaves
/// do not move (HPRJ-071).
fn prepare(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Result<Vec<ObjectId>, String> {
    check(doc, ids)?;
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        if pt::pattern_of(o).is_some_and(|p| !ids.contains(&p)) {
            return Err(format!(
                "{} is part of a pattern: move or turn the pattern",
                label(o)
            ));
        }
    }
    let expanded = expand(doc, document, ids);
    match blocked(doc, document, &expanded) {
        Some(why) => Err(why),
        None => Ok(expanded),
    }
}

/// Why `ids` (with their slaves) cannot move (HPRJ-071), if they cannot.
fn blocked(doc: &Document, document: ObjectId, ids: &[ObjectId]) -> Option<String> {
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        if anchored(o) {
            return Some(format!("{} is anchored", label(o)));
        }
    }
    for s in with_slaves(doc, document, ids) {
        if ids.contains(&s) {
            continue;
        }
        if let Some(o) = doc.get(s).filter(|o| anchored(o)) {
            return Some(format!(
                "{} cannot move with its master: it is anchored",
                label(o)
            ));
        }
    }
    None
}

fn check(doc: &Document, ids: &[ObjectId]) -> Result<(), String> {
    if ids.is_empty() {
        return Err("Select what to move".into());
    }
    for id in ids {
        let o = doc.get(*id).ok_or("An object is gone")?;
        if !movable(o) {
            return Err(format!("{} cannot be moved", o.class));
        }
    }
    Ok(())
}

/// The changes taking `ids` (patterns as their members) and their slaves through point map
/// `f`, placements turned by `q` too, when they may move (HPRJ-061, HPRJ-071): the shared
/// rules of Move, Rotate and the alignment commands.
pub fn transform_checked(
    doc: &Document,
    document: ObjectId,
    ids: &[ObjectId],
    f: &dyn Fn([f64; 3]) -> [f64; 3],
    q: Option<Quat>,
) -> Result<Vec<Change>, String> {
    let all = prepare(doc, document, ids)?;
    Ok(transform(doc, &with_slaves(doc, document, &all), f, q))
}

/// Move (HPRJ-078): `ids` and their slaves by `delta`, in global coordinates or, `local`,
/// in the first object's own (its axes turned by its orientation).
pub fn move_objects(
    doc: &Document,
    document: ObjectId,
    ids: &[ObjectId],
    delta: [f64; 3],
    local: bool,
) -> Result<Vec<Change>, String> {
    check(doc, ids)?;
    let d = match doc.get(ids[0]).filter(|o| local && rigid(o)) {
        Some(o) => {
            let r = orientation(o).rotate(v3(delta[0], delta[1], delta[2]));
            [r.x, r.y, r.z]
        }
        None => delta,
    };
    transform_checked(
        doc,
        document,
        ids,
        &|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]],
        None,
    )
}

/// Rotate (HPRJ-078): `ids` with their slaves by `degrees` about `axis`: in global
/// coordinates about the selection's centre together, or `local`ly each about its own origin
/// and its own axis (its slaves turning with it).
pub fn rotate_objects(
    doc: &Document,
    document: ObjectId,
    ids: &[ObjectId],
    axis: usize,
    degrees: f64,
    local: bool,
) -> Result<Vec<Change>, String> {
    let all = prepare(doc, document, ids)?;
    let q = axis_rotation(axis, degrees);
    if !local {
        // About the centre of what was selected: a group by its own origin (a strip's
        // position, a pattern's centre).
        let pts: Vec<[f64; 3]> = ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .map(|o| origin(doc, o))
            .collect();
        let c = centre(&pts);
        return Ok(transform(
            doc,
            &with_slaves(doc, document, &all),
            &|p| rotate_about(q, c, p),
            Some(q),
        ));
    }
    let mut out = Vec::new();
    for &id in ids {
        let o = doc.get(id).ok_or("An object is gone")?;
        // About its own axis: the global turn its orientation makes of the axis turn.
        let own = if rigid(o) {
            orientation(o)
        } else {
            Quat::IDENTITY
        };
        let world = (own * q * own.conjugate()).normalized();
        let c = origin(doc, o);
        // A pattern turns its members together about its centre.
        let own_members = expand(doc, document, &[id]);
        let group: Vec<ObjectId> = with_slaves(doc, document, &own_members)
            .into_iter()
            .filter(|x| own_members.contains(x) || !all.contains(x))
            .collect();
        out.extend(transform(
            doc,
            &group,
            &|p| rotate_about(world, c, p),
            Some(world),
        ));
    }
    Ok(out)
}

/// Scale (HPRJ-078): imported model `o` at `scale`, its proportions kept.
pub fn set_scale(o: &Object, scale: f64) -> Result<Change, String> {
    if !crate::harness_doc_exchange::is_imported(o) {
        return Err("Only imported geometry is scaled".into());
    }
    if scale.is_nan() || scale <= 0.0 {
        return Err("The scale must be more than 0".into());
    }
    Ok(Change::set(
        o.id,
        crate::harness_doc_exchange::SCALE_KEY,
        Value::Dec(scale),
    ))
}

/// The turn by `degrees` about global axis `axis` (0 = X, 1 = Y, 2 = Z).
pub fn axis_rotation(axis: usize, degrees: f64) -> Quat {
    let mut a = [0.0; 3];
    a[axis.min(2)] = 1.0;
    Quat::axis_angle(v3(a[0], a[1], a[2]), degrees)
}

/// Point `p` turned by `q` about `centre`.
pub fn rotate_about(q: Quat, centre: [f64; 3], p: [f64; 3]) -> [f64; 3] {
    let r = q.rotate(v3(p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]));
    [r.x + centre[0], r.y + centre[1], r.z + centre[2]]
}

/// Placement `o`'s orientation.
pub fn orientation(o: &Object) -> Quat {
    hd::frame(o).q
}

fn keys_point(o: &Object, keys: [&str; 3]) -> [f64; 3] {
    keys.map(|k| o.get(k).and_then(Value::as_dec).unwrap_or(0.0))
}

fn position(c: &Object) -> [f64; 3] {
    keys_point(c, hpa::CP_POSITION_KEYS)
}

/// The changes taking objects `ids` through point map `f`, placements also turned by `q`
/// (applied after their own orientation): a placement's origin, every control point and
/// free end of a path, a single control point's position. A control point whose path is
/// among `ids` moves once, with the path.
pub fn transform(
    doc: &Document,
    ids: &[ObjectId],
    f: &dyn Fn([f64; 3]) -> [f64; 3],
    q: Option<Quat>,
) -> Vec<Change> {
    let mut out = Vec::new();
    for &m in ids {
        let Some(o) = doc.get(m) else { continue };
        if rigid(o) {
            let p = f(hd::position(o));
            for (k, v) in hd::TRANSFORM_KEYS[..3].iter().zip(p) {
                out.push(Change::set(m, k, Value::Dec(v)));
            }
            if let Some(r) = q {
                let n = (r * orientation(o)).normalized();
                for (k, v) in hd::TRANSFORM_KEYS[3..].iter().zip([n.w, n.x, n.y, n.z]) {
                    out.push(Change::set(m, k, Value::Dec(v)));
                }
            }
        } else if o.class == hd::PATH_CLASS {
            // A tray or duct turns its open side with it.
            if let Some(r) = q.filter(|_| o.get(crate::harness_trays::UP_KEY).is_some()) {
                let [x, y, z] = crate::harness_trays::dimensions(o).up;
                let u = r.rotate(v3(x, y, z));
                out.push(crate::harness_trays::set_up(m, [u.x, u.y, u.z]));
            }
            for c in hpa::control_points(doc, m) {
                for (k, v) in hpa::CP_POSITION_KEYS.iter().zip(f(position(c))) {
                    out.push(Change::set(c.id, k, Value::Dec(v)));
                }
            }
            for (side, key) in [EndSide::A, EndSide::B].iter().zip(hpa::END_AT_KEYS) {
                if let End::Free(p) = hpa::end(o, *side) {
                    let p = f(p);
                    out.push(Change::set(
                        m,
                        key,
                        Value::Text(format!("{} {} {}", p[0], p[1], p[2])),
                    ));
                }
            }
        } else if o.class == ax::CLASS || o.class == ax::ANNOTATION_CLASS {
            // HWS-020, HWS-021: an auxiliary object's points; an annotation's text (its
            // leader keeps pointing where it was put).
            let sets: &[[&str; 3]] = if o.class == ax::CLASS {
                &[ax::AT_KEYS, ax::END_KEYS]
            } else {
                &[ax::TEXT_AT_KEYS]
            };
            for keys in sets {
                if o.get(keys[0]).is_none() {
                    continue;
                }
                for (k, v) in keys.iter().zip(f(keys_point(o, *keys))) {
                    out.push(Change::set(m, k, Value::Dec(v)));
                }
            }
        } else if o.class == crate::harness_terminal_strips::CLASS {
            if let Some(p) = crate::harness_terminal_strips::position(o) {
                for (k, v) in crate::harness_terminal_strips::AT_KEYS.iter().zip(f(p)) {
                    out.push(Change::set(m, k, Value::Dec(v)));
                }
            }
        } else if o.class == hpa::CONTROL_POINT_CLASS && !o.parent.is_some_and(|p| ids.contains(&p))
        {
            for (k, v) in hpa::CP_POSITION_KEYS.iter().zip(f(position(o))) {
                out.push(Change::set(m, k, Value::Dec(v)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_about_z() {
        let q = axis_rotation(2, 90.0);
        let p = q.rotate(v3(1.0, 0.0, 0.0));
        assert!(p.x.abs() < 1e-12 && (p.y - 1.0).abs() < 1e-12);
        let p = rotate_about(q, [1.0, 1.0, 0.0], [2.0, 1.0, 5.0]);
        assert!((p[0] - 1.0).abs() < 1e-12 && (p[1] - 2.0).abs() < 1e-12 && p[2] == 5.0);
    }
}
