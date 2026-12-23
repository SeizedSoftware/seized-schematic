//! The library part's 3D window (T10.19, ADR-0160; spec HLIB-040, HLIB-041, HLIB-042,
//! HLIB-045, HLIB-056): the window's objects under the part (primitives, groups and the
//! part's pins) with their placements, names and flags; their meshes for the viewport;
//! picking that skips unselectable objects; Move, Rotate and uniform Scale in global or
//! local coordinates; groups. T10.20 (spec HLIB-043, HLIB-044, HLIB-046, HLIB-048, HLIB-049,
//! HLIB-051) adds solids placed where they were built, auxiliary objects, the key points and
//! planes the design aids snap to, world motions for alignment, and patterns.

use seized_geom::design::{self, Aux, Constraint, Pattern};
use seized_geom::model3d::Quat;
use seized_geom::primitives::{Placement, Primitive, ray_mesh};
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::command::Change;
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// An object of a 3D window (ADR-0160), under the part or a group.
pub const CLASS: &str = "harness_w3d_object";
/// Its solid, as JSON; empty for a group or an auxiliary object.
pub const PRIMITIVE_KEY: &str = "harness_w3d.primitive";
/// An auxiliary object (HLIB-051), as JSON.
pub const AUX_KEY: &str = "harness_w3d.aux";
pub const NAME_KEY: &str = "harness_w3d.name";
/// The placement: translation, quaternion (w, x, y, z), uniform scale.
pub const PLACEMENT_KEYS: [&str; 8] = [
    "harness_w3d.x",
    "harness_w3d.y",
    "harness_w3d.z",
    "harness_w3d.qw",
    "harness_w3d.qx",
    "harness_w3d.qy",
    "harness_w3d.qz",
    "harness_w3d.scale",
];
pub const COLOR_KEY: &str = "harness_w3d.color";
/// The flags (HLIB-041, HLIB-045): selectable, highlightable, visible; on unless cleared.
pub const SELECTABLE_KEY: &str = "harness_w3d.selectable";
pub const HIGHLIGHTABLE_KEY: &str = "harness_w3d.highlightable";
pub const VISIBLE_KEY: &str = "harness_w3d.visible";
/// A pin's own selectable flag in the window.
pub const PIN_SELECTABLE_KEY: &str = "harness_pin.selectable";
/// The size pins are drawn at, mm.
pub const PIN_SIZE: f64 = 1.0;

fn flag(o: &Object, key: &str) -> bool {
    o.get(key).and_then(Value::as_bool) != Some(false)
}

pub fn selectable(o: &Object) -> bool {
    if o.class == pn::PIN_CLASS {
        flag(o, PIN_SELECTABLE_KEY)
    } else {
        flag(o, SELECTABLE_KEY)
    }
}

pub fn highlightable(o: &Object) -> bool {
    flag(o, HIGHLIGHTABLE_KEY)
}

pub fn visible(o: &Object) -> bool {
    flag(o, VISIBLE_KEY)
}

fn json<T: serde::de::DeserializeOwned>(o: &Object, key: &str) -> Option<T> {
    let t = o.text(key);
    (!t.is_empty())
        .then(|| serde_json::from_str(t).ok())
        .flatten()
}

pub fn primitive(o: &Object) -> Option<Primitive> {
    json(o, PRIMITIVE_KEY)
}

pub fn aux(o: &Object) -> Option<Aux> {
    json(o, AUX_KEY)
}

/// Whether window object `o` is a group: neither a solid, an auxiliary or logic object, nor
/// an inserted item.
pub fn is_group(o: &Object) -> bool {
    o.class == CLASS
        && primitive(o).is_none()
        && aux(o).is_none()
        && crate::harness_part_logic::inserted(o).is_none()
        && crate::harness_window_exchange::mesh_body(o).is_none()
}

/// An object's own placement.
pub fn placement(o: &Object) -> Placement {
    let v: Vec<f64> = PLACEMENT_KEYS
        .iter()
        .map(|k| o.get(k).and_then(Value::as_dec).unwrap_or(0.0))
        .collect();
    // Unset (all zero) is no rotation.
    let q = if v[3..7].iter().all(|x| *x == 0.0) {
        Quat::IDENTITY
    } else {
        Quat {
            w: v[3],
            x: v[4],
            y: v[5],
            z: v[6],
        }
    };
    Placement {
        t: v3(v[0], v[1], v[2]),
        q,
        scale: if v[7] > 0.0 { v[7] } else { 1.0 },
    }
}

