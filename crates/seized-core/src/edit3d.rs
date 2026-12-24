//! Editing 3D objects (T8.11; spec P3D-022…025, P3D-039, P3D-040, GED-025~):
//! duplicating with a constant spacing, grouping, rotating about an axis, fitting
//! length-variable items to a common edge, auxiliary lines and measuring.

use crate::arrange3d as ar;
use crate::assembly3d;
use crate::command::Change;
use crate::logic3d::{self as lg, Kind};
use crate::mechanics3d::{self as m3, Store};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d::{self as p3};
use crate::value::Value;
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

/// An item's element group (P3D-022): the group's id, shared by its members and by its
/// superior handle (P3D-028).
pub const GROUP_KEY: &str = "group3d";
/// Auxiliary lines (P3D-039): objects of the layout space with their ends.
pub const AUX_CLASS: &str = "auxiliary_line3d";
pub const AUX_KEYS: [&str; 6] = [
    "aux3d_x1", "aux3d_y1", "aux3d_z1", "aux3d_x2", "aux3d_y2", "aux3d_z2",
];

/// A copy of item `id` with everything beneath it, given new ids and mounted on `parent` at
/// `t` (P3D-022).
pub fn copy_to(doc: &Document, id: ObjectId, parent: ObjectId, t: &Rigid) -> Vec<Object> {
    let mut copies = doc.copy_subtree(id, Some(parent));
    // A copy is in no group, so a group's handle has nothing to hold there.
    copies.retain(|c| !is_group_handle(c));
    for c in &mut copies {
        c.props.remove(GROUP_KEY, 0);
    }
    if let Some(c) = copies.first_mut() {
        p3::put(c, t);
    }
    copies
}

// --- Logical structure (P3D-005) ---------------------------------------------------------

/// The function definition path of item `o`: discipline, area, category, group, definition.
fn definition_path(o: &Object) -> Option<[String; 5]> {
    crate::function_definitions::library()
        .get(o.text(crate::function::DEFINITION_KEY))
        .map(|d| d.path.clone())
}

/// Whether item `o` may take other items dropped on it in a macro project (P3D-005): a
/// general chassis or rail, or an item of the categories enclosure, housings, system
/// accessories, lock system or 19'' design.
pub fn accepts_drops(o: &Object) -> bool {
    let Some([_, _, category, group, _]) = definition_path(o) else {
        return false;
    };
    matches!(
        category.as_str(),
        "Enclosure" | "Housings" | "System accessories" | "Lock system" | "19'' design"
    ) || (category == "Housing accessories for internal extension"
        && matches!(group.as_str(), "Chassis" | "Rail"))
}

/// Why item `o` may not be moved in the hierarchy (P3D-005); none when it may: routing
/// accessories (ties, fastenings, protection) cannot be dragged, nor an assembly's enclosure
/// and body.
pub fn fixed(doc: &Document, o: &Object) -> Option<&'static str> {
    let routing = |[_, _, category, _, _]: [String; 5]| category == "Routing accessories";
    if definition_path(o).is_some_and(routing) {
        return Some("Routing accessories cannot be moved in the structure");
    }
    let definition = o.text(crate::function::DEFINITION_KEY);
    let base = [m3::ENCLOSURE_DEFINITION, m3::BODY_DEFINITION].contains(&definition);
    (base && assembly3d::of(doc, o).is_some())
        .then_some("The enclosure and the body of an assembly keep their place in it")
}

/// Attaches item `id` to `target`, an item or its layout space, keeping where it is
/// (P3D-005: in a macro project, e.g. a door onto a frame profile); it then moves and is
/// deleted with its new superior item.
pub fn attach(
    doc: &Document,
    id: ObjectId,
    target: ObjectId,
    macro_project: bool,
) -> Result<Vec<Change>, String> {
    if !macro_project {
        return Err("The logical structure is edited in macro projects".into());
    }
    let o = doc
        .get(id)
        .filter(|o| p3::is_item(o))
        .ok_or("Select an item")?;
    if let Some(why) = fixed(doc, o) {
        return Err(why.into());
    }
    let t = doc.get(target).ok_or("the target no longer exists")?;
    let space = p3::layout_space_of(doc, o);
    let into_space = t.class == crate::layout_space::CLASS;
    if into_space {
        if Some(target) != space {
            return Err("Items stay in their layout space".into());
        }
    } else {
        if !p3::is_item(t) || p3::layout_space_of(doc, t) != space {
            return Err("Drop onto an item of the same layout space".into());
        }
        if !accepts_drops(t) && !assembly3d::is(t) {
            return Err(format!(
                "{} takes no items: drop onto a chassis, rail, enclosure, housing, system accessory, lock system or 19'' design item",
                t.text(p3::NAME_KEY)
            ));
        }
        // Not into itself or below itself.
        let mut at = Some(target);
        let mut depth = 0;
        while let Some(x) = at.filter(|_| depth < 256) {
            if x == id {
                return Err("An item cannot be placed below itself".into());
            }
            at = doc.get(x).and_then(|y| y.parent);
            depth += 1;
        }
    }
    let within = |x: &Object| match assembly3d::is(x) {
        true => Some(x.id),
        false => assembly3d::of(doc, x),
    };
    if assembly3d::of(doc, o) != within(t) {
        return Err("Break up the assembly to add or take out items".into());
    }
    let world = p3::world(doc, o);
    let local = if into_space {
        world
    } else {
        p3::world(doc, t).inverse().then_inner(&world)
    };
    let mut out = vec![Change::SetParent {
        id,
        parent: Some(target),
    }];
    out.extend(p3::set_placement(id, &local));
    Ok(out)
}

