//! Building library part windows (T10.20, ADR-0160; spec HLIB-043, HLIB-044, HLIB-046,
//! HLIB-048, HLIB-049, HLIB-051): where a click lands under the design aids, the solids built
//! from clicks, surface, point and edge alignment, patterns, and the auxiliary objects
//! (planes, grids, radial grids, annotations, coordinate systems).
//!
//! Everything here is pure geometry on world coordinates; the window's objects and their
//! storage are `seized-core`'s.

use serde::{Deserialize, Serialize};

use crate::model3d::Quat;
use crate::primitives::{Placement, Primitive, ray_hit};
use crate::view3d::{Mesh, Vec3, v3};

const EPS: f64 = 1e-9;

/// Where ray `o + t·d` (t ≥ 0) meets the plane through `p0` with normal `n`.
pub fn ray_plane(o: Vec3, d: Vec3, p0: Vec3, n: Vec3) -> Option<Vec3> {
    let den = d.dot(n);
    if den.abs() < EPS {
        return None;
    }
    let t = (p0 - o).dot(n) / den;
    (t >= 0.0).then(|| o + d * t)
}

/// The point of the line through `lo` along `ld` nearest the ray (the axis lock: the pointer
/// slides the point along the axis).
pub fn ray_line(o: Vec3, d: Vec3, lo: Vec3, ld: Vec3) -> Vec3 {
    let (d, ld) = (d.normalized(), ld.normalized());
    let w = lo - o;
    let b = ld.dot(d);
    let den = 1.0 - b * b;
    if den < EPS {
        // Looking along the axis: every point is as near; keep the axis origin.
        return lo;
    }
    let s = (b * d.dot(w) - ld.dot(w)) / den;
    lo + ld * s
}

/// The distance between point `p` and the ray.
pub fn ray_point_distance(o: Vec3, d: Vec3, p: Vec3) -> f64 {
    let d = d.normalized();
    let v = p - o;
    let t = v.dot(d).max(0.0);
    (v - d * t).length()
}

/// A mesh's key points (HLIB-043): its distinct vertices.
pub fn key_points(m: &Mesh) -> Vec<Vec3> {
    let mut seen = std::collections::BTreeSet::new();
    m.positions
        .iter()
        .filter(|p| {
            let k = [p.x, p.y, p.z].map(|c| (c * 1e6).round() as i64);
            seen.insert(k)
        })
        .copied()
        .collect()
}

/// What a placed point is held to (HLIB-043): the ground plane (Free), a plane (a picked
/// surface, an auxiliary plane, or the plane lock) or a line (the axis lock).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Constraint {
    Ground,
    Plane { origin: Vec3, normal: Vec3 },
    Axis { origin: Vec3, dir: Vec3 },
}

impl Constraint {
    fn plane(&self) -> Option<(Vec3, Vec3)> {
        match *self {
            Constraint::Ground => Some((v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0))),
            Constraint::Plane { origin, normal } => Some((origin, normal.normalized())),
            Constraint::Axis { .. } => None,
        }
    }

    /// Whether `p` satisfies the constraint.
    pub fn contains(&self, p: Vec3) -> bool {
        match *self {
            Constraint::Axis { origin, dir } => {
                let d = dir.normalized();
                let v = p - origin;
                (v - d * v.dot(d)).length() < 1e-6
            }
            _ => self
                .plane()
                .is_some_and(|(o, n)| (p - o).dot(n).abs() < 1e-6),
        }
    }

    /// Where the ray lands under the constraint alone.
    pub fn hit(&self, o: Vec3, d: Vec3) -> Option<Vec3> {
        match *self {
            Constraint::Axis { origin, dir } => Some(ray_line(o, d, origin, dir)),
            _ => {
                let (p0, n) = self.plane()?;
                ray_plane(o, d, p0, n)
            }
        }
    }

    /// The plane's normal, for solids built on it (+Z for the axis lock and the ground).
    pub fn normal(&self) -> Vec3 {
        self.plane().map_or(v3(0.0, 0.0, 1.0), |p| p.1)
    }
}

const fn through_origin(x: f64, y: f64, z: f64) -> Constraint {
    Constraint::Plane {
        origin: v3(0.0, 0.0, 0.0),
        normal: v3(x, y, z),
    }
}

/// The reference planes through the origin (HLIB-043, HLIB-044: planes to place in and
/// targets to align with).
pub const REFERENCE_PLANES: [(&str, Constraint); 3] = [
    ("XY plane", through_origin(0.0, 0.0, 1.0)),
    ("XZ plane", through_origin(0.0, -1.0, 0.0)),
    ("YZ plane", through_origin(1.0, 0.0, 0.0)),
];

/// The point `distance` from `from` towards `to` (the distance input mode: the length is
/// typed, the mouse gives the direction); none without a direction.
pub fn at_distance(from: Vec3, to: Vec3, distance: f64) -> Option<Vec3> {
    let d = to - from;
    (d.length() > EPS).then(|| from + d.normalized() * distance)
}

/// The angle in degrees, over 0 to 360, by which `axis` turns the half plane holding `from`
/// onto the one holding `to`; none when either lies on the axis.
pub fn angle_about(axis: (Vec3, Vec3), from: Vec3, to: Vec3) -> Option<f64> {
    let z = (axis.1 - axis.0).normalized();
    let flat = |p: Vec3| {
        let v = p - axis.0;
        v - z * v.dot(z)
    };
    let (a, b) = (flat(from), flat(to));
    if a.length() < EPS || b.length() < EPS {
        return None;
    }
    let deg = a.cross(b).dot(z).atan2(a.dot(b)).to_degrees();
    Some(if deg <= 0.0 { deg + 360.0 } else { deg })
}

