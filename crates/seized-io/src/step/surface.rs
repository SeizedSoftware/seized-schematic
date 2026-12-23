//! The surfaces of STEP geometry (ISO 10303-42): evaluated, projected onto and measured for
//! their curvature (ADR-0244). Everything is in mm and radians.

use std::f64::consts::{FRAC_PI_2, TAU};

use seized_geom::view3d::{Vec3, v3};

use super::curve::{
    Curve, Frame, Homogeneous, Knots, add_scaled, angle_step, near, nearest_1d, project,
    project_derivative,
};

/// A point in a surface's parameters.
pub type Uv = [f64; 2];

#[derive(Debug, Clone, PartialEq)]
pub enum Surface {
    Plane(Frame),
    Cylinder {
        f: Frame,
        r: f64,
    },
    /// Radius `r` at the frame's origin, growing by `slope` per mm of height.
    Cone {
        f: Frame,
        r: f64,
        slope: f64,
    },
    Sphere {
        f: Frame,
        r: f64,
    },
    Torus {
        f: Frame,
        major: f64,
        minor: f64,
    },
    Nurbs(Box<Nurbs>),
    Extrusion {
        curve: Curve,
        d: Vec3,
    },
    /// `curve` turned by u about the axis `f.z` through `f.o`.
    Revolution {
        curve: Curve,
        f: Frame,
    },
    Offset {
        basis: Box<Surface>,
        d: f64,
    },
}

/// A point the surface shrinks to at `t` along `axis`; the other parameter says nothing
/// there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pole {
    pub axis: usize,
    pub t: f64,
    pub p: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Nurbs {
    pub u: Knots,
    pub v: Knots,
    /// By u, then v.
    points: Vec<Homogeneous>,
    /// The number of control points along v.
    nv: usize,
    periods: [Option<f64>; 2],
    /// Sample parameters and points, to start projections from.
    seeds: Vec<(Uv, Vec3)>,
}

impl Nurbs {
    pub fn new(u: Knots, v: Knots, points: Vec<Homogeneous>, nv: usize) -> Nurbs {
        let mut n = Nurbs {
            u,
            v,
            points,
            nv,
            periods: [None, None],
            seeds: Vec::new(),
        };
        let line = |k: &Knots| {
            let b = k.breaks();
            let per = if b.len() > 40 { 1 } else { k.degree.min(3) + 1 };
            let mut out: Vec<f64> = b
                .windows(2)
                .flat_map(|w| {
                    let (a, b) = (w[0], w[1]);
                    (0..per).map(move |i| a + (b - a) * i as f64 / per as f64)
                })
                .collect();
            out.extend(b.last());
            out
        };
        let (us, vs) = (line(&n.u), line(&n.v));
        for a in &us {
            for b in &vs {
                n.seeds.push(([*a, *b], n.ders(*a, *b).0));
            }
        }
        // A side that meets its opposite closes the surface: it repeats with its range.
        let at = |i: usize, k: usize| n.seeds[i * vs.len() + k].1;
        let size = extent(n.seeds.iter().map(|s| s.1)) * 1e-6 + 1e-9;
        let closed =
            |pairs: Vec<(Vec3, Vec3)>| pairs.iter().all(|(p, q)| (*p - *q).length() < size);
        let u_closed = closed(
            (0..vs.len())
                .map(|k| (at(0, k), at(us.len() - 1, k)))
                .collect(),
        );
        let v_closed = closed(
            (0..us.len())
                .map(|i| (at(i, 0), at(i, vs.len() - 1)))
                .collect(),
        );
        let ((u0, u1), (v0, v1)) = (n.u.range(), n.v.range());
        n.periods = [u_closed.then_some(u1 - u0), v_closed.then_some(v1 - v0)];
        n
    }

