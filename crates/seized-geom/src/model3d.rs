//! Part models (ADR-0120): tessellated meshes with their face tags and feature edges, the
//! file format they are stored in, and the rigid transforms placements carry (ADR-0119).

use crate::Point;
use crate::view3d::{Mesh, Vec3, v3};

/// A rotation as a unit quaternion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Quat {
    pub const IDENTITY: Quat = Quat {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    /// The rotation taking the world axes onto the orthonormal right-handed axes `x`, `y`,
    /// `z` (columns of the rotation matrix).
    pub fn from_axes(x: Vec3, y: Vec3, z: Vec3) -> Quat {
        // Shepperd's method: pick the largest of the four candidates for stability.
        let (m00, m11, m22) = (x.x, y.y, z.z);
        let trace = m00 + m11 + m22;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            Quat {
                w: 0.25 * s,
                x: (y.z - z.y) / s,
                y: (z.x - x.z) / s,
                z: (x.y - y.x) / s,
            }
        } else if m00 > m11 && m00 > m22 {
            let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
            Quat {
                w: (y.z - z.y) / s,
                x: 0.25 * s,
                y: (y.x + x.y) / s,
                z: (z.x + x.z) / s,
            }
        } else if m11 > m22 {
            let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
            Quat {
                w: (z.x - x.z) / s,
                x: (y.x + x.y) / s,
                y: 0.25 * s,
                z: (z.y + y.z) / s,
            }
        } else {
            let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
            Quat {
                w: (x.y - y.x) / s,
                x: (z.x + x.z) / s,
                y: (z.y + y.z) / s,
                z: 0.25 * s,
            }
        };
        q.normalized()
    }

    pub fn normalized(self) -> Quat {
        let n = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if n == 0.0 {
            return Quat::IDENTITY;
        }
        Quat {
            w: self.w / n,
            x: self.x / n,
            y: self.y / n,
            z: self.z / n,
        }
    }

    pub fn conjugate(self) -> Quat {
        Quat {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// The rotation by `degrees` about `axis`.
    pub fn axis_angle(axis: Vec3, degrees: f64) -> Quat {
        let a = axis.normalized();
        let (s, c) = (degrees.to_radians() / 2.0).sin_cos();
        Quat {
            w: c,
            x: a.x * s,
            y: a.y * s,
            z: a.z * s,
        }
    }

    /// The shortest rotation turning direction `a` onto direction `b`.
    pub fn between(a: Vec3, b: Vec3) -> Quat {
        let (a, b) = (a.normalized(), b.normalized());
        let c = a.dot(b);
        if c < -1.0 + 1e-12 {
            // Opposite: half a turn about any perpendicular.
            let h = if a.x.abs() < 0.9 {
                v3(1.0, 0.0, 0.0)
            } else {
                v3(0.0, 1.0, 0.0)
            };
            let p = (h - a * h.dot(a)).normalized();
            return Quat {
                w: 0.0,
                x: p.x,
                y: p.y,
                z: p.z,
            };
        }
        let x = a.cross(b);
        Quat {
            w: 1.0 + c,
            x: x.x,
            y: x.y,
            z: x.z,
        }
        .normalized()
    }

    /// The rotation by `x`, then `y`, then `z` degrees about the fixed axes.
    pub fn from_xyz([x, y, z]: [f64; 3]) -> Quat {
        let about = |a, deg| Quat::axis_angle(a, deg);
        about(v3(0.0, 0.0, 1.0), z) * about(v3(0.0, 1.0, 0.0), y) * about(v3(1.0, 0.0, 0.0), x)
    }

    /// The angles [`Quat::from_xyz`] makes the rotation from, in degrees.
    pub fn to_xyz(self) -> [f64; 3] {
        let q = self.normalized();
        let s = (2.0 * (q.w * q.y - q.z * q.x)).clamp(-1.0, 1.0);
        let y = s.asin();
        let (x, z) = if s.abs() > 1.0 - 1e-9 {
            // Straight up or down X and Z turn about the same axis: Z does it all.
            (0.0, 2.0 * (-q.x * s.signum()).atan2(q.w))
        } else {
            (
                (2.0 * (q.w * q.x + q.y * q.z)).atan2(1.0 - 2.0 * (q.x * q.x + q.y * q.y)),
                (2.0 * (q.w * q.z + q.x * q.y)).atan2(1.0 - 2.0 * (q.y * q.y + q.z * q.z)),
            )
        };
        [x, y, z].map(f64::to_degrees)
    }

    pub fn rotate(self, p: Vec3) -> Vec3 {
        let u = v3(self.x, self.y, self.z);
        let t = u.cross(p) * 2.0;
        p + t * self.w + u.cross(t)
    }
}

/// `a * b` is `a` after `b`: rotating by the product rotates by `b` first.
impl std::ops::Mul for Quat {
    type Output = Quat;

    fn mul(self, o: Quat) -> Quat {
        Quat {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }
}

/// A rigid transform: rotate, then translate (ADR-0119).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rigid {
    pub translation: Vec3,
    pub rotation: Quat,
}

impl Default for Rigid {
    fn default() -> Self {
        Rigid::IDENTITY
    }
}

impl Rigid {
    pub const IDENTITY: Rigid = Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: Quat::IDENTITY,
    };

    /// The transform taking local coordinates of the frame at `origin` with axes `x`, `y`,
    /// `z` into the coordinates the frame is given in.
    pub fn from_frame(origin: Vec3, x: Vec3, y: Vec3, z: Vec3) -> Rigid {
        Rigid {
            translation: origin,
            rotation: Quat::from_axes(x, y, z),
        }
    }

    pub fn apply(&self, p: Vec3) -> Vec3 {
        self.rotation.rotate(p) + self.translation
    }

    /// Rotation only, for directions.
    pub fn apply_direction(&self, d: Vec3) -> Vec3 {
        self.rotation.rotate(d)
    }

    /// `self` after `inner`: applying the result is applying `inner`, then `self`.
    pub fn then_inner(&self, inner: &Rigid) -> Rigid {
        Rigid {
            translation: self.apply(inner.translation),
            rotation: (self.rotation * inner.rotation).normalized(),
        }
    }

    pub fn inverse(&self) -> Rigid {
        let r = self.rotation.conjugate();
        Rigid {
            translation: -r.rotate(self.translation),
            rotation: r,
        }
    }
}