/// Where a click lands (HLIB-043): on the nearest key point within `tol` of the ray that
/// also satisfies the constraint (aids chain: a plane, then a key point on it), else where
/// the ray meets the constraint. `keys` is empty for the Free aid.
pub fn place(o: Vec3, d: Vec3, c: &Constraint, keys: &[Vec3], tol: f64) -> Option<Vec3> {
    keys.iter()
        .filter(|k| c.contains(**k))
        .map(|k| (ray_point_distance(o, d, *k), *k))
        .filter(|(dist, _)| *dist <= tol)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, k)| k)
        .or_else(|| c.hit(o, d))
}

/// A flat surface (HLIB-043, HLIB-044): a point on it and its outward normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub point: Vec3,
    pub normal: Vec3,
}

/// The surface under the ray: the first triangle hit among `meshes`, with the mesh's index.
pub fn surface(o: Vec3, d: Vec3, meshes: &[Mesh]) -> Option<(usize, Face)> {
    meshes
        .iter()
        .enumerate()
        .filter_map(|(k, m)| ray_hit(o, d, m).map(|(t, tri)| (k, t, m.normal(tri))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, t, n)| {
            // Facing the viewer: a surface picked from outside points back along the ray.
            let n = if n.dot(d) > 0.0 { -n } else { n };
            (
                k,
                Face {
                    point: o + d * t,
                    normal: n,
                },
            )
        })
}

/// The edges of a mesh, each once, with the normals of the triangles that meet there.
fn edge_normals(m: &Mesh) -> impl Iterator<Item = (Vec3, Vec3, Vec<Vec3>)> {
    // Keyed by the rounded end points, so the separate vertices a cuboid keeps per face
    // still meet.
    let key = |p: Vec3| [p.x, p.y, p.z].map(|c| (c * 1e6).round() as i64);
    let mut by_edge: std::collections::BTreeMap<_, (Vec3, Vec3, Vec<Vec3>)> =
        std::collections::BTreeMap::new();
    for t in &m.triangles {
        let n = m.normal(*t);
        let p = t.map(|k| m.positions[k as usize]);
        for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
            let (ka, kb) = (key(a), key(b));
            let k = if ka < kb { (ka, kb) } else { (kb, ka) };
            by_edge.entry(k).or_insert((a, b, Vec::new())).2.push(n);
        }
    }
    by_edge.into_values()
}

/// Whether two triangles meet at an angle there, or only one ends there.
fn is_feature(normals: &[Vec3]) -> bool {
    normals.len() != 2 || normals[0].dot(normals[1]) < 0.9
}

/// A mesh's feature edges (HLIB-044's edge alignment): edges whose two triangles meet at an
/// angle, and open edges; the seams inside a flat or smooth face are left out.
pub fn edges(m: &Mesh) -> Vec<(Vec3, Vec3)> {
    edge_normals(m)
        .filter(|(_, _, ns)| is_feature(ns))
        .map(|(a, b, _)| (a, b))
        .collect()
}

/// The outlines of a mesh's smooth faces for one who looks against `toward`: where they turn
/// away, like the two sides of a cylinder. No feature edge is among them.
pub fn silhouette(m: &Mesh, toward: Vec3) -> Vec<(Vec3, Vec3)> {
    edge_normals(m)
        .filter(|(_, _, ns)| !is_feature(ns))
        .filter(|(_, _, ns)| (ns[0].dot(toward) > 1e-9) != (ns[1].dot(toward) > 1e-9))
        .map(|(a, b, _)| (a, b))
        .collect()
}