    fn ders(&self, u: f64, v: f64) -> (Vec3, Vec3, Vec3) {
        let wrap = |t: f64, k: &Knots, period: Option<f64>| {
            let (a, b) = k.range();
            match period {
                Some(p) if t < a || t > b => a + (t - a).rem_euclid(p),
                _ => t,
            }
        };
        let (i, n, dn) = self.u.basis(wrap(u, &self.u, self.periods[0]));
        let (j, m, dm) = self.v.basis(wrap(v, &self.v, self.periods[1]));
        let (mut s, mut su, mut sv) = ([0.0; 4], [0.0; 4], [0.0; 4]);
        for a in 0..=self.u.degree {
            let (mut row, mut drow) = ([0.0; 4], [0.0; 4]);
            let from = (i + a) * self.nv + j;
            for (b, p) in self.points[from..=from + self.v.degree].iter().enumerate() {
                add_scaled(&mut row, p, m[b]);
                add_scaled(&mut drow, p, dm[b]);
            }
            add_scaled(&mut s, &row, n[a]);
            add_scaled(&mut su, &row, dn[a]);
            add_scaled(&mut sv, &drow, n[a]);
        }
        let p = project(&s);
        (
            p,
            project_derivative(p, s[3], &su),
            project_derivative(p, s[3], &sv),
        )
    }

    /// The parameters of the point nearest `p`: damped Gauss-Newton from the hint, and from
    /// the best seeds when that does not end on the surface.
    fn invert(&self, p: Vec3, hint: Option<Uv>) -> Uv {
        let size = extent(self.seeds.iter().map(|s| s.1));
        if let Some(h) = hint {
            let (uv, d) = self.newton(p, h);
            if d < size * 1e-6 {
                return uv;
            }
        }
        let mut best: Vec<(f64, Uv)> = self
            .seeds
            .iter()
            .map(|(uv, q)| ((*q - p).length(), *uv))
            .collect();
        let take = best.len().min(6);
        best.select_nth_unstable_by(take - 1, |a, b| a.0.total_cmp(&b.0));
        best.truncate(take);
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut found: Option<(Uv, f64)> = None;
        for (_, seed) in best {
            let (uv, d) = self.newton(p, seed);
            if found.is_none_or(|f| d < f.1) {
                found = Some((uv, d));
            }
            if d < size * 1e-7 {
                break;
            }
        }
        let uv = found.map_or([0.0; 2], |f| f.0);
        [0, 1].map(|k| near(uv[k], hint.map(|h| h[k]), self.periods[k]))
    }

    fn newton(&self, p: Vec3, start: Uv) -> (Uv, f64) {
        let ranges = [self.u.range(), self.v.range()];
        let bound = |k: usize, t: f64| match self.periods[k] {
            Some(_) => t,
            None => t.clamp(ranges[k].0, ranges[k].1),
        };
        let mut uv = [bound(0, start[0]), bound(1, start[1])];
        let mut damping = 1e-9;
        let (q, mut su, mut sv) = self.ders(uv[0], uv[1]);
        let mut r = p - q;
        for _ in 0..40 {
            let (a, b, c) = (su.dot(su), su.dot(sv), sv.dot(sv));
            let (g, h) = (su.dot(r), sv.dot(r));
            let (a, c) = (
                a * (1.0 + damping) + f64::MIN_POSITIVE,
                c * (1.0 + damping) + f64::MIN_POSITIVE,
            );
            let det = a * c - b * b;
            if det <= 0.0 || !det.is_finite() {
                damping = (damping * 10.0).max(1e-6);
                if damping > 1e3 {
                    break;
                }
                continue;
            }
            let next = [
                bound(0, uv[0] + (g * c - h * b) / det),
                bound(1, uv[1] + (h * a - g * b) / det),
            ];
            let (q, nu, nv) = self.ders(next[0], next[1]);
            let moved = (0..2)
                .map(|k| (next[k] - uv[k]).abs() / (ranges[k].1 - ranges[k].0))
                .fold(0.0, f64::max);
            if (p - q).length() <= r.length() {
                uv = next;
                (r, su, sv) = (p - q, nu, nv);
                damping = (damping * 0.1).max(1e-12);
                if moved < 1e-11 {
                    break;
                }
            } else {
                damping = (damping * 10.0).max(1e-6);
                if damping > 1e3 || moved < 1e-13 {
                    break;
                }
            }
        }
        (uv, r.length())
    }
}