/// What a face group of a model was in the B-rep (ADR-0120): mounting surfaces come from
/// planes (P3D-027), drillings and snapping use cylinders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FaceKind {
    Other,
    Plane {
        origin: Vec3,
        normal: Vec3,
    },
    Cylinder {
        origin: Vec3,
        axis: Vec3,
        radius: f64,
    },
}

/// The triangles `first..first + count` came from one B-rep face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceGroup {
    pub first: u32,
    pub count: u32,
    pub kind: FaceKind,
    /// The colour the part's file gives the face, with its opacity (ADR-0241).
    pub color: Option<[u8; 4]>,
}

/// A part model in its own coordinates (mm): its triangles, their faces and its feature
/// edges.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    pub positions: Vec<Vec3>,
    /// Counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    pub faces: Vec<FaceGroup>,
    /// The B-rep edges as polylines.
    pub edges: Vec<Vec<Vec3>>,
}

const MAGIC: &[u8; 8] = b"SZMODEL1";
/// With the faces' colours after the edges. Only models that have colours are written so:
/// the others keep their hashes.
const MAGIC_COLORS: &[u8; 8] = b"SZMODEL2";

impl Model {
    /// The area inside `contours` drawn from x = 0 to `length` (P3D-016 user-defined
    /// profiles): a contour's x runs along Y, its y along Z. Contours inside another are
    /// holes in it, contours inside those solid again. Corners sharper than an arc's facets
    /// give edges along the length.
    pub fn extrusion(contours: &[Vec<Point>], length: f64) -> Model {
        /// Facets of an arc turn less than this at their joins.
        const SHARP: f64 = 15.0;
        let mut m = Model::default();
        let inside = |p: Point, c: &[Point]| {
            let mut inside = false;
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
                {
                    inside = !inside;
                }
            }
            inside
        };
        let depth: Vec<usize> = contours
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let around = |(j, o): (usize, &Vec<Point>)| j != i && inside(c[0], o);
                contours.iter().enumerate().filter(|o| around(*o)).count()
            })
            .collect();
        for (i, outer) in contours.iter().enumerate() {
            if depth[i] % 2 == 1 {
                continue;
            }
            let holes: Vec<Vec<Point>> = contours
                .iter()
                .enumerate()
                .filter(|(j, h)| depth[*j] == depth[i] + 1 && inside(h[0], outer))
                .map(|(_, h)| h.clone())
                .collect();
            let walk = crate::fill::with_holes(outer, &holes);
            let flat = crate::fill::triangulate(&walk);
            for x in [0.0, length] {
                let base = m.positions.len() as u32;
                let first = m.triangles.len() as u32;
                m.positions.extend(walk.iter().map(|p| v3(x, p.x, p.y)));
                for [a, b, c] in &flat {
                    let t = [a, b, c].map(|k| base + *k as u32);
                    m.triangles
                        .push(if x == 0.0 { [t[0], t[2], t[1]] } else { t });
                }
                m.faces.push(FaceGroup {
                    first,
                    count: flat.len() as u32,
                    kind: FaceKind::Plane {
                        origin: v3(x, walk[0].x, walk[0].y),
                        normal: v3(if x == 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0),
                    },
                    color: None,
                });
            }
            for (contour, hole) in
                std::iter::once((outer, false)).chain(holes.iter().map(|h| (h, true)))
            {
                m.walls(contour, hole, length, SHARP);
            }
        }
        m
    }

    /// The sides of contour `c` drawn to `length`, facing out of it, or into it when `hole`.
    fn walls(&mut self, c: &[Point], hole: bool, length: f64, sharp: f64) {
        let n = c.len();
        let area: f64 = (0..n).map(|i| c[i].cross(c[(i + 1) % n])).sum();
        let mut c = c.to_vec();
        if (area > 0.0) == hole {
            c.reverse();
        }
        for i in 0..n {
            let (a, b, next) = (c[i], c[(i + 1) % n], c[(i + 2) % n]);
            let d = b - a;
            let base = self.positions.len() as u32;
            let first = self.triangles.len() as u32;
            let quad = [
                v3(0.0, a.x, a.y),
                v3(0.0, b.x, b.y),
                v3(length, b.x, b.y),
                v3(length, a.x, a.y),
            ];
            self.positions.extend(quad);
            self.triangles.push([base, base + 1, base + 2]);
            self.triangles.push([base, base + 2, base + 3]);
            self.faces.push(FaceGroup {
                first,
                count: 2,
                kind: FaceKind::Plane {
                    origin: quad[0],
                    normal: v3(0.0, d.y, -d.x).normalized(),
                },
                color: None,
            });
            let turn = ((next - b).angle() - d.angle() + 180.0).rem_euclid(360.0) - 180.0;
            if turn.abs() > sharp {
                self.edges.push(vec![quad[1], quad[2]]);
            }
        }
        for x in [0.0, length] {
            let ring = c.iter().chain(c.first()).map(|p| v3(x, p.x, p.y));
            self.edges.push(ring.collect());
        }
    }

    /// The box `lo..hi`, each face two triangles tagged as its plane (cuboid-based
    /// placements, ADR-0120), with its twelve edges.
    pub fn cuboid(lo: Vec3, hi: Vec3) -> Model {
        let mut m = Model::default();
        let c = |x: bool, y: bool, z: bool| {
            v3(
                if x { hi.x } else { lo.x },
                if y { hi.y } else { lo.y },
                if z { hi.z } else { lo.z },
            )
        };
        // Each face's corners counter-clockwise seen from outside, with its normal.
        let faces = [
            (
                [
                    c(false, false, false),
                    c(false, true, false),
                    c(true, true, false),
                    c(true, false, false),
                ],
                v3(0.0, 0.0, -1.0),
            ),
            (
                [
                    c(false, false, true),
                    c(true, false, true),
                    c(true, true, true),
                    c(false, true, true),
                ],
                v3(0.0, 0.0, 1.0),
            ),
            (
                [
                    c(false, false, false),
                    c(true, false, false),
                    c(true, false, true),
                    c(false, false, true),
                ],
                v3(0.0, -1.0, 0.0),
            ),
            (
                [
                    c(false, true, false),
                    c(false, true, true),
                    c(true, true, true),
                    c(true, true, false),
                ],
                v3(0.0, 1.0, 0.0),
            ),
            (
                [
                    c(false, false, false),
                    c(false, false, true),
                    c(false, true, true),
                    c(false, true, false),
                ],
                v3(-1.0, 0.0, 0.0),
            ),
            (
                [
                    c(true, false, false),
                    c(true, true, false),
                    c(true, true, true),
                    c(true, false, true),
                ],
                v3(1.0, 0.0, 0.0),
            ),
        ];
        for (quad, normal) in faces {
            let base = m.positions.len() as u32;
            let first = m.triangles.len() as u32;
            m.positions.extend(quad);
            m.triangles.push([base, base + 1, base + 2]);
            m.triangles.push([base, base + 2, base + 3]);
            m.faces.push(FaceGroup {
                first,
                count: 2,
                kind: FaceKind::Plane {
                    origin: quad[0],
                    normal,
                },
                color: None,
            });
        }
        for (a, b) in [
            ((false, false, false), (true, false, false)),
            ((false, true, false), (true, true, false)),
            ((false, false, true), (true, false, true)),
            ((false, true, true), (true, true, true)),
            ((false, false, false), (false, true, false)),
            ((true, false, false), (true, true, false)),
            ((false, false, true), (false, true, true)),
            ((true, false, true), (true, true, true)),
            ((false, false, false), (false, false, true)),
            ((true, false, false), (true, false, true)),
            ((false, true, false), (false, true, true)),
            ((true, true, false), (true, true, true)),
        ] {
            m.edges.push(vec![c(a.0, a.1, a.2), c(b.0, b.1, b.2)]);
        }
        m
    }

    /// The axis-aligned bounds; none for an empty model.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), p| {
            (
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        }))
    }

    /// The enclosed volume, negative when the triangles face inward; meaningful for closed
    /// models only.
    pub fn signed_volume(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.positions[i as usize]);
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }

    /// The triangles turned round, face tags' normals with them.
    pub fn flip(&mut self) {
        for t in &mut self.triangles {
            t.swap(1, 2);
        }
        for f in &mut self.faces {
            if let FaceKind::Plane { normal, .. } = &mut f.kind {
                *normal = -*normal;
            }
        }
    }

    /// The model in the coordinates `t` maps into.
    pub fn transformed(&self, t: &Rigid) -> Model {
        let kind = |k: FaceKind| match k {
            FaceKind::Other => FaceKind::Other,
            FaceKind::Plane { origin, normal } => FaceKind::Plane {
                origin: t.apply(origin),
                normal: t.apply_direction(normal),
            },
            FaceKind::Cylinder {
                origin,
                axis,
                radius,
            } => FaceKind::Cylinder {
                origin: t.apply(origin),
                axis: t.apply_direction(axis),
                radius,
            },
        };
        Model {
            positions: self.positions.iter().map(|p| t.apply(*p)).collect(),
            triangles: self.triangles.clone(),
            faces: self
                .faces
                .iter()
                .map(|f| FaceGroup {
                    kind: kind(f.kind),
                    ..*f
                })
                .collect(),
            edges: self
                .edges
                .iter()
                .map(|e| e.iter().map(|p| t.apply(*p)).collect())
                .collect(),
        }
    }

    /// `o` appended to this model (P3D-026: united items keep their geometry as it is).
    pub fn append(&mut self, o: &Model) {
        let base = self.positions.len() as u32;
        let tri_base = self.triangles.len() as u32;
        self.positions.extend_from_slice(&o.positions);
        self.triangles
            .extend(o.triangles.iter().map(|t| t.map(|i| i + base)));
        self.faces.extend(o.faces.iter().map(|f| FaceGroup {
            first: f.first + tri_base,
            ..*f
        }));
        self.edges.extend(o.edges.iter().cloned());
    }

    /// The mesh the viewport draws for this model placed by `t`.
    pub fn to_mesh(&self, t: &Rigid, color: [f32; 4]) -> Mesh {
        Mesh {
            positions: self.positions.iter().map(|p| t.apply(*p)).collect(),
            triangles: self.triangles.clone(),
            color,
            vertex_colors: Vec::new(),
            surface: None,
        }
    }

    /// The stored form (ADR-0120): little-endian, positions and face data as f32.
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(16 + self.positions.len() * 12 + self.triangles.len() * 12);
        let colored = self.faces.iter().any(|f| f.color.is_some());
        b.extend_from_slice(if colored { MAGIC_COLORS } else { MAGIC });
        let u32_ = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
        let f32_ = |b: &mut Vec<u8>, v: f64| b.extend_from_slice(&(v as f32).to_le_bytes());
        let p3 = |b: &mut Vec<u8>, p: Vec3| {
            f32_(b, p.x);
            f32_(b, p.y);
            f32_(b, p.z);
        };
        u32_(&mut b, self.positions.len() as u32);
        for p in &self.positions {
            p3(&mut b, *p);
        }
        u32_(&mut b, self.triangles.len() as u32);
        for t in &self.triangles {
            for i in t {
                u32_(&mut b, *i);
            }
        }
        u32_(&mut b, self.faces.len() as u32);
        for f in &self.faces {
            u32_(&mut b, f.first);
            u32_(&mut b, f.count);
            match f.kind {
                FaceKind::Other => b.push(0),
                FaceKind::Plane { origin, normal } => {
                    b.push(1);
                    p3(&mut b, origin);
                    p3(&mut b, normal);
                }
                FaceKind::Cylinder {
                    origin,
                    axis,
                    radius,
                } => {
                    b.push(2);
                    p3(&mut b, origin);
                    p3(&mut b, axis);
                    f32_(&mut b, radius);
                }
            }
        }
        u32_(&mut b, self.edges.len() as u32);
        for e in &self.edges {
            u32_(&mut b, e.len() as u32);
            for p in e {
                p3(&mut b, *p);
            }
        }
        if colored {
            for f in &self.faces {
                b.push(u8::from(f.color.is_some()));
                b.extend_from_slice(&f.color.unwrap_or_default());
            }
        }
        b
    }

    /// A model from its stored form; an error names what is wrong.
    pub fn decode(bytes: &[u8]) -> Result<Model, String> {
        let mut r = Reader { bytes, at: 0 };
        let magic = r.take(MAGIC.len())?;
        let colored = magic == MAGIC_COLORS;
        if !colored && magic != MAGIC {
            return Err("not a part model file".into());
        }
        let n = r.count(12)?;
        let positions = (0..n).map(|_| r.p3()).collect::<Result<Vec<_>, _>>()?;
        let n = r.count(12)?;
        let mut triangles = Vec::with_capacity(n);
        for _ in 0..n {
            let t = [r.u32()?, r.u32()?, r.u32()?];
            if t.iter().any(|i| *i as usize >= positions.len()) {
                return Err("a triangle refers to a missing point".into());
            }
            triangles.push(t);
        }
        let n = r.count(9)?;
        let mut faces = Vec::with_capacity(n);
        for _ in 0..n {
            let (first, count) = (r.u32()?, r.u32()?);
            if u64::from(first) + u64::from(count) > triangles.len() as u64 {
                return Err("a face refers to missing triangles".into());
            }
            let kind = match r.take(1)?[0] {
                0 => FaceKind::Other,
                1 => FaceKind::Plane {
                    origin: r.p3()?,
                    normal: r.p3()?,
                },
                2 => FaceKind::Cylinder {
                    origin: r.p3()?,
                    axis: r.p3()?,
                    radius: r.f32()?,
                },
                k => return Err(format!("unknown face kind {k}")),
            };
            faces.push(FaceGroup {
                first,
                count,
                kind,
                color: None,
            });
        }
        let n = r.count(4)?;
        let mut edges = Vec::with_capacity(n);
        for _ in 0..n {
            let m = r.count(12)?;
            edges.push((0..m).map(|_| r.p3()).collect::<Result<Vec<_>, _>>()?);
        }
        if colored {
            for f in &mut faces {
                let b = r.take(5)?;
                f.color = (b[0] != 0).then_some([b[1], b[2], b[3], b[4]]);
            }
        }
        if r.at != bytes.len() {
            return Err("trailing data after the model".into());
        }
        Ok(Model {
            positions,
            triangles,
            faces,
            edges,
        })
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len());
        let end = end.ok_or("the model file is cut short")?;
        let s = &self.bytes[self.at..end];
        self.at = end;
        Ok(s)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A count of items at least `min_size` bytes each: checked against what is left, so a
    /// corrupt count cannot ask for a huge allocation.
    fn count(&mut self, min_size: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min_size) > self.bytes.len() - self.at {
            return Err("the model file is cut short".into());
        }
        Ok(n)
    }

    fn f32(&mut self) -> Result<f64, String> {
        let b = self.take(4)?;
        Ok(f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])))
    }

    fn p3(&mut self) -> Result<Vec3, String> {
        Ok(v3(self.f32()?, self.f32()?, self.f32()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn a_profile_is_drawn_to_length_around_its_hole() {
        // MD-054: the volume by the divergence theorem is right only when every triangle
        // faces out.
        use crate::pt;
        let rect = |x: f64, y: f64, w: f64, h: f64| {
            vec![pt(x, y), pt(x, y + h), pt(x + w, y + h), pt(x + w, y)]
        };
        let m = Model::extrusion(
            &[rect(0.0, 0.0, 30.0, 10.0), rect(5.0, 2.0, 10.0, 4.0)],
            100.0,
        );
        let volume: f64 = m
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| m.positions[i as usize]);
                a.dot(b.cross(c)) / 6.0
            })
            .sum();
        assert!((volume - 26_000.0).abs() < 1e-6, "{volume}");
        assert_eq!(m.faces.len(), 2 + 8);
        assert_eq!(m.edges.len(), 8 + 4);
    }

    fn tetra() -> Model {
        Model {
            positions: vec![
                v3(0.0, 0.0, 0.0),
                v3(1.0, 0.0, 0.0),
                v3(0.0, 1.0, 0.0),
                v3(0.0, 0.0, 1.0),
            ],
            // Outward.
            triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
            faces: vec![
                FaceGroup {
                    first: 0,
                    count: 1,
                    kind: FaceKind::Plane {
                        origin: v3(0.0, 0.0, 0.0),
                        normal: v3(0.0, 0.0, -1.0),
                    },
                    color: None,
                },
                FaceGroup {
                    first: 1,
                    count: 3,
                    kind: FaceKind::Cylinder {
                        origin: v3(0.0, 0.0, 0.0),
                        axis: v3(0.0, 0.0, 1.0),
                        radius: 2.5,
                    },
                    color: None,
                },
            ],
            edges: vec![vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)]],
        }
    }

    #[test]
    fn models_round_trip_and_corrupt_files_are_refused() {
        let m = tetra();
        let bytes = m.encode();
        assert_eq!(Model::decode(&bytes).unwrap(), m);
        assert!(Model::decode(&bytes[..bytes.len() - 1]).is_err());
        // Colours are kept, and only models that have some are written the longer way.
        assert_eq!(&bytes[..8], MAGIC);
        let mut c = m.clone();
        c.faces[1].color = Some([10, 20, 30, 128]);
        let bytes = c.encode();
        assert_eq!(Model::decode(&bytes).unwrap(), c);
        assert!(Model::decode(&bytes[..bytes.len() - 1]).is_err());
        assert!(Model::decode(b"SZMODEL1\xff\xff\xff\xff").is_err());
        assert!(Model::decode(b"nonsense").is_err());
    }

    #[test]
    fn signed_volume_tells_inward_faces_and_flip_corrects_them() {
        let mut m = tetra();
        assert!((m.signed_volume() - 1.0 / 6.0).abs() < 1e-12);
        m.flip();
        assert!(m.signed_volume() < 0.0);
        assert_eq!(
            m.faces[0].kind,
            FaceKind::Plane {
                origin: v3(0.0, 0.0, 0.0),
                normal: v3(0.0, 0.0, 1.0)
            }
        );
    }

    #[test]
    fn rigid_transforms_compose_and_invert() {
        // A frame turned 90° about Z, moved to (10, 0, 0).
        let t = Rigid::from_frame(
            v3(10.0, 0.0, 0.0),
            v3(0.0, 1.0, 0.0),
            v3(-1.0, 0.0, 0.0),
            v3(0.0, 0.0, 1.0),
        );
        assert!(close(t.apply(v3(1.0, 0.0, 0.0)), v3(10.0, 1.0, 0.0)));
        let back = t.inverse().apply(t.apply(v3(3.0, -2.0, 5.0)));
        assert!(close(back, v3(3.0, -2.0, 5.0)));
        let twice = t.then_inner(&t);
        assert!(close(
            twice.apply(v3(1.0, 0.0, 0.0)),
            t.apply(t.apply(v3(1.0, 0.0, 0.0)))
        ));
        // Every branch of the quaternion construction: a half turn about X.
        let h = Rigid::from_frame(
            v3(0.0, 0.0, 0.0),
            v3(1.0, 0.0, 0.0),
            v3(0.0, -1.0, 0.0),
            v3(0.0, 0.0, -1.0),
        );
        assert!(close(h.apply(v3(0.0, 1.0, 1.0)), v3(0.0, -1.0, -1.0)));
    }

    #[test]
    fn cuboids_are_closed_outward_and_tagged() {
        let m = Model::cuboid(v3(0.0, 0.0, 0.0), v3(2.0, 3.0, 4.0));
        assert!((m.signed_volume() - 24.0).abs() < 1e-9);
        assert_eq!(m.faces.len(), 6);
        assert_eq!(m.edges.len(), 12);
        assert!(
            m.faces
                .iter()
                .all(|f| matches!(f.kind, FaceKind::Plane { .. }))
        );
    }

    #[test]
    fn appended_models_keep_their_faces() {
        let mut a = tetra();
        let b = tetra().transformed(&Rigid {
            translation: v3(5.0, 0.0, 0.0),
            rotation: Quat::IDENTITY,
        });
        a.append(&b);
        assert_eq!(a.positions.len(), 8);
        assert_eq!(a.triangles[4], [4, 6, 5]);
        assert_eq!(a.faces[2].first, 4);
        assert!(close(a.positions[5], v3(6.0, 0.0, 0.0)));
    }

    #[test]
    fn angles_about_the_axes_and_back() {
        for a in [
            [10.0, 20.0, 30.0],
            [-100.0, 45.0, 170.0],
            [0.0, 90.0, 25.0],
            [0.0, -90.0, 25.0],
        ] {
            let q = Quat::from_xyz(a);
            let back = Quat::from_xyz(q.to_xyz());
            for p in [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)] {
                assert!((q.rotate(p) - back.rotate(p)).length() < 1e-6, "{a:?}");
            }
        }
        let t = Quat::from_xyz([90.0, 0.0, 0.0]).rotate(v3(0.0, 1.0, 0.0));
        assert!((t - v3(0.0, 0.0, 1.0)).length() < 1e-9);
    }
}