/// The edge picked by the ray: of those within `tol` of it, the nearest along the ray, so
/// an edge in front wins over one hidden behind it.
pub fn nearest_edge(o: Vec3, d: Vec3, edges: &[(Vec3, Vec3)], tol: f64) -> Option<(Vec3, Vec3)> {
    let dn = d.normalized();
    edges
        .iter()
        .filter_map(|(a, b)| {
            let len = (*b - *a).length();
            // The edge's point nearest the ray's line, kept on the edge.
            let p = ray_line(o, d, *a, *b - *a);
            let s = (p - *a).dot((*b - *a).normalized()).clamp(0.0, len);
            let q = *a + (*b - *a).normalized() * s;
            (ray_point_distance(o, d, q) <= tol).then(|| ((q - o).dot(dn), (*a, *b)))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map(|(_, e)| e)
}

/// Some right-handed frame whose Z is `z`.
pub fn frame_from_z(z: Vec3) -> (Vec3, Vec3, Vec3) {
    let z = z.normalized();
    let a = if z.x.abs() < 0.9 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let x = (a - z * a.dot(z)).normalized();
    (x, z.cross(x), z)
}

fn placed(t: Vec3, (x, y, z): (Vec3, Vec3, Vec3)) -> Placement {
    Placement {
        t,
        q: Quat::from_axes(x, y, z),
        scale: 1.0,
    }
}

/// A world motion: rotation `q` about `pivot`, then translation `t`, as a placement to
/// compose in front of an object's world placement.
fn motion(pivot: Vec3, q: Quat, t: Vec3) -> Placement {
    Placement {
        t: pivot - q.rotate(pivot) + t,
        q,
        scale: 1.0,
    }
}

/// Surface on surface (HLIB-044): the motion putting source face `src` against target face
/// `dst`, facing it, parallel at `offset` (0: in contact).
pub fn align_surfaces(src: Face, dst: Face, offset: f64) -> Placement {
    let n = dst.normal.normalized();
    let q = Quat::between(src.normal, -n);
    let along = n * ((dst.point - src.point).dot(n) + offset);
    motion(src.point, q, along)
}

/// Point on point (HLIB-044): a translation; the source keeps its rotation.
pub fn align_points(src: Vec3, dst: Vec3) -> Placement {
    motion(src, Quat::IDENTITY, dst - src)
}

/// Edge on edge (HLIB-044): the source edge's direction turned onto the target's, its start
/// moved onto the target's start.
pub fn align_edges(src: (Vec3, Vec3), dst: (Vec3, Vec3)) -> Placement {
    let q = Quat::between(src.1 - src.0, dst.1 - dst.0);
    motion(src.0, q, dst.0 - src.0)
}

/// What an alignment picks on an object (HLIB-044, HPRJ-070).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Picked {
    Face(Face),
    Point(Vec3),
    Edge(Vec3, Vec3),
    /// A coordinate system, handle or mounting point.
    Frame(Placement),
}

impl Picked {
    /// The point that is brought onto the target's.
    pub fn at(&self) -> Vec3 {
        match self {
            Picked::Face(f) => f.point,
            Picked::Point(p) | Picked::Edge(p, _) => *p,
            Picked::Frame(f) => f.t,
        }
    }
}

/// The motion bringing what was picked on the source onto what was picked on the target,
/// surfaces `offset` apart; none for two of different kinds. `flip` turns the direction round:
/// surfaces face the same way, an edge runs the other way, a frame stands half round about X.
pub fn align(src: Picked, dst: Picked, offset: f64, flip: bool) -> Option<Placement> {
    Some(match (src, dst) {
        (Picked::Face(a), Picked::Face(b)) if flip => {
            let back = Face {
                normal: -b.normal,
                ..b
            };
            align_surfaces(a, back, -offset)
        }
        (Picked::Face(a), Picked::Face(b)) => align_surfaces(a, b, offset),
        (Picked::Point(a), Picked::Point(b)) => align_points(a, b),
        (Picked::Edge(a, b), Picked::Edge(c, d)) if flip => align_edges((a, b), (d, c)),
        (Picked::Edge(a, b), Picked::Edge(c, d)) => align_edges((a, b), (c, d)),
        (Picked::Frame(a), Picked::Frame(b)) => {
            let half = if flip { 180.0 } else { 0.0 };
            let q = b.q * Quat::axis_angle(v3(1.0, 0.0, 0.0), half) * a.q.conjugate();
            motion(a.t, q.normalized(), b.t - a.t)
        }
        _ => return None,
    })
}

/// A pattern (HLIB-046): copies per axis (the original counts), the offset between copies
/// per axis (negative reverses), an X offset of the odd rows, and the naming.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub counts: [usize; 3],
    pub offsets: [f64; 3],
    pub odd_offset: f64,
    /// The rows and columns turned about Z by this many degrees; the copies keep their own
    /// direction.
    #[serde(default)]
    pub rotation: f64,
    pub prefix: String,
    pub separator: String,
    pub start: usize,
}

impl Default for Pattern {
    fn default() -> Self {
        Pattern {
            counts: [1, 1, 1],
            offsets: [10.0, 10.0, 10.0],
            odd_offset: 0.0,
            rotation: 0.0,
            prefix: String::new(),
            separator: String::new(),
            start: 1,
        }
    }
}

/// More cells than any part needs; refused rather than building a runaway pattern.
pub const MAX_CELLS: usize = 10_000;

impl Pattern {
    /// Each cell's offset from the original, X fastest; the first is the original's.
    pub fn cells(&self) -> Result<Vec<Vec3>, String> {
        let [nx, ny, nz] = self.counts;
        if nx == 0 || ny == 0 || nz == 0 {
            return Err("A pattern needs at least one copy per axis".into());
        }
        if nx * ny * nz > MAX_CELLS {
            return Err(format!("A pattern has at most {MAX_CELLS} copies"));
        }
        let [ox, oy, oz] = self.offsets;
        let turn = Quat::axis_angle(v3(0.0, 0.0, 1.0), self.rotation);
        let mut out = Vec::with_capacity(nx * ny * nz);
        for k in 0..nz {
            for j in 0..ny {
                let shift = if j % 2 == 1 { self.odd_offset } else { 0.0 };
                for i in 0..nx {
                    let at = v3(i as f64 * ox + shift, j as f64 * oy, k as f64 * oz);
                    out.push(turn.rotate(at));
                }
            }
        }
        Ok(out)
    }

    /// Cell `n`'s name: prefix, separator and the suffix counted from the starting index.
    pub fn name(&self, n: usize) -> String {
        format!("{}{}{}", self.prefix, self.separator, self.start + n)
    }
}

/// How an annotation's text is written (HLIB-051).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Font {
    /// On the screen, points: a note stays readable however far away it is.
    pub size: f64,
    pub color: String,
    pub italic: bool,
    pub underline: bool,
}

impl Default for Font {
    fn default() -> Self {
        Font {
            size: 13.0,
            color: "#141414".into(),
            italic: false,
            underline: false,
        }
    }
}

/// An auxiliary object (HLIB-051) or a logic object (HLIB-052, HLIB-054), in its
/// placement's XY plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Aux {
    Plane {
        width: f64,
        height: f64,
    },
    Grid {
        width: f64,
        height: f64,
        cell_w: f64,
        cell_h: f64,
    },
    RadialGrid {
        radius: f64,
        rays: usize,
        circle: f64,
    },
    Annotation {
        text: String,
        #[serde(default)]
        font: Font,
    },
    CoordinateSystem {
        size: f64,
    },
    /// The part's placement origin (HLIB-054), with the names of the mounting points it
    /// attaches to (any case; all when empty).
    MainHandle {
        mounting: Vec<String>,
    },
    Handle,
    /// Where other parts attach by their main handle.
    MountingPoint,
    /// A leading part's path (HLIB-052): its points, local; its diameter and minimum
    /// bending radius; the bundle diameters it allows.
    LeadingPath {
        points: Vec<Vec3>,
        diameter: f64,
        min_radius: f64,
        max_bundle: f64,
        min_bundle: f64,
    },
    ClipPoint {
        radius: f64,
        max_bundle: f64,
        min_bundle: f64,
    },
}

