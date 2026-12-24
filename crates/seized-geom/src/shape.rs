//! Shapes of graphical elements (GED-033, GED-034, GED-036) and what editing needs of them:
//! bounds, transforms, distances, hit tests, selection by rectangle, snap points and
//! intersections.

use serde::{Deserialize, Serialize};

use crate::{
    EPS, Point, Rect, Transform, circle_through, pt, segment_intersection, segment_nearest,
};

/// Part of a circle: from `start` degrees, `sweep` degrees counter-clockwise (positive).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ArcSpan {
    pub center: Point,
    pub radius: f64,
    pub start: f64,
    pub sweep: f64,
}

impl ArcSpan {
    /// The arc from `a` through `b` to `c` (GED-034: arc through three points).
    pub fn through(a: Point, b: Point, c: Point) -> Option<ArcSpan> {
        let (center, radius) = circle_through(a, b, c)?;
        let ang = |p: Point| (p - center).angle();
        let (sa, sb, sc) = (ang(a), ang(b), ang(c));
        let ccw = |from: f64, to: f64| (to - from).rem_euclid(360.0);
        // Counter-clockwise from a to c unless b is not on that way.
        let (start, sweep) = if ccw(sa, sb) <= ccw(sa, sc) {
            (sa, ccw(sa, sc))
        } else {
            (sc, ccw(sc, sa))
        };
        Some(ArcSpan {
            center,
            radius,
            start,
            sweep,
        })
    }

    pub fn end(&self) -> f64 {
        self.start + self.sweep
    }

    pub fn point_at(&self, angle: f64) -> Point {
        self.center.polar(self.radius, angle)
    }

    pub fn start_point(&self) -> Point {
        self.point_at(self.start)
    }

    pub fn end_point(&self) -> Point {
        self.point_at(self.end())
    }

    /// Whether the direction `angle` (degrees) lies within the span.
    pub fn covers(&self, angle: f64) -> bool {
        self.sweep >= 360.0 - EPS || (angle - self.start).rem_euclid(360.0) <= self.sweep + 1e-9
    }

    fn transform(&self, t: &Transform) -> ArcSpan {
        let (start, end) = (t.angle_of(self.start), t.angle_of(self.end()));
        ArcSpan {
            center: t.apply(self.center),
            radius: self.radius * t.scale_factor(),
            // A mirror reverses the direction: the old end is the new start.
            start: if t.mirrors() { end } else { start },
            sweep: self.sweep,
        }
    }

    /// Nearest point of the arc to `p`.
    fn nearest(&self, p: Point) -> Point {
        let a = (p - self.center).angle();
        if p.distance(self.center) > EPS && self.covers(a) {
            return self.point_at(a);
        }
        let (s, e) = (self.start_point(), self.end_point());
        if p.distance(s) <= p.distance(e) { s } else { e }
    }
}

/// The geometry of one element (ADR-0007). Stored as JSON with a `kind` tag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    /// An anchor (insertion point of a text, image, …).
    Point {
        at: Point,
    },
    Line {
        a: Point,
        b: Point,
    },
    /// Open polyline, or a polygon when `closed`.
    Polyline {
        points: Vec<Point>,
        closed: bool,
        /// Arc segments (ADR-0010): for the segment from each point to the next (the last
        /// back to the first when closed), the tangent of a quarter of its arc's sweep,
        /// positive counter-clockwise, as DXF has it; 0 or missing is straight. Empty when
        /// every segment is straight.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bulges: Vec<f64>,
    },
    /// From `corner`, `width` along `angle` degrees and `height` 90° counter-clockwise of it.
    Rectangle {
        corner: Point,
        width: f64,
        height: f64,
        angle: f64,
    },
    Circle {
        center: Point,
        radius: f64,
    },
    Arc(ArcSpan),
    /// An arc closed by its two radii.
    Sector(ArcSpan),
    /// Radii `rx` along `angle` degrees and `ry` across it.
    Ellipse {
        center: Point,
        rx: f64,
        ry: f64,
        angle: f64,
    },
    /// Part of an ellipse (cut off from one, or read from DXF).
    EllipticArc(EllipseSpan),
    /// A cubic curve from `start` to `end` with two control points giving the tangents.
    Spline {
        start: Point,
        c1: Point,
        c2: Point,
        end: Point,
    },
    /// A dimension (ADR-0012): what it measures; its lines derive from it.
    Dimension(crate::Dim),
}

/// Part of an ellipse (GED-015): radii `rx` along `angle` degrees and `ry` across it, from
/// the parameter `start` degrees through `sweep` degrees, counter-clockwise when positive.
/// The parameter is the ellipse's own angle (x = rx cos t, y = ry sin t), as DXF has it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EllipseSpan {
    pub center: Point,
    pub rx: f64,
    pub ry: f64,
    pub angle: f64,
    pub start: f64,
    pub sweep: f64,
}

impl EllipseSpan {
    /// The point at parameter `t` degrees.
    pub fn point_at(&self, t: f64) -> Point {
        let (s, c) = t.to_radians().sin_cos();
        self.center
            + Transform::rotate(self.angle, Point::ORIGIN).apply(pt(self.rx * c, self.ry * s))
    }

    pub fn start_point(&self) -> Point {
        self.point_at(self.start)
    }

    pub fn end_point(&self) -> Point {
        self.point_at(self.start + self.sweep)
    }

    /// The parameter (degrees) of the point of the ellipse in the direction of `p`.
    pub fn param_of(&self, p: Point) -> f64 {
        let q = Transform::rotate(-self.angle, Point::ORIGIN).apply(p - self.center);
        if self.rx < EPS || self.ry < EPS {
            return 0.0;
        }
        (q.y / self.ry).atan2(q.x / self.rx).to_degrees()
    }

    /// Whether parameter `t` lies on the span.
    pub fn covers(&self, t: f64) -> bool {
        ((t - self.start) * self.sweep.signum()).rem_euclid(360.0) <= self.sweep.abs() + 1e-9
    }

    fn transform(&self, t: &Transform) -> EllipseSpan {
        let s = t.scale_factor();
        // Mirrored, the minor axis points the other way: the parameter runs backwards.
        let (start, sweep) = if t.mirrors() {
            (-self.start, -self.sweep)
        } else {
            (self.start, self.sweep)
        };
        EllipseSpan {
            center: t.apply(self.center),
            rx: self.rx * s,
            ry: self.ry * s,
            angle: t.angle_of(self.angle),
            start,
            sweep,
        }
    }

    /// The span as points no farther than `tol` from it.
    fn points(&self, tol: f64) -> Vec<Point> {
        let n = arc_steps(self.rx.max(self.ry), self.sweep, tol);
        (0..=n)
            .map(|k| self.point_at(self.start + self.sweep * k as f64 / n as f64))
            .collect()
    }
}

/// The straight and circular pieces of an outline, for exact intersections.
enum Piece {
    Segment(Point, Point),
    Arc(ArcSpan),
}