/// The diagonal of the points' box.
pub fn extent(points: impl Iterator<Item = Vec3>) -> f64 {
    let mut b: Option<(Vec3, Vec3)> = None;
    for p in points {
        let (lo, hi) = b.unwrap_or((p, p));
        b = Some((
            v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
            v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
        ));
    }
    b.map_or(0.0, |(lo, hi)| (hi - lo).length())
}

fn turn(f: &Frame, p: Vec3, u: f64) -> Vec3 {
    let q = f.local(p);
    let (s, c) = u.sin_cos();
    f.world(q.x * c - q.y * s, q.x * s + q.y * c, q.z)
}

impl Surface {
    /// The surface of `curve` moved along `d`, as the plane or cylinder it is where it is
    /// one. The flag says the simpler surface faces the other way.
    pub fn extrusion(curve: Curve, d: Vec3) -> (Surface, bool) {
        let axis = d.normalized();
        match base(&curve) {
            Curve::Line { p, d: l } if l.cross(d).length() > 1e-9 * l.length() * d.length() => {
                let f = Frame::new(*p, l.cross(d).normalized(), *l);
                (Surface::Plane(f), runs_back(&curve))
            }
            Curve::Ellipse { f, a, b } if a == b && f.z.cross(axis).length() < 1e-9 => {
                let along = f.z.dot(axis) > 0.0;
                let s = Surface::Cylinder {
                    f: Frame::new(f.o, axis, f.x),
                    r: *a,
                };
                (s, along == runs_back(&curve))
            }
            _ => (Surface::Extrusion { curve, d }, false),
        }
    }

    /// The surface of `curve` turned about the axis `z` through `o`, as the plane, cylinder
    /// or cone it is where it is one; the flag as in [`Surface::extrusion`].
    pub fn revolution(curve: Curve, o: Vec3, z: Vec3) -> (Surface, bool) {
        let x = match base(&curve) {
            Curve::Line { p, d } => {
                let q = *p - o;
                let q = q - z * q.dot(z);
                if q.length() > 1e-9 { q } else { *d }
            }
            _ => v3(1.0, 0.0, 0.0),
        };
        let f = Frame::new(o, z, x);
        if let Curve::Line { p, d } = base(&curve) {
            let (q, e) = (f.local(*p), d.normalized());
            let e = v3(e.dot(f.x), e.dot(f.y), e.dot(f.z));
            if e.y.abs() < 1e-9 && q.y.abs() < 1e-9 * (1.0 + q.x.abs()) {
                // The normal of a turned line is the turning direction × the line, which
                // for a line going up the axis points outward.
                let back = runs_back(&curve);
                if e.z.abs() < 1e-9 {
                    let at = Frame::new(f.world(0.0, 0.0, q.z), z, f.x);
                    // Outward lines give a normal down the axis.
                    return (Surface::Plane(at), (e.x > 0.0) != back);
                }
                let down = (e.z < 0.0) != back;
                if e.x.abs() < 1e-9 {
                    return (Surface::Cylinder { f, r: q.x }, down);
                }
                let slope = e.x / e.z;
                let s = Surface::Cone {
                    f: Frame::new(f.world(0.0, 0.0, q.z), z, f.x),
                    r: q.x,
                    slope,
                };
                return (s, down);
            }
        }
        (Surface::Revolution { curve, f }, false)
    }