/// Logic objects are drawn this size, mm.
pub const MARKER: f64 = 1.0;

/// Grid lines drawn this thin relative to the object.
const LINE: f64 = 0.004;

fn lines(segments: &[(Vec3, Vec3)], radius: f64, color: [f32; 4]) -> Mesh {
    let mut out = Mesh {
        color,
        ..Mesh::default()
    };
    for (a, b) in segments {
        let t = Mesh::tube(&[*a, *b], radius, 4, color);
        let base = out.positions.len() as u32;
        out.positions.extend(t.positions);
        out.triangles
            .extend(t.triangles.iter().map(|x| x.map(|k| k + base)));
    }
    out
}

impl Aux {
    /// Whether the object stands for a plane points can be placed in (HLIB-043's Plane aid).
    pub fn is_plane(&self) -> bool {
        matches!(
            self,
            Aux::Plane { .. } | Aux::Grid { .. } | Aux::RadialGrid { .. }
        )
    }

    /// The circles of a radial grid: every `circle` out to the radius.
    fn circles(radius: f64, circle: f64) -> Vec<f64> {
        if circle <= 0.0 {
            return vec![radius];
        }
        let n = (radius / circle + 1e-9).floor() as usize;
        (1..=n.min(1000)).map(|k| k as f64 * circle).collect()
    }

    /// The key points to snap to, local (HLIB-051: a grid's crossings, a radial grid's ray
    /// and circle intersections).
    pub fn key_points(&self) -> Vec<Vec3> {
        match self {
            Aux::Plane { width, height } => vec![
                v3(0.0, 0.0, 0.0),
                v3(*width, 0.0, 0.0),
                v3(*width, *height, 0.0),
                v3(0.0, *height, 0.0),
                v3(width / 2.0, height / 2.0, 0.0),
            ],
            Aux::Grid {
                width,
                height,
                cell_w,
                cell_h,
            } => {
                let n = |len: f64, cell: f64| {
                    if cell > 0.0 {
                        ((len / cell + 1e-9).floor() as usize).min(1000)
                    } else {
                        0
                    }
                };
                let (nx, ny) = (n(*width, *cell_w), n(*height, *cell_h));
                (0..=ny)
                    .flat_map(|j| {
                        (0..=nx).map(move |i| v3(i as f64 * cell_w, j as f64 * cell_h, 0.0))
                    })
                    .collect()
            }
            Aux::RadialGrid {
                radius,
                rays,
                circle,
            } => {
                let mut out = vec![v3(0.0, 0.0, 0.0)];
                for r in Aux::circles(*radius, *circle) {
                    for k in 0..*rays {
                        let a = std::f64::consts::TAU * k as f64 / *rays as f64;
                        out.push(v3(r * a.cos(), r * a.sin(), 0.0));
                    }
                }
                out
            }
            Aux::Annotation { .. }
            | Aux::MainHandle { .. }
            | Aux::Handle
            | Aux::MountingPoint
            | Aux::ClipPoint { .. } => vec![v3(0.0, 0.0, 0.0)],
            Aux::LeadingPath { points, .. } => points.clone(),
            Aux::CoordinateSystem { size } => vec![
                v3(0.0, 0.0, 0.0),
                v3(*size, 0.0, 0.0),
                v3(0.0, *size, 0.0),
                v3(0.0, 0.0, *size),
            ],
        }
    }

    /// The object as drawn, local.
    pub fn mesh(&self, color: [f32; 4]) -> Mesh {
        match self {
            Aux::Plane { width, height } => {
                let p = [
                    v3(0.0, 0.0, 0.0),
                    v3(*width, 0.0, 0.0),
                    v3(*width, *height, 0.0),
                    v3(0.0, *height, 0.0),
                ];
                // Both sides, so the plane shows from below too.
                Mesh {
                    positions: p.to_vec(),
                    triangles: vec![[0, 1, 2], [0, 2, 3], [0, 2, 1], [0, 3, 2]],
                    color,
                    vertex_colors: Vec::new(),
                    surface: None,
                }
            }
            Aux::Grid {
                width,
                height,
                cell_w,
                cell_h,
            } => {
                let mut seg = Vec::new();
                let mut x = 0.0;
                while *cell_w > 0.0 && x <= width + 1e-9 && seg.len() < 2000 {
                    seg.push((v3(x, 0.0, 0.0), v3(x, *height, 0.0)));
                    x += cell_w;
                }
                let mut y = 0.0;
                while *cell_h > 0.0 && y <= height + 1e-9 && seg.len() < 4000 {
                    seg.push((v3(0.0, y, 0.0), v3(*width, y, 0.0)));
                    y += cell_h;
                }
                lines(&seg, width.max(*height) * LINE, color)
            }
            Aux::RadialGrid {
                radius,
                rays,
                circle,
            } => {
                let mut seg = Vec::new();
                for k in 0..*rays {
                    let a = std::f64::consts::TAU * k as f64 / *rays as f64;
                    seg.push((
                        v3(0.0, 0.0, 0.0),
                        v3(radius * a.cos(), radius * a.sin(), 0.0),
                    ));
                }
                for r in Aux::circles(*radius, *circle) {
                    let n = 48;
                    for k in 0..n {
                        let (a, b) = (
                            std::f64::consts::TAU * k as f64 / n as f64,
                            std::f64::consts::TAU * (k + 1) as f64 / n as f64,
                        );
                        seg.push((
                            v3(r * a.cos(), r * a.sin(), 0.0),
                            v3(r * b.cos(), r * b.sin(), 0.0),
                        ));
                    }
                }
                lines(&seg, radius * LINE, color)
            }
            Aux::Annotation { .. } | Aux::MountingPoint => {
                let h = MARKER / 2.0;
                Mesh::cuboid(v3(-h, -h, -h), v3(h, h, h), color)
            }
            Aux::MainHandle { .. } => Primitive::Sphere { r: MARKER }.mesh(color),
            Aux::Handle => Primitive::Sphere { r: MARKER / 2.0 }.mesh(color),
            Aux::ClipPoint { radius, .. } => Primitive::Torus {
                major: radius.max(MARKER),
                minor: radius.max(MARKER) / 10.0,
            }
            .mesh(color),
            Aux::LeadingPath {
                points, diameter, ..
            } => {
                // Single-coloured here; `crate::leading::mesh` marks the tight bends.
                let mut out = Mesh {
                    color,
                    ..Mesh::default()
                };
                for w in points.windows(2) {
                    let t = Mesh::tube(w, (diameter / 2.0).max(0.05), 12, color);
                    let base = out.positions.len() as u32;
                    out.positions.extend(t.positions);
                    out.triangles
                        .extend(t.triangles.iter().map(|x| x.map(|k| k + base)));
                }
                out
            }
            Aux::CoordinateSystem { size } => lines(
                &[
                    (v3(0.0, 0.0, 0.0), v3(*size, 0.0, 0.0)),
                    (v3(0.0, 0.0, 0.0), v3(0.0, *size, 0.0)),
                    (v3(0.0, 0.0, 0.0), v3(0.0, 0.0, *size)),
                ],
                size * LINE * 4.0,
                color,
            ),
        }
    }
}