/// Group (P3D-023): items `ids` one element group.
pub fn group(ids: &[ObjectId]) -> Result<Vec<Change>, String> {
    if ids.len() < 2 {
        return Err("Select at least two items to group".into());
    }
    let g = ObjectId::new().to_string();
    Ok(ids
        .iter()
        .map(|id| Change::set(*id, GROUP_KEY, Value::Text(g.clone())))
        .collect())
}

/// The members of `o`'s group, `o` itself when it has none (P3D-023: selecting one selects
/// the group).
pub fn group_members(doc: &Document, o: &Object) -> Vec<ObjectId> {
    let g = o.text(GROUP_KEY);
    if g.is_empty() {
        return vec![o.id];
    }
    doc.of_class(crate::function::CLASS)
        .filter(|x| x.text(GROUP_KEY) == g)
        .map(|x| x.id)
        .collect()
}

fn is_group_handle(o: &Object) -> bool {
    lg::kind(o) == Some(Kind::Handle) && !o.text(GROUP_KEY).is_empty()
}

/// The superior handles of `o`'s group (P3D-028): one at most, unless a file brought more.
fn group_handles<'d>(doc: &'d Document, o: &Object) -> Vec<&'d Object> {
    let g = o.text(GROUP_KEY);
    if g.is_empty() {
        return Vec::new();
    }
    doc.of_class(lg::CLASS)
        .filter(|x| is_group_handle(x) && x.text(GROUP_KEY) == g)
        .collect()
}

/// A superior handle (P3D-028) for the group of item `o`, at `frame` in the item's
/// coordinates; it replaces the one the group had.
pub fn set_group_handle(doc: &Document, o: &Object, name: &str, frame: &Rigid) -> Vec<Change> {
    let mut handle = lg::handle(o.id, name, frame);
    handle
        .props
        .insert_raw(GROUP_KEY, 0, Value::Text(o.text(GROUP_KEY).into()));
    let mut out: Vec<Change> = group_handles(doc, o)
        .into_iter()
        .map(|h| Change::Remove(h.id))
        .collect();
    out.push(Change::Insert(handle));
    out
}

/// The point items `ids` are held by (P3D-028): their group's superior handle, when they are
/// one group and it has one.
pub fn held_by(doc: &Document, ids: &[ObjectId]) -> Option<Vec3> {
    let first = doc.get(*ids.first()?)?;
    let members = group_members(doc, first);
    if !ids.iter().all(|id| members.contains(id)) {
        return None;
    }
    group_handles(doc, first)
        .first()
        .map(|h| lg::world(doc, h).translation)
}

/// Ungroup (P3D-022): the superior handle goes with the group (P3D-028).
pub fn ungroup(doc: &Document, o: &Object) -> Vec<Change> {
    let handles = group_handles(doc, o)
        .into_iter()
        .map(|h| Change::Remove(h.id));
    let members = group_members(doc, o)
        .into_iter()
        .filter(|id| doc.get(*id).is_some_and(|x| x.get(GROUP_KEY).is_some()))
        .map(|id| Change::SetProp {
            id,
            key: GROUP_KEY.into(),
            slot: 0,
            value: None,
        });
    handles.chain(members).collect()
}

/// The rotation of `degrees` about the axis from `a` to `b` (right-handed: counter-clockwise
/// looking from `b` towards `a`); swapping the points turns the other way (P3D-025).
pub fn axis_rotation(a: Vec3, b: Vec3, degrees: f64) -> Result<Rigid, String> {
    let d = b - a;
    if d.length() <= 1e-9 {
        return Err("Pick two points apart for the axis".into());
    }
    let u = d.normalized();
    let h = degrees.to_radians() / 2.0;
    let q = Quat {
        w: h.cos(),
        x: u.x * h.sin(),
        y: u.y * h.sin(),
        z: u.z * h.sin(),
    };
    // Rotate about the axis through a: move a to the origin, rotate, move back.
    Ok(Rigid {
        translation: a,
        rotation: q,
    }
    .then_inner(&Rigid {
        translation: -a,
        rotation: Quat::IDENTITY,
    }))
}