/// The arc of a polyline segment from `a` to `b` with `bulge` (ADR-0010); `None` when the
/// segment is straight.
pub fn bulge_arc(a: Point, b: Point, bulge: f64) -> Option<ArcSpan> {
    let chord = a.distance(b);
    if bulge.abs() < 1e-9 || chord < EPS {
        return None;
    }
    let sweep = 4.0 * bulge.atan(); // radians, counter-clockwise when positive
    let radius = chord / (2.0 * (sweep / 2.0).sin().abs());
    let dir = (b - a) * (1.0 / chord);
    let left = pt(-dir.y, dir.x);
    // Counter-clockwise from a to b the centre lies left of the chord (right past a half
    // circle, where the cosine turns negative); clockwise, mirrored.
    let h = radius * (sweep / 2.0).cos();
    let center = a.mid(b) + left * if sweep > 0.0 { h } else { -h };
    let from = if sweep > 0.0 { a } else { b };
    Some(ArcSpan {
        center,
        radius,
        start: (from - center).angle(),
        sweep: sweep.abs().to_degrees(),
    })
}

/// The bulge of a segment that is an arc of `sweep` degrees, counter-clockwise when
/// positive.
pub fn bulge_of(sweep: f64) -> f64 {
    (sweep.to_radians() / 4.0).tan()
}

impl Shape {
    /// A polyline, or a polygon when `closed`, of straight segments.
    pub fn polyline(points: Vec<Point>, closed: bool) -> Shape {
        Shape::Polyline {
            points,
            closed,
            bulges: Vec::new(),
        }
    }

    /// A polyline's segments from point to point, with each one's bulge.
    pub fn segments(&self) -> Vec<(Point, Point, f64)> {
        let Shape::Polyline {
            points,
            closed,
            bulges,
        } = self
        else {
            return Vec::new();
        };
        let n = points.len();
        // Two points close when an arc leads back: a circle is two half circles.
        let back = n == 2 && bulges.get(1).is_some_and(|b| *b != 0.0);
        let count = if *closed && (n > 2 || back) {
            n
        } else {
            n.saturating_sub(1)
        };
        (0..count)
            .map(|k| {
                let bulge = bulges.get(k).copied().unwrap_or(0.0);
                (points[k], points[(k + 1) % n], bulge)
            })
            .collect()
    }

    /// A polyline with a new corner `at` before point `index` (GED-033): the segment it
    /// splits becomes two straight ones. `None` for any other shape.
    pub fn insert_corner(&self, index: usize, at: Point) -> Option<Shape> {
        let Shape::Polyline {
            points,
            closed,
            bulges,
        } = self
        else {
            return None;
        };
        let index = index.min(points.len());
        let mut points = points.clone();
        points.insert(index, at);
        let mut bulges = bulges.clone();
        if index > 0 && index - 1 < bulges.len() {
            bulges[index - 1] = 0.0;
            bulges.insert(index, 0.0);
        }
        Some(Shape::Polyline {
            points,
            closed: *closed,
            bulges,
        })
    }