/// A plane, grid or radial grid from clicks (HLIB-051): a plane and a grid from their origin,
/// a point along their width and a point setting their height; a radial grid from its centre
/// and a point on its radius, in the plane with normal `normal`.
pub fn aux_from_clicks(
    template: &Aux,
    pts: &[Vec3],
    normal: Vec3,
) -> Result<(Aux, Placement), String> {
    let short = || Err("Not enough points".to_string());
    match template {
        Aux::Plane { .. } | Aux::Grid { .. } => {
            let [o, a, b] = pts else { return short() };
            let u = *a - *o;
            let width = u.length();
            if width < EPS {
                return Err("The width is zero".into());
            }
            let x = u * (1.0 / width);
            let w = *b - *o;
            let v = w - x * w.dot(x);
            let height = v.length();
            if height < EPS {
                return Err("The height is zero".into());
            }
            let y = v * (1.0 / height);
            let aux = match template {
                Aux::Grid { cell_w, cell_h, .. } => Aux::Grid {
                    width,
                    height,
                    cell_w: *cell_w,
                    cell_h: *cell_h,
                },
                _ => Aux::Plane { width, height },
            };
            Ok((aux, placed(*o, (x, y, x.cross(y)))))
        }
        Aux::RadialGrid { rays, circle, .. } => {
            let [c, r] = pts else { return short() };
            let radius = (*r - *c).length();
            if radius < EPS || *rays == 0 {
                return Err("A radial grid needs a radius and rays".into());
            }
            let aux = Aux::RadialGrid {
                radius,
                rays: *rays,
                circle: *circle,
            };
            Ok((aux, placed(*c, frame_from_z(normal))))
        }
        Aux::CoordinateSystem { .. } => match pts {
            [c] => Ok((template.clone(), placed(*c, frame_from_z(normal)))),
            // Its centre and a point on its X axis; Z is as near the plane's normal as it
            // can be.
            [c, x] => {
                let x = *x - *c;
                if x.length() < EPS {
                    return Err("The X axis has no direction".into());
                }
                let x = x.normalized();
                let up = normal - x * normal.dot(x);
                let z = if up.length() < EPS {
                    frame_from_z(x).0
                } else {
                    up.normalized()
                };
                Ok((template.clone(), placed(*c, (x, z.cross(x), z))))
            }
            _ => short(),
        },
        Aux::Annotation { .. } | Aux::MainHandle { .. } | Aux::Handle | Aux::MountingPoint => {
            let [c] = pts else { return short() };
            Ok((template.clone(), placed(*c, frame_from_z(normal))))
        }
        Aux::ClipPoint {
            max_bundle,
            min_bundle,
            ..
        } => {
            let [c, r] = pts else { return short() };
            let radius = (*r - *c).length();
            if radius < EPS {
                return Err("A clip point needs a radius".into());
            }
            let aux = Aux::ClipPoint {
                radius,
                max_bundle: *max_bundle,
                min_bundle: *min_bundle,
            };
            Ok((aux, placed(*c, frame_from_z(normal))))
        }
        Aux::LeadingPath { .. } => leading_path(template, pts),
    }
}

/// The clicks an auxiliary or logic object takes; none for a leading path, which takes
/// points until it is finished.
pub fn aux_clicks(a: &Aux) -> Option<usize> {
    match a {
        Aux::Plane { .. } | Aux::Grid { .. } => Some(3),
        Aux::RadialGrid { .. } | Aux::ClipPoint { .. } | Aux::CoordinateSystem { .. } => Some(2),
        Aux::LeadingPath { .. } => None,
        _ => Some(1),
    }
}

/// A leading path through world points `pts` (HLIB-052), with `template`'s diameter,
/// minimum bending radius and bundle limits; placed at its first point.
pub fn leading_path(template: &Aux, pts: &[Vec3]) -> Result<(Aux, Placement), String> {
    let Aux::LeadingPath {
        diameter,
        min_radius,
        max_bundle,
        min_bundle,
        ..
    } = template
    else {
        return Err("Not a leading path".into());
    };
    if pts.len() < 2 {
        return Err("A leading path needs two points".into());
    }
    if *diameter <= 0.0 {
        return Err("A leading path needs a diameter".into());
    }
    let o = pts[0];
    let aux = Aux::LeadingPath {
        points: pts.iter().map(|p| *p - o).collect(),
        diameter: *diameter,
        min_radius: *min_radius,
        max_bundle: *max_bundle,
        min_bundle: *min_bundle,
    };
    Ok((
        aux,
        Placement {
            t: o,
            ..Placement::default()
        },
    ))
}

