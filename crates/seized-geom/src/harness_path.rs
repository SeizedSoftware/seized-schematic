//! Harness paths in 3D (ADR-0156; spec HWS-023, HWS-024, HPRJ-035, HPRJ-093): a path through
//! ordered control points, interpolated as a centripetal Catmull–Rom spline or as straight
//! segments with rounded corners of a per-point bending radius. Sampled to a polyline for
//! drawing and length.

use crate::view3d::Vec3;

/// How a path runs between its control points (HWS-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Interpolation {
    #[default]
    Spline,
    RoundedCorners,
}

/// A control point: its position and its own bending radius, if any.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlPoint {
    pub at: Vec3,
    pub radius: Option<f64>,
}

/// The tolerance a spline is sampled to, mm.
const TOLERANCE: f64 = 0.01;

fn dist(a: Vec3, b: Vec3) -> f64 {
    (a - b).length()
}

/// One centripetal Catmull–Rom span from `p1` to `p2` (α = ½) at `t` in [0, 1].
fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f64) -> Vec3 {
    let knot = |a: Vec3, b: Vec3| dist(a, b).sqrt().max(1e-9);
    let t0 = 0.0;
    let t1 = t0 + knot(p0, p1);
    let t2 = t1 + knot(p1, p2);
    let t3 = t2 + knot(p2, p3);
    let u = t1 + (t2 - t1) * t;
    let lerp = |a: Vec3, b: Vec3, ta: f64, tb: f64| {
        a * ((tb - u) / (tb - ta)) + b * ((u - ta) / (tb - ta))
    };
    let a1 = lerp(p0, p1, t0, t1);
    let a2 = lerp(p1, p2, t1, t2);
    let a3 = lerp(p2, p3, t2, t3);
    let b1 = lerp(a1, a2, t0, t2);
    let b2 = lerp(a2, a3, t1, t3);
    lerp(b1, b2, t1, t2)
}

/// The spline through `pts` as a polyline within [`TOLERANCE`] (ends mirrored for the first
/// and last span).
fn spline(pts: &[Vec3]) -> Vec<Vec3> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut out = vec![pts[0]];
    for i in 0..n - 1 {
        let p0 = if i == 0 {
            pts[0] * 2.0 - pts[1]
        } else {
            pts[i - 1]
        };
        let p3 = if i + 2 >= n {
            pts[n - 1] * 2.0 - pts[n - 2]
        } else {
            pts[i + 2]
        };
        // Enough steps that the chord error stays within the tolerance.
        let span = dist(pts[i], pts[i + 1]);
        let steps = ((span / (8.0 * TOLERANCE).sqrt()).sqrt().ceil() as usize).clamp(4, 256);
        for k in 1..=steps {
            out.push(catmull_rom(
                p0,
                pts[i],
                pts[i + 1],
                p3,
                k as f64 / steps as f64,
            ));
        }
    }
    out
}

/// The rounded-corner polyline of `pts` with the radius at each inner point (`radius[i]`
/// for point i), and the actual radius used there: a radius too large for the neighbouring
/// segments is reduced to fit (ADR-0156).
fn rounded(pts: &[Vec3], radius: &[f64]) -> (Vec<Vec3>, Vec<f64>) {
    let n = pts.len();
    let mut actual = vec![0.0; n];
    if n < 3 {
        return (pts.to_vec(), actual);
    }
    // Each segment is shared by two corners: each may use half of it.
    let mut out = vec![pts[0]];
    for i in 1..n - 1 {
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        let (u, v) = ((a - b).normalized(), (c - b).normalized());
        let cos = u.dot(v).clamp(-1.0, 1.0);
        let theta = cos.acos(); // the angle between the two legs at the corner
        let r = radius[i];
        if r <= 0.0 || theta < 1e-6 || (std::f64::consts::PI - theta) < 1e-6 {
            out.push(b);
            continue;
        }
        let half = theta / 2.0;
        // Tangent distance from the corner for radius r; limited to half of each leg.
        let room = (dist(a, b) / if i == 1 { 1.0 } else { 2.0 })
            .min(dist(b, c) / if i == n - 2 { 1.0 } else { 2.0 });
        let r = r.min(room * half.tan());
        actual[i] = r;
        let d = r / half.tan();
        let (t1, t2) = (b + u * d, b + v * d);
        // The arc's centre lies on the bisector.
        let bis = (u + v).normalized();
        let centre = b + bis * (r / half.sin());
        let sweep = std::f64::consts::PI - theta;
        let steps =
            ((sweep * r / (8.0 * TOLERANCE * r).sqrt().max(1e-6)).ceil() as usize).clamp(2, 128);
        let (s, e) = (t1 - centre, t2 - centre);
        out.push(t1);
        for k in 1..steps {
            let f = k as f64 / steps as f64;
            // Spherical interpolation between the two radius vectors.
            let w0 = ((1.0 - f) * sweep).sin() / sweep.sin();
            let w1 = (f * sweep).sin() / sweep.sin();
            out.push(centre + s * w0 + e * w1);
        }
        out.push(t2);
    }
    out.push(pts[n - 1]);
    (out, actual)
}

