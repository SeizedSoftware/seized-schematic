//! 2D geometry of page content (ADR-0007): points, rectangles, transforms and shapes with
//! bounds, distances, intersections, hit tests and snap points. Units are millimetres on the
//! page, origin at the lower left, y up; angles are degrees, counter-clockwise.
//!
//! Pure: no UI, no storage. Shapes serialize with serde for storage by `seized-core`.

pub mod band;
mod construct;
pub mod design;
mod dimension;
pub mod drawn;
mod fields;
mod fill;
pub mod harness_path;
pub mod leading;
pub mod model3d;
mod path;
pub mod pick3d;
pub mod primitives;
pub mod projection;
mod shape;
pub mod texture;
mod transform;
pub mod view3d;

pub use construct::{
    Corner, End, change_length, corner_at, join_corner, lengthen, nearer_end, round_corner,
};
pub use dimension::{BASELINE_STEP, Chain, Dim, DimKind, DimLine, DimPart, HelpLines, readable};
pub use fields::Field;
pub use fill::{dash, hatch, triangulate};
pub use path::{Path, Step, cut_off};
pub use shape::{ArcSpan, EllipseSpan, Shape, bulge_arc, bulge_of};
pub use transform::Transform;

use serde::{Deserialize, Serialize};

/// Distances below this count as equal (1 nm on the page).
pub const EPS: f64 = 1e-6;

/// A point (or vector) on the page, in mm.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Shorthand for [`Point::new`].
pub const fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

impl Point {
    pub const ORIGIN: Point = pt(0.0, 0.0);

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The point at `angle` degrees and distance `r` from `self` (polar coordinates).
    pub fn polar(self, r: f64, angle: f64) -> Point {
        let a = angle.to_radians();
        pt(self.x + r * a.cos(), self.y + r * a.sin())
    }

    pub fn dot(self, o: Point) -> f64 {
        self.x * o.x + self.y * o.y
    }

    /// z of the 3D cross product: positive when `o` lies counter-clockwise of `self`.
    pub fn cross(self, o: Point) -> f64 {
        self.x * o.y - self.y * o.x
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn distance(self, o: Point) -> f64 {
        (self - o).length()
    }

    /// Direction of the vector in degrees, in (-180, 180].
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x).to_degrees()
    }

    /// Halfway to `o`.
    pub fn mid(self, o: Point) -> Point {
        pt((self.x + o.x) / 2.0, (self.y + o.y) / 2.0)
    }

    /// `self + (o - self) * t`.
    pub fn lerp(self, o: Point, t: f64) -> Point {
        self + (o - self) * t
    }

    pub fn approx_eq(self, o: Point) -> bool {
        self.distance(o) < EPS
    }
}