/// The changes storing placement `p` on object `id`.
pub fn set_placement(id: ObjectId, p: &Placement) -> Vec<Change> {
    let v = [p.t.x, p.t.y, p.t.z, p.q.w, p.q.x, p.q.y, p.q.z, p.scale];
    PLACEMENT_KEYS
        .iter()
        .zip(v)
        .map(|(k, x)| Change::set(id, k, Value::Dec(x)))
        .collect()
}

/// The placement of the group holding `o`, or none (identity) at the part.
pub fn parent_world(doc: &Document, o: &Object) -> Placement {
    o.parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == CLASS)
        .map_or_else(Placement::default, |g| world(doc, g))
}

/// An object's placement in the window: composed along its groups.
pub fn world(doc: &Document, o: &Object) -> Placement {
    parent_world(doc, o).compose(&placement(o))
}

fn add_body(
    parent: ObjectId,
    key: &str,
    json: String,
    at: &Placement,
    name: &str,
) -> (ObjectId, Vec<Change>) {
    let mut o = Object::new(CLASS);
    o.parent = Some(parent);
    o.props.insert_raw(key, 0, Value::Text(json));
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    let id = o.id;
    let mut out = vec![Change::Insert(o)];
    out.extend(set_placement(id, at));
    (id, out)
}

/// Adds primitive `p` named `name` at `at` to the window of part (or group) `parent`
/// (HLIB-048, HLIB-049).
pub fn add_primitive(
    parent: ObjectId,
    p: &Primitive,
    at: &Placement,
    name: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    p.check()?;
    let json = serde_json::to_string(p).expect("a primitive serializes");
    Ok(add_body(parent, PRIMITIVE_KEY, json, at, name))
}

/// Adds auxiliary or logic object `a` (HLIB-051, HLIB-052, HLIB-054) named `name` at `at`
/// under `parent` (the part or a group), within the part's rules
/// ([`crate::harness_part_logic::check_logic`]).
pub fn add_aux(
    doc: &Document,
    parent: ObjectId,
    a: &Aux,
    at: &Placement,
    name: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    let part = crate::harness_part_logic::part_of(doc, parent).ok_or("No such part")?;
    crate::harness_part_logic::check_logic(doc, part, a)?;
    if let Aux::Annotation { text } = a
        && text.trim().is_empty()
    {
        return Err("An annotation needs a text".into());
    }
    let json = serde_json::to_string(a).expect("an auxiliary object serializes");
    Ok(add_body(parent, AUX_KEY, json, at, name))
}

/// The change setting parameter `k` of primitive object `o` (HLIB-045).
pub fn set_param(o: &Object, k: usize, v: f64) -> Result<Change, String> {
    let p = primitive(o)
        .ok_or("The object has no dimensions")?
        .with(k, v)?;
    Ok(Change::set(
        o.id,
        PRIMITIVE_KEY,
        Value::Text(serde_json::to_string(&p).expect("a primitive serializes")),
    ))
}

/// The window's objects under `root` (the part), groups' members included, in tree order.
pub fn objects(doc: &Document, root: ObjectId) -> Vec<&Object> {
    let mut out = Vec::new();
    let mut stack: Vec<ObjectId> = vec![root];
    while let Some(id) = stack.pop() {
        for c in doc.children(id).filter(|c| c.class == CLASS) {
            out.push(c);
            stack.push(c.id);
        }
    }
    out
}

/// A pin's position in the window.
pub fn pin_position(o: &Object) -> Vec3 {
    let d = |k: &str| {
        o.get(k)
            .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
            .unwrap_or(0.0)
    };
    v3(d(pn::X_KEY), d(pn::Y_KEY), d(pn::Z_KEY))
}