/// A path evaluated: its polyline and, for Rounded corners, the actual radius at each point.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluated {
    pub polyline: Vec<Vec3>,
    pub actual_radius: Vec<f64>,
}

impl Evaluated {
    pub fn length(&self) -> f64 {
        self.polyline.windows(2).map(|w| dist(w[0], w[1])).sum()
    }
}

/// Path `points` with `interpolation`; `default_radius` is the path's own bending radius, used
/// where a point has none (HPRJ-035).
pub fn evaluate(
    points: &[ControlPoint],
    interpolation: Interpolation,
    default_radius: f64,
) -> Evaluated {
    let pts: Vec<Vec3> = points.iter().map(|p| p.at).collect();
    match interpolation {
        Interpolation::Spline => Evaluated {
            polyline: spline(&pts),
            actual_radius: vec![0.0; pts.len()],
        },
        Interpolation::RoundedCorners => {
            let radius: Vec<f64> = points
                .iter()
                .map(|p| p.radius.unwrap_or(default_radius))
                .collect();
            let (polyline, actual_radius) = rounded(&pts, &radius);
            Evaluated {
                polyline,
                actual_radius,
            }
        }
    }
}

/// The length of the path between control points `from` and `to` (indices, `from < to`): the
/// span routed segments contribute (ADR-0156).
pub fn span_length(
    points: &[ControlPoint],
    interpolation: Interpolation,
    default_radius: f64,
    from: usize,
    to: usize,
) -> f64 {
    if to <= from || to >= points.len() {
        return 0.0;
    }
    let sub = &points[from..=to];
    // A sub-path's corners at its own ends are open; inner corners keep their radii.
    evaluate(sub, interpolation, default_radius).length()
}