    /// The surface `d` along `basis`'s normals. An elementary surface stays one; the flag
    /// says it faces the other way (an offset past its axis).
    pub fn offset(basis: Surface, d: f64) -> (Surface, bool) {
        match basis {
            Surface::Plane(f) => (
                Surface::Plane(Frame {
                    o: f.o + f.z * d,
                    ..f
                }),
                false,
            ),
            Surface::Cylinder { f, r } => (
                Surface::Cylinder {
                    f,
                    r: (r + d).abs(),
                },
                r + d < 0.0,
            ),
            Surface::Sphere { f, r } => (
                Surface::Sphere {
                    f,
                    r: (r + d).abs(),
                },
                r + d < 0.0,
            ),
            Surface::Cone { f, r, slope } => (
                Surface::Cone {
                    f,
                    r: r + d * slope.hypot(1.0),
                    slope,
                },
                false,
            ),
            Surface::Torus { f, major, minor } if minor + d > 0.0 => (
                Surface::Torus {
                    f,
                    major,
                    minor: minor + d,
                },
                false,
            ),
            basis => (
                Surface::Offset {
                    basis: Box::new(basis),
                    d,
                },
                false,
            ),
        }
    }

    pub fn point(&self, u: f64, v: f64) -> Vec3 {
        match self {
            Surface::Plane(f) => f.world(u, v, 0.0),
            Surface::Cylinder { f, r } => f.world(r * u.cos(), r * u.sin(), v),
            Surface::Cone { f, r, slope } => {
                let r = r + v * slope;
                f.world(r * u.cos(), r * u.sin(), v)
            }
            Surface::Sphere { f, r } => {
                f.world(r * v.cos() * u.cos(), r * v.cos() * u.sin(), r * v.sin())
            }
            Surface::Torus { f, major, minor } => {
                let r = major + minor * v.cos();
                f.world(r * u.cos(), r * u.sin(), minor * v.sin())
            }
            Surface::Nurbs(n) => n.ders(u, v).0,
            Surface::Extrusion { curve, d } => curve.point(curve.wrap(u)) + *d * v,
            Surface::Revolution { curve, f } => turn(f, curve.point(curve.wrap(v)), u),
            Surface::Offset { basis, d } => basis.point(u, v) + basis.normal(u, v) * *d,
        }
    }

    /// The first derivatives.
    pub fn ders(&self, u: f64, v: f64) -> (Vec3, Vec3) {
        match self {
            Surface::Plane(f) => (f.x, f.y),
            Surface::Nurbs(n) => {
                let (_, a, b) = n.ders(u, v);
                (a, b)
            }
            Surface::Extrusion { curve, d } => (curve.derivative(curve.wrap(u)), *d),
            Surface::Cylinder { f, r } => (f.y * (r * u.cos()) - f.x * (r * u.sin()), f.z),
            Surface::Cone { f, r, slope } => {
                let r = r + v * slope;
                let (s, c) = u.sin_cos();
                (
                    f.y * (r * c) - f.x * (r * s),
                    f.x * (slope * c) + f.y * (slope * s) + f.z,
                )
            }
            _ => {
                let [du, dv] = [0, 1].map(|k| {
                    let (a, b) = self.range(k);
                    (b - a) * 1e-5
                });
                let clamp = |k: usize, t: f64| {
                    let (a, b) = self.range(k);
                    if self.period(k).is_some() {
                        t
                    } else {
                        t.clamp(a, b)
                    }
                };
                let (u0, u1) = (clamp(0, u - du), clamp(0, u + du));
                let (v0, v1) = (clamp(1, v - dv), clamp(1, v + dv));
                (
                    (self.point(u1, v) - self.point(u0, v)) * (1.0 / (u1 - u0)),
                    (self.point(u, v1) - self.point(u, v0)) * (1.0 / (v1 - v0)),
                )
            }
        }
    }

    /// The surface's own normal, the derivative along u × the one along v.
    pub fn normal(&self, u: f64, v: f64) -> Vec3 {
        let (a, b) = self.ders(u, v);
        let n = a.cross(b);
        if n.length() > 1e-12 * a.length().max(b.length()).max(1e-12) {
            return n.normalized();
        }
        // A pole: the normal just beside it.
        let [u, v] = [(0, u), (1, v)].map(|(k, t)| {
            let (a, b) = self.range(k);
            t + if t > (a + b) / 2.0 { a - b } else { b - a } * 1e-3
        });
        let (a, b) = self.ders(u, v);
        a.cross(b).normalized()
    }

