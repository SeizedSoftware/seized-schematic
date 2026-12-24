//! The parametric solids of library part windows (ADR-0160; spec HLIB-040 … HLIB-045): their
//! tessellation about the origin (axes along +Z), rigid transforms with a uniform scale, ray
//! picking against triangles, the wire render mode's edges, and the numeric keypad's
//! standard views.

use serde::{Deserialize, Serialize};

use crate::model3d::Quat;
use crate::view3d::{Mesh, Vec3, Viewpoint, v3};

/// A solid and its parameters, mm (HLIB-048, HLIB-049).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Primitive {
    /// Centred on the origin.
    Cuboid {
        dx: f64,
        dy: f64,
        dz: f64,
    },
    /// From z = 0 to `h`.
    Cylinder {
        r: f64,
        h: f64,
    },
    /// Base radius `r1` at z = 0, top radius `r2` at `h`.
    Cone {
        r1: f64,
        r2: f64,
        h: f64,
    },
    /// A hollow cylinder.
    Tube {
        inner: f64,
        outer: f64,
        h: f64,
    },
    /// In the XY plane.
    Torus {
        major: f64,
        minor: f64,
    },
    Sphere {
        r: f64,
    },
    /// A prism: the closed polygon `base` in the XY plane, from z = 0 to `h`.
    Extrusion {
        base: Vec<[f64; 2]>,
        h: f64,
    },
    /// The closed polygon `base` in the XY plane turned about the Y axis by `angle` degrees,
    /// towards −Z.
    Revolution {
        base: Vec<[f64; 2]>,
        angle: f64,
    },
}

/// Segments round a circle.
const SEGMENTS: usize = 32;

fn ring(r: f64, z: f64) -> Vec<Vec3> {
    (0..SEGMENTS)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / SEGMENTS as f64;
            v3(r * a.cos(), r * a.sin(), z)
        })
        .collect()
}

/// Adds the side between rings `a` and `b` (same length) to `m`; `outward` flips the winding.
fn side(m: &mut Mesh, a: &[Vec3], b: &[Vec3], outward: bool) {
    let base = m.positions.len() as u32;
    m.positions.extend_from_slice(a);
    m.positions.extend_from_slice(b);
    let n = a.len() as u32;
    for k in 0..n {
        let (i, j) = (k, (k + 1) % n);
        let t1 = [base + i, base + j, base + n + j];
        let t2 = [base + i, base + n + j, base + n + i];
        if outward {
            m.triangles.push(t1);
            m.triangles.push(t2);
        } else {
            m.triangles.push([t1[0], t1[2], t1[1]]);
            m.triangles.push([t2[0], t2[2], t2[1]]);
        }
    }
}

/// Adds a disc (a fan round `c`) of ring `r` to `m`, facing +Z when `up`.
fn disc(m: &mut Mesh, r: &[Vec3], c: Vec3, up: bool) {
    let base = m.positions.len() as u32;
    m.positions.push(c);
    m.positions.extend_from_slice(r);
    let n = r.len() as u32;
    for k in 0..n {
        let (i, j) = (base + 1 + k, base + 1 + (k + 1) % n);
        m.triangles
            .push(if up { [base, i, j] } else { [base, j, i] });
    }
}