/// The solids built by mouse (HLIB-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cuboid,
    Cylinder,
    Cone,
    Tube,
    Torus,
    Sphere,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Cuboid,
        Kind::Cylinder,
        Kind::Cone,
        Kind::Tube,
        Kind::Torus,
        Kind::Sphere,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Cuboid => "Cuboid",
            Kind::Cylinder => "Cylinder",
            Kind::Cone => "Cone",
            Kind::Tube => "Tube",
            Kind::Torus => "Torus",
            Kind::Sphere => "Sphere",
        }
    }

    /// The clicks (or typed points) the solid takes: a cuboid's corner, width, depth and
    /// height; a cylinder's or cone's centre, radius and height; a tube's centre, inner and
    /// outer radius and length; a torus's centre, main and secondary radius; a sphere's
    /// centre and radius.
    pub fn clicks(self) -> usize {
        match self {
            Kind::Cuboid | Kind::Tube => 4,
            Kind::Cylinder | Kind::Cone | Kind::Torus => 3,
            Kind::Sphere => 2,
        }
    }

    /// The solid and its placement from its points; `normal` is the plane a torus lies in.
    pub fn build(self, pts: &[Vec3], normal: Vec3) -> Result<(Primitive, Placement), String> {
        if pts.len() < self.clicks() {
            return Err("Not enough points".into());
        }
        let dist = |a: usize, b: usize| (pts[b] - pts[a]).length();
        // The solid's axis from its centre towards point `k`.
        let axis = |k: usize| {
            let v = pts[k] - pts[0];
            (v.length() > EPS).then(|| (v.length(), frame_from_z(v)))
        };
        let (p, at) = match self {
            Kind::Sphere => (
                Primitive::Sphere { r: dist(0, 1) },
                placed(pts[0], frame_from_z(normal)),
            ),
            Kind::Cylinder | Kind::Cone => {
                let (h, f) = axis(2).ok_or("The height is zero")?;
                let r = dist(0, 1);
                let p = if self == Kind::Cone {
                    Primitive::Cone { r1: r, r2: 0.0, h }
                } else {
                    Primitive::Cylinder { r, h }
                };
                (p, placed(pts[0], f))
            }
            Kind::Tube => {
                let (h, f) = axis(3).ok_or("The length is zero")?;
                let (inner, outer) = (dist(0, 1), dist(0, 2));
                (Primitive::Tube { inner, outer, h }, placed(pts[0], f))
            }
            Kind::Torus => (
                Primitive::Torus {
                    major: dist(0, 1),
                    minor: dist(1, 2),
                },
                placed(pts[0], frame_from_z(normal)),
            ),
            Kind::Cuboid => {
                let u = pts[1] - pts[0];
                let dx = u.length();
                if dx < EPS {
                    return Err("The width is zero".into());
                }
                let x = u * (1.0 / dx);
                let w = pts[2] - pts[1];
                let v = w - x * w.dot(x);
                let dy = v.length();
                if dy < EPS {
                    return Err("The depth is zero".into());
                }
                let y = v * (1.0 / dy);
                let z = x.cross(y);
                let dz = (pts[3] - pts[2]).dot(z);
                if dz.abs() < EPS {
                    return Err("The height is zero".into());
                }
                // The cuboid is centred on its origin.
                let c = pts[0] + x * (dx / 2.0) + y * (dy / 2.0) + z * (dz / 2.0);
                (
                    Primitive::Cuboid {
                        dx,
                        dy,
                        dz: dz.abs(),
                    },
                    placed(c, (x, y, z)),
                )
            }
        };
        p.check()?;
        Ok((p, at))
    }
}

/// The plane through polygon `pts` (Newell's normal), if they span one.
pub fn polygon_normal(pts: &[Vec3]) -> Option<Vec3> {
    let mut n = v3(0.0, 0.0, 0.0);
    for (k, a) in pts.iter().enumerate() {
        let b = pts[(k + 1) % pts.len()];
        n = n + v3(
            (a.y - b.y) * (a.z + b.z),
            (a.z - b.z) * (a.x + b.x),
            (a.x - b.x) * (a.y + b.y),
        );
    }
    (n.length() > EPS).then(|| n.normalized())
}

/// An extrusion from clicks (HLIB-049): the base points, then a point setting the height
/// along the base's normal (either side).
pub fn extrusion(base: &[Vec3], height_point: Vec3) -> Result<(Primitive, Placement), String> {
    let n = polygon_normal(base).ok_or("The base points do not span a plane")?;
    let o = base[0];
    let h = (height_point - o).dot(n);
    let z = if h < 0.0 { -n } else { n };
    let x = (base[1] - o).normalized();
    let y = z.cross(x);
    let profile = base
        .iter()
        .map(|p| [(*p - o).dot(x), (*p - o).dot(y)])
        .collect();
    let p = Primitive::Extrusion {
        base: profile,
        h: h.abs(),
    };
    p.check()?;
    Ok((p, placed(o, (x, y, z))))
}

