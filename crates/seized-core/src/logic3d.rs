//! Device logic of 3D items (T8.4, ADR-0128; spec P3D-027…033, NEWS-017~, PART-022~):
//! placement areas, handles, mounting surfaces, points, lines, grids and base points, stored
//! as children of their item with a frame in its coordinates.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d::{self as p3};
use crate::value::Value;
use seized_geom::model3d::{FaceKind, Model, Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

pub const CLASS: &str = "logic3d";
pub const KIND_KEY: &str = "logic3d_kind";
pub const NAME_KEY: &str = "logic3d_name";
pub const DESCRIPTION_KEY: &str = "logic3d_description";
/// Size along X and Y (placement areas, mounting surfaces); a line's length is the width.
pub const WIDTH_KEY: &str = "logic3d_width";
pub const HEIGHT_KEY: &str = "logic3d_height";
/// A mounting surface's outline, `x,y;x,y;…` in surface coordinates.
pub const OUTLINE_KEY: &str = "logic3d_outline";
/// A mounting surface's field size (NC reference), `x,y,w,h` in surface coordinates.
pub const FIELD_KEY: &str = "logic3d_field";
/// A grid's increments and line counts (0: up to the surface's end).
pub const GRID_DX_KEY: &str = "logic3d_grid_dx";
pub const GRID_DY_KEY: &str = "logic3d_grid_dy";
pub const GRID_NX_KEY: &str = "logic3d_grid_nx";
pub const GRID_NY_KEY: &str = "logic3d_grid_ny";
/// A handle's "all mounting points permitted" flag, and its permitted names (`;`-separated).
pub const ALL_POINTS_KEY: &str = "logic3d_all_points";
pub const POINTS_KEY: &str = "logic3d_points";

/// The kinds of device logic (P3D-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    PlacementArea,
    Handle,
    MountingSurface,
    MountingPoint,
    MountingLine,
    MountingGrid,
    BasePoint,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::PlacementArea,
        Kind::Handle,
        Kind::MountingSurface,
        Kind::MountingPoint,
        Kind::MountingLine,
        Kind::MountingGrid,
        Kind::BasePoint,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kind::PlacementArea => "placement_area",
            Kind::Handle => "handle",
            Kind::MountingSurface => "mounting_surface",
            Kind::MountingPoint => "mounting_point",
            Kind::MountingLine => "mounting_line",
            Kind::MountingGrid => "mounting_grid",
            Kind::BasePoint => "base_point",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::PlacementArea => "Placement area",
            Kind::Handle => "Handle",
            Kind::MountingSurface => "Mounting surface",
            Kind::MountingPoint => "Mounting point",
            Kind::MountingLine => "Mounting line",
            Kind::MountingGrid => "Mounting grid",
            Kind::BasePoint => "Base point",
        }
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key)
    }

    /// The colour the mounting-aid display draws it in (ADR-0128).
    pub fn color(self) -> [f32; 4] {
        match self {
            Kind::Handle => [1.0, 0.55, 0.1, 1.0],
            Kind::MountingPoint => [0.85, 0.2, 0.75, 1.0],
            Kind::BasePoint => [0.1, 0.8, 0.85, 1.0],
            Kind::MountingLine => [0.95, 0.85, 0.15, 1.0],
            Kind::MountingGrid => [0.2, 0.35, 0.95, 1.0],
            Kind::MountingSurface => [0.3, 0.75, 0.35, 0.45],
            Kind::PlacementArea => [0.55, 0.55, 0.6, 0.45],
        }
    }
}

/// The kind of logic element `o`; none for anything else.
pub fn kind(o: &Object) -> Option<Kind> {
    (o.class == CLASS)
        .then(|| Kind::from_key(o.text(KIND_KEY)))
        .flatten()
}

fn dec(o: &Object, key: &str) -> f64 {
    match o.get(key) {
        Some(Value::Dec(x)) => *x,
        Some(Value::Int(i)) => *i as f64,
        _ => 0.0,
    }
}

fn int(o: &Object, key: &str) -> i64 {
    match o.get(key) {
        Some(Value::Int(i)) => *i,
        _ => 0,
    }
}

/// A new logic element of `kind` under `parent` (an item, or a mounting surface for a
/// grid) at `frame`, named `name`.
pub fn new(parent: ObjectId, kind: Kind, name: &str, frame: &Rigid) -> Object {
    let mut o = Object::new(CLASS);
    o.parent = Some(parent);
    o.props
        .insert_raw(KIND_KEY, 0, Value::Text(kind.key().into()));
    if !name.is_empty() {
        o.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    }
    p3::put(&mut o, frame);
    o
}

fn with(mut o: Object, key: &str, v: Value) -> Object {
    o.props.insert_raw(key, 0, v);
    o
}

/// The logic elements of item `item` (not of items mounted on it), mounting grids below their
/// surfaces included.
pub fn of_item(doc: &Document, item: ObjectId) -> Vec<&Object> {
    let mut out = Vec::new();
    let mut stack = vec![item];
    while let Some(id) = stack.pop() {
        for c in doc.children(id).filter(|c| c.class == CLASS) {
            out.push(c);
            stack.push(c.id);
        }
    }
    out.sort_by_key(|o| {
        (
            Kind::ALL.iter().position(|k| Some(*k) == kind(o)),
            o.text(NAME_KEY).to_string(),
        )
    });
    out
}

/// The element's frame in its layout space: its own composed with its parents' (a grid's
/// surface, the item and what the item is mounted on).
pub fn world(doc: &Document, o: &Object) -> Rigid {
    let mut t = p3::placement(o);
    let mut at = o.parent.and_then(|p| doc.get(p));
    while let Some(p) = at {
        if p.class == CLASS {
            t = p3::placement(p).then_inner(&t);
            at = p.parent.and_then(|q| doc.get(q));
        } else {
            if p3::is_item(p) {
                t = p3::world(doc, p).then_inner(&t);
            }
            break;
        }
    }
    t
}

/// The half turn about X that makes a handle's Z face a mounting element's Z (ADR-0128).
const FLIP: Quat = Quat {
    w: 0.0,
    x: 1.0,
    y: 0.0,
    z: 0.0,
};

/// Between a face and what stands on it: Z turned round, X kept.
pub fn flip() -> Rigid {
    Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: FLIP,
    }
}

/// A rotation of `degrees` about Z.
pub fn about_z(degrees: f64) -> Rigid {
    let h = degrees.to_radians() / 2.0;
    Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: Quat {
            w: h.cos(),
            x: 0.0,
            y: 0.0,
            z: h.sin(),
        },
    }
}

