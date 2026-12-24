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

use serde::{Deserialize, Serialize};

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
/// The size a handle or mounting point is drawn in, mm (HLIB-054).
pub const MARKER_SIZE_KEY: &str = "harness_w3d.marker_size";
/// What an annotation points at, an [`Anchor`] as JSON (HLIB-051).
pub const ANCHOR_KEY: &str = "harness_w3d.anchor";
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

pub(crate) fn add_body(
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
    if let Aux::Annotation { text, .. } = a
        && text.trim().is_empty()
    {
        return Err("An annotation needs a text".into());
    }
    Ok(new_aux(parent, a, at, name))
}

/// [`add_aux`] for an object known to be allowed.
pub(crate) fn new_aux(
    parent: ObjectId,
    a: &Aux,
    at: &Placement,
    name: &str,
) -> (ObjectId, Vec<Change>) {
    let json = serde_json::to_string(a).expect("an auxiliary object serializes");
    add_body(parent, AUX_KEY, json, at, name)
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

/// Pin `o` as the window draws it: a cube of its radius, a ribbon grouped pin as large as
/// its ribbon, in the pin's colour (HLIB-050).
pub fn pin_mesh(o: &Object) -> Mesh {
    let d = |k: &str, default: f64| {
        o.get(k)
            .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
            .filter(|v| *v > 0.0)
            .unwrap_or(default)
    };
    let half = match pn::kind(o) {
        pn::PinKind::Single => {
            let r = d(pn::RADIUS_KEY, PIN_SIZE / 2.0);
            v3(r, r, r)
        }
        pn::PinKind::RibbonGrouped => v3(
            d(pn::WIDTH_KEY, PIN_SIZE) / 2.0,
            d(pn::LENGTH_KEY, PIN_SIZE) / 2.0,
            d(pn::HEIGHT_KEY, PIN_SIZE) / 2.0,
        ),
        // The containers stand for all pins of the part: larger than one of them.
        pn::PinKind::Grouped | pn::PinKind::Connection => v3(PIN_SIZE, PIN_SIZE, PIN_SIZE),
    };
    let color = crate::connection_data::rgba(o.text(pn::COLOR_KEY)).unwrap_or(PIN_COLOR);
    let c = pin_position(o);
    Mesh::cuboid(c - half, c + half, color)
}

/// The mark at the first wire of ribbon grouped pin `o` (HLIB-050), on its top.
pub fn notch_mesh(o: &Object) -> Option<Mesh> {
    let color = crate::connection_data::rgba(o.text(pn::NOTCH_COLOR_KEY))?;
    if pn::kind(o) != pn::PinKind::RibbonGrouped {
        return None;
    }
    let (lo, hi) = pin_mesh(o).bounds()?;
    let side = (hi.y - lo.y).min(hi.x - lo.x) / 2.0;
    Some(Mesh::cuboid(
        v3(lo.x, lo.y, hi.z),
        v3(lo.x + side, lo.y + side, hi.z + side / 4.0),
        color,
    ))
}

/// A pin without a colour of its own is drawn in this one.
pub const PIN_COLOR: [f32; 4] = [0.85, 0.7, 0.2, 1.0];

/// The colour of logic object `o`: its own, else [`AUX_COLOR`].
fn logic_color(o: &Object) -> [f32; 4] {
    crate::connection_data::rgba(o.text(COLOR_KEY)).unwrap_or(AUX_COLOR)
}

/// The size factor of a handle or mounting point (HLIB-054), from its stored size.
fn marker_scale(o: &Object) -> f64 {
    o.get(MARKER_SIZE_KEY)
        .and_then(Value::as_dec)
        .filter(|v| *v > 0.0)
        .map_or(1.0, |v| v / (2.0 * design::MARKER))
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

/// How far `meshes` reach from the origin, mm.
pub fn extent(meshes: &[seized_geom::view3d::Mesh]) -> f64 {
    meshes
        .iter()
        .filter_map(seized_geom::view3d::Mesh::bounds)
        .fold(0.0, |a, (lo, hi)| a.max(lo.length()).max(hi.length()))
}

/// [`meshes`], with the objects hidden in the window too when `all` (HPRT-045: symbol
/// derivation that shows everything).
pub fn meshes_with_hidden(
    doc: &Document,
    part: ObjectId,
    color: [f32; 4],
    all: bool,
) -> Vec<(ObjectId, Mesh)> {
    let draw = Draw {
        depth: crate::harness_part_logic::MAX_DEPTH,
        held: None,
        all,
    };
    picked(bodies_at(doc, part, color, draw))
}

/// A body as a window or a document draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// The object it is picked as: of an inserted item always the insert.
    pub id: ObjectId,
    /// The object whose material it shows (HLIB-038).
    pub look: ObjectId,
    /// Where its own coordinates lie, for a material's images to stay in place on it.
    pub frame: Placement,
    pub mesh: Mesh,
}

impl Body {
    pub(crate) fn placed(&self, at: &Placement) -> Body {
        Body {
            frame: at.compose(&self.frame),
            mesh: at.mesh(&self.mesh),
            ..*self
        }
    }
}

fn picked(bodies: Vec<Body>) -> Vec<(ObjectId, Mesh)> {
    bodies.into_iter().map(|b| (b.id, b.mesh)).collect()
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
pub struct Contents(std::collections::HashMap<(String, String), Vec<Body>>);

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
            out.insert(key, item_bodies(doc, item.id, color, lg::MAX_DEPTH - 1));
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
    picked(bodies(doc, part, color, Some(held)))
}

/// [`meshes_held`] with what each body looks like and where it lies.
pub fn bodies(
    doc: &Document,
    part: ObjectId,
    color: [f32; 4],
    held: Option<&Contents>,
) -> Vec<Body> {
    let draw = Draw {
        depth: crate::harness_part_logic::MAX_DEPTH,
        held,
        all: false,
    };
    bodies_at(doc, part, color, draw)
}

/// Item `item`'s window drawn with its main handle at the origin.
fn item_bodies(doc: &Document, item: ObjectId, color: [f32; 4], depth: usize) -> Vec<Body> {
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
    bodies_at(doc, item, color, draw)
        .iter()
        .map(|b| b.placed(&shift))
        .collect()
}

fn bodies_at(doc: &Document, part: ObjectId, color: [f32; 4], draw: Draw) -> Vec<Body> {
    let Draw { depth, held, all } = draw;
    use crate::harness_part_logic as lg;
    let body = |id, frame, mesh| Body {
        id,
        look: id,
        frame,
        mesh,
    };
    let mut out = Vec::new();
    // HPRT-018: a special component's sphere, always at the origin.
    if let Some((r, c)) = doc
        .get(part)
        .and_then(crate::harness_special::representation)
    {
        let ball = Primitive::Sphere { r }.mesh(c);
        out.push(body(part, Placement::default(), ball));
    }
    for o in objects(doc, part).into_iter().filter(|o| all || visible(o)) {
        let w = world(doc, o);
        if let Some(p) = primitive(o) {
            out.push(body(o.id, w, w.mesh(&p.mesh(color))));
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
                out.push(body(o.id, w, w.mesh(&m)));
            }
        } else if let Some(a) = aux(o) {
            let drawn = a.mesh(logic_color(o));
            let size = Placement {
                scale: marker_scale(o),
                ..Placement::default()
            };
            out.push(body(o.id, w, w.mesh(&size.mesh(&drawn))));
        } else if let Some(m) = crate::harness_window_exchange::placed_mesh(doc, o, color) {
            out.push(body(o.id, w, m));
        } else if let Some(i) = lg::inserted(o).filter(|i| i.graphical)
            && depth > 0
        {
            // The item's window, its main handle at the insert's placement.
            let key = (i.number.clone(), i.variant.clone());
            let drawn = match held.and_then(|h| h.0.get(&key)) {
                Some(kept) => kept.clone(),
                None => crate::parts::find(doc, &i.number, &i.variant)
                    .map(|item| item_bodies(doc, item.id, color, depth - 1))
                    .unwrap_or_default(),
            };
            let own = crate::harness_style::material_text(doc, o).is_some();
            out.extend(drawn.iter().map(|b| Body {
                id: o.id,
                look: if own { o.id } else { b.look },
                ..b.placed(&w)
            }));
        }
    }
    out.extend(pn::pins(doc, part).into_iter().flat_map(|pin| {
        let meshes = std::iter::once(pin_mesh(pin)).chain(notch_mesh(pin));
        meshes.map(|m| body(pin.id, Placement::default(), m))
    }));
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
        } else {
            out.extend(item_points(doc, o));
        }
    }
    out.extend(pn::pins(doc, part).into_iter().map(pin_position));
    out
}