/// Rotate around axis (P3D-025): item `id` turned `degrees` about the axis from `a` to `b`
/// (layout space coordinates), its parent link kept.
pub fn rotate(
    doc: &Document,
    id: ObjectId,
    a: Vec3,
    b: Vec3,
    degrees: f64,
) -> Result<Vec<Change>, String> {
    let o = doc
        .get(id)
        .filter(|o| p3::is_item(o))
        .ok_or("Select a 3D item")?;
    let r = axis_rotation(a, b, degrees)?;
    let world = p3::world(doc, o);
    let parent_world = o
        .parent
        .and_then(|p| doc.get(p))
        .filter(|p| p3::is_item(p))
        .map_or(Rigid::IDENTITY, |p| p3::world(doc, p));
    let local = parent_world.inverse().then_inner(&r.then_inner(&world));
    Ok(p3::set_placement(id, &local))
}

/// Change length (P3D-024): length-variable item `id` made `length` long, its start or its
/// end moving. What is mounted on it stays where it is.
pub fn change_length(
    doc: &Document,
    id: ObjectId,
    length: f64,
    at_start: bool,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let mut out = m3::set_length(doc, id, length, store)?;
    if !at_start {
        return Ok(out);
    }
    let o = doc.get(id).ok_or("the item no longer exists")?;
    let by = |d: f64| Rigid {
        translation: v3(d, 0.0, 0.0),
        rotation: Quat::IDENTITY,
    };
    // The item grows by `d` before its old start, so what it carries counts from there.
    let d = length - m3::length_of(o);
    out.extend(p3::set_placement(id, &p3::placement(o).then_inner(&by(-d))));
    let gone: Vec<ObjectId> = out
        .iter()
        .filter_map(|c| match c {
            Change::Remove(x) => Some(*x),
            _ => None,
        })
        .collect();
    for c in doc.children(id).filter(|c| !gone.contains(&c.id)) {
        if p3::is_item(c) || lg::kind(c).is_some() {
            out.extend(p3::set_placement(
                c.id,
                &by(d).then_inner(&p3::placement(c)),
            ));
        }
    }
    Ok(out)
}

/// The start and end of length-variable item `o` in its layout space, in the middle of its
/// top (P3D-024: where its snap points sit).
pub fn length_ends(doc: &Document, o: &Object) -> Option<(Vec3, Vec3)> {
    if !m3::varies_in_length(o) {
        return None;
    }
    let (w, h) = m3::profile_of(o);
    let t = p3::world(doc, o);
    Some((
        t.apply(v3(0.0, w / 2.0, h)),
        t.apply(v3(m3::length_of(o), w / 2.0, h)),
    ))
}

/// Fit (P3D-025): each length-variable item of `ids` lengthened or shortened at the end
/// nearer the plane through `edge` across its length (layout space coordinates), so all end
/// flush there.
pub fn fit(
    doc: &Document,
    ids: &[ObjectId],
    edge: Vec3,
    store: &mut Store<'_>,
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for id in ids {
        let o = doc.get(*id).ok_or("the item no longer exists")?;
        if !m3::varies_in_length(o) {
            return Err(format!("{} is not length-variable", o.text(p3::NAME_KEY)));
        }
        let at = p3::world(doc, o).inverse().apply(edge).x;
        let length = m3::length_of(o);
        let at_start = at < length / 2.0;
        let new = if at_start { length - at } else { at };
        out.extend(change_length(doc, *id, new, at_start, store)?);
    }
    Ok(out)
}

/// An auxiliary line (P3D-039) in `space` from `a` to `b`.
pub fn auxiliary_line(space: ObjectId, a: Vec3, b: Vec3) -> Object {
    let mut o = Object::new(AUX_CLASS);
    o.parent = Some(space);
    put_ends(&mut o, a, b);
    o
}

