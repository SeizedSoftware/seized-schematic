//! Picking in 3D scenes (ADR-0235): what lies under a ray among placed part models. Faces,
//! edges, snap points and frames, each with the item it belongs to. Pure math, so every
//! command that works with the mouse is tested without a window.
//!
//! A ray comes from the camera ([`crate::view3d::Camera::ray`]). Reaches are in mm: the
//! caller turns its pixels into mm with the camera's scale.

use std::sync::Arc;

use crate::model3d::{FaceKind, Model, Rigid};
use crate::view3d::{Camera, Vec3, ray_box, v3};

/// How much nearer something may be before it hides a point or an edge (mm). Points lie on
/// the faces they belong to, and curved edges are chords.
const HIDING: f64 = 0.05;

/// The line of sight under a point of the screen; `dir` is a unit vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    pub fn at(&self, t: f64) -> Vec3 {
        self.origin + self.dir * t
    }

    /// How far along the ray `p` lies, and how far beside it.
    pub fn beside(&self, p: Vec3) -> (f64, f64) {
        let d = p - self.origin;
        let t = d.dot(self.dir);
        (t, (d - self.dir * t).length())
    }

    /// Where the ray meets the plane through `origin` with normal `normal`; none along it.
    pub fn on_plane(&self, origin: Vec3, normal: Vec3) -> Option<Vec3> {
        let across = self.dir.dot(normal);
        if across.abs() < 1e-9 {
            return None;
        }
        Some(self.at((origin - self.origin).dot(normal) / across))
    }

    /// The point of the segment `a` to `b` nearest the ray.
    pub fn nearest_on(&self, a: Vec3, b: Vec3) -> Vec3 {
        // Seen along the ray the segment is flat: its nearest point is found there.
        let flat = |v: Vec3| v - self.dir * v.dot(self.dir);
        let (d, from) = (flat(b - a), flat(self.origin - a));
        let l = d.dot(d);
        if l < 1e-18 {
            // The segment runs along the ray: its near end is the one seen.
            return if (a - self.origin).dot(self.dir) <= (b - self.origin).dot(self.dir) {
                a
            } else {
                b
            };
        }
        a + (b - a) * (from.dot(d) / l).clamp(0.0, 1.0)
    }
}

/// A part model placed in the scene as item `id`.
#[derive(Debug, Clone)]
pub struct Body<T> {
    pub id: T,
    pub model: Arc<Model>,
    pub at: Rigid,
    bounds: Option<(Vec3, Vec3)>,
}

impl<T> Body<T> {
    pub fn new(id: T, model: Arc<Model>, at: Rigid) -> Body<T> {
        let bounds = model.bounds();
        Body {
            id,
            model,
            at,
            bounds,
        }
    }

    /// The model's bounds in its own coordinates.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.bounds
    }

    /// The eight corners of its bounds in the scene.
    pub fn corners(&self) -> Option<[Vec3; 8]> {
        let (lo, hi) = self.bounds?;
        Some(std::array::from_fn(|k| {
            self.at.apply(v3(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            ))
        }))
    }

    /// The ray in the model's coordinates, when it comes within `reach` of its bounds.
    fn local(&self, ray: &Ray, reach: f64) -> Option<Ray> {
        let (lo, hi) = self.bounds?;
        let back = self.at.inverse();
        let r = Ray {
            origin: back.apply(ray.origin),
            dir: back.apply_direction(ray.dir),
        };
        let m = v3(reach, reach, reach);
        ray_box(r.origin, r.dir, lo - m, hi + m).map(|_| r)
    }

    /// The first triangle the ray meets: its distance and number.
    fn triangle(&self, ray: &Ray) -> Option<(f64, usize)> {
        let r = self.local(ray, 0.0)?;
        let mut best: Option<(f64, usize)> = None;
        for (k, tri) in self.model.triangles.iter().enumerate() {
            let corners = tri.map(|i| self.model.positions[i as usize]);
            if let Some(t) = crate::primitives::ray_triangle(r.origin, r.dir, corners)
                && best.is_none_or(|b| t < b.0)
            {
                best = Some((t, k));
            }
        }
        best
    }
}

/// A face under the ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceHit<T> {
    pub id: T,
    /// The face group of the model hit; none for a model without face tags.
    pub face: Option<usize>,
    pub point: Vec3,
    /// Out of the triangle hit.
    pub normal: Vec3,
    /// How far along the ray.
    pub distance: f64,
}

