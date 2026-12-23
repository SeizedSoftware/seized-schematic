//! The geometry of each shape as numbers to read and type (GED-054: geometry sections per
//! element type with coordinates and lengths; GED-036: the four points of a spline).

use crate::{ArcSpan, EPS, EllipseSpan, Point, Shape, pt};

/// One number of a shape's geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// English name, translated by the caller; `point` numbers points of polylines.
    pub name: &'static str,
    pub point: Option<usize>,
    pub value: f64,
    /// A length in mm (shown in the length unit); otherwise an angle in degrees.
    pub length: bool,
    /// Lengths of polylines and the like follow from the points: shown, not typed.
    pub editable: bool,
}

fn len(name: &'static str, value: f64) -> Field {
    Field {
        name,
        point: None,
        value,
        length: true,
        editable: true,
    }
}

fn angle(name: &'static str, value: f64) -> Field {
    Field {
        length: false,
        ..len(name, value)
    }
}

fn xy(x: &'static str, y: &'static str, p: Point) -> [Field; 2] {
    [len(x, p.x), len(y, p.y)]
}

impl Shape {
    /// The geometry as numbers, in a fixed order per kind.
    pub fn fields(&self) -> Vec<Field> {
        match self {
            // The measured points; the value follows from them.
            Shape::Dimension(d) => d
                .points
                .iter()
                .enumerate()
                .flat_map(|(n, p)| {
                    xy("Point X", "Point Y", *p).map(|fl| Field {
                        point: Some(n + 1),
                        ..fl
                    })
                })
                .collect(),
            Shape::Point { at } => xy("X", "Y", *at).to_vec(),
            Shape::Line { a, b } => {
                let mut f = xy("Start X", "Start Y", *a).to_vec();
                f.extend(xy("End X", "End Y", *b));
                f.push(len("Length", a.distance(*b)));
                f.push(angle("Angle", (*b - *a).angle()));
                f
            }
            Shape::Polyline { points, .. } => {
                let mut f: Vec<Field> = points
                    .iter()
                    .enumerate()
                    .flat_map(|(n, p)| {
                        xy("Point X", "Point Y", *p).map(|fl| Field {
                            point: Some(n + 1),
                            ..fl
                        })
                    })
                    .collect();
                // GED-015: each segment's radius, 0 for a straight one; typing one turns a
                // straight segment into an arc.
                f.extend(
                    self.segments()
                        .into_iter()
                        .enumerate()
                        .map(|(n, (a, b, bulge))| Field {
                            point: Some(n + 1),
                            ..len(
                                "Segment radius",
                                crate::bulge_arc(a, b, bulge).map_or(0.0, |s| s.radius),
                            )
                        }),
                );
                let total = self
                    .flatten(1.0)
                    .iter()
                    .flat_map(|l| {
                        l.windows(2)
                            .map(|w| w[0].distance(w[1]))
                            .collect::<Vec<_>>()
                    })
                    .sum();
                f.push(Field {
                    editable: false,
                    ..len("Length", total)
                });
                f
            }
            Shape::Rectangle {
                corner,
                width,
                height,
                angle: a,
            } => {
                let mut f = xy("Corner X", "Corner Y", *corner).to_vec();
                f.push(len("Width", *width));
                f.push(len("Height", *height));
                f.push(angle("Angle", *a));
                f
            }
            Shape::Circle { center, radius } => {
                let mut f = xy("Centre X", "Centre Y", *center).to_vec();
                f.push(len("Radius", *radius));
                f
            }
            Shape::Arc(s) | Shape::Sector(s) => {
                let mut f = xy("Centre X", "Centre Y", s.center).to_vec();
                f.push(len("Radius", s.radius));
                f.push(angle("Start angle", s.start));
                f.push(angle("Opening angle", s.sweep));
                f
            }
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle: a,
            } => {
                let mut f = xy("Centre X", "Centre Y", *center).to_vec();
                f.push(len("Radius X", *rx));
                f.push(len("Radius Y", *ry));
                f.push(angle("Angle", *a));
                f
            }
            Shape::EllipticArc(e) => {
                let mut f = xy("Centre X", "Centre Y", e.center).to_vec();
                f.push(len("Radius X", e.rx));
                f.push(len("Radius Y", e.ry));
                f.push(angle("Angle", e.angle));
                f.push(angle("Start angle", e.start));
                f.push(angle("Opening angle", e.sweep));
                f
            }
            Shape::Spline { start, c1, c2, end } => [
                xy("Start X", "Start Y", *start),
                xy("End X", "End Y", *end),
                xy("Control point 1 X", "Control point 1 Y", *c1),
                xy("Control point 2 X", "Control point 2 Y", *c2),
            ]
            .concat(),
        }
    }

    /// The shape with field `index` (of [`Shape::fields`]) set to `v`; `None` when that
    /// field is not typed or the value does not make a shape (a radius of zero).
    pub fn with_field(&self, index: usize, v: f64) -> Option<Shape> {
        let positive = |v: f64| (v > EPS).then_some(v);
        let set = |p: Point, axis: usize| if axis == 0 { pt(v, p.y) } else { pt(p.x, v) };
        Some(match self {
            Shape::Dimension(d) if index < 2 * d.points.len() => {
                let mut d = d.clone();
                d.points[index / 2] = set(d.points[index / 2], index % 2);
                Shape::Dimension(d)
            }
            Shape::Point { at } if index < 2 => Shape::Point {
                at: set(*at, index),
            },
            Shape::Line { a, b } => match index {
                0 | 1 => Shape::Line {
                    a: set(*a, index),
                    b: *b,
                },
                2 | 3 => Shape::Line {
                    a: *a,
                    b: set(*b, index - 2),
                },
                // Length and angle keep the start point.
                4 => Shape::Line {
                    a: *a,
                    b: a.polar(positive(v)?, (*b - *a).angle()),
                },
                5 => Shape::Line {
                    a: *a,
                    b: a.polar(a.distance(*b), v),
                },
                _ => return None,
            },
            Shape::Polyline {
                points,
                closed,
                bulges,
            } if index < 2 * points.len() => {
                let mut points = points.clone();
                points[index / 2] = set(points[index / 2], index % 2);
                Shape::Polyline {
                    points,
                    closed: *closed,
                    bulges: bulges.clone(),
                }
            }
            Shape::Polyline {
                points,
                closed,
                bulges,
            } => {
                let k = index - 2 * points.len();
                let (a, b, old) = *self.segments().get(k)?;
                let mut bulges = bulges.clone();
                bulges.resize(bulges.len().max(k + 1), 0.0);
                bulges[k] = if v.abs() < EPS {
                    0.0
                } else {
                    // The arc through both ends with that radius, turning as before
                    // (counter-clockwise if it was straight), the longer way if it was.
                    let half = a.distance(b) / 2.0;
                    if v < half - EPS {
                        return None;
                    }
                    let minor = 2.0 * (half / v).min(1.0).asin().to_degrees();
                    let sweep = if old.abs() > 1.0 {
                        360.0 - minor
                    } else {
                        minor
                    };
                    crate::bulge_of(sweep).copysign(if old < 0.0 { -1.0 } else { 1.0 })
                };
                if bulges.iter().all(|b| b.abs() < 1e-12) {
                    bulges.clear();
                }
                Shape::Polyline {
                    points: points.clone(),
                    closed: *closed,
                    bulges,
                }
            }
            Shape::Rectangle {
                corner,
                width,
                height,
                angle: a,
            } => {
                let (mut corner, mut width, mut height, mut a) = (*corner, *width, *height, *a);
                match index {
                    0 | 1 => corner = set(corner, index),
                    2 => width = positive(v)?,
                    3 => height = positive(v)?,
                    4 => a = v,
                    _ => return None,
                }
                Shape::Rectangle {
                    corner,
                    width,
                    height,
                    angle: a,
                }
            }
            Shape::Circle { center, radius } => match index {
                0 | 1 => Shape::Circle {
                    center: set(*center, index),
                    radius: *radius,
                },
                2 => Shape::Circle {
                    center: *center,
                    radius: positive(v)?,
                },
                _ => return None,
            },
            Shape::Arc(s) | Shape::Sector(s) => {
                let mut s: ArcSpan = *s;
                match index {
                    0 | 1 => s.center = set(s.center, index),
                    2 => s.radius = positive(v)?,
                    3 => s.start = v,
                    4 => s.sweep = positive(v)?.min(360.0),
                    _ => return None,
                }
                if matches!(self, Shape::Arc(_)) {
                    Shape::Arc(s)
                } else {
                    Shape::Sector(s)
                }
            }
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle: a,
            } => {
                let (mut center, mut rx, mut ry, mut a) = (*center, *rx, *ry, *a);
                match index {
                    0 | 1 => center = set(center, index),
                    2 => rx = positive(v)?,
                    3 => ry = positive(v)?,
                    4 => a = v,
                    _ => return None,
                }
                Shape::Ellipse {
                    center,
                    rx,
                    ry,
                    angle: a,
                }
            }
            Shape::EllipticArc(e) => {
                let mut e: EllipseSpan = *e;
                match index {
                    0 | 1 => e.center = set(e.center, index),
                    2 => e.rx = positive(v)?,
                    3 => e.ry = positive(v)?,
                    4 => e.angle = v,
                    5 => e.start = v,
                    6 => e.sweep = positive(v.abs())?.min(360.0) * v.signum(),
                    _ => return None,
                }
                Shape::EllipticArc(e)
            }
            Shape::Spline { start, c1, c2, end } if index < 8 => {
                let mut p = [*start, *end, *c1, *c2];
                p[index / 2] = set(p[index / 2], index % 2);
                Shape::Spline {
                    start: p[0],
                    end: p[1],
                    c1: p[2],
                    c2: p[3],
                }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spline_shows_and_takes_its_four_points() {
        // GED-036: the properties show the coordinates of the four points.
        let sp = Shape::Spline {
            start: pt(0.0, 0.0),
            c1: pt(5.0, 10.0),
            c2: pt(25.0, 10.0),
            end: pt(30.0, 0.0),
        };
        let f = sp.fields();
        assert_eq!(f.len(), 8);
        assert_eq!((f[4].name, f[4].value), ("Control point 1 X", 5.0));
        let Some(Shape::Spline { c2, .. }) = sp.with_field(7, 14.0) else {
            panic!()
        };
        assert_eq!(c2, pt(25.0, 14.0));
    }

    #[test]
    fn a_line_takes_a_length_and_an_angle_from_its_start() {
        let l = Shape::Line {
            a: pt(10.0, 10.0),
            b: pt(20.0, 10.0),
        };
        assert_eq!(l.fields()[4].value, 10.0);
        let Some(Shape::Line { b, .. }) = l.with_field(4, 25.0) else {
            panic!()
        };
        assert!(b.approx_eq(pt(35.0, 10.0)));
        let Some(Shape::Line { b, .. }) = l.with_field(5, 90.0) else {
            panic!()
        };
        assert!(b.approx_eq(pt(10.0, 20.0)));
        assert_eq!(l.with_field(4, 0.0), None, "no zero length");
    }

    #[test]
    fn a_polyline_segment_takes_a_radius() {
        // GED-015: a straight segment becomes an arc by entering a radius, and back with 0.
        let p = Shape::polyline(vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)], false);
        let f = p.fields();
        let radius = f.iter().position(|f| f.name == "Segment radius").unwrap();
        assert_eq!(f[radius].value, 0.0);
        let arc = p.with_field(radius, 5.0).unwrap();
        assert!(
            (arc.fields()[radius].value - 5.0).abs() < 1e-9,
            "a half circle"
        );
        assert_eq!(
            p.with_field(radius, 4.0),
            None,
            "shorter than half the chord"
        );
        assert_eq!(arc.with_field(radius, 0.0), Some(p));
    }

    #[test]
    fn every_kind_lists_fields_and_round_trips_them() {
        let shapes = [
            Shape::Point { at: pt(1.0, 2.0) },
            Shape::polyline(vec![pt(0.0, 0.0), pt(3.0, 4.0)], false),
            Shape::rect(pt(0.0, 0.0), pt(4.0, 2.0)),
            Shape::Circle {
                center: pt(0.0, 0.0),
                radius: 3.0,
            },
            Shape::Sector(ArcSpan {
                center: pt(0.0, 0.0),
                radius: 3.0,
                start: 10.0,
                sweep: 80.0,
            }),
            Shape::Ellipse {
                center: pt(0.0, 0.0),
                rx: 3.0,
                ry: 1.0,
                angle: 0.0,
            },
            Shape::EllipticArc(EllipseSpan {
                center: pt(0.0, 0.0),
                rx: 3.0,
                ry: 1.0,
                angle: 0.0,
                start: 10.0,
                sweep: 80.0,
            }),
        ];
        for s in shapes {
            for (n, f) in s.fields().iter().enumerate() {
                if f.editable {
                    assert_eq!(s.with_field(n, f.value).as_ref(), Some(&s), "{s:?} {n}");
                } else {
                    assert_eq!(s.with_field(n, f.value), None);
                }
            }
        }
    }
}
