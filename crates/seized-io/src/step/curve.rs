//! The curves of STEP geometry (ISO 10303-42), evaluated and projected onto (ADR-0241).
//! Everything is in mm and radians; the reader converts the file's units.

use std::f64::consts::{FRAC_PI_4, TAU};

use seized_geom::view3d::{Vec3, v3};

/// An axis placement: origin and orthonormal axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub o: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl Frame {
    pub fn new(o: Vec3, z: Vec3, x_hint: Vec3) -> Frame {
        let mut x = x_hint - z * x_hint.dot(z);
        if x.length() < 1e-9 {
            // The reference direction is missing or along the axis: any other will do.
            let h = if z.x.abs() < 0.9 {
                v3(1.0, 0.0, 0.0)
            } else {
                v3(0.0, 1.0, 0.0)
            };
            x = h - z * h.dot(z);
        }
        let x = x.normalized();
        Frame {
            o,
            x,
            y: z.cross(x),
            z,
        }
    }

    pub fn local(&self, p: Vec3) -> Vec3 {
        let d = p - self.o;
        v3(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }

    pub fn world(&self, x: f64, y: f64, z: f64) -> Vec3 {
        self.o + self.x * x + self.y * y + self.z * z
    }
}

/// The highest degree read. CAD kernels stop at 25.
pub const MAX_DEGREE: usize = 25;

/// One direction of a B-spline: its degree and expanded knot vector.
#[derive(Debug, Clone, PartialEq)]
pub struct Knots {
    pub degree: usize,
    pub knots: Vec<f64>,
}

type Basis = [f64; MAX_DEGREE + 1];

impl Knots {
    /// Checked against the number of control points `n`.
    pub fn new(degree: usize, knots: Vec<f64>, n: usize) -> Result<Knots, String> {
        if degree == 0 || degree > MAX_DEGREE {
            return Err(format!("a B-spline of degree {degree}"));
        }
        if n <= degree
            || knots.len() != n + degree + 1
            || knots.windows(2).any(|w| w[1] < w[0])
            || knots[n] <= knots[degree]
        {
            return Err("a B-spline whose knots do not fit its control points".into());
        }
        Ok(Knots { degree, knots })
    }

    pub fn range(&self) -> (f64, f64) {
        (
            self.knots[self.degree],
            self.knots[self.knots.len() - 1 - self.degree],
        )
    }

    /// The distinct knots within the range.
    pub fn breaks(&self) -> Vec<f64> {
        let (a, b) = self.range();
        let mut v: Vec<f64> = self
            .knots
            .iter()
            .copied()
            .filter(|k| *k >= a && *k <= b)
            .collect();
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        v
    }

    /// The first control point that acts at `t`, with the values and first derivatives of
    /// the `degree + 1` basis functions there.
    pub fn basis(&self, t: f64) -> (usize, Basis, Basis) {
        let p = self.degree;
        let (a, b) = self.range();
        let t = t.clamp(a, b);
        let last = self.knots.len() - p - 2;
        let span = self.knots[p..=last]
            .partition_point(|k| *k <= t)
            .saturating_sub(1)
            + p;
        // At the range's end the last span that is not empty.
        let mut span = span.min(last);
        while span > p && self.knots[span + 1] <= self.knots[span] {
            span -= 1;
        }
        let k = &self.knots;
        let mut n = [0.0; MAX_DEGREE + 1];
        let mut lower = [0.0; MAX_DEGREE + 1];
        n[0] = 1.0;
        for d in 1..=p {
            if d == p {
                lower = n;
            }
            let mut saved = 0.0;
            for r in 0..d {
                let (left, right) = (k[span + 1 + r - d], k[span + 1 + r]);
                let w = if right > left {
                    n[r] / (right - left)
                } else {
                    0.0
                };
                n[r] = saved + (right - t) * w;
                saved = (t - left) * w;
            }
            n[d] = saved;
        }
        let mut dn = [0.0; MAX_DEGREE + 1];
        for (r, dn) in dn.iter_mut().enumerate().take(p + 1) {
            let part = |low: usize, i: usize| {
                let w = k[i + p] - k[i];
                if w > 0.0 { lower[low] / w } else { 0.0 }
            };
            let i = span - p + r;
            let a = if r > 0 { part(r - 1, i) } else { 0.0 };
            let b = if r < p { part(r, i + 1) } else { 0.0 };
            *dn = p as f64 * (a - b);
        }
        (span - p, n, dn)
    }
}