/// An edge under the ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeHit<T> {
    pub id: T,
    /// The straight piece hit.
    pub from: Vec3,
    pub to: Vec3,
    /// The point of it nearest the ray.
    pub point: Vec3,
}

/// What a snap point is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    /// The end of an edge: a corner.
    End,
    /// The middle of an edge.
    Middle,
    /// The centre of a round edge: of a hole.
    Centre,
    /// A point the caller adds: a mounting point, a grid crossing.
    Aid,
}

/// A point commands snap to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapPoint<T> {
    pub at: Vec3,
    pub kind: SnapKind,
    pub id: Option<T>,
}

/// The items of a scene that can be picked.
#[derive(Debug, Clone)]
pub struct Picker<T> {
    pub bodies: Vec<Body<T>>,
}

impl<T> Default for Picker<T> {
    fn default() -> Self {
        Picker { bodies: Vec::new() }
    }
}

impl<T: Copy + PartialEq> Picker<T> {
    pub fn body(&self, id: T) -> Option<&Body<T>> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// Every item the ray passes through, at its nearest face, the nearest item first.
    pub fn faces(&self, ray: &Ray) -> Vec<FaceHit<T>> {
        let mut hits: Vec<FaceHit<T>> = self
            .bodies
            .iter()
            .filter_map(|b| {
                let (distance, k) = b.triangle(ray)?;
                let [p, q, r] = b.model.triangles[k].map(|i| b.model.positions[i as usize]);
                Some(FaceHit {
                    id: b.id,
                    face: b.model.faces.iter().position(|f| {
                        (f.first as usize..(f.first + f.count) as usize).contains(&k)
                    }),
                    point: ray.at(distance),
                    normal: b.at.apply_direction((q - p).cross(r - p).normalized()),
                    distance,
                })
            })
            .collect();
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        hits
    }

    /// The face under the ray.
    pub fn face(&self, ray: &Ray) -> Option<FaceHit<T>> {
        self.faces(ray).into_iter().next()
    }

    /// Whether something lies in front of `p`, seen along `dir`.
    pub fn hidden(&self, p: Vec3, dir: Vec3) -> bool {
        // From in front of the whole scene, so that nothing lies behind the eye.
        let far = self
            .bodies
            .iter()
            .filter_map(Body::corners)
            .flatten()
            .map(|c| (p - c).dot(dir))
            .fold(0.0, f64::max)
            + 1.0;
        let ray = Ray {
            origin: p - dir * far,
            dir,
        };
        self.bodies
            .iter()
            .filter_map(|b| b.triangle(&ray))
            .any(|(t, _)| t < far - HIDING)
    }

