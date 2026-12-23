//! Leading part geometry (T10.21, ADR-0160; spec HLIB-052): a leading path's bends against
//! its minimum bending radius, control points inserted on it, and how it is drawn.

use crate::view3d::{Mesh, Vec3};

/// The radius of the circle through `a`, `b` and `c`: the path's bend at `b`; infinite for
/// three points on a line.
pub fn bend_radius(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let (ab, bc, ca) = ((b - a).length(), (c - b).length(), (a - c).length());
    let area2 = (b - a).cross(c - a).length();
    if area2 < 1e-12 {
        return f64::INFINITY;
    }
    ab * bc * ca / (2.0 * area2)
}

/// The interior points whose bend is tighter than `min_radius` (HLIB-052: highlighted).
pub fn tight_bends(points: &[Vec3], min_radius: f64) -> Vec<usize> {
    (1..points.len().saturating_sub(1))
        .filter(|&k| bend_radius(points[k - 1], points[k], points[k + 1]) < min_radius)
        .collect()
}

/// The path with a control point at `p` (HLIB-052: clicking the path makes it flexible
/// there): inserted on the nearest segment, projected onto it. Returns the new point's
/// index.
pub fn insert_control_point(points: &mut Vec<Vec3>, p: Vec3) -> Option<usize> {
    let (k, q, _) = points
        .windows(2)
        .enumerate()
        .map(|(k, w)| {
            let d = w[1] - w[0];
            let len2 = d.dot(d);
            let s = if len2 < 1e-24 {
                0.0
            } else {
                ((p - w[0]).dot(d) / len2).clamp(0.0, 1.0)
            };
            let q = w[0] + d * s;
            (k, q, (p - q).length())
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))?;
    points.insert(k + 1, q);
    Some(k + 1)
}

/// The path's length.
pub fn length(points: &[Vec3]) -> f64 {
    points.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// The path drawn as a tube of its diameter, the segments around tight bends in `tight`
/// colour (HLIB-052).
pub fn mesh(
    points: &[Vec3],
    diameter: f64,
    min_radius: f64,
    color: [f32; 4],
    tight: [f32; 4],
) -> Vec<Mesh> {
    let bad = tight_bends(points, min_radius);
    let r = (diameter / 2.0).max(0.05);
    points
        .windows(2)
        .enumerate()
        .map(|(k, w)| {
            let c = if bad.contains(&k) || bad.contains(&(k + 1)) {
                tight
            } else {
                color
            };
            Mesh::tube(w, r, 12, c)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view3d::v3;

    #[test]
    fn a_tight_bend_is_found_and_a_control_point_lands_on_the_path() {
        // A quarter circle of radius 10 sampled at 0°, 45°, 90°: the bend is radius 10.
        let r = 10.0;
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let arc = [v3(r, 0.0, 0.0), v3(r * s, r * s, 0.0), v3(0.0, r, 0.0)];
        assert!((bend_radius(arc[0], arc[1], arc[2]) - r).abs() < 1e-9);
        assert!(tight_bends(&arc, 5.0).is_empty());
        assert_eq!(tight_bends(&arc, 15.0), vec![1]);
        assert!(bend_radius(v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(2.0, 0.0, 0.0)).is_infinite());
        let mut path = vec![v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(10.0, 10.0, 0.0)];
        assert_eq!(insert_control_point(&mut path, v3(4.0, 1.0, 0.0)), Some(1));
        assert_eq!(path[1], v3(4.0, 0.0, 0.0));
        assert!((length(&path) - 20.0).abs() < 1e-9);
        let m = mesh(&path, 2.0, 50.0, [1.0; 4], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(m.len(), 3);
        // The corner at (10, 0) is tight: its two segments are highlighted, the first not.
        assert_eq!(m[0].color, [1.0; 4]);
        assert_eq!(m[2].color, [1.0, 0.0, 0.0, 1.0]);
    }
}