    /// The parameters' ranges as far as the surface has ends of its own.
    pub fn range(&self, axis: usize) -> (f64, f64) {
        match (self, axis) {
            (Surface::Nurbs(n), 0) => n.u.range(),
            (Surface::Nurbs(n), _) => n.v.range(),
            (Surface::Extrusion { curve, .. }, 0) | (Surface::Revolution { curve, .. }, 1) => {
                curve.range()
            }
            (Surface::Offset { basis, .. }, _) => basis.range(axis),
            (Surface::Sphere { .. }, 1) => (-FRAC_PI_2, FRAC_PI_2),
            (Surface::Plane(_) | Surface::Extrusion { .. }, _)
            | (Surface::Cylinder { .. } | Surface::Cone { .. }, 1) => (0.0, 1.0),
            _ => (0.0, TAU),
        }
    }

    pub fn period(&self, axis: usize) -> Option<f64> {
        match (self, axis) {
            (Surface::Plane(_), _) => None,
            (Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. }, 1) => None,
            (Surface::Nurbs(n), _) => n.periods[axis],
            (Surface::Extrusion { curve, .. }, 0) | (Surface::Revolution { curve, .. }, 1) => {
                curve.period()
            }
            (Surface::Extrusion { .. }, _) => None,
            (Surface::Offset { basis, .. }, _) => basis.period(axis),
            _ => Some(TAU),
        }
    }

    /// The surface's poles: where the whole line across a parameter is one point, as a
    /// sphere's two and a cone's tip.
    pub fn poles(&self) -> Vec<Pole> {
        let mut out = Vec::new();
        if let Surface::Cone { r, slope, .. } = self {
            let t = -r / slope;
            let p = self.point(0.0, t);
            out.push(Pole { axis: 1, t, p });
            return out;
        }
        for axis in [0, 1] {
            let straight = match self {
                Surface::Plane(_) | Surface::Cylinder { .. } => true,
                Surface::Extrusion { .. } => axis == 1,
                _ => false,
            };
            if straight || self.period(axis).is_some() {
                continue;
            }
            let (a, b) = self.range(axis);
            let across = self.range(1 - axis);
            for t in [a, b] {
                let at = |f: f64| {
                    let o = across.0 + (across.1 - across.0) * f;
                    if axis == 0 {
                        self.point(t, o)
                    } else {
                        self.point(o, t)
                    }
                };
                let p = at(0.0);
                let size = 1e-6 * (1.0 + p.length());
                if [0.21, 0.48, 0.77, 1.0]
                    .iter()
                    .all(|f| (at(*f) - p).length() < size)
                {
                    out.push(Pole { axis, t, p });
                }
            }
        }
        out
    }

    /// The parameters of the surface's point nearest `p`, periodic ones near `hint`.
    pub fn invert(&self, p: Vec3, hint: Option<Uv>) -> Uv {
        let h = |k: usize| hint.map(|h| h[k]);
        match self {
            Surface::Plane(f) => {
                let q = f.local(p);
                [q.x, q.y]
            }
            Surface::Cylinder { f, .. } => {
                let q = f.local(p);
                [near(q.y.atan2(q.x), h(0), Some(TAU)), q.z]
            }
            Surface::Cone { f, r, slope } => {
                let q = f.local(p);
                // Beyond the tip the radius is negative and the angle half a turn off.
                let sign = if r + q.z * slope < 0.0 { -1.0 } else { 1.0 };
                [near((q.y * sign).atan2(q.x * sign), h(0), Some(TAU)), q.z]
            }
            Surface::Sphere { f, .. } => {
                let q = f.local(p);
                [
                    near(q.y.atan2(q.x), h(0), Some(TAU)),
                    q.z.atan2(q.x.hypot(q.y)),
                ]
            }
            Surface::Torus { f, major, .. } => {
                let q = f.local(p);
                [
                    near(q.y.atan2(q.x), h(0), Some(TAU)),
                    near(q.z.atan2(q.x.hypot(q.y) - major), h(1), Some(TAU)),
                ]
            }
            Surface::Nurbs(n) => n.invert(p, hint),
            Surface::Extrusion { curve, d } => {
                let axis = d.normalized();
                // A conic on the surface meets the line through p along the axis in its
                // plane; a point beside the surface has to be searched for.
                let direct = match curve {
                    Curve::Ellipse { f, .. }
                    | Curve::Hyperbola { f, .. }
                    | Curve::Parabola { f, .. }
                        if f.z.dot(axis).abs() > 1e-6 =>
                    {
                        let q = p + axis * ((f.o - p).dot(f.z) / axis.dot(f.z));
                        let u = curve.nearest(q, h(0));
                        let near = 1e-7 * (1.0 + (q - f.o).length());
                        ((curve.point(u) - q).length() < near).then_some(u)
                    }
                    _ => None,
                };
                let u = direct.unwrap_or_else(|| {
                    nearest_1d(&curve.samples(), curve.period(), h(0), |t| {
                        let q = curve.point(t) - p;
                        let q = q - axis * q.dot(axis);
                        q.dot(q)
                    })
                });
                let v = (p - curve.point(curve.wrap(u))).dot(axis) / d.length();
                [u, v]
            }
            Surface::Revolution { curve, f } => {
                let q = f.local(p);
                let rho = q.x.hypot(q.y);
                let v = nearest_1d(&curve.samples(), curve.period(), h(1), |t| {
                    let c = f.local(curve.point(t));
                    let (a, b) = (c.x.hypot(c.y) - rho, c.z - q.z);
                    a * a + b * b
                });
                let c = f.local(curve.point(curve.wrap(v)));
                let u = q.y.atan2(q.x) - c.y.atan2(c.x);
                [near(u, h(0), Some(TAU)), v]
            }
            // The offset lies along the basis's normals, so the feet are the same.
            Surface::Offset { basis, .. } => basis.invert(p, hint),
        }
    }

    /// How far each parameter may go in one straight piece within `lo..hi` and stay within
    /// `tol`; infinite along a direction that is straight.
    pub fn steps(&self, lo: Uv, hi: Uv, tol: f64) -> Uv {
        match self {
            Surface::Plane(_) => [f64::INFINITY; 2],
            Surface::Cylinder { r, .. } => [angle_step(*r, tol), f64::INFINITY],
            Surface::Cone { r, slope, .. } => {
                let r = (r + lo[1] * slope).abs().max((r + hi[1] * slope).abs());
                [angle_step(r, tol), f64::INFINITY]
            }
            Surface::Sphere { r, .. } => [angle_step(*r, tol); 2],
            Surface::Torus { major, minor, .. } => {
                [angle_step(major + minor, tol), angle_step(*minor, tol)]
            }
            _ => {
                let mut bend: [f64; 2] = [0.0; 2];
                const N: usize = 6;
                let size = [hi[0] - lo[0], hi[1] - lo[1]];
                let h = [size[0] / (2 * N) as f64, size[1] / (2 * N) as f64];
                for i in 0..N {
                    for j in 0..N {
                        let u = lo[0] + h[0] * (2 * i + 1) as f64;
                        let v = lo[1] + h[1] * (2 * j + 1) as f64;
                        let (n, p) = (self.normal(u, v), self.point(u, v));
                        for (k, (a, b)) in [
                            (self.point(u - h[0], v), self.point(u + h[0], v)),
                            (self.point(u, v - h[1]), self.point(u, v + h[1])),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            // How far the piece's middle lies from its chord, per square
                            // of the parameter.
                            let sag = ((a + b) * 0.5 - p).dot(n).abs();
                            bend[k] = bend[k].max(sag / (h[k] * h[k]));
                        }
                    }
                }
                [0, 1].map(|k| {
                    if bend[k] * size[k] * size[k] < tol * 0.01 {
                        return f64::INFINITY;
                    }
                    let step = 2.0 * (tol / bend[k]).sqrt();
                    let least = match (self, k) {
                        (Surface::Revolution { .. }, 0) => std::f64::consts::FRAC_PI_4,
                        _ => f64::INFINITY,
                    };
                    step.min(least).max(size[k] / 256.0)
                })
            }
        }
    }
}