    /// The edge seen nearest the ray, at most `reach` beside it.
    pub fn edge(&self, ray: &Ray, reach: f64) -> Option<EdgeHit<T>> {
        let mut near: Vec<(f64, EdgeHit<T>)> = Vec::new();
        for b in &self.bodies {
            let Some(r) = b.local(ray, reach) else {
                continue;
            };
            for e in &b.model.edges {
                for w in e.windows(2) {
                    let p = r.nearest_on(w[0], w[1]);
                    let (_, beside) = r.beside(p);
                    if beside <= reach {
                        near.push((
                            beside,
                            EdgeHit {
                                id: b.id,
                                from: b.at.apply(w[0]),
                                to: b.at.apply(w[1]),
                                point: b.at.apply(p),
                            },
                        ));
                    }
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter()
            .map(|(_, e)| e)
            .find(|e| !self.hidden(e.point, ray.dir))
    }

    /// The snap points of the items within `reach` of the ray, hidden ones too.
    pub fn snap_points(&self, ray: &Ray, reach: f64) -> Vec<SnapPoint<T>> {
        let mut out = Vec::new();
        for b in &self.bodies {
            if b.local(ray, reach).is_none() {
                continue;
            }
            for e in &b.model.edges {
                out.extend(edge_points(e).map(|(at, kind)| SnapPoint {
                    at: b.at.apply(at),
                    kind,
                    id: Some(b.id),
                }));
            }
        }
        out
    }

    /// The snap point seen nearest the ray, at most `reach` beside it: one of `aids`, else
    /// one of the items'. Aids win because they were put there to be hit.
    pub fn snap(&self, ray: &Ray, reach: f64, aids: &[SnapPoint<T>]) -> Option<SnapPoint<T>> {
        self.nearest(ray, reach, aids)
            .or_else(|| self.nearest(ray, reach, &self.snap_points(ray, reach)))
    }

    fn nearest(&self, ray: &Ray, reach: f64, points: &[SnapPoint<T>]) -> Option<SnapPoint<T>> {
        let mut near: Vec<(f64, f64, &SnapPoint<T>)> = points
            .iter()
            .filter_map(|p| {
                let (t, beside) = ray.beside(p.at);
                (beside <= reach).then_some((beside, t, p))
            })
            .collect();
        // Points in line with each other: the front one.
        near.sort_by(|a, b| {
            if (a.0 - b.0).abs() < 1e-6 {
                a.1.total_cmp(&b.1)
            } else {
                a.0.total_cmp(&b.0)
            }
        });
        near.into_iter()
            .find(|(_, _, p)| !self.hidden(p.at, ray.dir))
            .map(|(_, _, p)| *p)
    }

    /// The items in the frame between screen points `a` and `b` (pixels from the view's
    /// centre): those wholly in it, or with `touching` those it touches.
    pub fn framed(&self, camera: &Camera, a: (f64, f64), b: (f64, f64), touching: bool) -> Vec<T> {
        self.bodies
            .iter()
            .filter(|body| {
                let m = &body.model;
                body.corners().is_some_and(|corners| {
                    in_frame(&corners, camera, a, b)
                        || touching
                            && frame_touches(
                                m.triangles
                                    .iter()
                                    .map(|t| t.map(|i| body.at.apply(m.positions[i as usize]))),
                                camera,
                                a,
                                b,
                            )
                })
            })
            .map(|b| b.id)
            .collect()
    }
}

/// Whether all of `points` are in the frame between screen points `a` and `b`.
pub fn in_frame(points: &[Vec3], camera: &Camera, a: (f64, f64), b: (f64, f64)) -> bool {
    !points.is_empty()
        && points.iter().all(|p| {
            let (x, y) = camera.to_screen(*p);
            (a.0.min(b.0)..=a.0.max(b.0)).contains(&x) && (a.1.min(b.1)..=a.1.max(b.1)).contains(&y)
        })
}

/// Whether one of `triangles` meets the frame between screen points `a` and `b`.
pub fn frame_touches(
    mut triangles: impl Iterator<Item = [Vec3; 3]>,
    camera: &Camera,
    a: (f64, f64),
    b: (f64, f64),
) -> bool {
    let (lo, hi) = ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)));
    triangles.any(|t| triangle_meets(t.map(|p| camera.to_screen(p)), lo, hi))
}

/// The snap points of an edge: the ends and the middle of an open one, the centre of a round
/// closed one.
fn edge_points(e: &[Vec3]) -> impl Iterator<Item = (Vec3, SnapKind)> {
    let mut out = Vec::new();
    if let (Some(a), Some(b)) = (e.first(), e.last())
        && e.len() >= 2
    {
        if (*b - *a).length() > 1e-6 {
            out.push((*a, SnapKind::End));
            out.push((*b, SnapKind::End));
            out.push((middle(e), SnapKind::Middle));
        } else {
            let ring = &e[..e.len() - 1];
            let c = ring.iter().fold(Vec3::default(), |s, p| s + *p) * (1.0 / ring.len() as f64);
            let r = (*a - c).length();
            let round = ring.len() >= 6
                && ring
                    .iter()
                    .all(|p| ((*p - c).length() - r).abs() <= r * 1e-3);
            if round {
                out.push((c, SnapKind::Centre));
            } else {
                out.extend(ring.iter().map(|p| (*p, SnapKind::End)));
            }
        }
    }
    out.into_iter()
}

/// The point halfway along polyline `e`.
fn middle(e: &[Vec3]) -> Vec3 {
    let length = |w: &[Vec3]| (w[1] - w[0]).length();
    let mut left = e.windows(2).map(length).sum::<f64>() / 2.0;
    for w in e.windows(2) {
        let l = length(w);
        if left <= l && l > 0.0 {
            return w[0] + (w[1] - w[0]) * (left / l);
        }
        left -= l;
    }
    e[0]
}

/// Whether a flat triangle and the box `lo..hi` share a point: no axis separates them.
fn triangle_meets(t: [(f64, f64); 3], lo: (f64, f64), hi: (f64, f64)) -> bool {
    let corners = [lo, (hi.0, lo.1), hi, (lo.0, hi.1)];
    let mut axes = vec![(1.0, 0.0), (0.0, 1.0)];
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        axes.push((a.1 - b.1, b.0 - a.0));
    }
    let span = |ps: &[(f64, f64)], n: (f64, f64)| {
        ps.iter()
            .map(|p| p.0 * n.0 + p.1 * n.1)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), d| {
                (l.min(d), h.max(d))
            })
    };
    axes.into_iter().all(|n| {
        let (a, b) = (span(&t, n), span(&corners, n));
        a.0 <= b.1 && b.0 <= a.1
    })
}