/// Auxiliary and logic objects are drawn in this colour; a leading path's tight bends in
/// [`TIGHT_COLOR`] (HLIB-052).
pub const AUX_COLOR: [f32; 4] = [0.35, 0.6, 0.95, 1.0];
pub const TIGHT_COLOR: [f32; 4] = [0.9, 0.15, 0.1, 1.0];

/// What the window draws and picks: each visible object's mesh, auxiliary and logic objects
/// in [`AUX_COLOR`], inserted items as their own windows (HLIB-053; non-graphical ones not
/// at all), the part's pins as small cubes.
pub fn meshes(doc: &Document, part: ObjectId, color: [f32; 4]) -> Vec<(ObjectId, Mesh)> {
    meshes_with_hidden(doc, part, color, false)
}

/// [`meshes`], with the objects hidden in the window too when `all` (HPRT-045: symbol
/// derivation that shows everything).
pub fn meshes_with_hidden(
    doc: &Document,
    part: ObjectId,
    color: [f32; 4],
    all: bool,
) -> Vec<(ObjectId, Mesh)> {
    meshes_at(
        doc,
        part,
        color,
        Draw {
            depth: crate::harness_part_logic::MAX_DEPTH,
            held: None,
            all,
        },
    )
}

/// How deep inserted items are drawn, with what kept contents, and whether hidden objects
/// are drawn too.
#[derive(Clone, Copy)]
struct Draw<'a> {
    depth: usize,
    held: Option<&'a Contents>,
    all: bool,
}

/// The inserted items of an assembly or device as they were drawn when its window opened,
/// by part number and variant, each about its main handle (HPRT-029: an item edited
/// meanwhile shows its change only once the window is opened again).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contents(std::collections::HashMap<(String, String), Vec<Mesh>>);

/// Part `part`'s inserted items drawn now, to hold while its window is open.
pub fn contents(doc: &Document, part: ObjectId, color: [f32; 4]) -> Contents {
    use crate::harness_part_logic as lg;
    let mut out = std::collections::HashMap::new();
    for (_, i) in lg::contents(doc, part) {
        let key = (i.number.clone(), i.variant.clone());
        if !i.graphical || out.contains_key(&key) {
            continue;
        }
        if let Some(item) = crate::parts::find(doc, &i.number, &i.variant) {
            out.insert(key, item_meshes(doc, item.id, color, lg::MAX_DEPTH - 1));
        }
    }
    Contents(out)
}

/// [`meshes`] with the inserted items drawn as `held` keeps them; items inserted since are
/// drawn as they are now.
pub fn meshes_held(
    doc: &Document,
    part: ObjectId,
    color: [f32; 4],
    held: &Contents,
) -> Vec<(ObjectId, Mesh)> {
    meshes_at(
        doc,
        part,
        color,
        Draw {
            depth: crate::harness_part_logic::MAX_DEPTH,
            held: Some(held),
            all: false,
        },
    )
}

/// Item `item`'s window drawn with its main handle at the origin.
fn item_meshes(doc: &Document, item: ObjectId, color: [f32; 4], depth: usize) -> Vec<Mesh> {
    let (origin, _) = crate::harness_part_logic::main_handle(doc, item);
    let shift = Placement {
        t: -origin,
        ..Placement::default()
    };
    let draw = Draw {
        depth,
        held: None,
        all: false,
    };
    meshes_at(doc, item, color, draw)
        .into_iter()
        .map(|(_, m)| shift.mesh(&m))
        .collect()
}