/// The curve a trimmed curve is a part of.
fn base(c: &Curve) -> &Curve {
    match c {
        Curve::Trimmed { basis, .. } => base(basis),
        c => c,
    }
}

/// Whether trimming turned the curve round against its base.
fn runs_back(c: &Curve) -> bool {
    match c {
        Curve::Trimmed { basis, from, to } => (to < from) != runs_back(basis),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Z: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    fn frame() -> Frame {
        Frame::new(v3(1.0, -2.0, 3.0), v3(1.0, 2.0, 2.0).normalized(), Z)
    }

    fn arc(o: Vec3, r: f64) -> Curve {
        Curve::Ellipse {
            f: Frame::new(o, v3(0.0, -1.0, 0.0), v3(1.0, 0.0, 0.0)),
            a: r,
            b: r,
        }
    }

    /// A saddle over 0..10 × 0..10.
    fn saddle() -> Surface {
        let k = |n| Knots::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], n).unwrap();
        let mut p = Vec::new();
        for i in 0..3 {
            for j in 0..3 {
                let z = if (i == 1) != (j == 1) { 4.0 } else { 0.0 };
                p.push([f64::from(i) * 5.0, f64::from(j) * 5.0, z, 1.0]);
            }
        }
        Surface::Nurbs(Box::new(Nurbs::new(k(3), k(3), p, 3)))
    }

    fn all() -> Vec<Surface> {
        let f = frame();
        let line = Curve::Line {
            p: v3(4.0, 1.0, 0.0),
            d: v3(1.0, 1.0, 2.0),
        };
        vec![
            Surface::Plane(f),
            Surface::Cylinder { f, r: 4.0 },
            Surface::Cone {
                f,
                r: 4.0,
                slope: 0.5,
            },
            Surface::Sphere { f, r: 4.0 },
            Surface::Torus {
                f,
                major: 9.0,
                minor: 2.0,
            },
            saddle(),
            Surface::extrusion(arc(v3(0.0, 0.0, 0.0), 3.0), v3(1.0, 2.0, 0.5)).0,
            Surface::revolution(arc(v3(9.0, 0.0, 0.0), 2.0), v3(0.0, 0.0, 0.0), Z).0,
            Surface::revolution(line, v3(0.0, 0.0, 0.0), Z).0,
            Surface::offset(saddle(), 0.5).0,
        ]
    }

    #[test]
    fn projecting_a_surface_point_finds_its_parameters() {
        for s in all() {
            for (u, v) in [(0.2, 0.3), (0.7, 0.9), (0.95, 0.05)] {
                let p = s.point(u, v);
                for hint in [None, Some([u + 0.05, v - 0.05])] {
                    let q = s.invert(p, hint);
                    let back = s.point(q[0], q[1]);
                    assert!((back - p).length() < 1e-5, "{s:?} {u} {v}: {q:?}");
                }
            }
        }
    }

    #[test]
    fn simplified_surfaces_keep_their_place_and_side() {
        // Each general form against the elementary surface it becomes: the same points, and
        // normals that agree once the flag is applied.
        let o = v3(0.0, 0.0, 0.0);
        let line = |p, d| Curve::Line { p, d };
        let back = |c: Curve| Curve::Trimmed {
            basis: Box::new(c),
            from: 1.0,
            to: -1.0,
        };
        let f = Frame::new(o, Z, v3(1.0, 0.0, 0.0));
        let circle = Curve::Ellipse { f, a: 3.0, b: 3.0 };
        let extruded = [
            (line(o, v3(1.0, 0.0, 0.0)), v3(0.0, 2.0, 1.0)),
            (back(line(o, v3(1.0, 0.0, 0.0))), v3(0.0, 2.0, 1.0)),
            (circle.clone(), v3(0.0, 0.0, 5.0)),
            (circle.clone(), v3(0.0, 0.0, -5.0)),
            (back(circle), v3(0.0, 0.0, 5.0)),
        ];
        let turned = [
            line(v3(3.0, 0.0, 0.0), v3(0.0, 0.0, 1.0)),
            line(v3(3.0, 0.0, 0.0), v3(0.0, 0.0, -1.0)),
            line(v3(3.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)),
            line(v3(3.0, 0.0, 1.0), v3(-1.0, 0.0, 0.0)),
            line(v3(3.0, 0.0, 1.0), v3(1.0, 0.0, 2.0)),
            line(v3(3.0, 0.0, 1.0), v3(1.0, 0.0, -2.0)),
            back(line(v3(3.0, 0.0, 1.0), v3(1.0, 0.0, -2.0))),
            // Turned out of the frame's x axis.
            line(v3(0.0, 3.0, 1.0), v3(0.0, 1.0, 2.0)),
        ];
        let mut pairs = Vec::new();
        for (c, d) in extruded {
            let simple = Surface::extrusion(c.clone(), d);
            pairs.push((Surface::Extrusion { curve: c, d }, simple));
        }
        for c in turned {
            let simple = Surface::revolution(c.clone(), o, Z);
            pairs.push((Surface::Revolution { curve: c, f }, simple));
        }
        for (general, (simple, flip)) in pairs {
            assert!(
                !matches!(
                    simple,
                    Surface::Extrusion { .. } | Surface::Revolution { .. }
                ),
                "{general:?}"
            );
            for (u, v) in [(0.1, 0.2), (0.6, 0.7)] {
                let p = general.point(u, v);
                let q = simple.invert(p, None);
                assert!(
                    (simple.point(q[0], q[1]) - p).length() < 1e-9,
                    "{general:?}"
                );
                let side = general.normal(u, v).dot(simple.normal(q[0], q[1]));
                assert!(side.abs() > 0.99, "{general:?}");
                assert_eq!(side < 0.0, flip, "{general:?}");
            }
        }
    }

    #[test]
    fn an_offset_lies_its_distance_along_the_normal() {
        for s in all() {
            let (o, flip) = Surface::offset(s.clone(), 0.5);
            assert!(!flip);
            let (p, n) = (s.point(0.3, 0.4), s.normal(0.3, 0.4));
            let q = p + n * 0.5;
            let uv = o.invert(q, None);
            assert!((o.point(uv[0], uv[1]) - q).length() < 1e-5, "{s:?}");
        }
        let past = Surface::offset(Surface::Cylinder { f: frame(), r: 2.0 }, -3.0);
        assert!(past.1 && matches!(past.0, Surface::Cylinder { r, .. } if r == 1.0));
    }

    #[test]
    fn poles_and_periods_are_known() {
        let f = frame();
        let s = Surface::Sphere { f, r: 2.0 };
        let p = s.poles();
        assert_eq!(p.len(), 2);
        assert!((p[1].p - f.world(0.0, 0.0, 2.0)).length() < 1e-9 && p[1].t == FRAC_PI_2);
        let c = Surface::Cone {
            f,
            r: 4.0,
            slope: 0.5,
        };
        assert_eq!(c.poles()[0].t, -8.0);
        let t = Surface::Torus {
            f,
            major: 9.0,
            minor: 2.0,
        };
        assert_eq!([t.period(0), t.period(1)], [Some(TAU); 2]);
        assert!(t.poles().is_empty());
    }
}
