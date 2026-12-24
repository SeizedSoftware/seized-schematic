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

/// What closed `contours` enclose: each outer one with the holes right inside it. Contours
/// inside a hole are solid again.
pub fn regions(contours: &[Vec<Point>]) -> Vec<(&Vec<Point>, Vec<Vec<Point>>)> {
    let depth: Vec<usize> = contours
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let around = |(j, o): (usize, &Vec<Point>)| j != i && inside(c[0], o);
            contours.iter().enumerate().filter(|o| around(*o)).count()
        })
        .collect();
    let solid = contours
        .iter()
        .enumerate()
        .filter(|(i, _)| depth[*i].is_multiple_of(2));
    solid
        .map(|(i, outer)| {
            let holes = contours
                .iter()
                .enumerate()
                .filter(|(j, h)| depth[*j] == depth[i] + 1 && inside(h[0], outer))
                .map(|(_, h)| h.clone())
                .collect();
            (outer, holes)
        })
        .collect()
}

/// Whether `p` lies inside the closed polygon `c` (even-odd rule).
fn inside(p: Point, c: &[Point]) -> bool {
    let mut inside = false;
    for i in 0..c.len() {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

/// Polygon `outer` with `holes` cut into it as one closed walk: each hole joined to it by a
/// line there and back where nothing lies between, so that [`triangulate`] covers what is
/// left. The holes lie inside `outer` and apart from each other.
pub fn with_holes(outer: &[Point], holes: &[Vec<Point>]) -> Vec<Point> {
    let area =
        |p: &[Point]| -> f64 { (0..p.len()).map(|i| p[i].cross(p[(i + 1) % p.len()])).sum() };
    let turned = |p: &[Point], ccw: bool| -> Vec<Point> {
        let mut p = p.to_vec();
        if (area(&p) > 0.0) != ccw {
            p.reverse();
        }
        p
    };
    let mut walk = turned(outer, true);
    let mut left: Vec<Vec<Point>> = holes
        .iter()
        .filter(|h| h.len() > 2)
        .map(|h| turned(h, false))
        .collect();
    while !left.is_empty() {
        // The shortest join is never crossed by another edge.
        let mut best = (f64::MAX, 0, 0, 0);
        for (h, hole) in left.iter().enumerate() {
            for (j, q) in hole.iter().enumerate() {
                for (i, p) in walk.iter().enumerate() {
                    let d = p.distance(*q);
                    if d < best.0 && opens_to(&walk, i, *q) {
                        best = (d, h, j, i);
                    }
                }
            }
        }
        let (d, h, j, i) = best;
        if d == f64::MAX {
            break;
        }
        let hole = left.remove(h);
        let mut round: Vec<Point> = (0..=hole.len())
            .map(|k| hole[(j + k) % hole.len()])
            .collect();
        round.push(walk[i]);
        walk.splice(i + 1..i + 1, round);
    }
    walk
}

/// Whether `q` lies on the inner side of counter-clockwise `walk` at its corner `i`: of the
/// two passes of a joined corner only one faces a given direction.
fn opens_to(walk: &[Point], i: usize, q: Point) -> bool {
    let n = walk.len();
    let (a, b, c) = (walk[(i + n - 1) % n], walk[i], walk[(i + 1) % n]);
    let (left_of_in, left_of_out) = ((b - a).cross(q - b) > 0.0, (c - b).cross(q - b) > 0.0);
    if (b - a).cross(c - b) >= 0.0 {
        left_of_in && left_of_out
    } else {
        left_of_in || left_of_out
    }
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
    fn holes_are_left_out_of_the_triangles() {
        let rect = |x: f64, y: f64, w: f64, h: f64| {
            vec![pt(x, y), pt(x + w, y), pt(x + w, y + h), pt(x, y + h)]
        };
        let holes = [
            rect(10.0, 10.0, 20.0, 20.0),
            rect(40.0, 10.0, 20.0, 20.0),
            rect(70.0, 5.0, 10.0, 30.0),
        ];
        let walk = with_holes(&rect(0.0, 0.0, 100.0, 40.0), &holes);
        let covered: f64 = triangulate(&walk)
            .iter()
            .map(|[a, b, c]| (walk[*b] - walk[*a]).cross(walk[*c] - walk[*a]) / 2.0)
            .sum();
        assert!(
            (covered - (4000.0 - 400.0 - 400.0 - 300.0)).abs() < 1e-6,
            "{covered}"
        );
    }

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
