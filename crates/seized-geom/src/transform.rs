//! Similarity transforms: move, rotate, mirror and uniform scale (GED-029). Shapes stay the
//! same kind under them (a circle stays a circle), which a general affine map would not keep.

use crate::{Point, pt};

/// `p' = M p + t` with `M` a rotation, mirror and uniform scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    m: [[f64; 2]; 2],
    t: Point,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        m: [[1.0, 0.0], [0.0, 1.0]],
        t: Point::ORIGIN,
    };

    /// The transform of linear part `m` (rows) and shift `t`.
    pub fn of_parts(m: [[f64; 2]; 2], t: Point) -> Self {
        Self { m, t }
    }

    /// The linear part (rows) and the shift.
    pub fn parts(&self) -> ([[f64; 2]; 2], Point) {
        (self.m, self.t)
    }

    /// The linear part only, about the origin.
    pub fn linear(&self) -> Self {
        Self::of_parts(self.m, Point::ORIGIN)
    }

    pub fn translate(d: Point) -> Self {
        Self {
            t: d,
            ..Self::IDENTITY
        }
    }

    /// Rotation by `angle` degrees (counter-clockwise) about `center`.
    pub fn rotate(angle: f64, center: Point) -> Self {
        // Quarter turns exactly: sin_cos of π/2 leaves 6e-17 where 0 belongs, and points
        // turned by 90° would no longer sit on the grid or compare equal.
        let (s, c) = match angle.rem_euclid(360.0) {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => angle.to_radians().sin_cos(),
        };
        Self::about(
            Transform {
                m: [[c, -s], [s, c]],
                t: Point::ORIGIN,
            },
            center,
        )
    }

    /// Mirror about the line through `a` and `b`.
    pub fn mirror(a: Point, b: Point) -> Self {
        let d = b - a;
        let len2 = d.dot(d).max(f64::MIN_POSITIVE);
        let (x, y) = (d.x, d.y);
        Self::about(
            Transform {
                m: [
                    [(x * x - y * y) / len2, 2.0 * x * y / len2],
                    [2.0 * x * y / len2, (y * y - x * x) / len2],
                ],
                t: Point::ORIGIN,
            },
            a,
        )
    }

    /// Uniform scaling by `factor` about `center`.
    pub fn scale(factor: f64, center: Point) -> Self {
        Self::about(
            Transform {
                m: [[factor, 0.0], [0.0, factor]],
                t: Point::ORIGIN,
            },
            center,
        )
    }

    /// `linear` applied about `center` instead of the origin.
    fn about(linear: Transform, center: Point) -> Self {
        Transform {
            t: center - linear.apply_vector(center),
            ..linear
        }
    }

    /// First `self`, then `next`.
    pub fn then(self, next: Transform) -> Transform {
        let a = next.m;
        let b = self.m;
        Transform {
            m: [
                [
                    a[0][0] * b[0][0] + a[0][1] * b[1][0],
                    a[0][0] * b[0][1] + a[0][1] * b[1][1],
                ],
                [
                    a[1][0] * b[0][0] + a[1][1] * b[1][0],
                    a[1][0] * b[0][1] + a[1][1] * b[1][1],
                ],
            ],
            t: next.apply(self.t),
        }
    }

    pub fn apply(&self, p: Point) -> Point {
        self.apply_vector(p) + self.t
    }

    /// The linear part only (directions, sizes).
    pub fn apply_vector(&self, v: Point) -> Point {
        pt(
            self.m[0][0] * v.x + self.m[0][1] * v.y,
            self.m[1][0] * v.x + self.m[1][1] * v.y,
        )
    }

    /// How lengths change.
    pub fn scale_factor(&self) -> f64 {
        self.determinant().abs().sqrt()
    }

    /// Whether orientation flips (a mirror is part of it).
    pub fn mirrors(&self) -> bool {
        self.determinant() < 0.0
    }

    /// How directions turn, in degrees (after the mirror, if any).
    pub fn angle_of(&self, angle: f64) -> f64 {
        self.apply_vector(Point::ORIGIN.polar(1.0, angle)).angle()
    }

    /// Whether directions change: a rotation or a mirror is part of it (not only a move or
    /// a scale).
    pub fn turns(&self) -> bool {
        // Without a mirror the linear part is `k·[[c, -s], [s, c]]`: it turns unless s = 0
        // and c > 0 (a half turn has s = 0 too).
        self.mirrors() || self.m[1][0].abs() > 1e-9 * self.scale_factor() || self.m[0][0] < 0.0
    }

    /// Whether it keeps forms: a move, turn, mirror and even scale, no stretch or skew.
    pub fn is_similarity(&self) -> bool {
        let [[a, c], [b, d]] = self.m;
        let near = 1e-9 * (a * a + b * b).max(c * c + d * d).max(f64::MIN_POSITIVE);
        (a * a + b * b - c * c - d * d).abs() <= near && (a * c + b * d).abs() <= near
    }

    fn determinant(&self) -> f64 {
        self.m[0][0] * self.m[1][1] - self.m[0][1] * self.m[1][0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_mirror_scale_and_compose() {
        let r = Transform::rotate(90.0, pt(1.0, 0.0));
        assert!(r.apply(pt(2.0, 0.0)).approx_eq(pt(1.0, 1.0)));
        let m = Transform::mirror(pt(0.0, 0.0), pt(0.0, 1.0)); // the y axis
        assert!(m.apply(pt(3.0, 2.0)).approx_eq(pt(-3.0, 2.0)));
        assert!(r.turns() && m.turns());
        assert!(!Transform::scale(2.0, pt(1.0, 1.0)).turns());
        assert!(!Transform::translate(pt(1.0, 1.0)).turns());
        assert!(Transform::rotate(180.0, pt(0.0, 0.0)).turns());
        assert!(m.mirrors() && !r.mirrors());
        let s = Transform::scale(2.0, pt(1.0, 1.0));
        assert!(s.apply(pt(2.0, 3.0)).approx_eq(pt(3.0, 5.0)));
        assert!((s.scale_factor() - 2.0).abs() < 1e-12);
        let both = Transform::translate(pt(1.0, 0.0)).then(Transform::rotate(90.0, Point::ORIGIN));
        assert!(
            both.apply(pt(1.0, 0.0)).approx_eq(pt(0.0, 2.0)),
            "move, then rotate"
        );
        assert!((r.angle_of(0.0) - 90.0).abs() < 1e-9);
    }
}