/// A revolved extrusion from clicks (HLIB-049): the base points, the axis through two points
/// in the base's plane, and the end angle, degrees.
pub fn revolution(
    base: &[Vec3],
    axis: (Vec3, Vec3),
    angle: f64,
) -> Result<(Primitive, Placement), String> {
    let n = polygon_normal(base).ok_or("The base points do not span a plane")?;
    let y = axis.1 - axis.0;
    if y.length() < EPS {
        return Err("The axis has no direction".into());
    }
    let y = (y - n * y.dot(n)).normalized();
    let x = y.cross(n);
    let o = axis.0;
    let profile = base
        .iter()
        .map(|p| [(*p - o).dot(x), (*p - o).dot(y)])
        .collect();
    let p = Primitive::Revolution {
        base: profile,
        angle,
    };
    p.check()?;
    Ok((p, placed(o, (x, y, n))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    #[test]
    fn aids_place_on_the_ground_a_plane_an_axis_and_key_points() {
        let down = v3(0.0, 0.0, -1.0);
        let o = v3(3.0, 4.0, 10.0);
        assert!(near(
            place(o, down, &Constraint::Ground, &[], 0.5).unwrap(),
            v3(3.0, 4.0, 0.0)
        ));
        // The Plane aid: the pin lies in the chosen plane (z = 5).
        let plane = Constraint::Plane {
            origin: v3(0.0, 0.0, 5.0),
            normal: v3(0.0, 0.0, 1.0),
        };
        let p = place(o, down, &plane, &[], 0.5).unwrap();
        assert!(plane.contains(p) && near(p, v3(3.0, 4.0, 5.0)));
        // Chained: a key point on the plane wins within the tolerance; one off it does not.
        let keys = [v3(3.2, 4.0, 5.0), v3(3.0, 4.0, 7.0)];
        assert!(near(place(o, down, &plane, &keys, 0.5).unwrap(), keys[0]));
        // The axis lock slides along X whatever the pointer's height.
        let axis = Constraint::Axis {
            origin: v3(0.0, 0.0, 0.0),
            dir: v3(1.0, 0.0, 0.0),
        };
        assert!(near(
            place(v3(7.0, 0.0, 10.0), down, &axis, &[], 0.5).unwrap(),
            v3(7.0, 0.0, 0.0)
        ));
    }

    #[test]
    fn a_pin_snaps_to_a_ray_intersection_of_an_eight_ray_radial_grid() {
        let (g, at) = aux_from_clicks(
            &Aux::RadialGrid {
                radius: 0.0,
                rays: 8,
                circle: 10.0,
            },
            &[v3(0.0, 0.0, 0.0), v3(20.0, 0.0, 0.0)],
            v3(0.0, 0.0, 1.0),
        )
        .unwrap();
        let keys: Vec<Vec3> = g.key_points().iter().map(|p| at.apply(*p)).collect();
        // Centre plus 8 rays on 2 circles.
        assert_eq!(keys.len(), 17);
        let diag = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
        let hit = place(
            v3(diag + 0.3, diag, 50.0),
            v3(0.0, 0.0, -1.0),
            &Constraint::Ground,
            &keys,
            0.5,
        )
        .unwrap();
        assert!(near(hit, v3(diag, diag, 0.0)), "{hit:?}");
    }

    #[test]
    fn a_box_face_aligned_to_a_plane_with_offset_5_is_parallel_at_5() {
        // The cuboid's +X face (x = 5) goes onto the plane z = 20, facing it, 5 off.
        let src = Face {
            point: v3(5.0, 0.0, 0.0),
            normal: v3(1.0, 0.0, 0.0),
        };
        let dst = Face {
            point: v3(0.0, 0.0, 20.0),
            normal: v3(0.0, 0.0, 1.0),
        };
        let m = align_surfaces(src, dst, 5.0);
        let p = m.apply(src.point);
        assert!((p.z - 25.0).abs() < 1e-9, "{p:?}");
        let n = m.q.rotate(src.normal);
        assert!(near(n, v3(0.0, 0.0, -1.0)));
        // Every corner of that face lands in the parallel plane.
        for c in [v3(5.0, 5.0, 5.0), v3(5.0, -5.0, -5.0)] {
            assert!((m.apply(c).z - 25.0).abs() < 1e-9);
        }
        assert!(near(
            align_points(v3(1.0, 1.0, 1.0), v3(4.0, 5.0, 6.0)).apply(v3(1.0, 1.0, 1.0)),
            v3(4.0, 5.0, 6.0)
        ));
        let e = align_edges(
            (v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)),
            (v3(2.0, 2.0, 0.0), v3(2.0, 5.0, 0.0)),
        );
        assert!(near(e.apply(v3(1.0, 0.0, 0.0)), v3(2.0, 3.0, 0.0)));
    }

    #[test]
    fn a_cuboid_has_twelve_feature_edges_and_one_is_picked() {
        let m = Primitive::Cuboid {
            dx: 2.0,
            dy: 2.0,
            dz: 2.0,
        }
        .mesh([1.0; 4]);
        let e = edges(&m);
        assert_eq!(e.len(), 12);
        // Looking down at the top face's +X edge (x = 1, z = 1).
        let hit = nearest_edge(v3(1.05, 0.3, 10.0), v3(0.0, 0.0, -1.0), &e, 0.2).unwrap();
        assert!((hit.0.x - 1.0).abs() < 1e-9 && (hit.1.x - 1.0).abs() < 1e-9);
        assert!((hit.0.z - 1.0).abs() < 1e-9 && (hit.1.z - 1.0).abs() < 1e-9);
        let cyl = Primitive::Cylinder { r: 1.0, h: 2.0 }.mesh([1.0; 4]);
        // Two rims of 32 segments; the side's seams are smooth.
        assert_eq!(edges(&cyl).len(), 64);
        // Seen from the side it has two more outlines, from above none, a cuboid never.
        let sides = silhouette(&cyl, v3(0.3, -1.0, 0.2));
        assert_eq!(sides.len(), 2);
        assert!(
            sides
                .iter()
                .all(|(a, b)| ((*a - *b).length() - 2.0).abs() < 1e-9)
        );
        assert!(silhouette(&cyl, v3(0.0, 0.0, 1.0)).is_empty());
        assert!(silhouette(&m, v3(0.3, -1.0, 0.2)).is_empty());
    }

    #[test]
    fn a_3_by_2_pattern_names_from_the_starting_index_and_offsets_odd_rows() {
        let p = Pattern {
            counts: [3, 2, 1],
            offsets: [2.5, 4.0, 1.0],
            odd_offset: 1.0,
            rotation: 0.0,
            prefix: "P".into(),
            separator: "-".into(),
            start: 3,
        };
        let cells = p.cells().unwrap();
        assert_eq!(cells.len(), 6);
        assert!(near(cells[4], v3(3.5, 4.0, 0.0)));
        let names: Vec<String> = (0..6).map(|n| p.name(n)).collect();
        assert_eq!(names[0], "P-3");
        assert_eq!(names[5], "P-8");
        assert!(
            Pattern {
                counts: [0, 1, 1],
                ..p.clone()
            }
            .cells()
            .is_err()
        );
    }

    #[test]
    fn solids_by_clicks_and_a_triangle_revolved_by_180_degrees() {
        let z = v3(0.0, 0.0, 1.0);
        // Tube: inner radius 2, outer 3, as the properties show it.
        let (t, _) = Kind::Tube
            .build(
                &[
                    v3(0.0, 0.0, 0.0),
                    v3(2.0, 0.0, 0.0),
                    v3(0.0, 3.0, 0.0),
                    v3(0.0, 0.0, 8.0),
                ],
                z,
            )
            .unwrap();
        assert_eq!(
            t.params()[..2],
            [("Inner radius", 2.0), ("Outer radius", 3.0)]
        );
        // Cuboid by four clicks spans its corners.
        let (c, at) = Kind::Cuboid
            .build(
                &[
                    v3(0.0, 0.0, 0.0),
                    v3(4.0, 0.0, 0.0),
                    v3(4.0, 2.0, 0.0),
                    v3(4.0, 2.0, 3.0),
                ],
                z,
            )
            .unwrap();
        let (lo, hi) = at.mesh(&c.mesh([1.0; 4])).bounds().unwrap();
        assert!(near(lo, v3(0.0, 0.0, 0.0)) && near(hi, v3(4.0, 2.0, 3.0)));
        // A right triangle beside the Y axis, revolved half a turn about it.
        let tri = [v3(1.0, 0.0, 0.0), v3(3.0, 0.0, 0.0), v3(1.0, 2.0, 0.0)];
        let (r, at) = revolution(&tri, (v3(0.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)), 180.0).unwrap();
        let (lo, hi) = at.mesh(&r.mesh([1.0; 4])).bounds().unwrap();
        assert!(
            (hi.x - 3.0).abs() < 1e-6 && (lo.x + 3.0).abs() < 1e-6,
            "{lo:?} {hi:?}"
        );
        assert!((hi.y - 2.0).abs() < 1e-6 && lo.y.abs() < 1e-6);
        // Half a turn: one side of the base's plane only.
        assert!(lo.z.abs() < 1e-6 || hi.z.abs() < 1e-6, "{lo:?} {hi:?}");
        assert!(revolution(&tri, (v3(0.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)), 0.0).is_err());
        // An extrusion of the same triangle, 5 high below its plane.
        let (e, at) = extrusion(&tri, v3(0.0, 0.0, -5.0)).unwrap();
        let (lo, hi) = at.mesh(&e.mesh([1.0; 4])).bounds().unwrap();
        assert!((lo.z + 5.0).abs() < 1e-6 && hi.z.abs() < 1e-6);
    }

    #[test]
    fn placements_compose_and_invert() {
        let a = Placement {
            t: v3(1.0, 2.0, 3.0),
            q: Quat::axis_angle(v3(0.0, 0.0, 1.0), 90.0),
            scale: 2.0,
        };
        let b = Placement {
            t: v3(-4.0, 0.5, 0.0),
            q: Quat::axis_angle(v3(1.0, 0.0, 0.0), 30.0),
            scale: 0.5,
        };
        let p = v3(0.3, -0.7, 1.1);
        assert!(near(a.compose(&b).apply(p), a.apply(b.apply(p))));
        assert!(near(a.inverse().apply(a.apply(p)), p));
    }

    #[test]
    fn distances_angles_coordinate_systems_and_turned_patterns() {
        let o = v3(1.0, 0.0, 0.0);
        assert!(near(
            at_distance(o, v3(1.0, 9.0, 0.0), 2.0).unwrap(),
            v3(1.0, 2.0, 0.0)
        ));
        assert!(at_distance(o, o, 2.0).is_none());
        let axis = (v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 5.0));
        let deg = |to| angle_about(axis, o, to).unwrap();
        assert!((deg(v3(0.0, 3.0, 7.0)) - 90.0).abs() < 1e-9);
        assert!((deg(v3(0.0, -1.0, 0.0)) - 270.0).abs() < 1e-9);
        assert!((deg(v3(4.0, 0.0, 0.0)) - 360.0).abs() < 1e-9);
        assert!(angle_about(axis, o, v3(0.0, 0.0, 1.0)).is_none());
        // HLIB-051: a coordinate system by its centre and X axis vector.
        let cs = Aux::CoordinateSystem { size: 10.0 };
        let (_, at) = aux_from_clicks(&cs, &[o, v3(1.0, 4.0, 0.0)], v3(0.0, 0.0, 1.0)).unwrap();
        assert!(near(at.apply(v3(1.0, 0.0, 0.0)), v3(1.0, 1.0, 0.0)));
        assert!(near(at.apply(v3(0.0, 0.0, 1.0)), v3(1.0, 0.0, 1.0)));
        assert!(aux_from_clicks(&cs, &[o, o], v3(0.0, 0.0, 1.0)).is_err());
        let p = Pattern {
            counts: [2, 1, 1],
            offsets: [3.0, 0.0, 0.0],
            rotation: 90.0,
            ..Pattern::default()
        };
        assert!(near(p.cells().unwrap()[1], v3(0.0, 3.0, 0.0)));
    }
}
