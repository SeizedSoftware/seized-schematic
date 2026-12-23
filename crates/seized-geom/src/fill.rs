//! Drawing aids for formats (GED-054): dashes along an outline, triangles that fill a
//! polygon of any shape, and hatch lines clipped to it.

use crate::{EPS, Point, pt};

/// Splits the open line through `points` into dashes: `pattern` alternates drawn and
/// skipped lengths (mm), starting drawn. An empty pattern gives the line unchanged.
pub fn dash(points: &[Point], pattern: &[f64]) -> Vec<Vec<Point>> {
    if pattern.is_empty() || pattern.iter().sum::<f64>() < EPS || points.len() < 2 {
        return vec![points.to_vec()];
    }
    let mut out = Vec::new();
    let mut current: Vec<Point> = vec![points[0]];
    let (mut k, mut left) = (0, pattern[0]);
    for w in points.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut seg = a.distance(b);
        while seg > EPS {
            let step = left.min(seg);
            let p = a.lerp(b, step / seg);
            if k % 2 == 0 {
                current.push(p);
            }
            seg -= step;
            left -= step;
            a = p;
            if left <= EPS {
                if k % 2 == 0 && current.len() >= 2 {
                    out.push(std::mem::take(&mut current));
                }
                k = (k + 1) % pattern.len();
                left = pattern[k];
                current = if k % 2 == 0 { vec![a] } else { Vec::new() };
            }
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    out
}

/// Triangles covering the simple polygon `polygon` (ear clipping): indices into it.
/// Concave polygons are covered exactly; a self-crossing one as far as it can be.
pub fn triangulate(polygon: &[Point]) -> Vec<[usize; 3]> {
    let n = polygon.len();
    if n < 3 {
        return Vec::new();
    }
    let area: f64 = (0..n)
        .map(|i| polygon[i].cross(polygon[(i + 1) % n]))
        .sum::<f64>();
    let ccw = area > 0.0;
    let mut idx: Vec<usize> = if ccw {
        (0..n).collect()
    } else {
        (0..n).rev().collect()
    };
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let ear = (0..m).find(|&i| {
            let (a, b, c) = (
                polygon[idx[(i + m - 1) % m]],
                polygon[idx[i]],
                polygon[idx[(i + 1) % m]],
            );
            (b - a).cross(c - b) > EPS
                && idx.iter().all(|&j| {
                    let p = polygon[j];
                    p == a || p == b || p == c || !in_triangle(p, a, b, c)
                })
        });
        let Some(i) = ear else { break };
        out.push([idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]]);
        idx.remove(i);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

fn in_triangle(p: Point, a: Point, b: Point, c: Point) -> bool {
    let (d1, d2, d3) = (
        (b - a).cross(p - a),
        (c - b).cross(p - b),
        (a - c).cross(p - c),
    );
    d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0
}

/// Hatch lines at `angle` degrees, `spacing` mm apart, inside `polygon` (even-odd rule).
pub fn hatch(polygon: &[Point], angle: f64, spacing: f64) -> Vec<(Point, Point)> {
    if polygon.len() < 3 || spacing <= EPS {
        return Vec::new();
    }
    // Rotate the polygon so the hatch lines run along x, then scan rows of y.
    let (s, c) = (-angle).to_radians().sin_cos();
    let rot = |p: Point| pt(p.x * c - p.y * s, p.x * s + p.y * c);
    let back = |p: Point| pt(p.x * c + p.y * s, -p.x * s + p.y * c);
    let poly: Vec<Point> = polygon.iter().map(|p| rot(*p)).collect();
    let (lo, hi) = poly.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p.y), hi.max(p.y))
    });
    let mut out = Vec::new();
    let mut y = (lo / spacing).ceil() * spacing;
    while y <= hi {
        let mut xs: Vec<f64> = (0..poly.len())
            .filter_map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                // Half-open on y so a vertex on the row counts once.
                ((a.y <= y) != (b.y <= y)).then(|| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x))
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        for [x0, x1] in xs.as_chunks::<2>().0 {
            out.push((back(pt(*x0, y)), back(pt(*x1, y))));
        }
        y += spacing;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_follow_the_pattern() {
        let line = [pt(0.0, 0.0), pt(10.0, 0.0)];
        let d = dash(&line, &[3.0, 2.0]);
        let lens: Vec<f64> = d
            .iter()
            .map(|s| s[0].distance(*s.last().unwrap()))
            .collect();
        assert_eq!(d.len(), 2);
        assert!((lens[0] - 3.0).abs() < 1e-9 && (lens[1] - 3.0).abs() < 1e-9);
        assert!(d[1][0].approx_eq(pt(5.0, 0.0)));
        assert_eq!(dash(&line, &[]).len(), 1, "solid");
    }

    #[test]
    fn a_concave_polygon_is_covered_by_its_triangles() {
        // An L shape: area 3 squares.
        let l = [
            pt(0.0, 0.0),
            pt(2.0, 0.0),
            pt(2.0, 1.0),
            pt(1.0, 1.0),
            pt(1.0, 2.0),
            pt(0.0, 2.0),
        ];
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let area: f64 = tris
            .iter()
            .map(|[a, b, c]| (l[*b] - l[*a]).cross(l[*c] - l[*a]).abs() / 2.0)
            .sum();
        assert!((area - 3.0).abs() < 1e-9);
        let cw: Vec<Point> = l.iter().rev().copied().collect();
        assert_eq!(triangulate(&cw).len(), 4, "either orientation");
    }

    #[test]
    fn hatch_lines_stay_inside() {
        let square = [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)];
        let h = hatch(&square, 0.0, 2.0);
        assert_eq!(h.len(), 5, "rows at 2, 4, 6, 8 and the bottom edge");
        for (a, b) in &h {
            assert!((a.distance(*b) - 10.0).abs() < 1e-9);
        }
        let diag = hatch(&square, 45.0, 1.0);
        assert!(!diag.is_empty());
        for (a, b) in diag {
            for p in [a, b] {
                assert!(p.x > -1e-9 && p.x < 10.0 + 1e-9 && p.y > -1e-9 && p.y < 10.0 + 1e-9);
            }
        }
    }
}