fn put_ends(o: &mut Object, a: Vec3, b: Vec3) {
    for (k, v) in AUX_KEYS.iter().zip([a.x, a.y, a.z, b.x, b.y, b.z]) {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
}

/// What an aid looks like in the layout space: a line, or the points it catches at.
#[derive(Debug, Clone, PartialEq)]
pub enum AidShape {
    Line(Vec3, Vec3),
    Points(Vec<Vec3>),
}

/// The shape of `o` when it is an auxiliary line (P3D-039) or a handle, mounting point, line
/// or grid, or base point (P3D-033): what is selected and edited by itself in the 3D view.
pub fn aid_shape(doc: &Document, o: &Object) -> Option<AidShape> {
    if o.class == AUX_CLASS {
        let (a, b) = aux_ends(o);
        return Some(AidShape::Line(a, b));
    }
    match lg::kind(o)? {
        Kind::MountingLine => {
            let end = |d| lg::along_line(doc, o, d).translation;
            Some(AidShape::Line(end(0.0), end(f64::INFINITY)))
        }
        Kind::MountingGrid => {
            let w = lg::world(doc, o);
            let points = lg::grid_points(doc, o).into_iter();
            let points = points.map(|(x, y)| w.apply(v3(x, y, 0.0)));
            Some(AidShape::Points(points.collect()))
        }
        Kind::Handle | Kind::MountingPoint | Kind::BasePoint => {
            Some(AidShape::Points(vec![lg::world(doc, o).translation]))
        }
        Kind::MountingSurface | Kind::PlacementArea => None,
    }
}

/// Aid `o` carried along by `t`, a movement in the layout space. What it belongs to stays.
fn carried(doc: &Document, o: &Object, t: &Rigid) -> Result<Object, String> {
    let mut o = o.clone();
    if o.class == AUX_CLASS {
        let (a, b) = aux_ends(&o);
        put_ends(&mut o, t.apply(a), t.apply(b));
        return Ok(o);
    }
    let parent = lg::world(doc, &o).then_inner(&p3::placement(&o).inverse());
    let mut at = parent
        .inverse()
        .then_inner(&t.then_inner(&lg::world(doc, &o)));
    if lg::kind(&o) == Some(Kind::MountingGrid) {
        let z = v3(0.0, 0.0, 1.0);
        if (at.apply_direction(z) - z).length() > 1e-6 {
            return Err("A mounting grid stays flat on its mounting surface".into());
        }
        at.translation.z = 0.0;
    }
    p3::put(&mut o, &at);
    Ok(o)
}

/// Aids `ids` carried along by `t`, a movement in the layout space (P3D-033, P3D-039).
pub fn carry_aids(doc: &Document, ids: &[ObjectId], t: &Rigid) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        let new = carried(doc, o, t)?;
        if o.class == AUX_CLASS {
            let (a, b) = aux_ends(&new);
            let values = AUX_KEYS.iter().zip([a.x, a.y, a.z, b.x, b.y, b.z]);
            out.extend(values.map(|(k, v)| Change::set(o.id, k, Value::Dec(v))));
        } else {
            out.extend(p3::set_placement(o.id, &p3::placement(&new)));
        }
    }
    Ok(out)
}

/// Copies of aids `ids`, `total` of each in all, each `by` farther than the one before.
/// Handles and base points are one of their kind and stay single (P3D-033).
pub fn copy_aids(
    doc: &Document,
    ids: &[ObjectId],
    by: Vec3,
    total: u32,
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        if matches!(lg::kind(o), Some(Kind::Handle | Kind::BasePoint)) {
            return Err("Handles and base points cannot be duplicated".into());
        }
        for k in 1..total {
            let copy = doc.copy_subtree(o.id, o.parent);
            for c in copy {
                out.push(Change::Insert(carried(doc, &c, &shift(by * f64::from(k)))?));
            }
        }
    }
    Ok(out)
}

/// The movement by `v`.
pub fn shift(v: Vec3) -> Rigid {
    Rigid {
        translation: v,
        rotation: Quat::IDENTITY,
    }
}

/// The ends of auxiliary line `o`.
pub fn aux_ends(o: &Object) -> (Vec3, Vec3) {
    let d = |k: &str| match o.get(k) {
        Some(Value::Dec(x)) => *x,
        _ => 0.0,
    };
    (
        v3(d(AUX_KEYS[0]), d(AUX_KEYS[1]), d(AUX_KEYS[2])),
        v3(d(AUX_KEYS[3]), d(AUX_KEYS[4]), d(AUX_KEYS[5])),
    )
}

/// Where two auxiliary lines of `space` meet (P3D-039: snap points for placing), segments
/// whose closest points lie within `tol`.
pub fn intersections(doc: &Document, space: ObjectId, tol: f64) -> Vec<Vec3> {
    let lines: Vec<(Vec3, Vec3)> = doc
        .children(space)
        .filter(|o| o.class == AUX_CLASS)
        .map(aux_ends)
        .collect();
    let mut out = Vec::new();
    for i in 0..lines.len() {
        for j in i + 1..lines.len() {
            if let Some(p) = closest(lines[i], lines[j], tol) {
                out.push(p);
            }
        }
    }
    out
}