/// The tightest radius the path bends with between control points `from` and `to` (indices,
/// `from < to`), those two aside; none where it runs straight. A corner's is the radius it is
/// rounded with, a spline's that of the circle through each three neighbours on its line.
pub fn tightest(
    points: &[ControlPoint],
    interpolation: Interpolation,
    default_radius: f64,
    from: usize,
    to: usize,
) -> Option<f64> {
    if to <= from || to >= points.len() {
        return None;
    }
    let e = evaluate(points, interpolation, default_radius);
    let radii: Vec<f64> = match interpolation {
        Interpolation::RoundedCorners => e.actual_radius[from + 1..to].to_vec(),
        Interpolation::Spline => {
            // The line passes through every control point, in order.
            let mut at = 0;
            let mut ends = [0, e.polyline.len() - 1];
            for (k, p) in points.iter().enumerate().take(to + 1) {
                at += e.polyline[at..]
                    .iter()
                    .position(|q| dist(*q, p.at) < 1e-9)
                    .unwrap_or(0);
                if k == from {
                    ends[0] = at;
                }
            }
            ends[1] = at;
            e.polyline[ends[0]..=ends[1]]
                .windows(3)
                .filter_map(|w| {
                    let (a, b, c) = (dist(w[0], w[1]), dist(w[1], w[2]), dist(w[0], w[2]));
                    let double_area = (w[1] - w[0]).cross(w[2] - w[0]).length();
                    (double_area > 1e-9 * a * b).then(|| a * b * c / (2.0 * double_area))
                })
                .collect()
        }
    };
    radii.into_iter().filter(|r| *r > 0.0).reduce(f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view3d::v3;

    fn cp(x: f64, y: f64, z: f64) -> ControlPoint {
        ControlPoint {
            at: v3(x, y, z),
            radius: None,
        }
    }

    #[test]
    fn a_rounded_corner_bends_with_its_radius() {
        // T10.8 AC: a 3-point bundle with Rounded corners and radius 15 bends with radius 15
        // at its middle point.
        let pts = [
            cp(0.0, 0.0, 0.0),
            cp(100.0, 0.0, 0.0),
            cp(100.0, 100.0, 0.0),
        ];
        let e = evaluate(&pts, Interpolation::RoundedCorners, 15.0);
        assert!((e.actual_radius[1] - 15.0).abs() < 1e-9);
        // The length: two legs shortened by r each, plus a quarter circle.
        let want = 200.0 - 2.0 * 15.0 + std::f64::consts::FRAC_PI_2 * 15.0;
        assert!((e.length() - want).abs() < 0.01, "{} vs {want}", e.length());
        // Every arc point lies 15 from the centre (85, 15).
        let centre = v3(85.0, 15.0, 0.0);
        for p in e.polyline.iter().filter(|p| p.x > 85.0 && p.y < 15.0) {
            assert!(((*p - centre).length() - 15.0).abs() < 1e-6);
        }
        // T10.8 AC: radius 20 on the bundle, 10 on one point: two actual radii.
        let mut four = vec![
            cp(0.0, 0.0, 0.0),
            cp(100.0, 0.0, 0.0),
            cp(100.0, 100.0, 0.0),
            cp(200.0, 100.0, 0.0),
        ];
        four[2].radius = Some(10.0);
        let e = evaluate(&four, Interpolation::RoundedCorners, 20.0);
        assert!((e.actual_radius[1] - 20.0).abs() < 1e-9);
        assert!((e.actual_radius[2] - 10.0).abs() < 1e-9);
        // A radius too large for its legs is reduced.
        let tight = [cp(0.0, 0.0, 0.0), cp(10.0, 0.0, 0.0), cp(10.0, 10.0, 0.0)];
        let e = evaluate(&tight, Interpolation::RoundedCorners, 50.0);
        assert!(e.actual_radius[1] <= 10.0 + 1e-9);
    }

    #[test]
    fn a_spline_passes_through_its_points_and_a_line_stays_straight() {
        let pts = [
            cp(0.0, 0.0, 0.0),
            cp(50.0, 30.0, 0.0),
            cp(100.0, 0.0, 10.0),
            cp(150.0, 20.0, 0.0),
        ];
        let e = evaluate(&pts, Interpolation::Spline, 0.0);
        for p in &pts {
            assert!(e.polyline.iter().any(|q| (*q - p.at).length() < 1e-9));
        }
        let line = [cp(0.0, 0.0, 0.0), cp(50.0, 0.0, 0.0), cp(100.0, 0.0, 0.0)];
        let e = evaluate(&line, Interpolation::Spline, 0.0);
        assert!((e.length() - 100.0).abs() < 1e-6);
        assert!(e.polyline.iter().all(|p| p.y.abs() < 1e-9));
        // Two points: a straight line either way.
        let two = [cp(0.0, 0.0, 0.0), cp(3.0, 4.0, 0.0)];
        assert!((evaluate(&two, Interpolation::Spline, 0.0).length() - 5.0).abs() < 1e-12);
        assert!(
            (span_length(&line, Interpolation::RoundedCorners, 0.0, 0, 1) - 50.0).abs() < 1e-12
        );
    }

    #[test]
    fn the_tightest_bend_of_a_stretch() {
        let pts = [
            cp(0.0, 0.0, 0.0),
            cp(100.0, 0.0, 0.0),
            cp(100.0, 100.0, 0.0),
            cp(300.0, 100.0, 0.0),
        ];
        let round = |a, b| tightest(&pts, Interpolation::RoundedCorners, 15.0, a, b);
        assert_eq!(round(0, 1), None);
        assert!((round(0, 2).unwrap() - 15.0).abs() < 1e-9);
        // A spline through points of a circle of radius 50 bends about as the circle does.
        let circle: Vec<ControlPoint> = (0..=12)
            .map(|k| {
                let t = f64::from(k) * std::f64::consts::PI / 12.0;
                cp(50.0 * t.cos(), 50.0 * t.sin(), 0.0)
            })
            .collect();
        let r = tightest(&circle, Interpolation::Spline, 0.0, 3, 9).unwrap();
        assert!((r - 50.0).abs() < 2.0, "{r}");
        let line = [cp(0.0, 0.0, 0.0), cp(50.0, 0.0, 0.0), cp(100.0, 0.0, 0.0)];
        assert_eq!(tightest(&line, Interpolation::Spline, 0.0, 0, 2), None);
    }
}