/// A control point times its weight, and the weight.
pub type Homogeneous = [f64; 4];

pub fn homogeneous(p: Vec3, w: f64) -> Homogeneous {
    [p.x * w, p.y * w, p.z * w, w]
}

pub fn add_scaled(sum: &mut Homogeneous, p: &Homogeneous, f: f64) {
    for i in 0..4 {
        sum[i] += p[i] * f;
    }
}

/// The point and derivative from their homogeneous values.
pub fn project(p: &Homogeneous) -> Vec3 {
    v3(p[0] / p[3], p[1] / p[3], p[2] / p[3])
}

pub fn project_derivative(p: Vec3, w: f64, d: &Homogeneous) -> Vec3 {
    (v3(d[0], d[1], d[2]) - p * d[3]) * (1.0 / w)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Curve {
    Line {
        p: Vec3,
        d: Vec3,
    },
    /// A circle when `a == b`.
    Ellipse {
        f: Frame,
        a: f64,
        b: f64,
    },
    Hyperbola {
        f: Frame,
        a: f64,
        b: f64,
    },
    Parabola {
        f: Frame,
        focal: f64,
    },
    Nurbs {
        knots: Knots,
        points: Vec<Homogeneous>,
    },
    Polyline(Vec<Vec3>),
    /// `basis` from `from` to `to` (either way round) over 0..1.
    Trimmed {
        basis: Box<Curve>,
        from: f64,
        to: f64,
    },
    /// Curves end to end, each over a unit of the parameter.
    Composite(Vec<Curve>),
    Offset {
        basis: Box<Curve>,
        distance: f64,
        reference: Vec3,
    },
}

/// Half the parameter range searched on curves without ends.
const OPEN_RANGE: f64 = 20.0;

impl Curve {
    pub fn point(&self, t: f64) -> Vec3 {
        match self {
            Curve::Line { p, d } => *p + *d * t,
            Curve::Ellipse { f, a, b } => f.world(a * t.cos(), b * t.sin(), 0.0),
            Curve::Hyperbola { f, a, b } => f.world(a * t.cosh(), b * t.sinh(), 0.0),
            Curve::Parabola { f, focal } => f.world(focal * t * t, 2.0 * focal * t, 0.0),
            Curve::Nurbs { knots, points } => {
                let (first, n, _) = knots.basis(t);
                let mut s = [0.0; 4];
                for (k, p) in points[first..=first + knots.degree].iter().enumerate() {
                    add_scaled(&mut s, p, n[k]);
                }
                project(&s)
            }
            Curve::Polyline(p) => {
                let (k, f) = split(t, p.len() - 1);
                p[k] + (p[k + 1] - p[k]) * f
            }
            Curve::Trimmed { basis, from, to } => basis.point(from + (to - from) * t),
            Curve::Composite(c) => {
                let (k, f) = split(t, c.len());
                let (a, b) = c[k].range();
                c[k].point(a + (b - a) * f)
            }
            Curve::Offset {
                basis,
                distance,
                reference,
            } => {
                // ISO 10303-42: along the reference direction × the tangent.
                let side = reference.cross(basis.derivative(t)).normalized();
                basis.point(t) + side * *distance
            }
        }
    }

    pub fn derivative(&self, t: f64) -> Vec3 {
        match self {
            Curve::Line { d, .. } => *d,
            Curve::Ellipse { f, a, b } => f.x * (-a * t.sin()) + f.y * (b * t.cos()),
            Curve::Nurbs { knots, points } => {
                let (first, n, dn) = knots.basis(t);
                let (mut s, mut d) = ([0.0; 4], [0.0; 4]);
                for (k, p) in points[first..=first + knots.degree].iter().enumerate() {
                    add_scaled(&mut s, p, n[k]);
                    add_scaled(&mut d, p, dn[k]);
                }
                project_derivative(project(&s), s[3], &d)
            }
            _ => {
                let (a, b) = self.range();
                let h = (b - a) * 1e-6;
                let (lo, hi) = if self.period().is_some() {
                    (t - h, t + h)
                } else {
                    ((t - h).max(a), (t + h).min(b))
                };
                (self.point(hi) - self.point(lo)) * (1.0 / (hi - lo))
            }
        }
    }

    /// The parameters the curve is searched over; a line, parabola or hyperbola has no ends
    /// of its own.
    pub fn range(&self) -> (f64, f64) {
        match self {
            Curve::Line { .. } | Curve::Hyperbola { .. } | Curve::Parabola { .. } => {
                (-OPEN_RANGE, OPEN_RANGE)
            }
            Curve::Ellipse { .. } => (0.0, TAU),
            Curve::Nurbs { knots, .. } => knots.range(),
            Curve::Polyline(p) => (0.0, (p.len() - 1) as f64),
            Curve::Trimmed { .. } => (0.0, 1.0),
            Curve::Composite(c) => (0.0, c.len() as f64),
            Curve::Offset { basis, .. } => basis.range(),
        }
    }

    /// The period of a closed curve.
    pub fn period(&self) -> Option<f64> {
        if let Curve::Line { .. } | Curve::Hyperbola { .. } | Curve::Parabola { .. } = self {
            return None;
        }
        let (a, b) = self.range();
        let (p, q) = (self.point(a), self.point(b));
        let mid = self.point(a + (b - a) * 0.37);
        ((p - q).length() < 1e-6 * (1.0 + (mid - p).length())).then_some(b - a)
    }

    /// `t` moved into the range by whole periods.
    pub fn wrap(&self, t: f64) -> f64 {
        let (a, b) = self.range();
        if t >= a && t <= b {
            return t;
        }
        match self {
            Curve::Ellipse { .. }
            | Curve::Line { .. }
            | Curve::Hyperbola { .. }
            | Curve::Parabola { .. } => t,
            _ if self.period().is_some() => a + (t - a).rem_euclid(b - a),
            _ => t.clamp(a, b),
        }
    }

    /// Where the curve may bend sharply or change shape, within its range.
    pub fn breaks(&self) -> Vec<f64> {
        match self {
            Curve::Nurbs { knots, .. } => knots.breaks(),
            Curve::Polyline(p) => (0..p.len()).map(|k| k as f64).collect(),
            Curve::Composite(c) => {
                let mut v = Vec::new();
                for (k, c) in c.iter().enumerate() {
                    let (a, b) = c.range();
                    v.extend(c.breaks().iter().map(|t| k as f64 + (t - a) / (b - a)));
                }
                v.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
                v
            }
            Curve::Trimmed { basis, from, to } => {
                let mut v = vec![0.0, 1.0];
                let len = to - from;
                if len != 0.0 {
                    v.extend(
                        basis
                            .breaks()
                            .iter()
                            .map(|t| (t - from) / len)
                            .filter(|t| *t > 0.0 && *t < 1.0),
                    );
                }
                v.sort_by(f64::total_cmp);
                v
            }
            Curve::Offset { basis, .. } => basis.breaks(),
            _ => {
                let (a, b) = self.range();
                (0..=8).map(|k| a + (b - a) * f64::from(k) / 8.0).collect()
            }
        }
    }

    /// The parameter of the curve's point nearest `p`; of several equally near (a closed
    /// curve's ends), the one nearest `hint`.
    pub fn nearest(&self, p: Vec3, hint: Option<f64>) -> f64 {
        match self {
            Curve::Line { p: o, d } => (p - *o).dot(*d) / d.dot(*d),
            Curve::Ellipse { f, a, b } => {
                let q = f.local(p);
                near(ellipse_angle(q.x, q.y, *a, *b), hint, Some(TAU))
            }
            Curve::Hyperbola { f, b, .. } => (f.local(p).y / b).asinh(),
            Curve::Parabola { f, focal } => f.local(p).y / (2.0 * focal),
            _ => nearest_1d(&self.samples(), self.period(), hint, |t| {
                let q = self.point(t) - p;
                q.dot(q)
            }),
        }
    }

    /// Parameters dense enough to find every near branch from.
    pub fn samples(&self) -> Vec<f64> {
        let per = match self {
            Curve::Nurbs { knots, .. } => knots.degree + 2,
            Curve::Polyline(_) => 1,
            Curve::Offset { .. } => 6,
            Curve::Composite(_) | Curve::Trimmed { .. } => 4,
            _ => 2,
        };
        let b = self.breaks();
        let mut v = Vec::with_capacity(b.len() * per);
        for w in b.windows(2) {
            v.extend((0..per).map(|k| w[0] + (w[1] - w[0]) * k as f64 / per as f64));
        }
        v.extend(b.last());
        v
    }

    /// The parameters of a polyline within `tol` of the curve from `from` to `to`, both
    /// included. No segment turns by more than 45°, so a small circle stays round.
    pub fn divide(&self, from: f64, to: f64, tol: f64) -> Vec<f64> {
        match self {
            Curve::Line { .. } => return vec![from, to],
            Curve::Ellipse { a, b, .. } => {
                let n = ((to - from).abs() / angle_step(a.max(*b), tol))
                    .ceil()
                    .max(1.0);
                return (0..=n as usize)
                    .map(|k| from + (to - from) * k as f64 / n)
                    .collect();
            }
            _ => {}
        }
        let (lo, hi) = (from.min(to), from.max(to));
        let period = self.period().unwrap_or(0.0);
        let mut v: Vec<f64> = vec![lo, hi];
        for shift in [-period, 0.0, period] {
            v.extend(
                self.breaks()
                    .iter()
                    .map(|b| b + shift)
                    .filter(|b| *b > lo && *b < hi),
            );
        }
        v.sort_by(f64::total_cmp);
        let gap = (hi - lo) * 1e-9;
        v.dedup_by(|a, b| *a - *b <= gap);
        if v.len() == 1 {
            v = vec![lo, hi];
        }
        *v.last_mut().expect("two ends") = hi;
        let mut out = vec![lo];
        let at = |t: f64| self.point(self.wrap(t));
        for w in v.windows(2) {
            let ends = (at(w[0]), at(w[1]));
            divide(&at, w[0], w[1], ends, tol, 0, &mut out);
        }
        if from > to {
            out.reverse();
        }
        out
    }
}

/// Adds the parameters after `a` up to `b` that keep the chords within `tol`.
fn divide(
    at: &impl Fn(f64) -> Vec3,
    a: f64,
    b: f64,
    (pa, pb): (Vec3, Vec3),
    tol: f64,
    depth: usize,
    out: &mut Vec<f64>,
) {
    let t = [0.25, 0.5, 0.75].map(|f| a + (b - a) * f);
    let p = t.map(at);
    let off = p
        .iter()
        .map(|q| distance_to_segment(*q, pa, pb))
        .fold(0.0, f64::max);
    let chord = [p[0] - pa, pb - p[2]];
    let len = chord[0].length() * chord[1].length();
    // 45° between the first and last quarter chord, a little more over the whole span.
    let turns = len > 1e-18 && chord[0].dot(chord[1]) < 0.7 * len && off > tol * 0.02;
    if (off > tol || turns) && depth < 12 {
        divide(at, a, t[1], (pa, p[1]), tol, depth + 1, out);
        divide(at, t[1], b, (p[1], pb), tol, depth + 1, out);
    } else {
        out.push(b);
    }
}

pub fn distance_to_segment(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let d = b - a;
    let l = d.dot(d);
    let t = if l > 0.0 {
        ((p - a).dot(d) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a - d * t).length()
}

/// The angle a chord may span on radius `r` to stay within `tol`, at most 45°.
pub fn angle_step(r: f64, tol: f64) -> f64 {
    if r <= tol {
        return FRAC_PI_4;
    }
    (2.0 * (1.0 - tol / r).acos()).min(FRAC_PI_4)
}

/// `t` moved by whole periods to be nearest `hint`.
pub fn near(t: f64, hint: Option<f64>, period: Option<f64>) -> f64 {
    match (hint, period) {
        (Some(h), Some(p)) => t + ((h - t) / p).round() * p,
        _ => t,
    }
}

/// The parameter of the ellipse's point nearest `(x, y)`.
fn ellipse_angle(x: f64, y: f64, a: f64, b: f64) -> f64 {
    let mut t = (y / b).atan2(x / a);
    if (a - b).abs() > 1e-12 * a {
        for _ in 0..8 {
            let (s, c) = t.sin_cos();
            let (ex, ey) = (a * c - x, b * s - y);
            let (dx, dy) = (-a * s, b * c);
            let g = ex * dx + ey * dy;
            let h = dx * dx + dy * dy - ex * a * c - ey * b * s;
            if h <= 0.0 {
                break;
            }
            t -= g / h;
        }
    }
    t
}

fn split(t: f64, n: usize) -> (usize, f64) {
    let k = (t.max(0.0) as usize).min(n - 1);
    (k, (t - k as f64).clamp(0.0, 1.0))
}

/// The parameter minimising `f` (a squared distance), found from the ordered `samples`. Of
/// several minima equally deep, the one nearest `hint`.
pub fn nearest_1d(
    samples: &[f64],
    period: Option<f64>,
    hint: Option<f64>,
    f: impl Fn(f64) -> f64,
) -> f64 {
    let values: Vec<f64> = samples.iter().map(|t| f(*t)).collect();
    let n = samples.len();
    let mut found: Vec<(f64, f64)> = Vec::new();
    let lowest = values.iter().copied().fold(f64::INFINITY, f64::min);
    // Neighbouring samples' spread says how far below its sample a minimum may lie.
    for k in 0..n {
        let before = if k > 0 { values[k - 1] } else { f64::INFINITY };
        let after = if k + 1 < n {
            values[k + 1]
        } else {
            f64::INFINITY
        };
        if values[k] > before || values[k] > after {
            continue;
        }
        let spread = [before, after]
            .into_iter()
            .filter(|v| v.is_finite())
            .fold(0.0, f64::max);
        if values[k].sqrt() > lowest.sqrt() + spread.sqrt() {
            continue;
        }
        let lo = samples[k.saturating_sub(1)];
        let hi = samples[(k + 1).min(n - 1)];
        found.push(golden(lo, hi, samples[k], values[k], &f));
    }
    let best = found.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    let size = values.iter().copied().fold(0.0, f64::max).sqrt();
    found
        .into_iter()
        .filter(|x| x.1.sqrt() <= best.sqrt() + size * 1e-7)
        .map(|x| near(x.0, hint, period))
        .min_by(|a, b| match hint {
            Some(h) => (a - h).abs().total_cmp(&(b - h).abs()),
            None => a.total_cmp(b),
        })
        .unwrap_or(samples[0])
}

/// Golden section search in `lo..hi`, never worse than the known `(t, v)`.
fn golden(mut lo: f64, mut hi: f64, t: f64, v: f64, f: &impl Fn(f64) -> f64) -> (f64, f64) {
    const G: f64 = 0.618_033_988_749_894_9;
    let mut a = hi - (hi - lo) * G;
    let mut b = lo + (hi - lo) * G;
    let (mut fa, mut fb) = (f(a), f(b));
    for _ in 0..42 {
        if fa < fb {
            hi = b;
            b = a;
            fb = fa;
            a = hi - (hi - lo) * G;
            fa = f(a);
        } else {
            lo = a;
            a = b;
            fa = fb;
            b = lo + (hi - lo) * G;
            fb = f(b);
        }
    }
    let m = (lo + hi) / 2.0;
    let fm = f(m);
    if fm < v { (m, fm) } else { (t, v) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(r: f64) -> Curve {
        Curve::Ellipse {
            f: Frame::new(v3(1.0, 2.0, 3.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)),
            a: r,
            b: r,
        }
    }

    /// A quarter circle as a rational quadratic B-spline.
    fn quarter() -> Curve {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        Curve::Nurbs {
            knots: Knots::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], 3).unwrap(),
            points: vec![
                homogeneous(v3(1.0, 0.0, 0.0), 1.0),
                homogeneous(v3(1.0, 1.0, 0.0), w),
                homogeneous(v3(0.0, 1.0, 0.0), 1.0),
            ],
        }
    }

    #[test]
    fn a_rational_spline_is_the_circle_it_describes() {
        let c = quarter();
        for k in 0..=10 {
            let t = f64::from(k) / 10.0;
            let p = c.point(t);
            assert!((p.length() - 1.0).abs() < 1e-12);
            assert!(p.dot(c.derivative(t)).abs() < 1e-12, "tangent");
            assert!((c.nearest(p * 1.3, None) - t).abs() < 1e-6);
        }
    }

    #[test]
    fn divisions_stay_within_the_tolerance_and_keep_small_circles_round() {
        for c in [circle(10.0), quarter()] {
            let (a, b) = c.range();
            for tol in [1.0, 0.1, 0.001] {
                let t = c.divide(a, b, tol);
                assert_eq!((t[0], *t.last().unwrap()), (a, b));
                for w in t.windows(2) {
                    let mid = c.point((w[0] + w[1]) / 2.0);
                    let off = distance_to_segment(mid, c.point(w[0]), c.point(w[1]));
                    assert!(off <= tol * 1.001, "{off} > {tol}");
                }
            }
        }
        assert!(circle(0.01).divide(0.0, TAU, 1.0).len() >= 9);
    }

    #[test]
    fn trims_offsets_and_composites_follow_their_parts() {
        let c = Curve::Trimmed {
            basis: Box::new(circle(5.0)),
            from: 1.0,
            to: 0.0,
        };
        assert!((c.point(0.0) - circle(5.0).point(1.0)).length() < 1e-12);
        assert!((c.nearest(circle(5.0).point(0.25), None) - 0.75).abs() < 1e-6);
        let line = |a: Vec3, b: Vec3| Curve::Trimmed {
            basis: Box::new(Curve::Line { p: a, d: b - a }),
            from: 0.0,
            to: 1.0,
        };
        let (a, b, d) = (v3(0.0, 0.0, 0.0), v3(2.0, 0.0, 0.0), v3(2.0, 3.0, 0.0));
        let l = Curve::Composite(vec![line(a, b), line(b, d)]);
        assert_eq!(l.point(1.5), v3(2.0, 1.5, 0.0));
        assert_eq!(l.divide(0.0, 2.0, 0.1).len(), 3, "the corner is kept");
        let o = Curve::Offset {
            basis: Box::new(circle(5.0)),
            distance: 1.0,
            reference: v3(0.0, 0.0, 1.0),
        };
        assert!((o.point(0.3) - circle(4.0).point(0.3)).length() < 1e-6);
    }
}