/// The meeting point of two segments, when their closest points are within `tol`; none for
/// parallel ones.
fn closest(a: Span, b: Span, tol: f64) -> Option<Vec3> {
    let across = (a.1 - a.0).cross(b.1 - b.0);
    if across.dot(across) < 1e-12 {
        return None;
    }
    let (p, q) = nearest_points(a, b);
    ((p - q).length() <= tol).then(|| (p + q) * 0.5)
}

/// A straight edge by its ends, or a point: both ends the same.
pub type Span = (Vec3, Vec3);

/// The points of `a` and `b` that lie nearest each other.
pub fn nearest_points(a: Span, b: Span) -> (Vec3, Vec3) {
    let (d1, d2, r) = (a.1 - a.0, b.1 - b.0, a.0 - b.0);
    let (len1, len2) = (d1.dot(d1), d2.dot(d2));
    let (along1, along2, both) = (d1.dot(r), d2.dot(r), d1.dot(d2));
    // Where on each: 0 its start, 1 its end.
    let part = |v: f64, len: f64| {
        if len < 1e-12 {
            0.0
        } else {
            (v / len).clamp(0.0, 1.0)
        }
    };
    let denom = len1 * len2 - both * both;
    let s = if denom > 1e-12 * len1 * len2 {
        ((both * along2 - along1 * len2) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = part(both * s + along2, len2);
    // Held at an end of the second, the first's nearest point moves too.
    let s = part(both * t - along1, len1);
    (a.0 + d1 * s, b.0 + d2 * t)
}

/// The snap point nearest `p` among `points` within `tol`.
pub fn snap(points: &[Vec3], p: Vec3, tol: f64) -> Option<Vec3> {
    points
        .iter()
        .copied()
        .filter(|q| (*q - p).length() <= tol)
        .min_by(|a, b| (*a - p).length().total_cmp(&(*b - p).length()))
}

/// A measurement (P3D-040) in the coordinates of a mounting surface, projected onto it, or of
/// the layout space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    /// The elements measured.
    pub first: Span,
    pub second: Span,
    /// Their points nearest each other.
    pub from: Vec3,
    pub to: Vec3,
}

impl Measure {
    pub fn distance(&self) -> f64 {
        self.by().length()
    }

    /// The distances along the axes.
    pub fn by(&self) -> Vec3 {
        self.to - self.from
    }
}

/// Measures between `first` and `second`; `surface` is the frame of the mounting surface the
/// measurement is parallel to.
pub fn measure(first: Span, second: Span, surface: Option<&Rigid>) -> Measure {
    let place = |p: Vec3| match surface.map(|w| w.inverse().apply(p)) {
        Some(q) => v3(q.x, q.y, 0.0),
        None => p,
    };
    let (first, second) = [first, second].map(|(a, b)| (place(a), place(b))).into();
    let (from, to) = nearest_points(first, second);
    Measure {
        first,
        second,
        from,
        to,
    }
}

/// The mounting surface both points lie on or stand on, each on its item (P3D-040): the
/// nearest one in the hierarchy.
pub fn common_surface(
    doc: &Document,
    (a, at_a): (ObjectId, Vec3),
    (b, at_b): (ObjectId, Vec3),
) -> Option<ObjectId> {
    let below = |id: ObjectId, at: Vec3| -> Vec<ObjectId> {
        let off = |s: &&Object| lg::world(doc, s).inverse().apply(at).z.abs();
        let mut own = ar::surfaces(doc, id);
        own.sort_by(|x, y| off(x).total_cmp(&off(y)));
        let mut out: Vec<ObjectId> = own.into_iter().map(|s| s.id).collect();
        let mut item = doc.get(id);
        while let Some(o) = item.filter(|o| p3::is_item(o)) {
            out.extend(ar::carrier(doc, o).map(|s| s.id));
            item = o.parent.and_then(|p| doc.get(p));
        }
        out
    };
    let others = below(b, at_b);
    below(a, at_a).into_iter().find(|s| others.contains(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::layout_space;
    use crate::logic3d::Kind;
    use crate::mechanics3d::{LengthHandle, LengthKind};
    use crate::numbering::CopyMode;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::Model;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    fn store() -> impl FnMut(&Model) -> Result<String, String> {
        let mut n = 0;
        move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        }
    }

    /// A project with a 600 x 800 panel; its id and front surface.
    fn panel() -> (Session, ObjectId, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let (p, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (600.0, 800.0, 3.0),
            &mut store(),
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = lg::of_item(&s.doc, p)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .id;
        (s, space, p, surface)
    }

    fn rail(s: &mut Session, surface: ObjectId, y: f64, length: f64) -> ObjectId {
        let (r, c) = m3::length_item(
            s.doc.get(surface).unwrap(),
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((50.0, y), (50.0 + length, y)),
            LengthHandle::Center,
            &mut store(),
        )
        .unwrap();
        s.commit("rail", c).unwrap();
        r
    }

    fn length(s: &Session, id: ObjectId) -> f64 {
        match s.doc.get(id).unwrap().get(m3::LENGTH_KEY) {
            Some(Value::Dec(x)) => *x,
            _ => panic!(),
        }
    }

    #[test]
    fn a_rail_duplicated_with_total_five_gives_four_copies_and_changes_length() {
        // P3D-022 AC; P3D-024 AC: typing -50 shortens a rail by 50 mm.
        let (mut s, space, panel, surface) = panel();
        let r = rail(&mut s, surface, 100.0, 400.0);
        let up = crate::arrange3d::Target::By(v3(0.0, 100.0, 0.0));
        let c =
            crate::arrange3d::copy_items(&s.doc, &[r], Vec3::default(), up, 5, CopyMode::Number)
                .unwrap();
        s.commit("dup", c).unwrap();
        let rails: Vec<&Object> = p3::items_in(&s.doc, space)
            .into_iter()
            .filter(|o| m3::length_kind(o).is_some())
            .collect();
        assert_eq!(rails.len(), 5);
        let mut ys: Vec<f64> = rails
            .iter()
            .map(|o| p3::world(&s.doc, o).translation.y)
            .collect();
        ys.sort_by(f64::total_cmp);
        let gaps: Vec<f64> = ys.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.iter().all(|g| (g - 100.0).abs() < 1e-9), "{gaps:?}");
        assert!(rails.iter().all(|o| o.parent == Some(panel)));
        assert_eq!(lg::of_item(&s.doc, rails[4].id).len(), 2, "logic copied");
        let new_len = length(&s, r) - 50.0;
        s.commit_system(
            "len",
            m3::set_length(&s.doc, r, new_len, &mut store()).unwrap(),
        )
        .unwrap();
        assert!((length(&s, r) - 350.0).abs() < 1e-9);
        assert_eq!(lg::of_item(&s.doc, r).len(), 2);
    }

    #[test]
    fn a_group_is_held_by_one_handle_until_it_is_ungrouped() {
        // P3D-028: the superior handle; P3D-022: copies are in no group.
        let (mut s, _, _, surface) = panel();
        let a = rail(&mut s, surface, 100.0, 400.0);
        let b = rail(&mut s, surface, 300.0, 400.0);
        let c = rail(&mut s, surface, 500.0, 400.0);
        s.commit("group", group(&[a, b]).unwrap()).unwrap();
        assert_eq!(held_by(&s.doc, &[a, b]), None);
        for (item, x) in [(a, 10.0), (b, 20.0)] {
            let at = Rigid {
                translation: v3(x, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            };
            let c = set_group_handle(&s.doc, s.doc.get(item).unwrap(), "", &at);
            s.commit("handle", c).unwrap();
        }
        let want = p3::world(&s.doc, s.doc.get(b).unwrap()).apply(v3(20.0, 0.0, 0.0));
        assert!(close(held_by(&s.doc, &[a, b]).unwrap(), want), "the last");
        assert_eq!(held_by(&s.doc, &[a, c]), None, "not one group");
        let handles = |s: &Session| {
            s.doc
                .of_class(lg::CLASS)
                .filter(|o| is_group_handle(o))
                .count()
        };
        assert_eq!(handles(&s), 1);
        let up = crate::arrange3d::Target::By(v3(0.0, 40.0, 0.0));
        let copies =
            crate::arrange3d::copy_items(&s.doc, &[a, b], Vec3::default(), up, 2, CopyMode::Keep);
        s.commit("copy", copies.unwrap()).unwrap();
        assert_eq!(handles(&s), 1);
        assert_eq!(group_members(&s.doc, s.doc.get(a).unwrap()).len(), 2);
        let c = ungroup(&s.doc, s.doc.get(a).unwrap());
        s.commit("ungroup", c).unwrap();
        assert_eq!((handles(&s), held_by(&s.doc, &[a])), (0, None));
    }

    #[test]
    fn rotating_about_an_edge_turns_by_the_end_point_chosen() {
        // P3D-025 AC.
        let (mut s, space, _, _) = panel();
        let item = p3::new_item(
            space,
            "Box",
            "",
            &Rigid {
                translation: v3(10.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            },
            "",
        );
        let id = item.id;
        s.commit("box", vec![Change::Insert(item)]).unwrap();
        let (a, b) = (v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 100.0));
        let forward = rotate(&s.doc, id, a, b, 30.0).unwrap();
        let backward = rotate(&s.doc, id, b, a, 30.0).unwrap();
        s.commit("f", forward).unwrap();
        let p1 = p3::world(&s.doc, s.doc.get(id).unwrap()).translation;
        s.undo().unwrap();
        s.commit("b", backward).unwrap();
        let p2 = p3::world(&s.doc, s.doc.get(id).unwrap()).translation;
        assert!(p1.y > 0.0 && p2.y < 0.0, "{p1:?} {p2:?}");
        assert!(close(
            p1,
            v3(
                10.0 * 30f64.to_radians().cos(),
                10.0 * 30f64.to_radians().sin(),
                0.0
            )
        ));
        assert!(rotate(&s.doc, id, a, a, 30.0).is_err());
    }

    #[test]
    fn five_rails_fitted_to_the_panel_edge_end_flush() {
        // P3D-024 AC.
        let (mut s, _, _, surface) = panel();
        let ids: Vec<ObjectId> = (0..5)
            .map(|k| {
                rail(
                    &mut s,
                    surface,
                    100.0 + 100.0 * f64::from(k),
                    200.0 + 50.0 * f64::from(k),
                )
            })
            .collect();
        let edge = v3(600.0, 0.0, 3.0);
        s.commit_system("fit", fit(&s.doc, &ids, edge, &mut store()).unwrap())
            .unwrap();
        for id in &ids {
            let o = s.doc.get(*id).unwrap();
            let end = p3::world(&s.doc, o).apply(v3(length(&s, *id), 0.0, 0.0));
            assert!((end.x - 600.0).abs() < 1e-9, "{end:?}");
        }
    }

    #[test]
    fn a_rail_changed_at_its_start_keeps_its_end_and_what_is_on_it() {
        // P3D-024 at the other end, P3D-025 on the left side of the items.
        let (mut s, _, _, surface) = panel();
        let r = rail(&mut s, surface, 100.0, 300.0);
        let module = p3::new_item(
            r,
            "Module",
            "",
            &Rigid {
                translation: v3(200.0, 0.0, 7.5),
                rotation: Quat::IDENTITY,
            },
            "",
        );
        let m = module.id;
        s.commit("module", vec![Change::Insert(module)]).unwrap();
        let ends = |s: &Session| length_ends(&s.doc, s.doc.get(r).unwrap()).unwrap();
        let before = ends(&s);
        assert!(close(before.0, v3(50.0, 100.0, 10.5)), "{before:?}");
        let on_it = p3::world(&s.doc, s.doc.get(m).unwrap()).translation;
        let c = fit(&s.doc, &[r], v3(0.0, 700.0, 3.0), &mut store()).unwrap();
        s.commit_system("fit", c).unwrap();
        assert!((length(&s, r) - 350.0).abs() < 1e-9);
        let after = ends(&s);
        assert!(close(after.1, before.1) && close(after.0, v3(0.0, 100.0, 10.5)));
        assert!(close(
            p3::world(&s.doc, s.doc.get(m).unwrap()).translation,
            on_it
        ));
    }

    #[test]
    fn a_device_snaps_to_where_two_auxiliary_lines_meet_and_measuring_ignores_z() {
        // P3D-039 AC; P3D-040 AC.
        let (mut s, space, _, _) = panel();
        s.commit(
            "aux",
            vec![
                Change::Insert(auxiliary_line(
                    space,
                    v3(0.0, 300.0, 3.0),
                    v3(600.0, 300.0, 3.0),
                )),
                Change::Insert(auxiliary_line(
                    space,
                    v3(200.0, 0.0, 3.0),
                    v3(200.0, 800.0, 3.0),
                )),
            ],
        )
        .unwrap();
        let points = intersections(&s.doc, space, 0.01);
        assert_eq!(points.len(), 1);
        assert_eq!(
            snap(&points, v3(203.0, 297.0, 3.0), 10.0),
            Some(v3(200.0, 300.0, 3.0))
        );
        assert_eq!(snap(&points, v3(250.0, 297.0, 3.0), 10.0), None);
        // Groups select together.
        let x = p3::new_item(space, "A", "", &Rigid::IDENTITY, "");
        let y = p3::new_item(space, "B", "", &Rigid::IDENTITY, "");
        let (xi, yi) = (x.id, y.id);
        s.commit("items", vec![Change::Insert(x), Change::Insert(y)])
            .unwrap();
        s.commit("group", group(&[xi, yi]).unwrap()).unwrap();
        assert_eq!(group_members(&s.doc, s.doc.get(xi).unwrap()).len(), 2);
        s.commit("ungroup", ungroup(&s.doc, s.doc.get(xi).unwrap()))
            .unwrap();
        assert_eq!(group_members(&s.doc, s.doc.get(xi).unwrap()), [xi]);
    }

    #[test]
    fn a_door_dragged_onto_a_profile_moves_with_it() {
        // P3D-005 AC.
        let (mut s, space, _, surface) = panel();
        let (enc, _, c) = m3::enclosure(
            &s.doc,
            space,
            &Rigid {
                translation: v3(2000.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            },
            (800.0, 300.0, 1000.0),
            m3::EnclosureType::Component,
            &mut store(),
        )
        .unwrap();
        s.commit("enc", c).unwrap();
        let door = p3::items_in(&s.doc, space)
            .into_iter()
            .find(|o| o.text(crate::function::DEFINITION_KEY) == m3::DOOR_DEFINITION)
            .unwrap()
            .id;
        let profile_def = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && d.path[3] == "Frame profile")
            .unwrap()
            .key
            .clone();
        let profile = p3::new_item(
            enc,
            "Profile",
            &"0".repeat(64),
            &Rigid {
                translation: v3(800.0, 0.0, 300.0),
                rotation: Quat::IDENTITY,
            },
            &profile_def,
        );
        let profile_id = profile.id;
        s.commit("profile", vec![Change::Insert(profile)]).unwrap();
        let before = p3::world(&s.doc, s.doc.get(door).unwrap());
        // Outside a macro project the structure is fixed.
        assert!(attach(&s.doc, door, profile_id, false).is_err());
        let c = attach(&s.doc, door, profile_id, true).unwrap();
        s.commit("attach", c).unwrap();
        let o = s.doc.get(door).unwrap();
        assert_eq!(o.parent, Some(profile_id));
        let after = p3::world(&s.doc, o);
        assert!(
            close(before.translation, after.translation),
            "it stays where it is"
        );
        // Moving the profile moves the door.
        s.commit(
            "move",
            p3::set_placement(
                profile_id,
                &Rigid {
                    translation: v3(800.0, 100.0, 300.0),
                    rotation: Quat::IDENTITY,
                },
            ),
        )
        .unwrap();
        let moved = p3::world(&s.doc, s.doc.get(door).unwrap());
        assert!(close(
            moved.translation,
            before.translation + v3(0.0, 100.0, 0.0)
        ));
        // Not below itself; not onto an item that takes none.
        assert!(attach(&s.doc, profile_id, door, true).is_err());
        let r = rail(&mut s, surface, 100.0, 200.0);
        assert!(
            accepts_drops(s.doc.get(r).unwrap()),
            "a rail is a general rail"
        );
        let (duct, c) = m3::length_item(
            s.doc.get(surface).unwrap(),
            LengthKind::WireDuct,
            (40.0, 60.0),
            ((50.0, 400.0), (450.0, 400.0)),
            LengthHandle::Center,
            &mut store(),
        )
        .unwrap();
        s.commit("duct", c).unwrap();
        assert!(!accepts_drops(s.doc.get(duct).unwrap()));
        assert!(attach(&s.doc, door, duct, true).is_err());
        // Back to the layout space itself.
        let c = attach(&s.doc, door, space, true).unwrap();
        s.commit("detach", c).unwrap();
        assert_eq!(s.doc.get(door).unwrap().parent, Some(space));
    }

    #[test]
    fn points_and_edges_are_measured_on_a_surface_or_in_the_layout_space() {
        // P3D-040 AC: Z is ignored parallel to the surface and counts otherwise.
        let at = |p: Vec3| (p, p);
        let (a, b) = (at(v3(0.0, 0.0, 3.0)), at(v3(30.0, 40.0, 10.0)));
        let surface = Rigid {
            translation: v3(10.0, 0.0, 3.0),
            rotation: Quat::IDENTITY,
        };
        let m = measure(a, b, Some(&surface));
        assert!((m.distance() - 50.0).abs() < 1e-9 && m.by().z == 0.0);
        assert!(close(m.first.0, v3(-10.0, 0.0, 0.0)), "from its origin");
        let m = measure(a, b, None);
        assert!((m.by().z - 7.0).abs() < 1e-9 && m.distance() > 50.0);
        // The shortest way: between parallel edges, past the end of one, across each other.
        let x = |y: f64, from: f64, to: f64| (v3(from, y, 0.0), v3(to, y, 0.0));
        let d = |a, b| measure(a, b, None).distance();
        assert!((d(x(0.0, 0.0, 100.0), x(20.0, 50.0, 300.0)) - 20.0).abs() < 1e-9);
        assert!((d(x(0.0, 0.0, 100.0), x(40.0, 130.0, 300.0)) - 50.0).abs() < 1e-9);
        assert!((d(at(v3(40.0, 7.0, 0.0)), x(0.0, 0.0, 100.0)) - 7.0).abs() < 1e-9);
        let up = (v3(50.0, -10.0, 5.0), v3(50.0, 10.0, 5.0));
        assert!((d(x(0.0, 0.0, 100.0), up) - 5.0).abs() < 1e-9);
    }
}