/// The outline of face group `face` of `model`, for highlighting: the triangle sides only
/// one of its triangles has.
pub fn face_outline(model: &Model, face: usize) -> Vec<(Vec3, Vec3)> {
    let Some(f) = model.faces.get(face) else {
        return Vec::new();
    };
    // By position: a tessellation may repeat a corner for each triangle.
    let key = |p: Vec3| [p.x, p.y, p.z].map(|c| (c * 1e4).round() as i64);
    let mut sides: Vec<(Vec3, Vec3)> = Vec::new();
    let mut seen: std::collections::HashMap<_, usize> = Default::default();
    for t in &model.triangles[f.first as usize..(f.first + f.count) as usize] {
        let c = t.map(|i| model.positions[i as usize]);
        for k in 0..3 {
            let (a, b) = (c[k], c[(k + 1) % 3]);
            let side = (key(a).min(key(b)), key(a).max(key(b)));
            *seen.entry(side).or_default() += 1;
            sides.push((a, b));
        }
    }
    sides.retain(|(a, b)| seen[&(key(*a).min(key(*b)), key(*a).max(key(*b)))] == 1);
    sides
}

/// The faces of `model` in the plane of its face `face`, that one included; none when it is
/// not flat.
pub fn coplanar(model: &Model, face: usize) -> Vec<usize> {
    let plane = |k: usize| match model.faces.get(k).map(|f| f.kind) {
        Some(FaceKind::Plane { origin, normal }) => {
            let n = normal.normalized();
            Some((n, origin.dot(n)))
        }
        _ => None,
    };
    let Some((n, d)) = plane(face) else {
        return Vec::new();
    };
    let aligned = 0.1f64.to_radians().cos();
    (0..model.faces.len())
        .filter(|k| plane(*k).is_some_and(|(m, e)| m.dot(n) >= aligned && (d - e).abs() <= 0.01))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model3d::{FaceGroup, Quat};
    use crate::view3d::Viewpoint;

    fn at(x: f64, y: f64, z: f64) -> Rigid {
        Rigid {
            translation: v3(x, y, z),
            rotation: Quat::IDENTITY,
        }
    }

    /// A plate of 100 × 100 × 10 with a block of 20 × 20 × 30 on it.
    fn scene() -> Picker<u32> {
        let cuboid = |x, y, z| Arc::new(Model::cuboid(v3(0.0, 0.0, 0.0), v3(x, y, z)));
        Picker {
            bodies: vec![
                Body::new(1, cuboid(100.0, 100.0, 10.0), at(0.0, 0.0, 0.0)),
                Body::new(2, cuboid(20.0, 20.0, 30.0), at(40.0, 40.0, 10.0)),
            ],
        }
    }

    fn down(x: f64, y: f64) -> Ray {
        Ray {
            origin: v3(x, y, 500.0),
            dir: v3(0.0, 0.0, -1.0),
        }
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-6
    }

    #[test]
    fn the_nearest_face_is_hit_with_its_normal_and_all_items_are_listed() {
        let s = scene();
        let hits = s.faces(&down(50.0, 45.0));
        assert_eq!(hits.iter().map(|h| h.id).collect::<Vec<_>>(), [2, 1]);
        assert!(close(hits[0].point, v3(50.0, 45.0, 40.0)));
        assert!(close(hits[0].normal, v3(0.0, 0.0, 1.0)));
        assert_eq!(hits[0].face, Some(1), "the top of a cuboid");
        assert_eq!(s.face(&down(10.0, 10.0)).unwrap().id, 1);
        assert_eq!(s.face(&down(-1.0, 10.0)), None);
        // A turned item is hit where it stands.
        let turned = Picker {
            bodies: vec![Body::new(
                7,
                Arc::new(Model::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 100.0, 1.0))),
                Rigid {
                    translation: v3(0.0, 0.0, 0.0),
                    rotation: Quat::axis_angle(v3(0.0, 0.0, 1.0), -90.0),
                },
            )],
        };
        assert!(turned.face(&down(90.0, -5.0)).is_some());
        assert!(turned.face(&down(5.0, 90.0)).is_none());
    }

    #[test]
    fn edges_and_points_are_found_within_reach_and_only_where_they_are_seen() {
        let s = scene();
        let e = s.edge(&down(30.0, 1.5), 3.0).unwrap();
        assert_eq!(e.id, 1);
        assert!(close(e.point, v3(30.0, 0.0, 10.0)), "{e:?}");
        assert_eq!(s.edge(&down(30.0, 5.0), 3.0), None);
        let p = s.snap(&down(1.0, 1.0), 3.0, &[]).unwrap();
        assert_eq!((p.id, p.kind), (Some(1), SnapKind::End));
        assert!(close(p.at, v3(0.0, 0.0, 10.0)), "the front of two in line");
        let p = s.snap(&down(50.0, 1.0), 3.0, &[]).unwrap();
        assert_eq!(p.kind, SnapKind::Middle);
        // From below, the block's corners are behind the plate.
        let up = Ray {
            origin: v3(40.0, 40.0, -500.0),
            dir: v3(0.0, 0.0, 1.0),
        };
        assert_eq!(s.snap(&up, 3.0, &[]), None);
        assert!(s.hidden(v3(40.0, 40.0, 10.0), up.dir));
        assert!(!s.hidden(v3(40.0, 40.0, 40.0), v3(0.0, 0.0, -1.0)));
    }

    #[test]
    fn an_aid_is_taken_before_a_corner_and_a_hole_by_its_centre() {
        let s = scene();
        let aid = SnapPoint {
            at: v3(3.0, 0.0, 10.0),
            kind: SnapKind::Aid,
            id: None,
        };
        let r = down(0.5, 0.0);
        assert_eq!(s.snap(&r, 3.0, &[aid]).unwrap().kind, SnapKind::Aid);
        assert_eq!(s.snap(&r, 2.0, &[aid]).unwrap().kind, SnapKind::End);
        let ring: Vec<Vec3> = (0..=24)
            .map(|k| {
                let a = f64::from(k % 24) * 15f64.to_radians();
                v3(5.0 + 2.0 * a.cos(), 7.0 + 2.0 * a.sin(), 0.0)
            })
            .collect();
        let points: Vec<_> = edge_points(&ring).collect();
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].1, SnapKind::Centre);
        assert!(close(points[0].0, v3(5.0, 7.0, 0.0)));
    }

    #[test]
    fn a_frame_takes_what_is_in_it_or_what_it_touches() {
        let s = scene();
        let camera = Camera {
            target: v3(50.0, 50.0, 0.0),
            view: Viewpoint::Top.view(),
            scale: 1.0,
            ..Camera::default()
        };
        let framed = |a, b, touching| s.framed(&camera, a, b, touching);
        assert_eq!(framed((-15.0, -15.0), (15.0, 15.0), false), [2]);
        assert_eq!(framed((15.0, 15.0), (-15.0, -15.0), true), [1, 2]);
        assert_eq!(framed((20.0, 20.0), (30.0, 30.0), true), [1]);
        assert!(framed((60.0, 60.0), (80.0, 80.0), true).is_empty());
    }

    #[test]
    fn a_ray_meets_planes_and_segments() {
        let r = down(3.0, 4.0);
        let p = r.on_plane(v3(0.0, 0.0, 7.0), v3(0.0, 0.0, 1.0)).unwrap();
        assert!(close(p, v3(3.0, 4.0, 7.0)));
        assert_eq!(r.on_plane(v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)), None);
        let n = r.nearest_on(v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 5.0));
        assert!(close(n, v3(3.0, 0.0, 1.5)));
        let n = r.nearest_on(v3(3.0, 0.0, 0.0), v3(3.0, 0.0, 9.0));
        assert!(close(n, v3(3.0, 0.0, 9.0)), "the end nearer the eye");
    }

    #[test]
    fn a_face_is_outlined_without_its_inner_sides_and_finds_its_plane() {
        let mut m = Model::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 5.0));
        assert_eq!(face_outline(&m, 1).len(), 4);
        assert_eq!(coplanar(&m, 1), [1]);
        m.append(&Model::cuboid(v3(20.0, 0.0, 0.0), v3(30.0, 10.0, 5.0)));
        assert_eq!(coplanar(&m, 1), [1, 7]);
        m.faces.push(FaceGroup {
            first: 0,
            count: 1,
            kind: FaceKind::Other,
            color: None,
        });
        assert!(coplanar(&m, 12).is_empty());
    }
}