/// Where the handles, mounting points and pins of inserted item `o` lie in the window it was
/// inserted into (HLIB-054: a handle aligns with the handles of other parts); its main handle
/// is the insert itself. Empty for any other object.
pub fn item_points(doc: &Document, o: &Object) -> Vec<Vec3> {
    let Some(item) = crate::harness_part_logic::inserted(o)
        .filter(|i| i.graphical)
        .and_then(|i| crate::parts::find(doc, &i.number, &i.variant))
    else {
        return Vec::new();
    };
    let w = world(doc, o);
    let (origin, _) = crate::harness_part_logic::main_handle(doc, item.id);
    let own = objects(doc, item.id)
        .into_iter()
        .filter(|p| matches!(aux(p), Some(Aux::Handle | Aux::MountingPoint)))
        .map(|p| world(doc, p).t)
        .chain(pn::pins(doc, item.id).into_iter().map(pin_position));
    std::iter::once(w.t)
        .chain(own.map(|p| w.apply(p - origin)))
        .collect()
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

/// The changes putting pin `id` at `p`.
pub fn set_pin_position(id: ObjectId, p: Vec3) -> Vec<Change> {
    [(pn::X_KEY, p.x), (pn::Y_KEY, p.y), (pn::Z_KEY, p.z)]
        .into_iter()
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect()
}

/// Objects `ids` moved together by world motion `m` (HLIB-041: the mouse handles). An object
/// inside a group that is moved too goes with its group.
pub fn move_all(doc: &Document, ids: &[ObjectId], m: &Placement) -> Vec<Change> {
    ids.iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| !held_by(doc, o, ids))
        .filter(|o| o.class == CLASS || o.class == pn::PIN_CLASS)
        .flat_map(|o| transform(doc, o, m))
        .collect()
}