fn meshes_at(doc: &Document, part: ObjectId, color: [f32; 4], draw: Draw) -> Vec<(ObjectId, Mesh)> {
    let Draw { depth, held, all } = draw;
    use crate::harness_part_logic as lg;
    let mut out = Vec::new();
    // HPRT-018: a special component's sphere, always at the origin.
    if let Some((r, c)) = doc
        .get(part)
        .and_then(crate::harness_special::representation)
    {
        out.push((part, Primitive::Sphere { r }.mesh(c)));
    }
    for o in objects(doc, part).into_iter().filter(|o| all || visible(o)) {
        let w = world(doc, o);
        if let Some(p) = primitive(o) {
            out.push((o.id, w.mesh(&p.mesh(color))));
        } else if let Some(Aux::LeadingPath {
            points,
            diameter,
            min_radius,
            ..
        }) = aux(o)
        {
            for m in
                seized_geom::leading::mesh(&points, diameter, min_radius, AUX_COLOR, TIGHT_COLOR)
            {
                out.push((o.id, w.mesh(&m)));
            }
        } else if let Some(a) = aux(o) {
            out.push((o.id, w.mesh(&a.mesh(AUX_COLOR))));
        } else if let Some(m) = crate::harness_window_exchange::placed_mesh(doc, o, color) {
            out.push((o.id, m));
        } else if let Some(i) = lg::inserted(o).filter(|i| i.graphical)
            && depth > 0
        {
            // The item's window, its main handle at the insert's placement.
            let key = (i.number.clone(), i.variant.clone());
            let drawn = match held.and_then(|h| h.0.get(&key)) {
                Some(kept) => kept.clone(),
                None => crate::parts::find(doc, &i.number, &i.variant)
                    .map(|item| item_meshes(doc, item.id, color, depth - 1))
                    .unwrap_or_default(),
            };
            out.extend(drawn.iter().map(|m| (o.id, w.mesh(m))));
        }
    }
    for pin in pn::pins(doc, part) {
        let c = pin_position(pin);
        let h = PIN_SIZE / 2.0;
        out.push((
            pin.id,
            Mesh::cuboid(c - v3(h, h, h), c + v3(h, h, h), [0.85, 0.7, 0.2, 1.0]),
        ));
    }
    out
}

/// Pick (HLIB-041): the selectable objects along the ray, nearest first.
pub fn pick(doc: &Document, part: ObjectId, origin: Vec3, dir: Vec3) -> Vec<ObjectId> {
    let mut hits: Vec<(f64, ObjectId)> = meshes(doc, part, [1.0; 4])
        .into_iter()
        // A special component's sphere is the part itself, never moved (HPRT-018).
        .filter(|(id, _)| *id != part && doc.get(*id).is_some_and(selectable))
        .filter_map(|(id, m)| ray_mesh(origin, dir, &m).map(|t| (t, id)))
        .collect();
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits.into_iter().map(|(_, id)| id).collect()
}

/// The key points the Key point aid snaps to (HLIB-043): the visible solids' vertices, the
/// auxiliary objects' points (a grid's crossings, a radial grid's intersections) and the
/// pins.
pub fn key_points(doc: &Document, part: ObjectId) -> Vec<Vec3> {
    let mut out = Vec::new();
    for o in objects(doc, part).into_iter().filter(|o| visible(o)) {
        let w = world(doc, o);
        if let Some(p) = primitive(o) {
            out.extend(design::key_points(&w.mesh(&p.mesh([1.0; 4]))));
        } else if let Some(a) = aux(o) {
            out.extend(a.key_points().into_iter().map(|k| w.apply(k)));
        }
    }
    out.extend(pn::pins(doc, part).into_iter().map(pin_position));
    out
}

/// The planes the Plane aid offers (HLIB-043): the auxiliary planes, grids and radial grids.
pub fn planes(doc: &Document, part: ObjectId) -> Vec<(ObjectId, Constraint)> {
    objects(doc, part)
        .into_iter()
        .filter(|o| aux(o).is_some_and(|a| a.is_plane()))
        .map(|o| {
            let w = world(doc, o);
            let normal = w.q.rotate(v3(0.0, 0.0, 1.0));
            (
                o.id,
                Constraint::Plane {
                    origin: w.t,
                    normal,
                },
            )
        })
        .collect()
}

fn set_pin_position(id: ObjectId, p: Vec3) -> Vec<Change> {
    [(pn::X_KEY, p.x), (pn::Y_KEY, p.y), (pn::Z_KEY, p.z)]
        .into_iter()
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect()
}

/// Object `o` moved by world motion `m` (HLIB-044's alignments): a window object keeps its
/// place in its group, a pin moves its position.
pub fn transform(doc: &Document, o: &Object, m: &Placement) -> Vec<Change> {
    if o.class == pn::PIN_CLASS {
        return set_pin_position(o.id, m.apply(pin_position(o)));
    }
    let local = parent_world(doc, o)
        .inverse()
        .compose(&m.compose(&world(doc, o)));
    set_placement(o.id, &local)
}