    /// The kind's English name (translated by the caller).
    pub fn kind_name(&self) -> &'static str {
        match self {
            Shape::Dimension(_) => "Dimension",
            Shape::Point { .. } => "Point",
            Shape::Line { .. } => "Line",
            Shape::Polyline { closed: false, .. } => "Polyline",
            Shape::Polyline { closed: true, .. } => "Polygon",
            Shape::Rectangle { .. } => "Rectangle",
            Shape::Circle { .. } => "Circle",
            Shape::Arc(_) => "Arc",
            Shape::Sector(_) => "Sector",
            Shape::Ellipse { .. } => "Ellipse",
            Shape::EllipticArc(_) => "Elliptical arc",
            Shape::Spline { .. } => "Spline",
        }
    }

    /// An axis-aligned rectangle as a shape.
    pub fn rect(a: Point, b: Point) -> Shape {
        let r = Rect::from_corners(a, b);
        Shape::Rectangle {
            corner: r.min,
            width: r.width(),
            height: r.height(),
            angle: 0.0,
        }
    }

    /// Whether the outline encloses an area (and can be filled).
    pub fn is_closed(&self) -> bool {
        matches!(
            self,
            Shape::Polyline { closed: true, .. }
                | Shape::Rectangle { .. }
                | Shape::Circle { .. }
                | Shape::Sector(_)
                | Shape::Ellipse { .. }
        )
    }

    fn rect_corners(corner: Point, width: f64, height: f64, angle: f64) -> [Point; 4] {
        let u = Point::ORIGIN.polar(1.0, angle);
        let v = Point::ORIGIN.polar(1.0, angle + 90.0);
        [
            corner,
            corner + u * width,
            corner + u * width + v * height,
            corner + v * height,
        ]
    }

    /// The outline as polylines with no point farther than `tol` from the true curve. A
    /// closed outline repeats its first point at the end.
    pub fn flatten(&self, tol: f64) -> Vec<Vec<Point>> {
        let tol = tol.max(1e-9);
        let arc_points = |s: &ArcSpan| -> Vec<Point> {
            let n = arc_steps(s.radius, s.sweep, tol);
            (0..=n)
                .map(|k| s.point_at(s.start + s.sweep * k as f64 / n as f64))
                .collect()
        };
        match self {
            // Its dimension lines and help lines, as drawn by default.
            Shape::Dimension(d) => d
                .parts(crate::HelpLines::default(), 0.0)
                .into_iter()
                .flat_map(|part| {
                    let line = match part.line {
                        crate::DimLine::Straight(a, b) => vec![a, b],
                        crate::DimLine::Arc(s) => arc_points(&s),
                    };
                    std::iter::once(line).chain(part.help.into_iter().map(|(a, b)| vec![a, b]))
                })
                .collect(),
            Shape::Point { at } => vec![vec![*at]],
            Shape::Line { a, b } => vec![vec![*a, *b]],
            Shape::Polyline { points, closed, .. } => {
                let mut v: Vec<Point> = points.first().copied().into_iter().collect();
                for (a, b, bulge) in self.segments() {
                    match bulge_arc(a, b, bulge) {
                        None => v.push(b),
                        Some(s) => {
                            // Sampled from a to b, whichever way the arc turns.
                            let mut arc = arc_points(&s);
                            if bulge < 0.0 {
                                arc.reverse();
                            }
                            v.extend(arc.into_iter().skip(1));
                        }
                    }
                }
                // A closed outline repeats its first point (also with fewer than three).
                if *closed
                    && points.len() <= 2
                    && let Some(first) = points.first()
                {
                    v.push(*first);
                }
                vec![v]
            }
            Shape::Rectangle {
                corner,
                width,
                height,
                angle,
            } => {
                let c = Self::rect_corners(*corner, *width, *height, *angle);
                vec![vec![c[0], c[1], c[2], c[3], c[0]]]
            }
            Shape::Circle { center, radius } => vec![arc_points(&ArcSpan {
                center: *center,
                radius: *radius,
                start: 0.0,
                sweep: 360.0,
            })],
            Shape::Arc(s) => vec![arc_points(s)],
            Shape::Sector(s) => {
                let mut v = vec![s.center];
                v.extend(arc_points(s));
                v.push(s.center);
                vec![v]
            }
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle,
            } => {
                let n = arc_steps(rx.max(*ry), 360.0, tol);
                let t = Transform::rotate(*angle, Point::ORIGIN);
                vec![
                    (0..=n)
                        .map(|k| {
                            let a = (360.0 * k as f64 / n as f64).to_radians();
                            *center + t.apply(pt(rx * a.cos(), ry * a.sin()))
                        })
                        .collect(),
                ]
            }
            Shape::EllipticArc(e) => vec![e.points(tol)],
            Shape::Spline { start, c1, c2, end } => {
                // A chord of a cubic deviates at most max|B''| / (8 n²) from it, and
                // |B''| <= 6 max(|p0 - 2p1 + p2|, |p1 - 2p2 + p3|).
                let bend = (*start - *c1 * 2.0 + *c2)
                    .length()
                    .max((*c1 - *c2 * 2.0 + *end).length());
                let n = ((0.75 * bend / tol).sqrt().ceil() as usize).clamp(4, 4096);
                vec![
                    (0..=n)
                        .map(|k| cubic(*start, *c1, *c2, *end, k as f64 / n as f64))
                        .collect(),
                ]
            }
        }
    }

    /// The smallest axis-aligned rectangle around the shape.
    pub fn bounds(&self) -> Rect {
        let exact = |pts: Vec<Point>| Rect::around(pts).expect("a shape has points");
        match self {
            Shape::Circle { center, radius } => Rect::from_corners(
                *center - pt(*radius, *radius),
                *center + pt(*radius, *radius),
            ),
            Shape::Arc(s) | Shape::Sector(s) => {
                let mut pts = vec![s.start_point(), s.end_point()];
                if matches!(self, Shape::Sector(_)) {
                    pts.push(s.center);
                }
                pts.extend(
                    [0.0, 90.0, 180.0, 270.0]
                        .into_iter()
                        .filter(|a| s.covers(*a))
                        .map(|a| s.point_at(a)),
                );
                exact(pts)
            }
            _ => exact(self.flatten(1e-4).into_iter().flatten().collect()),
        }
    }

    /// The shape under any linear map: as [`Shape::transform`] gives it when `t` keeps forms,
    /// else, where only points can be mapped, a polyline along its outline.
    pub fn mapped(&self, t: &Transform) -> Shape {
        match self {
            Shape::Point { .. } | Shape::Line { .. } | Shape::Spline { .. } => self.transform(t),
            _ if t.is_similarity() => self.transform(t),
            Shape::Polyline {
                points,
                closed,
                bulges,
            } if bulges.iter().all(|b| *b == 0.0) => {
                Shape::polyline(points.iter().map(|p| t.apply(*p)).collect(), *closed)
            }
            Shape::Circle { center, radius } => {
                Self::mapped_ellipse(*center, (*radius, *radius), 0.0, t)
                    .unwrap_or_else(|| self.outline_mapped(t))
            }
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle,
            } => Self::mapped_ellipse(*center, (*rx, *ry), *angle, t)
                .unwrap_or_else(|| self.outline_mapped(t)),
            _ => self.outline_mapped(t),
        }
    }

    fn outline_mapped(&self, t: &Transform) -> Shape {
        match self.flatten(0.05).into_iter().next() {
            Some(outline) => Shape::polyline(
                outline.into_iter().map(|p| t.apply(p)).collect(),
                self.is_closed(),
            ),
            None => self.transform(t),
        }
    }

    /// The ellipse a linear map makes of one; none if it falls flat.
    fn mapped_ellipse(
        center: Point,
        (rx, ry): (f64, f64),
        angle: f64,
        t: &Transform,
    ) -> Option<Shape> {
        // The half axes' images span it; the longest and shortest radius of what they span
        // are its new half axes (the singular values of the map from the unit circle).
        let u = t.apply_vector(Point::ORIGIN.polar(rx, angle));
        let v = t.apply_vector(Point::ORIGIN.polar(ry, angle + 90.0));
        let (e, f) = ((u.x + v.y) / 2.0, (u.x - v.y) / 2.0);
        let (g, h) = ((u.y + v.x) / 2.0, (u.y - v.x) / 2.0);
        let (turned, mirrored) = (e.hypot(h), f.hypot(g));
        let short = (turned - mirrored).abs();
        (short > 1e-6).then(|| Shape::Ellipse {
            center: t.apply(center),
            rx: turned + mirrored,
            ry: short,
            angle: ((g.atan2(f) + h.atan2(e)) / 2.0).to_degrees(),
        })
    }

    /// The shape moved, rotated, mirrored or scaled (GED-029).
    pub fn transform(&self, t: &Transform) -> Shape {
        let p = |q: &Point| t.apply(*q);
        let s = t.scale_factor();
        match self {
            Shape::Dimension(d) => Shape::Dimension(d.transform(t)),
            Shape::Point { at } => Shape::Point { at: p(at) },
            Shape::Line { a, b } => Shape::Line { a: p(a), b: p(b) },
            Shape::Polyline {
                points,
                closed,
                bulges,
            } => Shape::Polyline {
                points: points.iter().map(p).collect(),
                closed: *closed,
                // A mirror turns arcs the other way.
                bulges: if t.mirrors() {
                    bulges.iter().map(|b| -b).collect()
                } else {
                    bulges.clone()
                },
            },
            Shape::Rectangle {
                corner,
                width,
                height,
                angle,
            } => {
                let c = Self::rect_corners(*corner, *width, *height, *angle);
                // Mirrored, the height runs clockwise of the width: start from the corner
                // that keeps it counter-clockwise.
                Shape::Rectangle {
                    corner: if t.mirrors() { p(&c[3]) } else { p(&c[0]) },
                    width: width * s,
                    height: height * s,
                    angle: t.angle_of(*angle),
                }
            }
            Shape::Circle { center, radius } => Shape::Circle {
                center: p(center),
                radius: radius * s,
            },
            Shape::Arc(a) => Shape::Arc(a.transform(t)),
            Shape::Sector(a) => Shape::Sector(a.transform(t)),
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle,
            } => Shape::Ellipse {
                center: p(center),
                rx: rx * s,
                ry: ry * s,
                angle: t.angle_of(*angle),
            },
            Shape::EllipticArc(e) => Shape::EllipticArc(e.transform(t)),
            Shape::Spline { start, c1, c2, end } => Shape::Spline {
                start: p(start),
                c1: p(c1),
                c2: p(c2),
                end: p(end),
            },
        }
    }

    fn pieces(&self) -> Vec<Piece> {
        match self {
            Shape::Circle { center, radius } => vec![Piece::Arc(ArcSpan {
                center: *center,
                radius: *radius,
                start: 0.0,
                sweep: 360.0,
            })],
            Shape::Arc(s) => vec![Piece::Arc(*s)],
            // Arc segments are exact.
            Shape::Polyline { .. } => self
                .segments()
                .into_iter()
                .map(|(a, b, bulge)| match bulge_arc(a, b, bulge) {
                    Some(s) => Piece::Arc(s),
                    None => Piece::Segment(a, b),
                })
                .collect(),
            Shape::Sector(s) => vec![
                Piece::Arc(*s),
                Piece::Segment(s.center, s.start_point()),
                Piece::Segment(s.center, s.end_point()),
            ],
            // Straight outlines are exact; ellipses and splines come close enough.
            _ => self
                .flatten(1e-4)
                .into_iter()
                .flat_map(|line| {
                    line.windows(2)
                        .map(|w| Piece::Segment(w[0], w[1]))
                        .collect::<Vec<_>>()
                })
                .collect(),
        }
    }

    /// The nearest point of the outline to `p`, and its distance.
    pub fn nearest(&self, p: Point) -> (f64, Point) {
        if let Shape::Point { at } = self {
            return (p.distance(*at), *at);
        }
        self.pieces()
            .iter()
            .map(|piece| match piece {
                Piece::Segment(a, b) => segment_nearest(p, *a, *b),
                Piece::Arc(s) => {
                    let q = s.nearest(p);
                    (p.distance(q), q)
                }
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((f64::INFINITY, p))
    }

    /// Whether `p` lies inside a closed outline (even-odd rule).
    pub fn encloses(&self, p: Point) -> bool {
        if !self.is_closed() {
            return false;
        }
        if let Shape::Circle { center, radius } = self {
            return p.distance(*center) <= *radius;
        }
        let mut inside = false;
        for line in self.flatten(1e-3) {
            for w in line.windows(2) {
                let (a, b) = (w[0], w[1]);
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
                {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Whether a click at `p` with tolerance `tol` hits the shape: its outline, or its area
    /// when it is `filled` (GED-023).
    pub fn hit(&self, p: Point, tol: f64, filled: bool) -> bool {
        self.nearest(p).0 <= tol || (filled && self.encloses(p))
    }

    /// Window selection: the shape lies entirely inside `r` (GED-023).
    pub fn inside(&self, r: Rect) -> bool {
        r.contains_rect(self.bounds())
    }

    /// Crossing selection: the shape lies inside `r` or touches its border.
    pub fn crosses(&self, r: Rect) -> bool {
        if !r.intersects(self.bounds()) {
            return false;
        }
        if self.inside(r) || self.encloses(r.center()) {
            return true;
        }
        let edges = r.corners();
        let border = [
            (edges[0], edges[1]),
            (edges[1], edges[2]),
            (edges[2], edges[3]),
            (edges[3], edges[0]),
        ];
        self.flatten(1e-3).iter().any(|line| {
            line.iter().any(|q| r.contains(*q))
                || line.windows(2).any(|w| {
                    border
                        .iter()
                        .any(|(a, b)| segment_intersection(w[0], w[1], *a, *b).is_some())
                })
        })
    }

    /// Corner and end points: object snap "end point" (GED-011).
    pub fn vertices(&self) -> Vec<Point> {
        match self {
            Shape::Point { at } => vec![*at],
            Shape::Dimension(d) => d.points.clone(),
            Shape::Line { a, b } => vec![*a, *b],
            Shape::Polyline { points, .. } => points.clone(),
            Shape::Rectangle {
                corner,
                width,
                height,
                angle,
            } => Self::rect_corners(*corner, *width, *height, *angle).to_vec(),
            Shape::Arc(s) => vec![s.start_point(), s.end_point()],
            Shape::Sector(s) => vec![s.center, s.start_point(), s.end_point()],
            Shape::Spline { start, end, .. } => vec![*start, *end],
            Shape::EllipticArc(e) => vec![e.start_point(), e.end_point()],
            Shape::Circle { .. } | Shape::Ellipse { .. } => Vec::new(),
        }
    }

    /// Middles of straight edges and of arcs: object snap "midpoint" (GED-011).
    pub fn midpoints(&self) -> Vec<Point> {
        match self {
            Shape::Arc(s) => vec![s.point_at(s.start + s.sweep / 2.0)],
            Shape::EllipticArc(e) => vec![e.point_at(e.start + e.sweep / 2.0)],
            Shape::Sector(s) => vec![
                s.point_at(s.start + s.sweep / 2.0),
                s.center.mid(s.start_point()),
                s.center.mid(s.end_point()),
            ],
            Shape::Polyline { .. } => self
                .segments()
                .into_iter()
                .map(|(a, b, bulge)| match bulge_arc(a, b, bulge) {
                    Some(s) => s.point_at(s.start + s.sweep / 2.0),
                    None => a.mid(b),
                })
                .collect(),
            Shape::Line { .. } | Shape::Rectangle { .. } => self
                .flatten(1.0)
                .iter()
                .flat_map(|l| l.windows(2).map(|w| w[0].mid(w[1])).collect::<Vec<_>>())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Centre of circles, arcs, ellipses and rectangles: object snap "centre" (GED-011).
    pub fn center(&self) -> Option<Point> {
        match self {
            Shape::Circle { center, .. } | Shape::Ellipse { center, .. } => Some(*center),
            Shape::Arc(s) | Shape::Sector(s) => Some(s.center),
            Shape::EllipticArc(e) => Some(e.center),
            Shape::Rectangle {
                corner,
                width,
                height,
                angle,
            } => {
                let c = Self::rect_corners(*corner, *width, *height, *angle);
                Some(c[0].mid(c[2]))
            }
            _ => None,
        }
    }

    /// The defining points shown as handles when the element is selected (element points,
    /// GED-011): what editing drags.
    pub fn element_points(&self) -> Vec<Point> {
        match self {
            Shape::Circle { center, radius } => vec![*center, center.polar(*radius, 0.0)],
            Shape::Arc(s) => vec![s.center, s.start_point(), s.end_point()],
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle,
            } => vec![
                *center,
                center.polar(*rx, *angle),
                center.polar(*ry, angle + 90.0),
            ],
            Shape::EllipticArc(e) => vec![e.center, e.start_point(), e.end_point()],
            Shape::Spline { start, c1, c2, end } => vec![*start, *end, *c1, *c2],
            // The measured points and the value's handle (GED-066).
            Shape::Dimension(d) => d.points.iter().copied().chain(d.value_handle()).collect(),
            _ => self.vertices(),
        }
    }

    /// Stretch (GED-029): the points of lines, polylines, splines and axis-parallel
    /// rectangles inside `window` move by `d`; any other element moves as a whole when it
    /// lies wholly inside, and stays otherwise.
    pub fn stretch(&self, window: Rect, d: Point) -> Shape {
        let mv = |p: &Point| if window.contains(*p) { *p + d } else { *p };
        match self {
            Shape::Line { a, b } => Shape::Line { a: mv(a), b: mv(b) },
            Shape::Polyline {
                points,
                closed,
                bulges,
            } => Shape::Polyline {
                points: points.iter().map(mv).collect(),
                closed: *closed,
                bulges: bulges.clone(),
            },
            Shape::Rectangle {
                corner,
                width,
                height,
                angle,
            } if angle.rem_euclid(360.0) < EPS => {
                let c = Self::rect_corners(*corner, *width, *height, 0.0);
                // Each side follows the corners it has inside the window.
                let left = if window.contains(c[0]) || window.contains(c[3]) {
                    c[0].x + d.x
                } else {
                    c[0].x
                };
                let right = if window.contains(c[1]) || window.contains(c[2]) {
                    c[1].x + d.x
                } else {
                    c[1].x
                };
                let bottom = if window.contains(c[0]) || window.contains(c[1]) {
                    c[0].y + d.y
                } else {
                    c[0].y
                };
                let top = if window.contains(c[2]) || window.contains(c[3]) {
                    c[2].y + d.y
                } else {
                    c[2].y
                };
                Shape::rect(pt(left, bottom), pt(right, top))
            }
            // A dimension follows its measured points; its value moves alone when only its
            // handle is in the window (GED-066).
            Shape::Dimension(dim) => {
                let handle = dim.value_handle();
                let mut moved = dim.map_points(|p| mv(&p));
                if dim.value_at.is_none()
                    && let Some(h) = handle.filter(|h| window.contains(*h))
                {
                    moved.value_at = Some(h + d);
                }
                Shape::Dimension(moved)
            }
            // A spline's four points are its element points (GED-036): each moves on its own.
            Shape::Spline { start, c1, c2, end } => Shape::Spline {
                start: mv(start),
                c1: mv(c1),
                c2: mv(c2),
                end: mv(end),
            },
            _ if self.inside(window) => self.transform(&Transform::translate(d)),
            _ => self.clone(),
        }
    }

    /// Perpendicular construction (GED-011): the feet of the perpendiculars from `from` on
    /// the straight sides and the circular outlines, where they fall on them. Ellipses and
    /// splines have none.
    pub fn perpendicular_feet(&self, from: Point) -> Vec<Point> {
        if matches!(
            self,
            Shape::Point { .. }
                | Shape::Ellipse { .. }
                | Shape::EllipticArc(_)
                | Shape::Spline { .. }
        ) {
            return Vec::new();
        }
        self.pieces()
            .into_iter()
            .flat_map(|piece| match piece {
                Piece::Segment(a, b) => {
                    let ab = b - a;
                    let len2 = ab.dot(ab);
                    let t = if len2 < EPS * EPS {
                        -1.0
                    } else {
                        (from - a).dot(ab) / len2
                    };
                    ((-EPS..=1.0 + EPS).contains(&t))
                        .then(|| a + ab * t)
                        .into_iter()
                        .collect::<Vec<_>>()
                }
                // On a circle both ends of the diameter through `from` are feet.
                Piece::Arc(s) => {
                    let d = from - s.center;
                    if d.length() < EPS {
                        return Vec::new();
                    }
                    [d.angle(), d.angle() + 180.0]
                        .into_iter()
                        .filter(|a| s.covers(*a))
                        .map(|a| s.point_at(a))
                        .collect()
                }
            })
            .collect()
    }

    /// Tangential construction (GED-011): the points where lines from `from` touch the
    /// circular outlines (circles, arcs, the arcs of sectors), where they fall on them.
    pub fn tangent_points(&self, from: Point) -> Vec<Point> {
        self.pieces()
            .into_iter()
            .filter(|_| {
                matches!(
                    self,
                    Shape::Circle { .. }
                        | Shape::Arc(_)
                        | Shape::Sector(_)
                        | Shape::Polyline { .. }
                )
            })
            .flat_map(|piece| match piece {
                Piece::Arc(s) => {
                    let d = from - s.center;
                    let dist = d.length();
                    if dist <= s.radius + EPS {
                        return Vec::new(); // inside or on it: no tangent from there
                    }
                    let alpha = (s.radius / dist).acos().to_degrees();
                    [d.angle() + alpha, d.angle() - alpha]
                        .into_iter()
                        .filter(|a| s.covers(*a))
                        .map(|a| s.point_at(a))
                        .collect()
                }
                Piece::Segment(..) => Vec::new(),
            })
            .collect()
    }

    /// Align on grid (GED-018): the significant points move to the nearest point of a grid
    /// of `g` mm: ends and corners of lines, polylines and axis-parallel rectangles, the
    /// ends of splines (their control points move along), and the centre of circles, arcs,
    /// sectors, ellipses and rotated rectangles' first corner, which move as a whole.
    pub fn align_to_grid(&self, g: f64) -> Shape {
        if g <= EPS {
            return self.clone();
        }
        let snap = |p: Point| pt((p.x / g).round() * g, (p.y / g).round() * g);
        let shift = |p: Point| self.transform(&Transform::translate(snap(p) - p));
        match self {
            Shape::Dimension(d) => Shape::Dimension(d.map_points(snap)),
            Shape::Point { at } => Shape::Point { at: snap(*at) },
            Shape::Line { a, b } => Shape::Line {
                a: snap(*a),
                b: snap(*b),
            },
            Shape::Polyline {
                points,
                closed,
                bulges,
            } => Shape::Polyline {
                points: points.iter().map(|p| snap(*p)).collect(),
                closed: *closed,
                bulges: bulges.clone(),
            },
            Shape::Rectangle {
                corner, angle: a, ..
            } if a.rem_euclid(360.0) < EPS => {
                let b = self.bounds();
                let (lo, hi) = (snap(b.min), snap(b.max));
                if (hi.x - lo.x).abs() < EPS || (hi.y - lo.y).abs() < EPS {
                    shift(*corner) // smaller than a grid step: keep its size
                } else {
                    Shape::rect(lo, hi)
                }
            }
            Shape::Rectangle { corner, .. } => shift(*corner),
            Shape::Spline { start, c1, c2, end } => {
                let (s, e) = (snap(*start), snap(*end));
                Shape::Spline {
                    start: s,
                    c1: *c1 + (s - *start),
                    c2: *c2 + (e - *end),
                    end: e,
                }
            }
            Shape::Circle { center, .. } | Shape::Ellipse { center, .. } => shift(*center),
            Shape::Arc(s) | Shape::Sector(s) => shift(s.center),
            Shape::EllipticArc(e) => shift(e.center),
        }
    }

    /// Where the outlines of `self` and `other` cross: object snap "intersection"
    /// (GED-011), trim and extend (GED-015).
    pub fn intersections(&self, other: &Shape) -> Vec<Point> {
        if !self.bounds().expand(EPS).intersects(other.bounds()) {
            return Vec::new();
        }
        let mut out: Vec<Point> = Vec::new();
        for a in self.pieces() {
            for b in other.pieces() {
                for p in piece_intersections(&a, &b) {
                    if !out.iter().any(|q| q.distance(p) < 1e-4) {
                        out.push(p);
                    }
                }
            }
        }
        out
    }
}

/// Point of the cubic curve at `t` in [0, 1].
fn cubic(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

/// Segments for an arc of `radius` and `sweep` degrees whose chords stay within `tol`.
fn arc_steps(radius: f64, sweep: f64, tol: f64) -> usize {
    if radius <= tol {
        return 4;
    }
    let step = 2.0 * (1.0 - tol / radius).clamp(-1.0, 1.0).acos().to_degrees();
    ((sweep.abs() / step.max(0.5)).ceil() as usize).clamp(4, 1440)
}

fn piece_intersections(a: &Piece, b: &Piece) -> Vec<Point> {
    match (a, b) {
        (Piece::Segment(p, q), Piece::Segment(r, s)) => {
            segment_intersection(*p, *q, *r, *s).into_iter().collect()
        }
        (Piece::Segment(p, q), Piece::Arc(c)) | (Piece::Arc(c), Piece::Segment(p, q)) => {
            segment_arc(*p, *q, c)
        }
        (Piece::Arc(c), Piece::Arc(d)) => arc_arc(c, d),
    }
}

fn segment_arc(p: Point, q: Point, c: &ArcSpan) -> Vec<Point> {
    let d = q - p;
    let f = p - c.center;
    let (a, b, cc) = (d.dot(d), 2.0 * f.dot(d), f.dot(f) - c.radius * c.radius);
    let disc = b * b - 4.0 * a * cc;
    if a < EPS * EPS || disc < -EPS {
        return Vec::new();
    }
    let root = disc.max(0.0).sqrt();
    let mut out = Vec::new();
    for t in [(-b - root) / (2.0 * a), (-b + root) / (2.0 * a)] {
        let x = p + d * t;
        if (-1e-9..=1.0 + 1e-9).contains(&t)
            && c.covers((x - c.center).angle())
            && !out.iter().any(|o: &Point| o.approx_eq(x))
        {
            out.push(x);
        }
    }
    out
}

fn arc_arc(c: &ArcSpan, d: &ArcSpan) -> Vec<Point> {
    let dist = c.center.distance(d.center);
    if dist < EPS || dist > c.radius + d.radius + EPS || dist < (c.radius - d.radius).abs() - EPS {
        return Vec::new();
    }
    let a = (c.radius * c.radius - d.radius * d.radius + dist * dist) / (2.0 * dist);
    let h = (c.radius * c.radius - a * a).max(0.0).sqrt();
    let dir = (d.center - c.center) * (1.0 / dist);
    let base = c.center + dir * a;
    let perp = pt(-dir.y, dir.x);
    let mut out = Vec::new();
    for x in [base + perp * h, base - perp * h] {
        if c.covers((x - c.center).angle())
            && d.covers((x - d.center).angle())
            && !out.iter().any(|o: &Point| o.approx_eq(x))
        {
            out.push(x);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn scaling_a_rectangle_about_a_corner_doubles_it() {
        // GED-029 acceptance.
        let r = Shape::rect(pt(10.0, 10.0), pt(40.0, 30.0));
        let Shape::Rectangle {
            corner,
            width,
            height,
            ..
        } = r.transform(&Transform::scale(2.0, pt(10.0, 10.0)))
        else {
            unreachable!()
        };
        assert!(corner.approx_eq(pt(10.0, 10.0)));
        assert!(close(width, 60.0) && close(height, 40.0));
    }

    #[test]
    fn rotate_and_mirror_keep_kinds_and_points() {
        let r = Shape::rect(pt(0.0, 0.0), pt(4.0, 2.0));
        let turned = r.transform(&Transform::rotate(90.0, Point::ORIGIN));
        let b = turned.bounds();
        assert!(b.min.approx_eq(pt(-2.0, 0.0)) && b.max.approx_eq(pt(0.0, 4.0)));
        let mirrored = r.transform(&Transform::mirror(Point::ORIGIN, pt(0.0, 1.0)));
        let b = mirrored.bounds();
        assert!(b.min.approx_eq(pt(-4.0, 0.0)) && b.max.approx_eq(pt(0.0, 2.0)));
        let Shape::Rectangle { width, height, .. } = mirrored else {
            unreachable!()
        };
        assert!(
            close(width, 4.0) && close(height, 2.0),
            "still positive sizes"
        );

        // A quarter arc from 0° to 90°, mirrored about the y axis, runs from 90° to 180°.
        let arc = Shape::Arc(ArcSpan {
            center: Point::ORIGIN,
            radius: 1.0,
            start: 0.0,
            sweep: 90.0,
        });
        let Shape::Arc(m) = arc.transform(&Transform::mirror(Point::ORIGIN, pt(0.0, 1.0))) else {
            unreachable!()
        };
        assert!(close(m.start.rem_euclid(360.0), 90.0) && close(m.sweep, 90.0));
        assert!(m.end_point().approx_eq(pt(-1.0, 0.0)));
    }

    #[test]
    fn elliptical_arcs_keep_their_points_when_turned_mirrored_or_scaled() {
        let e = EllipseSpan {
            center: pt(5.0, 5.0),
            rx: 20.0,
            ry: 8.0,
            angle: 30.0,
            start: 20.0,
            sweep: 120.0,
        };
        let shape = Shape::EllipticArc(e);
        for t in [
            Transform::rotate(40.0, pt(1.0, 2.0)),
            Transform::mirror(pt(0.0, 0.0), pt(1.0, 3.0)),
            Transform::scale(2.0, pt(3.0, 3.0)),
        ] {
            let Shape::EllipticArc(m) = shape.transform(&t) else {
                panic!()
            };
            for k in 0..=4 {
                let a = e.start + e.sweep * f64::from(k) / 4.0;
                let b = m.start + m.sweep * f64::from(k) / 4.0;
                assert!(
                    t.apply(e.point_at(a)).approx_eq(m.point_at(b)),
                    "{t:?} at {k}"
                );
            }
        }
        assert_eq!(shape.vertices(), [e.start_point(), e.end_point()]);
        assert!(!shape.is_closed());
        let b = shape.bounds();
        assert!(b.contains(e.start_point()) && b.contains(e.point_at(80.0)));
    }

    #[test]
    fn bounds_of_curves() {
        let arc = Shape::Arc(ArcSpan {
            center: Point::ORIGIN,
            radius: 2.0,
            start: 45.0,
            sweep: 90.0,
        });
        let b = arc.bounds();
        assert!(close(b.max.y, 2.0), "passes the top at 90°");
        assert!(close(b.min.y, 2.0_f64.sqrt()));
        let e = Shape::Ellipse {
            center: Point::ORIGIN,
            rx: 3.0,
            ry: 1.0,
            angle: 90.0,
        };
        let b = e.bounds();
        assert!((b.max.y - 3.0).abs() < 1e-3 && (b.max.x - 1.0).abs() < 1e-3);
        let sp = Shape::Spline {
            start: pt(0.0, 0.0),
            c1: pt(0.0, 10.0),
            c2: pt(10.0, 10.0),
            end: pt(10.0, 0.0),
        };
        assert!(
            (sp.bounds().max.y - 7.5).abs() < 1e-3,
            "a cubic peaks at 3/4 of its hull"
        );
    }

    #[test]
    fn hits_window_and_crossing_selection() {
        let line = Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(10.0, 0.0),
        };
        assert!(line.hit(pt(5.0, 0.4), 0.5, false));
        assert!(!line.hit(pt(5.0, 0.6), 0.5, false));
        let square = Shape::rect(pt(0.0, 0.0), pt(10.0, 10.0));
        assert!(!square.hit(pt(5.0, 5.0), 0.5, false), "outline only");
        assert!(square.hit(pt(5.0, 5.0), 0.5, true), "filled");
        let window = Rect::from_corners(pt(-1.0, -1.0), pt(5.0, 5.0));
        assert!(!line.inside(window));
        assert!(line.crosses(window), "crossing: touches the window");
        assert!(line.inside(Rect::from_corners(pt(-1.0, -1.0), pt(11.0, 1.0))));
        assert!(
            square.crosses(Rect::from_corners(pt(4.0, 4.0), pt(6.0, 6.0))),
            "inside it"
        );
        assert!(!line.crosses(Rect::from_corners(pt(20.0, 20.0), pt(30.0, 30.0))));
    }

    #[test]
    fn snap_points() {
        let r = Shape::rect(pt(0.0, 0.0), pt(4.0, 2.0));
        assert_eq!(r.vertices().len(), 4);
        assert!(r.midpoints().iter().any(|p| p.approx_eq(pt(2.0, 0.0))));
        assert!(r.center().unwrap().approx_eq(pt(2.0, 1.0)));
        let c = Shape::Circle {
            center: pt(1.0, 1.0),
            radius: 2.0,
        };
        let (d, q) = c.nearest(pt(1.0, 5.0));
        assert!(close(d, 2.0) && q.approx_eq(pt(1.0, 3.0)));
        let sp = Shape::Spline {
            start: pt(0.0, 0.0),
            c1: pt(1.0, 1.0),
            c2: pt(2.0, 1.0),
            end: pt(3.0, 0.0),
        };
        assert_eq!(
            sp.element_points().len(),
            4,
            "GED-036: four editable points"
        );
    }

    #[test]
    fn intersections_of_lines_and_circles() {
        let line = Shape::Line {
            a: pt(-5.0, 0.0),
            b: pt(5.0, 0.0),
        };
        let circle = Shape::Circle {
            center: Point::ORIGIN,
            radius: 3.0,
        };
        let mut xs = line.intersections(&circle);
        xs.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(xs.len(), 2);
        assert!(xs[0].approx_eq(pt(-3.0, 0.0)) && xs[1].approx_eq(pt(3.0, 0.0)));
        let upper = Shape::Arc(ArcSpan {
            center: Point::ORIGIN,
            radius: 3.0,
            start: 10.0,
            sweep: 160.0,
        });
        assert!(
            line.intersections(&upper).is_empty(),
            "the arc does not reach the line"
        );
        let other = Shape::Circle {
            center: pt(4.0, 0.0),
            radius: 3.0,
        };
        let xs = circle.intersections(&other);
        assert_eq!(xs.len(), 2);
        for p in xs {
            assert!(close(p.x, 2.0));
        }
        let square = Shape::rect(pt(-1.0, -1.0), pt(1.0, 1.0));
        assert_eq!(line.intersections(&square).len(), 2);
    }

    #[test]
    fn perpendicular_feet_and_tangent_points() {
        // GED-011 acceptance (geometry): a line drawn from outside a circle has tangent
        // points; each touches the circle at a right angle to the radius.
        let c = Shape::Circle {
            center: pt(0.0, 0.0),
            radius: 5.0,
        };
        let from = pt(10.0, 0.0);
        let t = c.tangent_points(from);
        assert_eq!(t.len(), 2);
        for p in &t {
            assert!((p.length() - 5.0).abs() < 1e-9, "on the circle");
            assert!(p.dot(from - *p).abs() < 1e-9, "radius ⟂ tangent");
        }
        assert!(
            c.tangent_points(pt(1.0, 1.0)).is_empty(),
            "none from inside"
        );
        let line = Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(10.0, 0.0),
        };
        assert_eq!(line.perpendicular_feet(pt(4.0, 7.0)), [pt(4.0, 0.0)]);
        assert!(
            line.perpendicular_feet(pt(14.0, 7.0)).is_empty(),
            "beyond the end"
        );
        let feet = c.perpendicular_feet(from);
        assert!(
            feet.len() == 2 && feet[0].approx_eq(pt(5.0, 0.0)) && feet[1].approx_eq(pt(-5.0, 0.0))
        );
        let half = Shape::Arc(ArcSpan {
            center: pt(0.0, 0.0),
            radius: 5.0,
            start: 0.0,
            sweep: 180.0,
        });
        assert_eq!(
            half.tangent_points(from).len(),
            1,
            "only the one on the arc"
        );
    }

    #[test]
    fn aligning_on_the_grid_puts_ends_and_centres_on_grid_points() {
        // GED-018 acceptance: endpoints of an off-grid line lie on grid points after it.
        let on = |p: Point| (p.x / 4.0).fract().abs() < EPS && (p.y / 4.0).fract().abs() < EPS;
        let line = Shape::Line {
            a: pt(1.3, 2.9),
            b: pt(10.6, 7.1),
        };
        let Shape::Line { a, b } = line.align_to_grid(4.0) else {
            panic!()
        };
        assert!(on(a) && on(b), "{a:?} {b:?}");
        assert_eq!(
            Shape::rect(pt(1.0, 1.0), pt(9.0, 7.0)).align_to_grid(4.0),
            Shape::rect(pt(0.0, 0.0), pt(8.0, 8.0))
        );
        let c = Shape::Circle {
            center: pt(5.0, 5.0),
            radius: 3.0,
        };
        assert_eq!(
            c.align_to_grid(4.0),
            Shape::Circle {
                center: pt(4.0, 4.0),
                radius: 3.0
            },
            "a circle moves, its size stays"
        );
        let tiny = Shape::rect(pt(1.0, 1.0), pt(1.5, 1.5)).align_to_grid(4.0);
        assert_eq!(
            tiny,
            Shape::rect(pt(0.0, 0.0), pt(0.5, 0.5)),
            "smaller than a step: moved only"
        );
    }

    #[test]
    fn stretching_moves_the_points_in_the_window() {
        let r = Shape::rect(pt(0.0, 0.0), pt(10.0, 5.0));
        let window = Rect::from_corners(pt(8.0, -1.0), pt(12.0, 6.0)); // the right side
        assert_eq!(
            r.stretch(window, pt(5.0, 0.0)),
            Shape::rect(pt(0.0, 0.0), pt(15.0, 5.0))
        );
        let line = Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(10.0, 0.0),
        };
        assert_eq!(
            line.stretch(window, pt(0.0, 3.0)),
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(10.0, 3.0)
            }
        );
        let c = Shape::Circle {
            center: pt(10.0, 2.0),
            radius: 1.0,
        };
        assert_eq!(
            c.stretch(window, pt(1.0, 0.0)).center().unwrap(),
            pt(11.0, 2.0),
            "wholly inside"
        );
        let big = Shape::Circle {
            center: pt(10.0, 2.0),
            radius: 5.0,
        };
        assert_eq!(
            big.stretch(window, pt(1.0, 0.0)),
            big,
            "partly inside: stays"
        );
    }

    #[test]
    fn arc_through_three_points_and_json() {
        let a = ArcSpan::through(pt(1.0, 0.0), pt(0.0, 1.0), pt(-1.0, 0.0)).unwrap();
        assert!(close(a.sweep, 180.0) && a.center.approx_eq(Point::ORIGIN));
        let b = ArcSpan::through(pt(-1.0, 0.0), pt(0.0, 1.0), pt(1.0, 0.0)).unwrap();
        assert!(b.covers(90.0), "passes the middle point either way round");
        let shape = Shape::polyline(vec![pt(0.0, 0.0), pt(1.0, 2.0)], true);
        let json = serde_json::to_string(&shape).unwrap();
        assert!(json.contains("\"kind\":\"polyline\""), "{json}");
        assert!(
            !json.contains("bulges"),
            "straight polylines store no bulges: {json}"
        );
        assert_eq!(serde_json::from_str::<Shape>(&json).unwrap(), shape);
    }

    #[test]
    fn two_half_circles_are_a_closed_polyline() {
        let circle = Shape::Polyline {
            points: vec![pt(-5.0, 0.0), pt(5.0, 0.0)],
            closed: true,
            bulges: vec![1.0, 1.0],
        };
        assert_eq!(circle.segments().len(), 2);
        let b = circle.bounds();
        assert!((b.height() - 10.0).abs() < 0.1, "{b:?}");
        assert_eq!(
            Shape::polyline(vec![pt(0.0, 0.0), pt(5.0, 0.0)], true)
                .segments()
                .len(),
            1
        );
    }

    #[test]
    fn polyline_arc_segments() {
        // ADR-0010: bulge 1 is a half circle; the sign says which way it turns.
        let up = bulge_arc(pt(0.0, 0.0), pt(10.0, 0.0), -1.0).unwrap();
        assert!(close(up.radius, 5.0) && up.center.approx_eq(pt(5.0, 0.0)));
        assert!(up.covers(90.0), "clockwise from left to right passes above");
        let down = bulge_arc(pt(0.0, 0.0), pt(10.0, 0.0), 1.0).unwrap();
        assert!(down.covers(270.0), "counter-clockwise passes below");
        assert!(bulge_arc(pt(0.0, 0.0), pt(10.0, 0.0), 0.0).is_none());
        // A quarter circle of radius 10 rounding a corner.
        let q = bulge_arc(pt(10.0, 0.0), pt(0.0, 10.0), bulge_of(90.0)).unwrap();
        assert!(
            close(q.radius, 10.0) && q.center.approx_eq(Point::ORIGIN),
            "{q:?}"
        );

        let shape = Shape::Polyline {
            points: vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)],
            closed: false,
            bulges: vec![-1.0, 0.0],
        };
        let b = shape.bounds();
        assert!(close(b.max.y, 10.0) && close(b.min.y, 0.0));
        assert!(close(shape.bounds().max.x, 10.0));
        let line = shape.flatten(0.01).remove(0);
        let top = line.iter().map(|p| p.y).fold(f64::MIN, f64::max);
        assert!(
            (top - 10.0).abs() < 1e-9
                && line[1..line.len() - 1]
                    .iter()
                    .any(|p| p.y > 4.99 && p.x < 6.0),
            "the arc's top"
        );
        assert!(line.last().unwrap().approx_eq(pt(10.0, 10.0)));
        assert!(
            shape.nearest(pt(5.0, 7.0)).0 < 2.0 + 1e-6,
            "exact arc: 7 - 5"
        );
        assert!(shape.midpoints()[0].approx_eq(pt(5.0, 5.0)), "on the arc");
        // A mirror turns the arc the other way; the json keeps the bulges.
        let m = shape.transform(&Transform::mirror(pt(0.0, 0.0), pt(10.0, 0.0)));
        assert!(m.flatten(0.01)[0].iter().any(|p| p.y < -4.99));
        let json = serde_json::to_string(&shape).unwrap();
        assert_eq!(serde_json::from_str::<Shape>(&json).unwrap(), shape);
        // A new corner splits the arc into two straight segments.
        let Some(Shape::Polyline { points, bulges, .. }) = shape.insert_corner(1, pt(5.0, 8.0))
        else {
            panic!()
        };
        assert_eq!(points.len(), 4);
        assert_eq!(bulges, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_stretched_circle_is_an_ellipse_wherever_it_lies() {
        // Every point of the outline goes where the map takes it.
        let ellipse = Shape::Ellipse {
            center: pt(7.0, -2.0),
            rx: 5.0,
            ry: 2.0,
            angle: 25.0,
        };
        let circle = Shape::Circle {
            center: pt(3.0, 4.0),
            radius: 5.0,
        };
        for m in [
            [[1.0, 0.0], [0.0, 0.5]],
            [[0.3, 0.9], [-0.4, 2.0]],
            [[1.0, 0.2], [0.5, -1.0]],
        ] {
            let t = Transform::of_parts(m, pt(10.0, 20.0));
            for s in [&circle, &ellipse] {
                let Shape::Ellipse {
                    center,
                    rx,
                    ry,
                    angle,
                } = s.mapped(&t)
                else {
                    panic!("no ellipse")
                };
                for p in s.flatten(1e-4).concat() {
                    let q = Transform::rotate(-angle, center).apply(t.apply(p)) - center;
                    let r = (q.x / rx).hypot(q.y / ry);
                    assert!((r - 1.0).abs() < 1e-3, "{r}");
                }
            }
        }
        // Edge-on it is a line.
        let flat = Transform::of_parts([[1.0, 0.0], [0.0, 0.0]], Point::ORIGIN);
        assert!(matches!(circle.mapped(&flat), Shape::Polyline { .. }));
    }
}