/// The window's objects among `ids` or in a group of them: what is shown and hidden with them
/// (HLIB-004). Pins are always shown.
pub fn with_contents(doc: &Document, part: ObjectId, ids: &[ObjectId]) -> Vec<ObjectId> {
    objects(doc, part)
        .into_iter()
        .filter(|o| ids.contains(&o.id) || held_by(doc, o, ids))
        .map(|o| o.id)
        .collect()
}

/// The outermost group of the window of `part` that holds `id`, or `id` itself.
pub fn outermost(doc: &Document, part: ObjectId, id: ObjectId) -> ObjectId {
    std::iter::successors(doc.get(id), |o| o.parent.and_then(|p| doc.get(p)))
        .take_while(|o| o.id != part)
        .last()
        .map_or(id, |o| o.id)
}

/// Copy (HLIB-004): the objects and pins `ids` with what they hold, as they stand in the
/// window, to be pasted into this part or another with [`paste`].
pub fn copy(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Object>, String> {
    let mut out = Vec::new();
    for o in ids.iter().filter_map(|id| doc.get(*id)) {
        if held_by(doc, o, ids) {
            continue;
        }
        let single = o.class == pn::PIN_CLASS && pn::kind(o) == pn::PinKind::Single;
        if o.class != CLASS && !single {
            return Err("Grouped pins cannot be copied".into());
        }
        let mut copies = doc.copy_subtree(o.id, None);
        if o.class == CLASS {
            for c in set_placement(copies[0].id, &world(doc, o)) {
                if let Change::SetProp {
                    key,
                    value: Some(v),
                    ..
                } = c
                {
                    copies[0].props.insert_raw(&key, 0, v);
                }
            }
        }
        out.extend(copies);
    }
    if out.is_empty() {
        return Err("Select window objects first".into());
    }
    Ok(out)
}

/// Paste (HLIB-004): what [`copy`] took into the window of `part`, where it stood. A pin
/// whose designation the part has already takes the next free number. The new objects, those
/// in their groups left out, and the changes.
pub fn paste(doc: &Document, part: ObjectId, clip: &[Object]) -> (Vec<ObjectId>, Vec<Change>) {
    let mut held = Document::new();
    for o in clip {
        held.insert(o.clone());
    }
    let mut taken: std::collections::BTreeSet<String> = pn::pins(doc, part)
        .into_iter()
        .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
        .collect();
    let (mut tops, mut out) = (Vec::new(), Vec::new());
    for o in clip.iter().filter(|o| o.parent.is_none()) {
        let mut copies = held.copy_subtree(o.id, Some(part));
        if o.class == pn::PIN_CLASS {
            let was = o.text(pn::DESIGNATION_KEY);
            let free = std::iter::once(was.to_string())
                .chain((1..).map(|n| n.to_string()))
                .find(|d| !taken.contains(d))
                .expect("numbers do not end");
            taken.insert(free.clone());
            copies[0]
                .props
                .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text(free));
        }
        tops.push(copies[0].id);
        out.extend(copies.into_iter().map(Change::Insert));
    }
    (tops, out)
}