/// Align (HLIB-044): source `src` moved by motion `m`; annotations are never moved this way.
pub fn align(doc: &Document, src: ObjectId, m: &Placement) -> Result<Vec<Change>, String> {
    let o = doc.get(src).ok_or("No such object")?;
    if matches!(aux(o), Some(Aux::Annotation { .. })) {
        return Err("Annotations are not aligned".into());
    }
    Ok(transform(doc, o, m))
}

/// Pattern (HLIB-046): copies of `sel` (window objects with their members, or single pins)
/// in each cell of `pat`. With one object every cell is named after the pattern (the
/// original takes the first name); with several, each keeps its name with the cell's name
/// appended. Grouped pins are refused: a part has one grouped pin.
pub fn pattern(doc: &Document, sel: &[ObjectId], pat: &Pattern) -> Result<Vec<Change>, String> {
    let cells = pat.cells()?;
    if sel.is_empty() {
        return Err("Select the objects to pattern".into());
    }
    let mut out = Vec::new();
    for id in sel {
        let o = doc.get(*id).ok_or("No such object")?;
        let pin = o.class == pn::PIN_CLASS;
        if pin && pn::kind(o) != pn::PinKind::Single {
            return Err("Grouped pins cannot be patterned".into());
        }
        if pin
            && o.parent
                .and_then(|p| doc.get(p))
                .is_some_and(|p| p.class == pn::PIN_CLASS)
        {
            return Err("Grouped pins cannot be patterned".into());
        }
        if !pin && o.class != CLASS {
            return Err("Only window objects and pins are patterned".into());
        }
        let key = if pin { pn::DESIGNATION_KEY } else { NAME_KEY };
        let name = |n: usize| {
            if sel.len() == 1 {
                pat.name(n)
            } else {
                format!("{}{}", o.text(key), pat.name(n))
            }
        };
        out.push(Change::set(o.id, key, Value::Text(name(0))));
        for (n, off) in cells.iter().enumerate().skip(1) {
            let mut copies = doc.copy_subtree(o.id, o.parent);
            let top = &mut copies[0];
            top.props.insert_raw(key, 0, Value::Text(name(n)));
            let moved = Placement {
                t: *off,
                ..Placement::default()
            };
            // The original's moved placement (or pin position), written onto its copy.
            for c in transform(doc, o, &moved) {
                if let Change::SetProp {
                    key,
                    value: Some(v),
                    ..
                } = c
                {
                    top.props.insert_raw(&key, 0, v);
                }
            }
            out.extend(copies.into_iter().map(Change::Insert));
        }
    }
    Ok(out)
}

/// Move (HLIB-041) object `o` by `d`, globally or along its own axes.
pub fn move_by(o: &Object, d: Vec3, local: bool) -> Vec<Change> {
    set_placement(o.id, &placement(o).moved(d, local))
}

/// Rotate (HLIB-041) object `o` by `degrees` about `axis`, globally or locally.
pub fn rotate_by(o: &Object, axis: Vec3, degrees: f64, local: bool) -> Vec<Change> {
    set_placement(o.id, &placement(o).rotated(axis, degrees, local))
}

/// Scale (HLIB-041): uniform, positive.
pub fn scale_by(o: &Object, factor: f64) -> Result<Vec<Change>, String> {
    if factor <= 0.0 {
        return Err("The scale must be more than 0".into());
    }
    let p = placement(o);
    Ok(set_placement(
        o.id,
        &Placement {
            scale: p.scale * factor,
            ..p
        },
    ))
}

/// Group (HLIB-041): a new group under the part takes `members`, which keep where they are.
pub fn group(
    doc: &Document,
    part: ObjectId,
    members: &[ObjectId],
    name: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    if members.is_empty() {
        return Err("Select the objects to group".into());
    }
    let mut g = Object::new(CLASS);
    g.parent = Some(part);
    g.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    let gid = g.id;
    let mut out = vec![Change::Insert(g)];
    out.extend(set_placement(gid, &Placement::default()));
    for m in members {
        let o = doc
            .get(*m)
            .filter(|o| o.class == CLASS)
            .ok_or("Only window objects are grouped")?;
        let w = world(doc, o);
        out.push(Change::SetParent {
            id: *m,
            parent: Some(gid),
        });
        out.extend(set_placement(*m, &w));
    }
    Ok((gid, out))
}

