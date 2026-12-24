//! A flat band folded along a polyline (HWS-005: ribbon cables): between two points it is a
//! thin box, at a point it bends with the path, or is folded over like a strip of paper.

use crate::view3d::{Mesh, Vec3, v3};

/// What a band does at a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Crease {
    #[default]
    Bend,
    /// Folded once: its other face is on top behind the fold, which lies over (`up`) or
    /// under what comes before.
    Once { up: bool },
    /// Folded twice: the same face stays on top; the corner between the folds shows to the
    /// left or right.
    Twice { up: bool, left: bool },
}

/// A stretch of band: its middle line, its face's normal, and how its two ends are cut: the
/// direction from the middle to the right edge there.
struct Strip {
    ends: [Vec3; 2],
    normal: Vec3,
    cuts: [Vec3; 2],
}

/// `n` turned as `a` is turned the shortest way into `b`.
fn turned(n: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let axis = a.cross(b);
    let c = a.dot(b);
    if c < -0.999 {
        // Straight back over itself: turned over about its own side.
        return n * -1.0;
    }
    n + axis.cross(n) + axis.cross(axis.cross(n)) * (1.0 / (1.0 + c))
}

/// The edge of a strip running along `t` with face `n` and half width `half` cut along
/// `cut`; square where the cut would run along the strip.
fn edge(t: Vec3, n: Vec3, cut: Vec3, half: f64) -> Vec3 {
    let side = t.cross(n);
    let cut = cut - n * cut.dot(n);
    let across = cut.dot(side);
    // Sharper than this the tip would run away along the strip.
    if across.abs() < 0.2 * cut.length() || cut.length() < 1e-9 {
        return side * half;
    }
    cut * (half / across)
}

/// The band through `points`, `widths` wide from each point to the next and `height` thick,
/// with a crease at each point (those at its two ends say nothing), its face up where it
/// starts as far as its direction allows.
pub fn band(
    points: &[Vec3],
    creases: &[Crease],
    widths: &[f64],
    height: f64,
    color: [f32; 4],
) -> Mesh {
    let mut mesh = Mesh {
        color,
        ..Mesh::default()
    };
    let steps: Vec<(usize, Vec3)> = points
        .windows(2)
        .enumerate()
        .filter(|(_, w)| (w[1] - w[0]).length() > 1e-9)
        .map(|(k, w)| (k, (w[1] - w[0]).normalized()))
        .collect();
    let Some((_, first)) = steps.first() else {
        return mesh;
    };
    let up = if first.z.abs() < 0.9 {
        v3(0.0, 0.0, 1.0)
    } else {
        v3(1.0, 0.0, 0.0)
    };
    let mut normal = first.cross(up).cross(*first).normalized();
    let mut lift = v3(0.0, 0.0, 0.0);
    let mut start = first.cross(normal);
    for (n, (k, t)) in steps.iter().enumerate() {
        let half = widths.get(*k).copied().unwrap_or(1.0) / 2.0;
        let side = t.cross(normal);
        let (mut end, mut next) = (side, None);
        if let Some((j, b)) = steps.get(n + 1) {
            let along = normal;
            let after = turned(normal, *t, *b);
            let step = |up: bool, by: f64| along * (if up { height * by } else { -height * by });
            next = Some(match creases.get(*j).copied().unwrap_or_default() {
                Crease::Bend => {
                    end = normal.cross(*t + *b);
                    (after, after.cross(*t + *b), lift)
                }
                Crease::Once { up } => {
                    // The fold runs between the two directions, and the face turns over.
                    end = *t + *b;
                    (after * -1.0, *t + *b, lift + step(up, 1.0))
                }
                Crease::Twice { up, left } => {
                    let to = if left { -1.0 } else { 1.0 };
                    end = *t + side * to;
                    let back = *b - b.cross(after) * to;
                    (after, back, lift + step(up, 2.0))
                }
            });
        }
        strip(
            &mut mesh,
            &Strip {
                ends: [points[*k] + lift, points[*k + 1] + lift],
                normal,
                cuts: [edge(*t, normal, start, half), edge(*t, normal, end, half)],
            },
            height,
        );
        if let Some((face, cut, offset)) = next {
            (normal, start, lift) = (face, cut, offset);
        }
    }
    mesh
}