/// Whether a group above `o` is one of `ids`.
fn held_by(doc: &Document, o: &Object, ids: &[ObjectId]) -> bool {
    std::iter::successors(o.parent.and_then(|p| doc.get(p)), |p| {
        p.parent.and_then(|q| doc.get(q))
    })
    .any(|p| ids.contains(&p.id))
}

/// The frame objects `ids` are moved and turned in (HLIB-041): about the first object's
/// origin; its axes with `local`, or those of a coordinate system selected with the objects,
/// else the window's.
pub fn frame(doc: &Document, ids: &[ObjectId], local: bool) -> Option<Placement> {
    let objects: Vec<&Object> = ids.iter().filter_map(|id| doc.get(*id)).collect();
    let system = objects
        .iter()
        .find(|o| matches!(aux(o), Some(Aux::CoordinateSystem { .. })));
    let first = system
        .filter(|_| local)
        .or_else(|| objects.iter().find(|o| system.is_none_or(|s| s.id != o.id)))
        .or(system)?;
    let at = if first.class == pn::PIN_CLASS {
        Placement {
            t: pin_position(first),
            ..Placement::default()
        }
    } else {
        world(doc, first)
    };
    Some(Placement {
        t: at.t,
        q: if local { at.q } else { Quat::IDENTITY },
        scale: 1.0,
    })
}

/// The turn by `degrees` about `axis` through `pivot`, as a world motion.
pub fn turn(pivot: Vec3, axis: Vec3, degrees: f64) -> Placement {
    let q = Quat::axis_angle(axis, degrees);
    Placement {
        t: pivot - q.rotate(pivot),
        q,
        scale: 1.0,
    }
}

/// Control point `k` of leading path `o` moved by `d` in window coordinates (HLIB-052).
pub fn move_control_point(doc: &Document, o: &Object, k: usize, d: Vec3) -> Result<Change, String> {
    let Some(Aux::LeadingPath {
        mut points,
        diameter,
        min_radius,
        max_bundle,
        min_bundle,
    }) = aux(o)
    else {
        return Err("Choose a leading path".into());
    };
    let w = world(doc, o);
    let p = points.get_mut(k).ok_or("No such control point")?;
    *p = w.inverse().apply(w.apply(*p) + d);
    let a = Aux::LeadingPath {
        points,
        diameter,
        min_radius,
        max_bundle,
        min_bundle,
    };
    Ok(set_aux(o.id, &a))
}

/// The change storing auxiliary or logic object `a` on `id`.
pub fn set_aux(id: ObjectId, a: &Aux) -> Change {
    let json = serde_json::to_string(a).expect("an auxiliary object serializes");
    Change::set(id, AUX_KEY, Value::Text(json))
}