/// The world transform of an item placed with its handle frame `handle` (item coordinates)
/// on mounting frame `target` (world), turned `degrees` about the target's Z (ADR-0128).
pub fn place(handle: &Rigid, target: &Rigid, degrees: f64) -> Rigid {
    target
        .then_inner(&about_z(degrees))
        .then_inner(&flip())
        .then_inner(&handle.inverse())
}

// --- Placement areas (P3D-031) -------------------------------------------------------

/// A placement area of `w` × `h` at `frame` (its Z out of the mounting face).
pub fn placement_area(item: ObjectId, frame: &Rigid, w: f64, h: f64) -> Object {
    let o = new(item, Kind::PlacementArea, "", frame);
    with(with(o, WIDTH_KEY, Value::Dec(w)), HEIGHT_KEY, Value::Dec(h))
}

/// A placement area on the model's bottom face (P3D-031: the face it sits on its target
/// with): the largest planar face facing down, Z out of it; none without one.
pub fn bottom_placement_area(item: ObjectId, model: &Model) -> Option<Object> {
    let down = v3(0.0, 0.0, -1.0);
    let face = model
        .faces
        .iter()
        .filter_map(|f| match f.kind {
            FaceKind::Plane { normal, .. } if normal.normalized().dot(down) > 0.999 => {
                let tris = &model.triangles[f.first as usize..(f.first + f.count) as usize];
                let pts: Vec<Vec3> = tris
                    .iter()
                    .flat_map(|t| t.map(|i| model.positions[i as usize]))
                    .collect();
                let area: f64 = tris
                    .iter()
                    .map(|t| {
                        let [a, b, c] = t.map(|i| model.positions[i as usize]);
                        (b - a).cross(c - a).length() / 2.0
                    })
                    .sum();
                Some((area, pts))
            }
            _ => None,
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(area_on(item, &face.1, down))
}

/// The placement area around coplanar `points`, its Z along `normal`.
fn area_on(item: ObjectId, points: &[Vec3], normal: Vec3) -> Object {
    let (frame, outline) = surface_frame(points, normal, v3(1.0, 0.0, 0.0));
    let (w, h) = outline
        .iter()
        .fold((0.0f64, 0.0f64), |(w, h), (x, y)| (w.max(*x), h.max(*y)));
    placement_area(item, &frame, w, h)
}

/// The corners of faces `faces` of `model` and the normal of the first, when it is flat.
fn flat_faces(model: &Model, faces: &[usize]) -> Option<(Vec<Vec3>, Vec3)> {
    let FaceKind::Plane { normal, .. } = model.faces.get(*faces.first()?)?.kind else {
        return None;
    };
    let points = faces
        .iter()
        .filter_map(|k| model.faces.get(*k))
        .flat_map(|f| &model.triangles[f.first as usize..(f.first + f.count) as usize])
        .flat_map(|t| t.map(|i| model.positions[i as usize]))
        .collect();
    Some((points, normal.normalized()))
}

const NOT_FLAT: &str = "The points of the surface do not lie in one plane";

/// A placement area on face `face` of the model of item `item` (P3D-031: Define).
pub fn area_on_face(item: ObjectId, model: &Model, face: usize) -> Result<Object, String> {
    let (points, normal) = flat_faces(model, &[face]).ok_or(NOT_FLAT)?;
    Ok(area_on(item, &points, normal))
}

/// One mounting surface over faces `faces` of the model of item `item`, which lie in one
/// plane, named with the item's next free number (P3D-027: Mounting surface).
pub fn surface_on_faces(
    doc: &Document,
    item: ObjectId,
    model: &Model,
    faces: &[usize],
) -> Result<Object, String> {
    let (points, normal) = flat_faces(model, faces).ok_or(NOT_FLAT)?;
    let (frame, outline) = surface_frame(&points, normal, v3(1.0, 0.0, 0.0));
    let taken: Vec<&str> = of_item(doc, item)
        .iter()
        .map(|o| o.text(NAME_KEY))
        .collect();
    let name = (1..)
        .map(|n| format!("Mounting surface {n}"))
        .find(|n| !taken.contains(&n.as_str()))
        .unwrap_or_default();
    Ok(mounting_surface(item, &name, &frame, &outline))
}

/// The nine automatic handles of placement area `o` (P3D-031), in its item's coordinates:
/// corners, edge midpoints and centre, in reading order from bottom left.
pub fn area_handles(o: &Object) -> Vec<Rigid> {
    let f = p3::placement(o);
    let (w, h) = (dec(o, WIDTH_KEY), dec(o, HEIGHT_KEY));
    let mut out = Vec::new();
    for y in [0.0, h / 2.0, h] {
        for x in [0.0, w / 2.0, w] {
            out.push(f.then_inner(&Rigid {
                translation: v3(x, y, 0.0),
                rotation: Quat::IDENTITY,
            }));
        }
    }
    out
}

/// Move (P3D-031): the area shifted by `v` along its Z; a negative value puts the macro
/// deeper into its target.
pub fn move_area(o: &Object, v: f64) -> Vec<Change> {
    let f = p3::placement(o);
    let shifted = f.then_inner(&Rigid {
        translation: v3(0.0, 0.0, v),
        rotation: Quat::IDENTITY,
    });
    p3::set_placement(o.id, &shifted)
}

/// Turn around (P3D-031): half a turn about the area's centre line in Y.
pub fn turn_area(o: &Object) -> Vec<Change> {
    let f = p3::placement(o);
    let w = dec(o, WIDTH_KEY);
    let turned = f
        .then_inner(&Rigid {
            translation: v3(w, 0.0, 0.0),
            rotation: Quat::IDENTITY,
        })
        .then_inner(&Rigid {
            translation: v3(0.0, 0.0, 0.0),
            rotation: Quat {
                w: 0.0,
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
        });
    p3::set_placement(o.id, &turned)
}

/// Rotate (P3D-031): `degrees` about the area's centre, counter-clockwise for positive.
pub fn rotate_area(o: &Object, degrees: f64) -> Vec<Change> {
    let f = p3::placement(o);
    let c = v3(dec(o, WIDTH_KEY) / 2.0, dec(o, HEIGHT_KEY) / 2.0, 0.0);
    let to_c = Rigid {
        translation: c,
        rotation: Quat::IDENTITY,
    };
    let back = Rigid {
        translation: -c,
        rotation: Quat::IDENTITY,
    };
    let rotated = f
        .then_inner(&to_c)
        .then_inner(&about_z(degrees))
        .then_inner(&back);
    p3::set_placement(o.id, &rotated)
}

// --- Handles (P3D-028) -----------------------------------------------------------------

/// A user handle at `frame`, every mounting point permitted.
pub fn handle(item: ObjectId, name: &str, frame: &Rigid) -> Object {
    with(
        new(item, Kind::Handle, name, frame),
        ALL_POINTS_KEY,
        Value::Bool(true),
    )
}

/// The mounting point names handle `o` is restricted to; none when all are permitted.
pub fn permitted_points(o: &Object) -> Option<Vec<String>> {
    if matches!(o.get(ALL_POINTS_KEY), Some(Value::Bool(false))) {
        Some(
            o.text(POINTS_KEY)
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect(),
        )
    } else {
        None
    }
}

/// The changes restricting handle `id` to the mounting points `names`, or permitting all
/// again (P3D-028).
pub fn set_permitted_points(id: ObjectId, names: Option<&[String]>) -> Vec<Change> {
    match names {
        None => vec![
            Change::set(id, ALL_POINTS_KEY, Value::Bool(true)),
            Change::SetProp {
                id,
                key: POINTS_KEY.into(),
                slot: 0,
                value: None,
            },
        ],
        Some(n) => vec![
            Change::set(id, ALL_POINTS_KEY, Value::Bool(false)),
            Change::set(id, POINTS_KEY, Value::Text(n.join(";"))),
        ],
    }
}

/// Whether handle `handle` may snap to mounting point `point` (P3D-028): with the extended
/// handle logic on, only to a permitted one.
pub fn handle_fits(handle: &Object, point: &Object, extended: bool) -> bool {
    if !extended || kind(point) != Some(Kind::MountingPoint) {
        return true;
    }
    match permitted_points(handle) {
        None => true,
        Some(names) => names.iter().any(|n| n == point.text(NAME_KEY)),
    }
}

/// The project's mounting points, each name once with the first description it has
/// (P3D-028, NEWS-017).
pub fn project_points(doc: &Document) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    let points = doc.of_class(CLASS);
    for o in points.filter(|o| kind(o) == Some(Kind::MountingPoint)) {
        let name = o.text(NAME_KEY);
        if name.is_empty() {
            continue;
        }
        let known: &mut String = out.entry(name.to_string()).or_default();
        if known.is_empty() {
            *known = o.text(DESCRIPTION_KEY).to_string();
        }
    }
    out
}

// --- Mounting lines (P3D-029) ----------------------------------------------------------

/// A mounting line from `start` to `end` aligned with `normal` (item coordinates).
pub fn mounting_line(item: ObjectId, name: &str, start: Vec3, end: Vec3, normal: Vec3) -> Object {
    let x = (end - start).normalized();
    let z = (normal - x * normal.dot(x)).normalized();
    let frame = Rigid::from_frame(start, x, z.cross(x), z);
    with(
        new(item, Kind::MountingLine, name, &frame),
        WIDTH_KEY,
        Value::Dec((end - start).length()),
    )
}

/// The frame `distance` along line `o` (world), clamped to its length (P3D-029: every item
/// on the line shares its alignment).
pub fn along_line(doc: &Document, o: &Object, distance: f64) -> Rigid {
    let d = distance.clamp(0.0, dec(o, WIDTH_KEY));
    world(doc, o).then_inner(&Rigid {
        translation: v3(d, 0.0, 0.0),
        rotation: Quat::IDENTITY,
    })
}

// --- Mounting grids (P3D-030) ----------------------------------------------------------

/// A grid on mounting surface `surface`, its origin at `at` (surface coordinates), with
/// increments `dx`, `dy` and line counts `nx`, `ny` (0: up to the surface's end).
pub fn mounting_grid(
    surface: &Object,
    name: &str,
    at: (f64, f64),
    (dx, dy): (f64, f64),
    (nx, ny): (u32, u32),
) -> Result<Object, String> {
    if kind(surface) != Some(Kind::MountingSurface) {
        return Err("A mounting grid lies on a mounting surface".into());
    }
    if nx == 1 && ny == 1 {
        return Err("The numbers of grid lines in X and Y cannot both be 1".into());
    }
    if dx <= 0.0 || dy <= 0.0 {
        return Err("The grid increments must be greater than 0".into());
    }
    let frame = Rigid {
        translation: v3(at.0, at.1, 0.0),
        rotation: Quat::IDENTITY,
    };
    let o = new(surface.id, Kind::MountingGrid, name, &frame);
    Ok([
        (GRID_DX_KEY, Value::Dec(dx)),
        (GRID_DY_KEY, Value::Dec(dy)),
        (GRID_NX_KEY, Value::Int(i64::from(nx))),
        (GRID_NY_KEY, Value::Int(i64::from(ny))),
    ]
    .into_iter()
    .fold(o, |o, (k, v)| with(o, k, v)))
}

/// The intersections of grid `o` in its own coordinates; unlimited directions run to the
/// surface's end.
pub fn grid_points(doc: &Document, o: &Object) -> Vec<(f64, f64)> {
    let (dx, dy) = grid_step(o);
    if dx <= 0.0 || dy <= 0.0 {
        return Vec::new();
    }
    let surface = o.parent.and_then(|p| doc.get(p));
    let origin = p3::placement(o).translation;
    let count = |n: i64, step: f64, size: f64, from: f64| -> usize {
        if n > 0 {
            n as usize
        } else {
            (((size - from) / step).floor().max(0.0) as usize + 1).min(10_000)
        }
    };
    let (sw, sh) = surface.map_or((0.0, 0.0), |s| (dec(s, WIDTH_KEY), dec(s, HEIGHT_KEY)));
    let nx = count(int(o, GRID_NX_KEY), dx, sw, origin.x);
    let ny = count(int(o, GRID_NY_KEY), dy, sh, origin.y);
    let mut out = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        for i in 0..nx {
            out.push((i as f64 * dx, j as f64 * dy));
        }
    }
    out
}

/// The increments of grid `o` in X and Y.
pub fn grid_step(o: &Object) -> (f64, f64) {
    (dec(o, GRID_DX_KEY), dec(o, GRID_DY_KEY))
}

/// The mounting grids on mounting surface `surface`.
pub fn grids_on(doc: &Document, surface: ObjectId) -> Vec<ObjectId> {
    doc.children(surface)
        .filter(|o| kind(o) == Some(Kind::MountingGrid))
        .map(|o| o.id)
        .collect()
}

/// The world frame of the grid intersection nearest `p` (world), when within `tol` of it
/// (P3D-030: a grid accepts placements only on its intersections).
pub fn grid_snap(doc: &Document, o: &Object, p: Vec3, tol: f64) -> Option<Rigid> {
    let w = world(doc, o);
    let local = w.inverse().apply(p);
    let best = grid_points(doc, o).into_iter().min_by(|a, b| {
        let da = (a.0 - local.x).hypot(a.1 - local.y);
        let db = (b.0 - local.x).hypot(b.1 - local.y);
        da.total_cmp(&db)
    })?;
    let d = (best.0 - local.x).hypot(best.1 - local.y);
    (d <= tol && local.z.abs() <= tol).then(|| {
        w.then_inner(&Rigid {
            translation: v3(best.0, best.1, 0.0),
            rotation: Quat::IDENTITY,
        })
    })
}

// --- Mounting surfaces (P3D-027) ------------------------------------------------------

/// The function definitions whose items get mounting surfaces generated (P3D-027): bodies,
/// mounting panels, doors, panels, partitions, floor sheets and flange plates.
pub fn generates_surfaces(definition: &str) -> bool {
    let d = definition.to_ascii_lowercase();
    [
        "body",
        "mounting_panel",
        "door",
        "panel",
        "partition",
        "floor_sheet",
        "flange_plate",
    ]
    .iter()
    .any(|k| d.contains(k))
}

/// A mounting surface at `frame` with outline `outline` (surface coordinates, origin at its
/// bottom left).
pub fn mounting_surface(
    item: ObjectId,
    name: &str,
    frame: &Rigid,
    outline: &[(f64, f64)],
) -> Object {
    let (w, h) = outline
        .iter()
        .fold((0.0f64, 0.0f64), |(w, h), (x, y)| (w.max(*x), h.max(*y)));
    let text: Vec<String> = outline.iter().map(|(x, y)| format!("{x},{y}")).collect();
    [
        (WIDTH_KEY, Value::Dec(w)),
        (HEIGHT_KEY, Value::Dec(h)),
        (OUTLINE_KEY, Value::Text(text.join(";"))),
    ]
    .into_iter()
    .fold(
        new(item, Kind::MountingSurface, name, frame),
        |o, (k, v)| with(o, k, v),
    )
}

/// A surface's outline points in surface coordinates.
pub fn outline(o: &Object) -> Vec<(f64, f64)> {
    o.text(OUTLINE_KEY)
        .split(';')
        .filter_map(|p| {
            let (x, y) = p.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect()
}

/// The 2D convex hull, counter-clockwise (Andrew's monotone chain).
fn hull(mut pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(f64, f64)> = Vec::new();
    for p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<(f64, f64)> = Vec::new();
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// The frame and outline of a surface with normal `z` through `points`, its X axis towards
/// `x_hint` (made orthogonal), its origin at the outline's bottom left.
fn surface_frame(points: &[Vec3], z: Vec3, x_hint: Vec3) -> (Rigid, Vec<(f64, f64)>) {
    let mut x = x_hint - z * x_hint.dot(z);
    if x.length() < 1e-9 {
        x = v3(0.0, 1.0, 0.0) - z * z.y;
    }
    let x = x.normalized();
    let y = z.cross(x);
    let o = points.first().copied().unwrap_or(v3(0.0, 0.0, 0.0));
    let flat: Vec<(f64, f64)> = points
        .iter()
        .map(|p| ((*p - o).dot(x), (*p - o).dot(y)))
        .collect();
    let (minx, miny) = flat
        .iter()
        .fold((f64::INFINITY, f64::INFINITY), |(a, b), (u, v)| {
            (a.min(*u), b.min(*v))
        });
    let origin = o + x * minx + y * miny;
    let outline = hull(flat.iter().map(|(u, v)| (u - minx, v - miny)).collect());
    (Rigid::from_frame(origin, x, y, z), outline)
}

/// Generate mounting surfaces (P3D-027) for an item with model `model`: one per plane whose
/// area is at least half the largest plane's (a door's inside and outside), named
/// "Mounting surface 1", "2", ….
pub fn generate_surfaces(item: ObjectId, model: &Model) -> Vec<Object> {
    // Planar face groups gathered by plane: normal within 0.1°, offset within 0.01 mm.
    struct Plane {
        normal: Vec3,
        offset: f64,
        area: f64,
        points: Vec<Vec3>,
    }
    let mut planes: Vec<Plane> = Vec::new();
    for f in &model.faces {
        let FaceKind::Plane { origin, normal } = f.kind else {
            continue;
        };
        let n = normal.normalized();
        let offset = origin.dot(n);
        let tris = &model.triangles[f.first as usize..(f.first + f.count) as usize];
        let mut area = 0.0;
        let mut pts = Vec::new();
        for t in tris {
            let [a, b, c] = t.map(|i| model.positions[i as usize]);
            area += (b - a).cross(c - a).length() / 2.0;
            pts.extend([a, b, c]);
        }
        let cos_tol = 0.1f64.to_radians().cos();
        match planes
            .iter_mut()
            .find(|p| p.normal.dot(n) >= cos_tol && (p.offset - offset).abs() <= 0.01)
        {
            Some(p) => {
                p.area += area;
                p.points.extend(pts);
            }
            None => planes.push(Plane {
                normal: n,
                offset,
                area,
                points: pts,
            }),
        }
    }
    let largest = planes.iter().map(|p| p.area).fold(0.0, f64::max);
    planes
        .iter()
        .filter(|p| largest > 0.0 && p.area >= largest / 2.0)
        .enumerate()
        .map(|(k, p)| {
            let (frame, outline) = surface_frame(&p.points, p.normal, v3(1.0, 0.0, 0.0));
            mounting_surface(
                item,
                &format!("Mounting surface {}", k + 1),
                &frame,
                &outline,
            )
        })
        .collect()
}

/// Adjust X axis (P3D-027): the surface's X turned towards `b` from `a` (item coordinates,
/// projected onto the surface), its origin moved to the outline's bottom left in the new
/// axes.
pub fn adjust_x_axis(o: &Object, a: Vec3, b: Vec3) -> Result<Vec<Change>, String> {
    let f = p3::placement(o);
    let z = f.apply_direction(v3(0.0, 0.0, 1.0));
    let dir = (b - a) - z * (b - a).dot(z);
    if dir.length() < 1e-9 {
        return Err("Pick two points apart on the surface".into());
    }
    let corners: Vec<Vec3> = outline(o)
        .into_iter()
        .map(|(x, y)| f.apply(v3(x, y, 0.0)))
        .collect();
    let (frame, new_outline) = surface_frame(&corners, z, dir);
    let mut changes = p3::set_placement(o.id, &frame);
    let (w, h) = new_outline
        .iter()
        .fold((0.0f64, 0.0f64), |(w, h), (x, y)| (w.max(*x), h.max(*y)));
    let text: Vec<String> = new_outline
        .iter()
        .map(|(x, y)| format!("{x},{y}"))
        .collect();
    changes.extend([
        Change::set(o.id, WIDTH_KEY, Value::Dec(w)),
        Change::set(o.id, HEIGHT_KEY, Value::Dec(h)),
        Change::set(o.id, OUTLINE_KEY, Value::Text(text.join(";"))),
    ]);
    Ok(changes)
}

/// A side of a rectangle on a mounting surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Bottom,
    Top,
}

/// A rectangle on a mounting surface: its left bottom and its right top corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub min: (f64, f64),
    pub max: (f64, f64),
}

impl Limits {
    /// The extent of mounting surface `o`.
    pub fn of(o: &Object) -> Limits {
        Limits {
            min: (0.0, 0.0),
            max: (dec(o, WIDTH_KEY), dec(o, HEIGHT_KEY)),
        }
    }

    /// The side nearest to `(x, y)`.
    pub fn nearest(&self, (x, y): (f64, f64)) -> Side {
        let away = |s: Side| match s {
            Side::Left | Side::Right => (x - self.at(s)).abs(),
            Side::Bottom | Side::Top => (y - self.at(s)).abs(),
        };
        [Side::Right, Side::Bottom, Side::Top]
            .into_iter()
            .fold(Side::Left, |a, b| if away(b) < away(a) { b } else { a })
    }

    /// Where `side` lies.
    fn at(&self, side: Side) -> f64 {
        match side {
            Side::Left => self.min.0,
            Side::Right => self.max.0,
            Side::Bottom => self.min.1,
            Side::Top => self.max.1,
        }
    }

    /// With `side` moved to where `(x, y)` lies.
    pub fn moved(mut self, side: Side, (x, y): (f64, f64)) -> Limits {
        match side {
            Side::Left => self.min.0 = x,
            Side::Right => self.max.0 = x,
            Side::Bottom => self.min.1 = y,
            Side::Top => self.max.1 = y,
        }
        self
    }

    /// With `side` moved outwards by `by`, inwards when it is negative.
    pub fn grown(self, side: Side, by: f64) -> Limits {
        let to = match side {
            Side::Left | Side::Bottom => self.at(side) - by,
            Side::Right | Side::Top => self.at(side) + by,
        };
        self.moved(side, (to, to))
    }

    pub(crate) fn size(&self) -> Result<(f64, f64), String> {
        let (w, h) = (self.max.0 - self.min.0, self.max.1 - self.min.1);
        if w < 1e-6 || h < 1e-6 {
            return Err("The sides must not meet or cross".into());
        }
        Ok((w, h))
    }

    /// Its four corners, counter-clockwise from the left bottom one.
    pub fn corners(&self) -> [(f64, f64); 4] {
        [
            self.min,
            (self.max.0, self.min.1),
            self.max,
            (self.min.0, self.max.1),
        ]
    }
}

/// Change size (P3D-027): mounting surface `o` reaches over `to`, given in its coordinates,
/// and has its origin at the left bottom corner. What lies on it stays where it is, and so
/// does the size its item is machined to.
pub fn resize_surface(doc: &Document, o: &Object, to: Limits) -> Result<Vec<Change>, String> {
    if kind(o) != Some(Kind::MountingSurface) {
        return Err("Select a mounting surface".into());
    }
    let item = o.parent.and_then(|p| doc.get(p));
    if item.is_some_and(|i| crate::mechanics3d::length_kind(i).is_some()) {
        return Err("The mounting surface of a rail or duct follows its size".into());
    }
    let (w, h) = to.size()?;
    let (dx, dy) = to.min;
    let shift = |x: f64, y: f64| Rigid {
        translation: v3(x, y, 0.0),
        rotation: Quat::IDENTITY,
    };
    let field = crate::machining::field_rect(doc, o);
    let outline: Vec<String> = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
        .iter()
        .map(|(x, y)| format!("{x},{y}"))
        .collect();
    let mut changes = p3::set_placement(o.id, &p3::placement(o).then_inner(&shift(dx, dy)));
    changes.extend([
        Change::set(o.id, WIDTH_KEY, Value::Dec(w)),
        Change::set(o.id, HEIGHT_KEY, Value::Dec(h)),
        Change::set(o.id, OUTLINE_KEY, Value::Text(outline.join(";"))),
    ]);
    changes.extend(field.map(|(x, y, w, h)| set_field(o.id, x - dx, y - dy, w, h)));
    if (dx, dy) != (0.0, 0.0) {
        for on in doc.children(o.id) {
            if on.class == CLASS {
                let t = shift(-dx, -dy).then_inner(&p3::placement(on));
                changes.extend(p3::set_placement(on.id, &t));
            }
            changes.extend(crate::collision3d::shift_area(on, -dx, -dy));
            changes.extend(crate::drilling::shift_cutout(on, -dx, -dy));
        }
    }
    Ok(changes)
}

/// Field size (P3D-027): the size mounting surface `o` is machined to, in its coordinates.
pub fn resize_field(o: &Object, to: Limits) -> Result<Change, String> {
    let (w, h) = to.size()?;
    Ok(set_field(o.id, to.min.0, to.min.1, w, h))
}

/// The surface's field size (P3D-027): position and size in surface coordinates.
pub fn set_field(id: ObjectId, x: f64, y: f64, w: f64, h: f64) -> Change {
    Change::set(id, FIELD_KEY, Value::Text(format!("{x},{y},{w},{h}")))
}

// --- Base points (P3D-032) -------------------------------------------------------------

/// The names of automatic base points (P3D-032): the corners of floor and cover profiles
/// and of housings' exteriors and interiors.
pub fn automatic_base_point_names() -> Vec<String> {
    let corners4 = ["left front", "left rear", "right front", "right rear"];
    let mut v = Vec::new();
    for c in corners4 {
        v.push(format!("Floor profile, {c}"));
    }
    for c in corners4 {
        v.push(format!("Cover profile, {c}"));
    }
    for side in ["exterior", "interior"] {
        for z in ["top", "bottom"] {
            for c in corners4 {
                v.push(format!("Housing {side}, {z} {c}"));
            }
        }
    }
    v
}

/// The automatic base points of a housing item with exterior bounds `lo..hi` and wall
/// thickness `wall` (P3D-032): eight corners outside, eight inside; X right, Y rear, Z up.
pub fn housing_base_points(item: ObjectId, lo: Vec3, hi: Vec3, wall: f64) -> Vec<Object> {
    let mut out = Vec::new();
    for (side, a, b) in [
        ("exterior", lo, hi),
        (
            "interior",
            lo + v3(wall, wall, wall),
            hi - v3(wall, wall, wall),
        ),
    ] {
        for (zname, z) in [("top", b.z), ("bottom", a.z)] {
            for (cname, x, y) in [
                ("left front", a.x, a.y),
                ("left rear", a.x, b.y),
                ("right front", b.x, a.y),
                ("right rear", b.x, b.y),
            ] {
                let frame = Rigid {
                    translation: v3(x, y, z),
                    rotation: Quat::IDENTITY,
                };
                out.push(new(
                    item,
                    Kind::BasePoint,
                    &format!("Housing {side}, {zname} {cname}"),
                    &frame,
                ));
            }
        }
    }
    out
}

/// The warning for naming a base point of item `item` `name` (P3D-032): another base point
/// of the same macro has it. `except` is the point being renamed.
pub fn base_point_duplicate(
    doc: &Document,
    item: ObjectId,
    name: &str,
    except: Option<ObjectId>,
) -> Option<String> {
    let taken = of_item(doc, item).into_iter().any(|o| {
        kind(o) == Some(Kind::BasePoint) && Some(o.id) != except && o.text(NAME_KEY) == name
    });
    taken.then(|| format!("The macro already has a base point named {name}"))
}

/// The changes renaming element `id`.
pub fn rename(id: ObjectId, name: &str, description: &str) -> Vec<Change> {
    let opt = |key: &str, v: &str| Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: (!v.trim().is_empty()).then(|| Value::Text(v.trim().into())),
    };
    vec![opt(NAME_KEY, name), opt(DESCRIPTION_KEY, description)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::layout_space;
    use crate::props::{PropertyRegistry, class};

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    fn at(x: f64, y: f64, z: f64) -> Rigid {
        Rigid {
            translation: v3(x, y, z),
            rotation: Quat::IDENTITY,
        }
    }

    /// A project with a layout space holding an item named `name`.
    fn space_with_item(name: &str) -> (Session, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = layout_space::create(&s.doc, root_id, "1", "").unwrap();
        let item = p3::new_item(space, name, "", &Rigid::IDENTITY, "");
        let id = item.id;
        s.commit("i", vec![c, Change::Insert(item)]).unwrap();
        (s, space, id)
    }

    fn box_model(lo: Vec3, hi: Vec3) -> Model {
        Model::cuboid(lo, hi)
    }

    #[test]
    fn a_surface_is_resized_with_what_lies_on_it_and_its_field_kept_in_place() {
        // P3D-027: Change size and Field size.
        use crate::{collision3d as c3, drilling as dr, machining};
        let (mut s, _, item) = space_with_item("Panel");
        let outline = [(0.0, 0.0), (600.0, 0.0), (600.0, 800.0), (0.0, 800.0)];
        let surface = mounting_surface(item, "S", &at(10.0, 0.0, 3.0), &outline);
        let grid = mounting_grid(&surface, "", (100.0, 100.0), (25.0, 25.0), (3, 5)).unwrap();
        let locked = c3::locked_area(&surface, 200.0, 300.0, 50.0, 60.0).unwrap();
        let (id, grid_id, locked_id) = (surface.id, grid.id, locked.id);
        let cut = dr::Cutout {
            kind: Default::default(),
            subtype: Default::default(),
            at: (400.0, 500.0),
            angle: 0.0,
            dimensions: [5.0, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let field = resize_field(&surface, Limits::of(&surface).grown(Side::Top, -100.0)).unwrap();
        let mut c: Vec<Change> = [surface, grid, locked].map(Change::Insert).into();
        c.push(field);
        s.commit_system("surface", c).unwrap();
        let hole = dr::insert(&s.doc, s.doc.get(id).unwrap(), &cut).unwrap();
        let hole_id = hole.id;
        s.commit_system("hole", vec![Change::Insert(hole)]).unwrap();

        let spots = |s: &Session| {
            let o = s.doc.get(id).unwrap();
            let w = world(&s.doc, o);
            let on = |(x, y): (f64, f64)| w.apply(v3(x, y, 0.0));
            let [x, y, ..] = c3::rect(s.doc.get(locked_id).unwrap()).unwrap();
            let hole = dr::cutout_of(s.doc.get(hole_id).unwrap()).unwrap().0;
            let (fx, fy, fw, fh) = machining::field_rect(&s.doc, o).unwrap();
            [
                world(&s.doc, s.doc.get(grid_id).unwrap()).translation,
                on((x, y)),
                on(hole.at),
                on((fx, fy)),
                on((fx + fw, fy + fh)),
            ]
        };
        let before = spots(&s);
        let o = s.doc.get(id).unwrap();
        let limits = Limits::of(o);
        assert_eq!(limits.nearest((5.0, 400.0)), Side::Left);
        assert_eq!(limits.nearest((300.0, 790.0)), Side::Top);
        let to = limits
            .moved(Side::Left, (50.0, 0.0))
            .grown(Side::Bottom, 20.0);
        let c = resize_surface(&s.doc, o, to).unwrap();
        s.commit_system("size", c).unwrap();
        let o = s.doc.get(id).unwrap();
        assert_eq!((dec(o, WIDTH_KEY), dec(o, HEIGHT_KEY)), (550.0, 820.0));
        assert!(close(p3::placement(o).translation, v3(60.0, -20.0, 3.0)));
        for (a, b) in before.into_iter().zip(spots(&s)) {
            assert!(close(a, b), "{a:?} {b:?}");
        }
        let crossed = limits.moved(Side::Left, (700.0, 0.0));
        assert!(resize_surface(&s.doc, o, crossed).is_err());
    }

    #[test]
    fn mounting_surfaces_are_generated_on_a_door_and_x_adjusted_by_two_points() {
        // P3D-027 AC.
        assert!(generates_surfaces(
            "general/enclosures/door/door/door_general"
        ));
        let (mut s, _, item) = space_with_item("Door");
        // A door 600 wide, 20 deep, 800 high.
        let door = box_model(v3(0.0, 0.0, 0.0), v3(600.0, 20.0, 800.0));
        let surfaces = generate_surfaces(item, &door);
        assert_eq!(surfaces.len(), 2, "inside and outside");
        let front = surfaces
            .iter()
            .find(|o| p3::placement(o).apply_direction(v3(0.0, 0.0, 1.0)).y < -0.5)
            .unwrap()
            .clone();
        assert!((dec(&front, WIDTH_KEY) - 600.0).abs() < 1e-9);
        assert!((dec(&front, HEIGHT_KEY) - 800.0).abs() < 1e-9);
        let id = front.id;
        s.commit("gen", surfaces.into_iter().map(Change::Insert).collect())
            .unwrap();
        // X turned to point up the door: the old height is the new width.
        let o = s.doc.get(id).unwrap();
        let changes = adjust_x_axis(o, v3(100.0, 0.0, 100.0), v3(100.0, 0.0, 500.0)).unwrap();
        s.commit("x", changes).unwrap();
        let o = s.doc.get(id).unwrap();
        let f = p3::placement(o);
        assert!(close(
            f.apply_direction(v3(1.0, 0.0, 0.0)),
            v3(0.0, 0.0, 1.0)
        ));
        assert!((dec(o, WIDTH_KEY) - 800.0).abs() < 1e-9);
        assert!((dec(o, HEIGHT_KEY) - 600.0).abs() < 1e-9);
        // The origin is the outline's bottom left in the new axes, on the front face.
        let corners: Vec<Vec3> = outline(o)
            .iter()
            .map(|(x, y)| f.apply(v3(*x, *y, 0.0)))
            .collect();
        assert!(corners.iter().all(|c| c.y.abs() < 1e-9));
        assert!(outline(o).iter().all(|(x, y)| *x >= -1e-9 && *y >= -1e-9));
        assert!(adjust_x_axis(o, v3(1.0, 0.0, 1.0), v3(1.0, 5.0, 1.0)).is_err());
    }

    #[test]
    fn a_restricted_handle_fits_only_its_points_with_the_extended_logic_on() {
        // P3D-028 AC.
        let (mut s, _, item) = space_with_item("Rail");
        let h = handle(item, "H", &Rigid::IDENTITY);
        let hid = h.id;
        let p1 = new(item, Kind::MountingPoint, "Hole 5.2", &at(10.0, 0.0, 0.0));
        let p2 = new(item, Kind::MountingPoint, "Hole 6.5", &at(20.0, 0.0, 0.0));
        let (id1, id2) = (p1.id, p2.id);
        s.commit(
            "x",
            vec![Change::Insert(h), Change::Insert(p1), Change::Insert(p2)],
        )
        .unwrap();
        let points = project_points(&s.doc);
        assert!(points.keys().eq(["Hole 5.2", "Hole 6.5"]), "{points:?}");
        s.commit(
            "restrict",
            set_permitted_points(hid, Some(&["Hole 5.2".to_string()])),
        )
        .unwrap();
        let (h, p1, p2) = (
            s.doc.get(hid).unwrap(),
            s.doc.get(id1).unwrap(),
            s.doc.get(id2).unwrap(),
        );
        assert!(handle_fits(h, p1, true));
        assert!(!handle_fits(h, p2, true));
        assert!(handle_fits(h, p2, false), "extended logic off");
        s.commit("all", set_permitted_points(hid, None)).unwrap();
        assert!(handle_fits(
            s.doc.get(hid).unwrap(),
            s.doc.get(id2).unwrap(),
            true
        ));
    }

    #[test]
    fn clamps_along_a_mounting_line_share_its_alignment() {
        // P3D-029 AC: three clamps on a C rail's mounting line.
        let (mut s, _, rail) = space_with_item("C rail");
        // A sloping rail: the line runs along X, its alignment tilted 45° towards -Y.
        let normal = v3(0.0, -1.0, 1.0).normalized();
        let line = mounting_line(rail, "L", v3(0.0, 0.0, 30.0), v3(400.0, 0.0, 30.0), normal);
        let lid = line.id;
        s.commit("l", vec![Change::Insert(line)]).unwrap();
        let o = s.doc.get(lid).unwrap();
        let clamp_handle = at(0.0, 0.0, 0.0);
        let placed: Vec<Rigid> = [50.0, 200.0, 999.0]
            .iter()
            .map(|d| place(&clamp_handle, &along_line(&s.doc, o, *d), 0.0))
            .collect();
        for p in &placed {
            assert_eq!(p.rotation, placed[0].rotation);
            // The clamp's Z faces into the line's alignment (half turn about X).
            assert!(close(p.apply_direction(v3(0.0, 0.0, 1.0)), -normal));
        }
        assert!(close(placed[1].translation, v3(200.0, 0.0, 30.0)));
        assert!(
            close(placed[2].translation, v3(400.0, 0.0, 30.0)),
            "clamped to the line"
        );
    }

    #[test]
    fn a_grid_accepts_devices_only_on_its_intersections() {
        // P3D-030 AC: a 3 x 5 grid.
        let (mut s, _, plate) = space_with_item("Plate");
        let surface = mounting_surface(
            plate,
            "S",
            &at(0.0, 0.0, 10.0),
            &[(0.0, 0.0), (300.0, 0.0), (300.0, 500.0), (0.0, 500.0)],
        );
        assert!(mounting_grid(&surface, "G", (0.0, 0.0), (25.0, 25.0), (1, 1)).is_err());
        let grid = mounting_grid(&surface, "G", (50.0, 50.0), (25.0, 40.0), (3, 5)).unwrap();
        let gid = grid.id;
        s.commit("g", vec![Change::Insert(surface), Change::Insert(grid)])
            .unwrap();
        let g = s.doc.get(gid).unwrap();
        assert_eq!(grid_points(&s.doc, g).len(), 15);
        let snapped = grid_snap(&s.doc, g, v3(76.0, 89.0, 10.0), 2.0).unwrap();
        assert!(close(snapped.translation, v3(75.0, 90.0, 10.0)));
        assert!(grid_snap(&s.doc, g, v3(62.0, 70.0, 10.0), 2.0).is_none());
        assert!(
            grid_snap(&s.doc, g, v3(200.0, 50.0, 10.0), 2.0).is_none(),
            "past the third line"
        );
        // Unlimited lines run to the surface's end: (300 - 50) / 25 + 1.
        let mut open = s.doc.get(gid).unwrap().clone();
        open.props.insert_raw(GRID_NX_KEY, 0, Value::Int(0));
        assert_eq!(grid_points(&s.doc, &open).len(), 11 * 5);
    }

    #[test]
    fn a_placement_area_moved_by_minus_100_puts_the_macro_100_lower() {
        // P3D-031 AC.
        let (mut s, _, item) = space_with_item("Device");
        // The bottom face: Z out of the item, downwards.
        let down = Rigid::from_frame(
            v3(0.0, 0.0, 0.0),
            v3(1.0, 0.0, 0.0),
            v3(0.0, -1.0, 0.0),
            v3(0.0, 0.0, -1.0),
        );
        let area = placement_area(item, &down, 40.0, 60.0);
        let aid = area.id;
        s.commit("a", vec![Change::Insert(area)]).unwrap();
        let floor = at(0.0, 0.0, 0.0);
        let handles = area_handles(s.doc.get(aid).unwrap());
        assert_eq!(handles.len(), 9);
        let before = place(&handles[0], &floor, 0.0);
        assert!(close(before.translation, v3(0.0, 0.0, 0.0)), "{before:?}");
        assert!(close(
            before.apply_direction(v3(0.0, 0.0, 1.0)),
            v3(0.0, 0.0, 1.0)
        ));
        s.commit("move", move_area(s.doc.get(aid).unwrap(), -100.0))
            .unwrap();
        let after = place(&area_handles(s.doc.get(aid).unwrap())[0], &floor, 0.0);
        assert!(close(after.translation, v3(0.0, 0.0, -100.0)), "{after:?}");
        // Rotating keeps the centre; turning round flips the face.
        s.commit("rot", rotate_area(s.doc.get(aid).unwrap(), 90.0))
            .unwrap();
        assert!(close(
            area_handles(s.doc.get(aid).unwrap())[4].translation,
            handles[4].translation + v3(0.0, 0.0, 100.0)
        ));
        let z_before = p3::placement(s.doc.get(aid).unwrap()).apply_direction(v3(0.0, 0.0, 1.0));
        s.commit("turn", turn_area(s.doc.get(aid).unwrap()))
            .unwrap();
        let z_after = p3::placement(s.doc.get(aid).unwrap()).apply_direction(v3(0.0, 0.0, 1.0));
        assert!(close(z_after, -z_before));
    }

    #[test]
    fn a_placement_area_is_defined_on_the_bottom_face() {
        let (_, _, item) = space_with_item("Relay");
        let m = box_model(v3(0.0, 0.0, 5.0), v3(20.0, 60.0, 80.0));
        let a = bottom_placement_area(item, &m).unwrap();
        let f = p3::placement(&a);
        assert!(close(
            f.apply_direction(v3(0.0, 0.0, 1.0)),
            v3(0.0, 0.0, -1.0)
        ));
        assert!((f.translation.z - 5.0).abs() < 1e-9);
        assert!((dec(&a, WIDTH_KEY) - 20.0).abs() < 1e-9);
        assert!((dec(&a, HEIGHT_KEY) - 60.0).abs() < 1e-9);
        // Placed on a floor, the box stands on it.
        let world = place(&area_handles(&a)[0], &at(0.0, 0.0, 0.0), 0.0);
        let corners = [v3(0.0, 0.0, 5.0), v3(20.0, 60.0, 80.0)].map(|p| world.apply(p));
        assert!(
            corners
                .iter()
                .map(|c| c.z)
                .fold(f64::INFINITY, f64::min)
                .abs()
                < 1e-9
        );
        assert!(bottom_placement_area(item, &Model::default()).is_none());
    }

    #[test]
    fn a_base_point_named_like_an_automatic_one_warns() {
        // P3D-032 AC.
        let (mut s, _, housing) = space_with_item("Housing");
        let auto = housing_base_points(housing, v3(0.0, 0.0, 0.0), v3(600.0, 400.0, 800.0), 2.0);
        assert_eq!(auto.len(), 16);
        let names = automatic_base_point_names();
        assert!(
            auto.iter()
                .all(|o| names.iter().any(|n| n == o.text(NAME_KEY)))
        );
        s.commit("auto", auto.into_iter().map(Change::Insert).collect())
            .unwrap();
        let w = base_point_duplicate(&s.doc, housing, "Housing exterior, top left front", None);
        assert!(w.unwrap().contains("already has a base point"));
        assert!(base_point_duplicate(&s.doc, housing, "Rail start", None).is_none());
        // Placed anyway: both exist.
        let user = new(
            housing,
            Kind::BasePoint,
            "Housing exterior, top left front",
            &at(1.0, 1.0, 1.0),
        );
        s.commit("user", vec![Change::Insert(user)]).unwrap();
        assert_eq!(
            of_item(&s.doc, housing)
                .iter()
                .filter(|o| o.text(NAME_KEY) == "Housing exterior, top left front")
                .count(),
            2
        );
    }

    #[test]
    fn logic_frames_follow_their_item() {
        // ADR-0128: element frames compose through the item chain.
        let (mut s, _, item) = space_with_item("Panel");
        s.commit("move", p3::set_placement(item, &at(100.0, 0.0, 0.0)))
            .unwrap();
        let surface =
            mounting_surface(item, "S", &at(0.0, 0.0, 5.0), &[(0.0, 0.0), (100.0, 100.0)]);
        let grid = mounting_grid(&surface, "G", (10.0, 10.0), (10.0, 10.0), (2, 2)).unwrap();
        let gid = grid.id;
        s.commit("x", vec![Change::Insert(surface), Change::Insert(grid)])
            .unwrap();
        let g = s.doc.get(gid).unwrap();
        assert!(close(world(&s.doc, g).translation, v3(110.0, 10.0, 5.0)));
        assert_eq!(of_item(&s.doc, item).len(), 2);
    }

    #[test]
    fn a_surface_and_an_area_are_put_on_the_faces_picked() {
        // P3D-027, P3D-031: coplanar faces give one surface around them all.
        let mut m = Model::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 20.0, 5.0));
        m.append(&Model::cuboid(v3(30.0, 0.0, 0.0), v3(40.0, 20.0, 5.0)));
        let item = ObjectId::new();
        let doc = Document::new();
        let s = surface_on_faces(&doc, item, &m, &[1, 7]).unwrap();
        assert_eq!((dec(&s, WIDTH_KEY), dec(&s, HEIGHT_KEY)), (40.0, 20.0));
        assert_eq!(s.text(NAME_KEY), "Mounting surface 1");
        assert!((p3::placement(&s).translation.z - 5.0).abs() < 1e-9);
        let a = area_on_face(item, &m, 0).unwrap();
        assert_eq!((dec(&a, WIDTH_KEY), dec(&a, HEIGHT_KEY)), (10.0, 20.0));
        m.faces[0].kind = FaceKind::Other;
        assert!(area_on_face(item, &m, 0).is_err());
    }
}