impl std::ops::Add for Point {
    type Output = Point;
    fn add(self, o: Point) -> Point {
        pt(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        pt(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f64> for Point {
    type Output = Point;
    fn mul(self, k: f64) -> Point {
        pt(self.x * k, self.y * k)
    }
}

impl std::ops::Neg for Point {
    type Output = Point;
    fn neg(self) -> Point {
        pt(-self.x, -self.y)
    }
}

/// An axis-aligned rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    /// The rectangle spanned by two corners in any order.
    pub fn from_corners(a: Point, b: Point) -> Self {
        Self {
            min: pt(a.x.min(b.x), a.y.min(b.y)),
            max: pt(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    /// The smallest rectangle holding `points`; `None` for none.
    pub fn around(points: impl IntoIterator<Item = Point>) -> Option<Self> {
        let mut it = points.into_iter();
        let first = it.next()?;
        Some(it.fold(Rect::from_corners(first, first), |r, p| {
            r.union(Rect::from_corners(p, p))
        }))
    }

    pub fn union(self, o: Rect) -> Rect {
        Rect {
            min: pt(self.min.x.min(o.min.x), self.min.y.min(o.min.y)),
            max: pt(self.max.x.max(o.max.x), self.max.y.max(o.max.y)),
        }
    }

    pub fn width(self) -> f64 {
        self.max.x - self.min.x
    }

    pub fn height(self) -> f64 {
        self.max.y - self.min.y
    }

    pub fn center(self) -> Point {
        self.min.mid(self.max)
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.min.x - EPS
            && p.x <= self.max.x + EPS
            && p.y >= self.min.y - EPS
            && p.y <= self.max.y + EPS
    }

    /// Whether `o` lies entirely inside.
    pub fn contains_rect(self, o: Rect) -> bool {
        self.contains(o.min) && self.contains(o.max)
    }

    pub fn intersects(self, o: Rect) -> bool {
        self.min.x <= o.max.x + EPS
            && o.min.x <= self.max.x + EPS
            && self.min.y <= o.max.y + EPS
            && o.min.y <= self.max.y + EPS
    }

    /// Grown by `d` on every side.
    pub fn expand(self, d: f64) -> Rect {
        Rect {
            min: pt(self.min.x - d, self.min.y - d),
            max: pt(self.max.x + d, self.max.y + d),
        }
    }

    /// The four corners, counter-clockwise from the lower left.
    pub fn corners(self) -> [Point; 4] {
        [
            self.min,
            pt(self.max.x, self.min.y),
            self.max,
            pt(self.min.x, self.max.y),
        ]
    }
}

/// Distance from `p` to the segment `a`–`b`, and the nearest point on it.
pub fn segment_nearest(p: Point, a: Point, b: Point) -> (f64, Point) {
    let ab = b - a;
    let len2 = ab.dot(ab);
    let t = if len2 < EPS * EPS {
        0.0
    } else {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    };
    let q = a + ab * t;
    (p.distance(q), q)
}

/// The intersection of segments `a`–`b` and `c`–`d`, if they cross or touch.
pub fn segment_intersection(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let r = b - a;
    let s = d - c;
    let denom = r.cross(s);
    if denom.abs() < EPS * EPS {
        return None; // parallel (overlapping collinear segments have no single crossing)
    }
    let t = (c - a).cross(s) / denom;
    let u = (c - a).cross(r) / denom;
    let tol = EPS / r.length().max(s.length()).max(EPS);
    ((-tol..=1.0 + tol).contains(&t) && (-tol..=1.0 + tol).contains(&u)).then(|| a + r * t)
}

/// Where the infinite lines through `a`–`b` and `c`–`d` meet.
pub fn line_intersection(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let r = b - a;
    let s = d - c;
    let denom = r.cross(s);
    (denom.abs() >= EPS * EPS).then(|| a + r * ((c - a).cross(s) / denom))
}

/// The circle through three points: centre and radius. `None` when they lie on a line.
pub fn circle_through(a: Point, b: Point, c: Point) -> Option<(Point, f64)> {
    let center = line_intersection(
        a.mid(b),
        a.mid(b) + pt(-(b - a).y, (b - a).x),
        b.mid(c),
        b.mid(c) + pt(-(c - b).y, (c - b).x),
    )?;
    Some((center, center.distance(a)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_cross_touch_or_miss() {
        let x = segment_intersection(pt(0.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0), pt(10.0, 0.0));
        assert!(x.unwrap().approx_eq(pt(5.0, 5.0)));
        let touch = segment_intersection(pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 0.0), pt(10.0, 5.0));
        assert!(touch.unwrap().approx_eq(pt(10.0, 0.0)), "end points touch");
        assert!(
            segment_intersection(pt(0.0, 0.0), pt(1.0, 0.0), pt(2.0, -1.0), pt(2.0, 1.0)).is_none()
        );
        assert!(
            segment_intersection(pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0), pt(1.0, 1.0)).is_none(),
            "parallel"
        );
    }

    #[test]
    fn nearest_point_on_a_segment_is_clamped() {
        let (d, q) = segment_nearest(pt(5.0, 3.0), pt(0.0, 0.0), pt(10.0, 0.0));
        assert!((d - 3.0).abs() < EPS && q.approx_eq(pt(5.0, 0.0)));
        let (d, q) = segment_nearest(pt(-4.0, 3.0), pt(0.0, 0.0), pt(10.0, 0.0));
        assert!((d - 5.0).abs() < EPS && q.approx_eq(Point::ORIGIN));
    }

    #[test]
    fn circle_through_three_points() {
        // GED-034 acceptance: the circle passes through all three points.
        let (a, b, c) = (pt(0.0, 0.0), pt(4.0, 0.0), pt(0.0, 3.0));
        let (center, r) = circle_through(a, b, c).unwrap();
        for p in [a, b, c] {
            assert!((center.distance(p) - r).abs() < EPS);
        }
        assert!((r - 2.5).abs() < EPS);
        assert!(
            circle_through(a, pt(1.0, 1.0), pt(2.0, 2.0)).is_none(),
            "collinear"
        );
    }

    #[test]
    fn rectangles() {
        let r = Rect::from_corners(pt(5.0, 1.0), pt(1.0, 4.0));
        assert_eq!((r.width(), r.height()), (4.0, 3.0));
        assert!(r.contains(pt(1.0, 1.0)) && !r.contains(pt(0.0, 0.0)));
        let around = Rect::around([pt(1.0, 2.0), pt(-1.0, 5.0), pt(3.0, 0.0)]).unwrap();
        assert_eq!(around, Rect::from_corners(pt(-1.0, 0.0), pt(3.0, 5.0)));
        assert!(around.contains_rect(Rect::from_corners(pt(0.0, 1.0), pt(1.0, 2.0))));
        assert!(r.intersects(around));
        assert!(!r.intersects(Rect::from_corners(pt(6.0, 6.0), pt(7.0, 7.0))));
        assert!(Point::ORIGIN.polar(2.0, 90.0).approx_eq(pt(0.0, 2.0)));
    }
}