/// Ungroup: the members return to the part with their world placements (scale kept).
pub fn ungroup(doc: &Document, g: ObjectId) -> Result<Vec<Change>, String> {
    let go = doc.get(g).filter(|o| is_group(o)).ok_or("No such group")?;
    let part = go.parent.ok_or("The group is in no part")?;
    let mut out = Vec::new();
    for m in doc.children(g).filter(|c| c.class == CLASS) {
        let w = world(doc, m);
        out.push(Change::SetParent {
            id: m.id,
            parent: Some(part),
        });
        out.extend(set_placement(m.id, &w));
    }
    out.push(Change::Remove(g));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn part_with_pin() -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let part = Object::new(crate::parts::CLASS);
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.parent = Some(part.id);
        pin.props.insert_raw(pn::X_KEY, 0, Value::Dec(20.0));
        let (pid, pin_id) = (part.id, pin.id);
        doc.insert(part);
        doc.insert(pin);
        (doc, pid, pin_id)
    }

    #[test]
    fn a_pin_with_selectable_cleared_cannot_be_picked() {
        let (mut doc, part, pin) = part_with_pin();
        let (b, cs) = add_primitive(
            part,
            &Primitive::Cuboid {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            },
            &Placement::default(),
            "Body",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let down = v3(0.0, 0.0, -1.0);
        assert_eq!(pick(&doc, part, v3(0.0, 0.0, 50.0), down), vec![b]);
        assert_eq!(pick(&doc, part, v3(20.0, 0.0, 50.0), down), vec![pin]);
        // T10.19 AC: with Selectable cleared the pin is not picked.
        doc.get_mut(pin)
            .unwrap()
            .props
            .insert_raw(PIN_SELECTABLE_KEY, 0, Value::Bool(false));
        assert!(pick(&doc, part, v3(20.0, 0.0, 50.0), down).is_empty());
        // An invisible object is neither drawn nor picked.
        doc.get_mut(b)
            .unwrap()
            .props
            .insert_raw(VISIBLE_KEY, 0, Value::Bool(false));
        assert!(pick(&doc, part, v3(0.0, 0.0, 50.0), down).is_empty());
    }

    #[test]
    fn move_rotate_scale_and_groups() {
        let (mut doc, part, _) = part_with_pin();
        let (a, cs) = add_primitive(
            part,
            &Primitive::Sphere { r: 1.0 },
            &Placement::default(),
            "A",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let (b, cs) = add_primitive(
            part,
            &Primitive::Sphere { r: 1.0 },
            &Placement::default(),
            "B",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let cs = rotate_by(doc.get(a).unwrap(), v3(0.0, 0.0, 1.0), 90.0, false);
        apply_raw(&mut doc, cs);
        let cs = move_by(doc.get(a).unwrap(), v3(10.0, 0.0, 0.0), true);
        apply_raw(&mut doc, cs);
        assert!((placement(doc.get(a).unwrap()).t - v3(0.0, 10.0, 0.0)).length() < 1e-9);
        assert!(scale_by(doc.get(b).unwrap(), 0.0).is_err());
        let cs = scale_by(doc.get(b).unwrap(), 2.0).unwrap();
        apply_raw(&mut doc, cs);
        // Grouped and moved together; ungrouped, each keeps its place and scale.
        let (g, cs) = group(&doc, part, &[a, b], "G").unwrap();
        apply_raw(&mut doc, cs);
        let cs = move_by(doc.get(g).unwrap(), v3(0.0, 0.0, 5.0), false);
        apply_raw(&mut doc, cs);
        assert!((world(&doc, doc.get(a).unwrap()).t - v3(0.0, 10.0, 5.0)).length() < 1e-9);
        let cs = ungroup(&doc, g).unwrap();
        apply_raw(&mut doc, cs);
        assert!(doc.get(g).is_none());
        assert!((placement(doc.get(a).unwrap()).t - v3(0.0, 10.0, 5.0)).length() < 1e-9);
        assert_eq!(placement(doc.get(b).unwrap()).scale, 2.0);
        // Parameters through the properties panel.
        let c = set_param(doc.get(b).unwrap(), 0, 3.0).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            primitive(doc.get(b).unwrap()),
            Some(Primitive::Sphere { r: 3.0 })
        );
        assert!(set_param(doc.get(b).unwrap(), 0, -1.0).is_err());
    }

    #[test]
    fn aids_alignment_and_patterns_in_the_window() {
        let (mut doc, part, pin) = part_with_pin();
        // An auxiliary plane at z = 20 (HLIB-051) is offered to the Plane aid.
        let (plane, at) = design::aux_from_clicks(
            &Aux::Plane {
                width: 0.0,
                height: 0.0,
            },
            &[v3(0.0, 0.0, 20.0), v3(30.0, 0.0, 20.0), v3(0.0, 30.0, 20.0)],
            v3(0.0, 0.0, 1.0),
        )
        .unwrap();
        let (pl, cs) = add_aux(&doc, part, &plane, &at, "Plane").unwrap();
        apply_raw(&mut doc, cs);
        let offered = planes(&doc, part);
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].0, pl);
        let c = offered[0].1;
        let p = design::place(v3(5.0, 5.0, 100.0), v3(0.0, 0.0, -1.0), &c, &[], 0.5).unwrap();
        assert!((p.z - 20.0).abs() < 1e-9);
        // The plane's corners and centre, and the pin.
        assert_eq!(key_points(&doc, part).len(), 6);
        // A box's +X face aligned to the plane with offset 5: parallel at 25.
        let (b, cs) = add_primitive(
            part,
            &Primitive::Cuboid {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            },
            &Placement::default(),
            "Box",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let src = design::Face {
            point: v3(5.0, 0.0, 0.0),
            normal: v3(1.0, 0.0, 0.0),
        };
        let dst = design::Face {
            point: v3(0.0, 0.0, 20.0),
            normal: v3(0.0, 0.0, 1.0),
        };
        let cs = align(&doc, b, &design::align_surfaces(src, dst, 5.0)).unwrap();
        apply_raw(&mut doc, cs);
        let m = meshes(&doc, part, [1.0; 4]);
        let (lo, hi) = m
            .iter()
            .find(|(id, _)| *id == b)
            .unwrap()
            .1
            .bounds()
            .unwrap();
        assert!(
            (lo.z - 25.0).abs() < 1e-9 && (hi.z - 35.0).abs() < 1e-9,
            "{lo:?} {hi:?}"
        );
        // A pin patterned 3 × 2, named from the starting index.
        let pat = Pattern {
            counts: [3, 2, 1],
            offsets: [2.0, 3.0, 0.0],
            prefix: "P".into(),
            start: 1,
            ..Pattern::default()
        };
        let cs = pattern(&doc, &[pin], &pat).unwrap();
        apply_raw(&mut doc, cs);
        let mut names: Vec<String> = pn::pins(&doc, part)
            .iter()
            .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
            .collect();
        names.sort();
        assert_eq!(names, ["P1", "P2", "P3", "P4", "P5", "P6"]);
        assert!(
            pn::pins(&doc, part)
                .iter()
                .any(|p| (pin_position(p) - v3(24.0, 3.0, 0.0)).length() < 1e-9)
        );
        // A grouped body patterned copies its members; annotations are not aligned.
        let (g, cs) = group(&doc, part, &[b], "G").unwrap();
        apply_raw(&mut doc, cs);
        let before = objects(&doc, part).len();
        let cs = pattern(
            &doc,
            &[g],
            &Pattern {
                counts: [2, 1, 1],
                ..Pattern::default()
            },
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(objects(&doc, part).len(), before + 2);
        let (note, cs) = add_aux(
            &doc,
            part,
            &Aux::Annotation {
                text: "Note".into(),
            },
            &Placement::default(),
            "Note",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        assert!(align(&doc, note, &Placement::default()).is_err());
        assert!(
            add_aux(
                &doc,
                part,
                &Aux::Annotation { text: " ".into() },
                &Placement::default(),
                "N"
            )
            .is_err()
        );
    }
}