fn strip(mesh: &mut Mesh, s: &Strip, height: f64) {
    let from = mesh.positions.len() as u32;
    let half = s.normal * (height / 2.0);
    for (p, cut) in s.ends.iter().zip(s.cuts) {
        // Right and left below, left and right above.
        mesh.positions.extend([
            *p + cut - half,
            *p - cut - half,
            *p - cut + half,
            *p + cut + half,
        ]);
    }
    let mut quad = |a: u32, b: u32, c: u32, d: u32| {
        mesh.triangles.push([from + a, from + b, from + c]);
        mesh.triangles.push([from + a, from + c, from + d]);
    };
    for k in 0..4 {
        let l = (k + 1) % 4;
        quad(k, k + 4, l + 4, l);
    }
    quad(0, 1, 2, 3);
    quad(7, 6, 5, 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(m: &Mesh, p: Vec3) -> bool {
        m.positions.iter().any(|q| (*q - p).length() < 1e-6)
    }

    #[test]
    fn a_band_folds_over_at_a_corner() {
        let points = [
            v3(0.0, 0.0, 0.0),
            v3(100.0, 0.0, 0.0),
            v3(100.0, 100.0, 0.0),
        ];
        let of = |c| {
            let creases = [Crease::Bend, c, Crease::Bend];
            band(&points, &creases, &[20.0, 20.0], 1.0, [1.0; 4])
        };
        // Bent it is mitred: the inner corner is nearer.
        let bent = of(Crease::Bend);
        assert!(at(&bent, v3(90.0, 10.0, 0.5)) && at(&bent, v3(110.0, -10.0, 0.5)));
        // Folded the crease runs the other way, and the rest lies on top.
        let up = of(Crease::Once { up: true });
        assert!(at(&up, v3(110.0, 10.0, 0.5)) && at(&up, v3(90.0, -10.0, 0.5)));
        let top = |m: &Mesh| m.positions.iter().map(|p| p.z).fold(f64::MIN, f64::max);
        let bottom = |m: &Mesh| m.positions.iter().map(|p| p.z).fold(f64::MAX, f64::min);
        assert!((top(&up) - 1.5).abs() < 1e-9 && (bottom(&up) + 0.5).abs() < 1e-9);
        let down = of(Crease::Once { up: false });
        assert!((bottom(&down) + 1.5).abs() < 1e-9);
        let twice = of(Crease::Twice {
            up: true,
            left: true,
        });
        assert!((top(&twice) - 2.5).abs() < 1e-9);
        // Closed all round: every edge has two faces.
        for m in [&bent, &up, &twice] {
            assert_eq!((m.positions.len(), m.triangles.len()), (16, 24));
        }
    }

    #[test]
    fn a_band_follows_a_path_out_of_its_plane() {
        let points = [
            v3(0.0, 0.0, 0.0),
            v3(100.0, 0.0, 0.0),
            v3(100.0, 0.0, 100.0),
        ];
        let m = band(&points, &[], &[20.0, 10.0], 1.0, [1.0; 4]);
        // Its width stays across the bend, narrower behind it.
        let wide = |x: f64, z: f64| {
            let near = |p: &&Vec3| (p.x - x).abs() < 1.0 && (p.z - z).abs() < 1.0;
            m.positions
                .iter()
                .filter(near)
                .map(|p| p.y)
                .fold(0.0, f64::max)
        };
        assert!((wide(0.0, 0.0) - 10.0).abs() < 1e-9);
        assert!((wide(100.0, 100.0) - 5.0).abs() < 1e-9);
    }
}