impl Primitive {
    /// The solid's triangles about the origin.
    pub fn mesh(&self, color: [f32; 4]) -> Mesh {
        let mut m = Mesh {
            color,
            ..Mesh::default()
        };
        match *self {
            Primitive::Extrusion { ref base, h } => return extrusion_mesh(base, h, color),
            Primitive::Revolution { ref base, angle } => {
                return revolution_mesh(base, angle, color);
            }
            Primitive::Cuboid { dx, dy, dz } => {
                return Mesh::cuboid(
                    v3(-dx / 2.0, -dy / 2.0, -dz / 2.0),
                    v3(dx / 2.0, dy / 2.0, dz / 2.0),
                    color,
                );
            }
            Primitive::Cylinder { r, h } => {
                let (a, b) = (ring(r, 0.0), ring(r, h));
                side(&mut m, &a, &b, true);
                disc(&mut m, &a, v3(0.0, 0.0, 0.0), false);
                disc(&mut m, &b, v3(0.0, 0.0, h), true);
            }
            Primitive::Cone { r1, r2, h } => {
                let (a, b) = (ring(r1, 0.0), ring(r2, h));
                side(&mut m, &a, &b, true);
                disc(&mut m, &a, v3(0.0, 0.0, 0.0), false);
                if r2 > 0.0 {
                    disc(&mut m, &b, v3(0.0, 0.0, h), true);
                }
            }
            Primitive::Tube { inner, outer, h } => {
                let (oa, ob) = (ring(outer, 0.0), ring(outer, h));
                let (ia, ib) = (ring(inner, 0.0), ring(inner, h));
                side(&mut m, &oa, &ob, true);
                side(&mut m, &ia, &ib, false);
                // The two annuli.
                side(&mut m, &ib, &ob, true);
                side(&mut m, &oa, &ia, true);
            }
            Primitive::Torus { major, minor } => {
                let rings: Vec<Vec<Vec3>> = (0..SEGMENTS)
                    .map(|k| {
                        let a = std::f64::consts::TAU * k as f64 / SEGMENTS as f64;
                        (0..SEGMENTS)
                            .map(|j| {
                                let b = std::f64::consts::TAU * j as f64 / SEGMENTS as f64;
                                let rr = major + minor * b.cos();
                                v3(rr * a.cos(), rr * a.sin(), minor * b.sin())
                            })
                            .collect()
                    })
                    .collect();
                for k in 0..SEGMENTS {
                    side(&mut m, &rings[k], &rings[(k + 1) % SEGMENTS], false);
                }
            }
            Primitive::Sphere { r } => {
                let lat = SEGMENTS / 2;
                let rings: Vec<Vec<Vec3>> = (0..=lat)
                    .map(|k| {
                        let t = std::f64::consts::PI * k as f64 / lat as f64;
                        ring(r * t.sin(), -r * t.cos())
                    })
                    .collect();
                for k in 0..lat {
                    side(&mut m, &rings[k], &rings[k + 1], true);
                }
            }
        }
        m
    }

    /// The parameters by name, for the properties panel (HLIB-045).
    pub fn params(&self) -> Vec<(&'static str, f64)> {
        match *self {
            Primitive::Cuboid { dx, dy, dz } => vec![("Length", dx), ("Width", dy), ("Height", dz)],
            Primitive::Cylinder { r, h } => vec![("Radius", r), ("Height", h)],
            Primitive::Cone { r1, r2, h } => {
                vec![("Base radius", r1), ("Top radius", r2), ("Height", h)]
            }
            Primitive::Tube { inner, outer, h } => {
                vec![
                    ("Inner radius", inner),
                    ("Outer radius", outer),
                    ("Height", h),
                ]
            }
            Primitive::Torus { major, minor } => {
                vec![("Major radius", major), ("Minor radius", minor)]
            }
            Primitive::Sphere { r } => vec![("Radius", r)],
            Primitive::Extrusion { h, .. } => vec![("Height", h)],
            Primitive::Revolution { angle, .. } => vec![("Angle", angle)],
        }
    }

    /// The primitive with parameter `k` (in [`Primitive::params`] order) set to `v`; refused
    /// when it no longer describes a solid.
    pub fn with(&self, k: usize, v: f64) -> Result<Primitive, String> {
        let mut p: Vec<f64> = self.params().iter().map(|x| x.1).collect();
        *p.get_mut(k).ok_or("No such parameter")? = v;
        let out = match *self {
            Primitive::Cuboid { .. } => Primitive::Cuboid {
                dx: p[0],
                dy: p[1],
                dz: p[2],
            },
            Primitive::Cylinder { .. } => Primitive::Cylinder { r: p[0], h: p[1] },
            Primitive::Cone { .. } => Primitive::Cone {
                r1: p[0],
                r2: p[1],
                h: p[2],
            },
            Primitive::Tube { .. } => Primitive::Tube {
                inner: p[0],
                outer: p[1],
                h: p[2],
            },
            Primitive::Torus { .. } => Primitive::Torus {
                major: p[0],
                minor: p[1],
            },
            Primitive::Sphere { .. } => Primitive::Sphere { r: p[0] },
            Primitive::Extrusion { ref base, .. } => Primitive::Extrusion {
                base: base.clone(),
                h: p[0],
            },
            Primitive::Revolution { ref base, .. } => Primitive::Revolution {
                base: base.clone(),
                angle: p[0],
            },
        };
        out.check()?;
        Ok(out)
    }