/// What an annotation points at (HLIB-051): a point of a window object or pin, in that
/// object's own coordinates, so the line follows it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub object: ObjectId,
    pub at: Vec3,
}

/// The anchor on object `id` at window point `p`.
pub fn anchor_on(doc: &Document, id: ObjectId, p: Vec3) -> Option<Anchor> {
    let o = doc.get(id)?;
    let at = if o.class == pn::PIN_CLASS {
        p - pin_position(o)
    } else {
        world(doc, o).inverse().apply(p)
    };
    Some(Anchor { object: id, at })
}

/// Where annotation `o`'s connecting line ends, in window coordinates; none for a free one
/// or when what it pointed at is gone.
pub fn anchor(doc: &Document, o: &Object) -> Option<Vec3> {
    let a: Anchor = json(o, ANCHOR_KEY)?;
    let target = doc.get(a.object)?;
    Some(if target.class == pn::PIN_CLASS {
        pin_position(target) + a.at
    } else {
        world(doc, target).apply(a.at)
    })
}

/// The change anchoring annotation `id`, or freeing it.
pub fn set_anchor(id: ObjectId, a: Option<Anchor>) -> Change {
    Change::SetProp {
        id,
        key: ANCHOR_KEY.into(),
        slot: 0,
        value: a.map(|a| Value::Text(serde_json::to_string(&a).expect("an anchor serializes"))),
    }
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

/// `ids` and all that shares their outermost groups: what the object selection dialog lists
/// for a place in the view (HLIB-041), hidden parts included.
pub fn with_members(doc: &Document, part: ObjectId, ids: &[ObjectId]) -> Vec<ObjectId> {
    let top = |id: ObjectId| outermost(doc, part, id);
    let tops: Vec<ObjectId> = ids.iter().map(|id| top(*id)).collect();
    let mut out = ids.to_vec();
    for o in objects(doc, part) {
        if !out.contains(&o.id) && tops.contains(&top(o.id)) {
            out.push(o.id);
        }
    }
    out
}

/// Group (HLIB-041): a new group under the part takes `members`, which keep where they are.
pub fn group(
    doc: &Document,
    part: ObjectId,
    members: &[ObjectId],
    name: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    if members.len() < 2 {
        return Err("A group needs at least two objects".into());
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
    fn a_copied_group_and_pin_are_pasted_where_they_stood_under_free_numbers() {
        // HLIB-004: Copy and Paste in the 3D window, into the same part and another.
        let (mut doc, part, pin) = part_with_pin();
        doc.get_mut(pin)
            .unwrap()
            .props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text("1".into()));
        let mut balls = Vec::new();
        for (name, x) in [("A", 0.0), ("B", 30.0)] {
            let at = Placement {
                t: v3(x, 0.0, 0.0),
                ..Placement::default()
            };
            let (id, cs) = add_primitive(part, &Primitive::Sphere { r: 1.0 }, &at, name).unwrap();
            apply_raw(&mut doc, cs);
            balls.push(id);
        }
        let (g, cs) = group(&doc, part, &balls, "Pair").unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(outermost(&doc, part, balls[1]), g);
        // Named with its group, a member is not copied twice.
        let clip = copy(&doc, &[g, balls[0], pin]).unwrap();
        let (made, cs) = paste(&doc, part, &clip);
        apply_raw(&mut doc, cs);
        assert_eq!(made.len(), 2);
        assert_eq!(with_contents(&doc, part, &made).len(), 3, "a group and two");
        let numbers: Vec<String> = pn::pins(&doc, part)
            .iter()
            .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
            .collect();
        assert_eq!(numbers.len(), 2);
        assert_ne!(numbers[0], numbers[1]);
        let group = *made
            .iter()
            .find(|id| **id != g && !is_pin(&doc, **id))
            .unwrap();
        let mut xs: Vec<f64> = with_contents(&doc, part, &[group])
            .iter()
            .filter(|id| **id != group)
            .map(|id| world(&doc, doc.get(*id).unwrap()).t.x)
            .collect();
        xs.sort_by(f64::total_cmp);
        assert!(
            (xs[0]).abs() < 1e-9 && (xs[1] - 30.0).abs() < 1e-9,
            "{xs:?}"
        );
        // Another part has no pin 1: the number stays.
        let other = Object::new(crate::parts::CLASS);
        let to = other.id;
        doc.insert(other);
        let (_, cs) = paste(&doc, to, &clip);
        apply_raw(&mut doc, cs);
        assert_eq!(pn::pins(&doc, to)[0].text(pn::DESIGNATION_KEY), "1");
        assert!(copy(&doc, &[]).is_err());
    }

    fn is_pin(doc: &Document, id: ObjectId) -> bool {
        doc.get(id).unwrap().class == pn::PIN_CLASS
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
        let by = |t: Vec3| Placement {
            t,
            ..Placement::default()
        };
        let cs = move_all(&doc, &[a], &by(v3(0.0, 10.0, 0.0)));
        apply_raw(&mut doc, cs);
        assert!((placement(doc.get(a).unwrap()).t - v3(0.0, 10.0, 0.0)).length() < 1e-9);
        assert!(scale_by(doc.get(b).unwrap(), 0.0).is_err());
        let cs = scale_by(doc.get(b).unwrap(), 2.0).unwrap();
        apply_raw(&mut doc, cs);
        // Grouped and moved together; ungrouped, each keeps its place and scale.
        let (g, cs) = group(&doc, part, &[a, b], "G").unwrap();
        apply_raw(&mut doc, cs);
        let cs = move_all(&doc, &[g], &by(v3(0.0, 0.0, 5.0)));
        apply_raw(&mut doc, cs);
        assert!((world(&doc, doc.get(a).unwrap()).t - v3(0.0, 10.0, 5.0)).length() < 1e-9);
        // The object selection dialog lists a member with its group.
        let listed = with_members(&doc, part, &[a]);
        assert_eq!(listed[0], a);
        assert!(listed.contains(&b) && listed.contains(&g));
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
        assert!(group(&doc, part, &[b], "G").is_err());
        let mates: Vec<ObjectId> = objects(&doc, part)
            .iter()
            .filter(|o| o.id != b && o.parent == Some(part))
            .map(|o| o.id)
            .take(1)
            .collect();
        let (g, cs) = group(&doc, part, &[b, mates[0]], "G").unwrap();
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
        assert_eq!(objects(&doc, part).len(), before + 3);
        let (note, cs) = add_aux(
            &doc,
            part,
            &Aux::Annotation {
                text: "Note".into(),
                font: design::Font::default(),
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
                &Aux::Annotation {
                    text: " ".into(),
                    font: Default::default()
                },
                &Placement::default(),
                "N"
            )
            .is_err()
        );
    }

    fn at(x: f64, y: f64, z: f64) -> Placement {
        Placement {
            t: v3(x, y, z),
            ..Placement::default()
        }
    }

    #[test]
    fn world_motions_move_members_of_turned_groups_and_the_objects_together() {
        let (mut doc, part, _) = part_with_pin();
        let cube = Primitive::Cuboid {
            dx: 2.0,
            dy: 2.0,
            dz: 2.0,
        };
        let add = |doc: &mut Document, x: f64| {
            let (id, cs) = add_primitive(part, &cube, &at(x, 0.0, 0.0), "Cube").unwrap();
            apply_raw(doc, cs);
            id
        };
        let (a, b) = (add(&mut doc, 0.0), add(&mut doc, 10.0));
        let (g, cs) = group(&doc, part, &[a, b], "G").unwrap();
        apply_raw(&mut doc, cs);
        let cs = move_all(
            &doc,
            &[g],
            &turn(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), 90.0),
        );
        apply_raw(&mut doc, cs);
        let here = |doc: &Document, id| world(doc, doc.get(id).unwrap()).t;
        let was = here(&doc, b);
        assert!((was - v3(0.0, 10.0, 0.0)).length() < 1e-9, "{was:?}");
        // A member moves along the window's X although its group is turned; selected with
        // its group it moves once.
        let cs = move_all(&doc, &[b], &at(5.0, 0.0, 0.0));
        apply_raw(&mut doc, cs);
        assert!((here(&doc, b) - v3(5.0, 10.0, 0.0)).length() < 1e-9);
        let cs = move_all(&doc, &[g, b], &at(1.0, 0.0, 0.0));
        apply_raw(&mut doc, cs);
        assert!((here(&doc, b) - v3(6.0, 10.0, 0.0)).length() < 1e-9);
        // HLIB-041: the axes are the window's, the object's own, or those of a coordinate
        // system selected with the objects.
        let x = v3(1.0, 0.0, 0.0);
        let f = frame(&doc, &[b], false).unwrap();
        assert!((f.q.rotate(x) - x).length() < 1e-9 && (f.t - here(&doc, b)).length() < 1e-9);
        let f = frame(&doc, &[b], true).unwrap();
        assert!((f.q.rotate(x) - v3(0.0, 1.0, 0.0)).length() < 1e-9);
        let system = Placement {
            q: Quat::axis_angle(v3(0.0, 1.0, 0.0), 90.0),
            ..at(3.0, 0.0, 0.0)
        };
        let (cs_id, cs) = add_aux(
            &doc,
            part,
            &Aux::CoordinateSystem { size: 5.0 },
            &system,
            "CS",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let f = frame(&doc, &[b, cs_id], true).unwrap();
        assert!(
            (f.q.rotate(x) - v3(0.0, 0.0, -1.0)).length() < 1e-9,
            "{f:?}"
        );
    }

    #[test]
    fn an_annotation_follows_what_it_is_anchored_to_and_a_control_point_moves_alone() {
        let (mut doc, part, _) = part_with_pin();
        let (body, cs) = add_primitive(
            part,
            &Primitive::Sphere { r: 2.0 },
            &at(1.0, 0.0, 0.0),
            "Ball",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let note = Aux::Annotation {
            text: "Here".into(),
            font: design::Font::default(),
        };
        let (n, cs) = add_aux(&doc, part, &note, &at(20.0, 0.0, 0.0), "Here").unwrap();
        apply_raw(&mut doc, cs);
        assert!(anchor(&doc, doc.get(n).unwrap()).is_none());
        let a = anchor_on(&doc, body, v3(3.0, 0.0, 0.0)).unwrap();
        apply_raw(&mut doc, vec![set_anchor(n, Some(a))]);
        let cs = move_all(&doc, &[body], &at(0.0, 5.0, 0.0));
        apply_raw(&mut doc, cs);
        let p = anchor(&doc, doc.get(n).unwrap()).unwrap();
        assert!((p - v3(3.0, 5.0, 0.0)).length() < 1e-9);
        apply_raw(&mut doc, vec![Change::Remove(body)]);
        assert!(anchor(&doc, doc.get(n).unwrap()).is_none());
        // HLIB-052: one control point of a path moved.
        let leading = crate::harness_library::ItemType::LeadingPart;
        let c = Change::set(
            part,
            crate::harness_library::TYPE_KEY,
            Value::Text(leading.key().into()),
        );
        apply_raw(&mut doc, vec![c]);
        let path = Aux::LeadingPath {
            points: vec![v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(20.0, 0.0, 0.0)],
            diameter: 1.0,
            min_radius: 0.0,
            max_bundle: 0.0,
            min_bundle: 0.0,
        };
        let (id, cs) = add_aux(&doc, part, &path, &at(0.0, 0.0, 7.0), "LP1").unwrap();
        apply_raw(&mut doc, cs);
        let c = move_control_point(&doc, doc.get(id).unwrap(), 1, v3(0.0, 4.0, 0.0)).unwrap();
        apply_raw(&mut doc, vec![c]);
        let Some(Aux::LeadingPath { points, .. }) = aux(doc.get(id).unwrap()) else {
            panic!("a path")
        };
        assert_eq!(points[1], v3(10.0, 4.0, 0.0));
        assert_eq!(points[2], v3(20.0, 0.0, 0.0));
        assert!(move_control_point(&doc, doc.get(id).unwrap(), 9, v3(0.0, 0.0, 0.0)).is_err());
    }
}