    /// Whether the parameters describe a solid.
    pub fn check(&self) -> Result<(), String> {
        let ok = match *self {
            Primitive::Cuboid { dx, dy, dz } => dx > 0.0 && dy > 0.0 && dz > 0.0,
            Primitive::Cylinder { r, h } => r > 0.0 && h > 0.0,
            Primitive::Cone { r1, r2, h } => r1 > 0.0 && r2 >= 0.0 && h > 0.0,
            Primitive::Tube { inner, outer, h } => inner > 0.0 && outer > inner && h > 0.0,
            Primitive::Torus { major, minor } => minor > 0.0 && major > minor,
            Primitive::Sphere { r } => r > 0.0,
            Primitive::Extrusion { ref base, h } => h > 0.0 && profile_ok(base),
            Primitive::Revolution { ref base, angle } => {
                angle > 0.0 && angle <= 360.0 && profile_ok(base)
            }
        };
        if ok {
            Ok(())
        } else {
            Err("The dimensions do not describe a solid".into())
        }
    }
}

/// Twice the signed area of closed polygon `p` (positive counter-clockwise).
fn area2(p: &[[f64; 2]]) -> f64 {
    (0..p.len())
        .map(|k| {
            let (a, b) = (p[k], p[(k + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// Whether a profile is a polygon with an area.
fn profile_ok(p: &[[f64; 2]]) -> bool {
    p.len() >= 3 && area2(p).abs() > 1e-12 && p.iter().flatten().all(|c| c.is_finite())
}

/// Polygon `p`'s triangles by ear clipping, counter-clockwise; a simple polygon is
/// assumed (a self-intersecting one still yields triangles, not a crash).
fn triangulate(p: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let ccw = area2(p) > 0.0;
    let mut idx: Vec<usize> = (0..p.len()).collect();
    if !ccw {
        idx.reverse();
    }
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let inside = |q: [f64; 2], a, b, c| {
        cross(a, b, q) >= 0.0 && cross(b, c, q) >= 0.0 && cross(c, a, q) >= 0.0
    };
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < p.len() * p.len() {
        guard += 1;
        let n = idx.len();
        let ear = (0..n).find(|&k| {
            let (i, j, l) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            cross(p[i], p[j], p[l]) > 0.0
                && !idx
                    .iter()
                    .filter(|&&m| m != i && m != j && m != l)
                    .any(|&m| inside(p[m], p[i], p[j], p[l]))
        });
        // No ear: degenerate input; clip the first corner anyway.
        let k = ear.unwrap_or(0);
        out.push([idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]]);
        idx.remove(k);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// The prism of an extrusion (HLIB-049).
fn extrusion_mesh(base: &[[f64; 2]], h: f64, color: [f32; 4]) -> Mesh {
    let mut m = Mesh {
        color,
        ..Mesh::default()
    };
    let ring = |z: f64| -> Vec<Vec3> { base.iter().map(|p| v3(p[0], p[1], z)).collect() };
    let (a, b) = (ring(0.0), ring(h));
    side(&mut m, &a, &b, area2(base) > 0.0);
    let n = base.len() as u32;
    m.positions.extend(a);
    m.positions.extend(b);
    let (lo, hi) = (
        m.positions.len() as u32 - 2 * n,
        m.positions.len() as u32 - n,
    );
    for [i, j, k] in triangulate(base) {
        let [i, j, k] = [i, j, k].map(|x| x as u32);
        m.triangles.push([lo + i, lo + k, lo + j]);
        m.triangles.push([hi + i, hi + j, hi + k]);
    }
    m
}

/// The solid of a revolved extrusion (HLIB-049): the profile swept about Y, capped at both
/// ends unless it turns all the way round.
fn revolution_mesh(base: &[[f64; 2]], angle: f64, color: [f32; 4]) -> Mesh {
    let mut m = Mesh {
        color,
        ..Mesh::default()
    };
    let steps = ((SEGMENTS as f64 * angle / 360.0).ceil() as usize).max(1);
    let at = |k: usize| -> Vec<Vec3> {
        let a = (angle * k as f64 / steps as f64).to_radians();
        base.iter()
            .map(|p| v3(p[0] * a.cos(), p[1], -p[0] * a.sin()))
            .collect()
    };
    let rings: Vec<Vec<Vec3>> = (0..=steps).map(at).collect();
    // Each profile edge sweeps a strip between consecutive angles.
    let n = base.len();
    let outward = area2(base) < 0.0;
    for w in rings.windows(2) {
        for e in 0..n {
            let f = (e + 1) % n;
            let ix = m.positions.len() as u32;
            m.positions
                .extend_from_slice(&[w[0][e], w[0][f], w[1][f], w[1][e]]);
            let (t1, t2) = ([ix, ix + 1, ix + 2], [ix, ix + 2, ix + 3]);
            if outward {
                m.triangles.extend([t1, t2]);
            } else {
                m.triangles
                    .extend([[t1[0], t1[2], t1[1]], [t2[0], t2[2], t2[1]]]);
            }
        }
    }
    if angle < 360.0 {
        for (k, flip) in [(0, true), (steps, false)] {
            let base_ix = m.positions.len() as u32;
            m.positions.extend(&rings[k]);
            for [i, j, l] in triangulate(base) {
                let [i, j, l] = [i, j, l].map(|x| base_ix + x as u32);
                m.triangles.push(if flip { [i, l, j] } else { [i, j, l] });
            }
        }
    }
    m
}

/// A rigid transform with a uniform scale (ADR-0160): scale, then rotate by `q`, then
/// translate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub t: Vec3,
    pub q: Quat,
    pub scale: f64,
}

impl Default for Placement {
    fn default() -> Self {
        Placement {
            t: v3(0.0, 0.0, 0.0),
            q: Quat::IDENTITY,
            scale: 1.0,
        }
    }
}

impl Placement {
    pub fn apply(&self, p: Vec3) -> Vec3 {
        self.q.rotate(p * self.scale) + self.t
    }

    /// `self` after `other`: the placement applying `other`, then `self`.
    pub fn compose(&self, other: &Placement) -> Placement {
        Placement {
            t: self.apply(other.t),
            q: (self.q * other.q).normalized(),
            scale: self.scale * other.scale,
        }
    }

    /// The placement undoing `self`.
    pub fn inverse(&self) -> Placement {
        let q = self.q.conjugate();
        let s = 1.0 / self.scale;
        Placement {
            t: q.rotate(self.t) * -s,
            q,
            scale: s,
        }
    }

    /// The mesh placed.
    pub fn mesh(&self, m: &Mesh) -> Mesh {
        Mesh {
            positions: m.positions.iter().map(|p| self.apply(*p)).collect(),
            triangles: m.triangles.clone(),
            color: m.color,
            vertex_colors: m.vertex_colors.clone(),
            surface: m.surface.clone().map(|s| crate::texture::Surface {
                frame: s.frame.compose(&self.inverse()),
                ..s
            }),
        }
    }
}

/// The ray parameter at which `origin + t·dir` first meets `m`'s triangles.
pub fn ray_mesh(origin: Vec3, dir: Vec3, m: &Mesh) -> Option<f64> {
    ray_hit(origin, dir, m).map(|h| h.0)
}

/// [`ray_mesh`] with the triangle hit, for picking surfaces (HLIB-043, HLIB-044).
pub fn ray_hit(origin: Vec3, dir: Vec3, m: &Mesh) -> Option<(f64, [u32; 3])> {
    let mut best: Option<(f64, [u32; 3])> = None;
    for tri in &m.triangles {
        let corners = tri.map(|k| m.positions[k as usize]);
        if let Some(t) = ray_triangle(origin, dir, corners)
            && best.is_none_or(|b| t < b.0)
        {
            best = Some((t, *tri));
        }
    }
    best
}

/// How far segment `p` to `q` stays from a triangle; 0 where it goes through it.
pub fn segment_triangle_distance(p: Vec3, q: Vec3, [a, b, c]: [Vec3; 3]) -> f64 {
    if ray_triangle(p, q - p, [a, b, c]).is_some_and(|t| t <= 1.0) {
        return 0.0;
    }
    // Else an end over the triangle's face or one of its edges is nearest.
    let n = (b - a).cross(c - a);
    let face = [p, q].into_iter().filter_map(|x| {
        let len = n.length();
        if len < 1e-12 {
            return None;
        }
        let over = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|(s, e)| (*e - *s).cross(x - *s).dot(n) >= 0.0);
        over.then(|| ((x - a).dot(n) / len).abs())
    });
    let edges = [(a, b), (b, c), (c, a)]
        .into_iter()
        .map(|(s, e)| segment_distance(p, q, s, e));
    face.chain(edges).fold(f64::INFINITY, f64::min)
}

/// How far segments `p` to `q` and `s` to `e` stay from each other.
fn segment_distance(p: Vec3, q: Vec3, s: Vec3, e: Vec3) -> f64 {
    let (d1, d2, r) = (q - p, e - s, p - s);
    let (a, b, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (c, m) = (d1.dot(r), d1.dot(d2));
    let det = a * b - m * m;
    // Along the first the nearest point of the two lines, then along the second the point
    // nearest to it, then the first again where that left the second segment.
    let mut t = if det > 1e-12 {
        ((m * f - c * b) / det).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut u = if b > 1e-12 { (m * t + f) / b } else { 0.0 };
    if !(0.0..=1.0).contains(&u) || b <= 1e-12 {
        u = u.clamp(0.0, 1.0);
        t = if a > 1e-12 {
            ((m * u - c) / a).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    ((p + d1 * t) - (s + d2 * u)).length()
}

/// The parameter `t ≥ 0` at which a ray meets a triangle (Möller–Trumbore), from either side.
pub fn ray_triangle(origin: Vec3, dir: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t >= 0.0).then_some(t)
}

/// The wire render mode (HLIB-056): each triangle edge as a thin tube of `radius`.
pub fn wire(m: &Mesh, radius: f64) -> Mesh {
    let mut out = Mesh {
        color: m.color,
        ..Mesh::default()
    };
    let mut seen = std::collections::BTreeSet::new();
    for tri in &m.triangles {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            if !seen.insert((a.min(b), a.max(b))) {
                continue;
            }
            let t = Mesh::tube(
                &[m.positions[a as usize], m.positions[b as usize]],
                radius,
                4,
                m.color,
            );
            let base = out.positions.len() as u32;
            out.positions.extend(t.positions);
            out.triangles
                .extend(t.triangles.iter().map(|x| x.map(|k| k + base)));
        }
    }
    out
}

/// The numeric keypad's standard views (HLIB-056): 7 top, 1 front, 3 right, with Ctrl the
/// opposite side; 0 the isometric home.
pub fn keypad_view(digit: u8, ctrl: bool) -> Option<Viewpoint> {
    Some(match (digit, ctrl) {
        (7, false) => Viewpoint::Top,
        (7, true) => Viewpoint::Bottom,
        (1, false) => Viewpoint::Front,
        (1, true) => Viewpoint::Rear,
        (3, false) => Viewpoint::Right,
        (3, true) => Viewpoint::Left,
        (0, _) => Viewpoint::SouthWest,
        _ => return None,
    })
}

/// A measuring chain's link lengths and total (HLIB-042).
pub fn chain(points: &[Vec3]) -> (Vec<f64>, f64) {
    let links: Vec<f64> = points.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let total = links.iter().sum();
    (links, total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view3d::{View, cube_view, nearest_cube_view};

    #[test]
    fn primitives_are_closed_where_they_should_be_and_pick_by_ray() {
        for p in [
            Primitive::Cuboid {
                dx: 10.0,
                dy: 4.0,
                dz: 2.0,
            },
            Primitive::Cylinder { r: 3.0, h: 5.0 },
            Primitive::Cone {
                r1: 3.0,
                r2: 1.0,
                h: 5.0,
            },
            Primitive::Tube {
                inner: 2.0,
                outer: 3.0,
                h: 5.0,
            },
            Primitive::Torus {
                major: 5.0,
                minor: 1.0,
            },
            Primitive::Sphere { r: 2.0 },
        ] {
            assert!(p.check().is_ok());
            let m = p.mesh([1.0; 4]);
            assert!(!m.triangles.is_empty());
            // A ray down the Z axis from above meets every solid but the tube and torus
            // (hollow at the axis).
            let hit = ray_mesh(v3(0.0, 0.0, 100.0), v3(0.0, 0.0, -1.0), &m);
            let hollow = matches!(p, Primitive::Tube { .. } | Primitive::Torus { .. });
            assert_eq!(hit.is_some(), !hollow, "{p:?}");
        }
        // T10.20's AC in advance: a tube with inner radius 2 and outer radius 3.
        let t = Primitive::Tube {
            inner: 2.0,
            outer: 3.0,
            h: 5.0,
        };
        assert_eq!(
            t.params()[..2],
            [("Inner radius", 2.0), ("Outer radius", 3.0)]
        );
        assert!(t.with(0, 4.0).is_err());
    }

    #[test]
    fn a_placement_scales_what_it_places() {
        let s = Placement {
            scale: 2.0,
            ..Placement::default()
        };
        assert!((s.apply(v3(1.0, 0.0, 0.0)) - v3(2.0, 0.0, 0.0)).length() < 1e-12);
    }

    #[test]
    fn views_wire_and_measuring() {
        // T10.19 AC: numpad 7 is the top view; Shift+click on the top face is exactly it.
        assert_eq!(keypad_view(7, false), Some(Viewpoint::Top));
        assert_eq!(cube_view([0, 0, 1]), Some(Viewpoint::Top.view()));
        let tilted = View {
            azimuth: 10.0,
            elevation: 80.0,
            roll: 0.0,
        };
        assert_ne!(nearest_cube_view(tilted, [0, 0, 1]), Some(tilted));
        let w = wire(
            &Primitive::Cuboid {
                dx: 1.0,
                dy: 1.0,
                dz: 1.0,
            }
            .mesh([1.0; 4]),
            0.01,
        );
        assert!(!w.triangles.is_empty());
        // T10.19 AC: three measured links show their total.
        let (links, total) = chain(&[
            v3(0.0, 0.0, 0.0),
            v3(3.0, 0.0, 0.0),
            v3(3.0, 4.0, 0.0),
            v3(3.0, 4.0, 5.0),
        ]);
        assert_eq!(links, vec![3.0, 4.0, 5.0]);
        assert_eq!(total, 12.0);
    }

    #[test]
    fn a_segment_near_a_triangle() {
        let t = [v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(0.0, 10.0, 0.0)];
        let d = |p, q| segment_triangle_distance(p, q, t);
        assert_eq!(d(v3(2.0, 2.0, -5.0), v3(2.0, 2.0, 5.0)), 0.0);
        // Above its face, beside an edge, before it.
        assert!((d(v3(2.0, 2.0, 3.0), v3(2.0, 2.0, 9.0)) - 3.0).abs() < 1e-9);
        assert!((d(v3(-5.0, -4.0, 0.0), v3(15.0, -4.0, 0.0)) - 4.0).abs() < 1e-9);
        assert!((d(v3(2.0, 2.0, 1.0), v3(3.0, 3.0, 1.0)) - 1.0).abs() < 1e-9);
        assert!((d(v3(-3.0, 1.0, -4.0), v3(-3.0, 1.0, 4.0)) - 3.0).abs() < 1e-9);
    }
}
