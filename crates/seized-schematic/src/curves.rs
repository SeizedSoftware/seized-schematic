//! Drawing curves (T2.8; spec GED-034, GED-036): circles, arcs, sectors, ellipses and
//! splines. Each command repeats until cancelled.

use seized_geom::{ArcSpan, Point, Shape, circle_through};

const EPS: f64 = seized_geom::EPS;

/// A curve command and the steps taken.
#[derive(Debug, Clone, PartialEq)]
pub enum Curve {
    /// Circles about a centre: centre, then a point on the circle.
    Circle { center: Option<Point> },
    /// Circles through three points.
    Circle3 { points: Vec<Point> },
    /// Arcs or sectors about a centre: centre, radius, start and end direction.
    ArcCenter {
        center: Option<Point>,
        radius: Option<f64>,
        start: Option<f64>,
        sector: bool,
    },
    /// Arcs through three points: both ends, then the bulge.
    Arc3 { points: Vec<Point> },
    /// Ellipses: centre, then a corner of the box around it.
    Ellipse { center: Option<Point> },
    /// Ellipses through three points (HDOC-021): the major axis's ends, then a point the
    /// minor half-axis reaches.
    Ellipse3 { points: Vec<Point> },
    /// Splines: start, end, then the control points of start and end (GED-036).
    Spline { points: Vec<Point> },
}

impl Curve {
    pub fn label(&self) -> &'static str {
        match self {
            Curve::Circle { .. } => "Circle",
            Curve::Circle3 { .. } => "Circle through three points",
            Curve::ArcCenter { sector: false, .. } => "Arc about centre",
            Curve::ArcCenter { sector: true, .. } => "Sector",
            Curve::Arc3 { .. } => "Arc through three points",
            Curve::Ellipse { .. } => "Ellipse",
            Curve::Ellipse3 { .. } => "Ellipse through three points",
            Curve::Spline { .. } => "Spline",
        }
    }

    pub fn prompt(&self) -> &'static str {
        match self {
            Curve::Circle { center: None }
            | Curve::ArcCenter { center: None, .. }
            | Curve::Ellipse { center: None } => "Pick the centre",
            Curve::Circle { .. } => "Pick a point on the circle",
            Curve::ArcCenter { radius: None, .. } => "Pick the radius",
            Curve::ArcCenter { start: None, .. } => "Pick the start direction",
            Curve::ArcCenter { .. } => "Pick the end direction",
            Curve::Ellipse3 { points } if points.is_empty() => "Pick one end of the major axis",
            Curve::Ellipse3 { points } if points.len() == 1 => {
                "Pick the other end of the major axis"
            }
            Curve::Ellipse3 { .. } => "Pick the minor half-axis",
            Curve::Circle3 { points } | Curve::Arc3 { points } if points.is_empty() => {
                "Pick the first point"
            }
            Curve::Circle3 { points } if points.len() == 1 => "Pick the second point",
            Curve::Circle3 { .. } => "Pick the third point",
            Curve::Arc3 { points } if points.len() == 1 => "Pick the end point",
            Curve::Arc3 { .. } => "Pull the arc out and pick",
            Curve::Ellipse { .. } => "Pick a corner of the ellipse's box",
            Curve::Spline { points } => match points.len() {
                0 => "Pick the start point",
                1 => "Pick the end point",
                2 => "Pick the first control point",
                _ => "Pick the second control point",
            },
        }
    }

    /// The last point taken, for orthogonal mode and relative entry.
    pub fn reference(&self) -> Option<Point> {
        match self {
            Curve::Circle { center } | Curve::Ellipse { center } => *center,
            Curve::ArcCenter { center, .. } => *center,
            Curve::Circle3 { points }
            | Curve::Arc3 { points }
            | Curve::Ellipse3 { points }
            | Curve::Spline { points } => points.last().copied(),
        }
    }

    /// The command as it starts.
    pub fn fresh(&self) -> Curve {
        match self {
            Curve::Circle { .. } => Curve::Circle { center: None },
            Curve::Circle3 { .. } => Curve::Circle3 { points: Vec::new() },
            Curve::ArcCenter { sector, .. } => Curve::ArcCenter {
                center: None,
                radius: None,
                start: None,
                sector: *sector,
            },
            Curve::Arc3 { .. } => Curve::Arc3 { points: Vec::new() },
            Curve::Ellipse { .. } => Curve::Ellipse { center: None },
            Curve::Ellipse3 { .. } => Curve::Ellipse3 { points: Vec::new() },
            Curve::Spline { .. } => Curve::Spline { points: Vec::new() },
        }
    }

    pub fn in_progress(&self) -> bool {
        *self != self.fresh()
    }

    /// The centre whose radius is still to come: radius through tangent (GED-035).
    pub fn radius_center(&self) -> Option<Point> {
        match self {
            Curve::Circle { center } => *center,
            Curve::ArcCenter {
                center,
                radius: None,
                ..
            } => *center,
            _ => None,
        }
    }

    /// The rubber band to `cursor`.
    pub fn preview(&self, cursor: Point) -> Vec<Shape> {
        let line = |a: Point| Shape::Line { a, b: cursor };
        match self {
            Curve::Circle { center: Some(c) } => circle(*c, cursor).into_iter().collect(),
            Curve::ArcCenter {
                center: Some(c),
                radius: None,
                ..
            } => circle(*c, cursor).into_iter().chain([line(*c)]).collect(),
            Curve::ArcCenter {
                center: Some(c),
                radius: Some(r),
                start: None,
                ..
            } => vec![
                Shape::Circle {
                    center: *c,
                    radius: *r,
                },
                line(*c),
            ],
            Curve::ArcCenter {
                center: Some(c),
                radius: Some(r),
                start: Some(a),
                sector,
            } => arc(*c, *r, *a, (cursor - *c).angle(), *sector)
                .into_iter()
                .collect(),
            Curve::Circle3 { points } | Curve::Arc3 { points } if points.len() == 1 => {
                vec![line(points[0])]
            }
            Curve::Circle3 { points } if points.len() == 2 => {
                circle_through(points[0], points[1], cursor)
                    .map(|(center, radius)| Shape::Circle { center, radius })
                    .into_iter()
                    .collect()
            }
            Curve::Arc3 { points } if points.len() == 2 => {
                ArcSpan::through(points[0], cursor, points[1])
                    .map(Shape::Arc)
                    .into_iter()
                    .collect()
            }
            Curve::Ellipse { center: Some(c) } => ellipse(*c, cursor).into_iter().collect(),
            Curve::Ellipse3 { points } => match points.as_slice() {
                [a] => vec![line(*a)],
                [a, b] => ellipse3(*a, *b, cursor).into_iter().collect(),
                _ => Vec::new(),
            },
            Curve::Spline { points } => match points.as_slice() {
                [a] => vec![line(*a)],
                [s, e] => vec![Shape::Spline {
                    start: *s,
                    c1: cursor,
                    c2: *e,
                    end: *e,
                }],
                [s, e, c1] => vec![Shape::Spline {
                    start: *s,
                    c1: *c1,
                    c2: cursor,
                    end: *e,
                }],
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// A point picked: the curve it completes, if any. The command then starts over.
    pub fn pick(&mut self, p: Point) -> Option<Shape> {
        let done = match self {
            Curve::Circle { center } => match center {
                None => {
                    *center = Some(p);
                    return None;
                }
                Some(c) => circle(*c, p)?,
            },
            Curve::ArcCenter {
                center,
                radius,
                start,
                sector,
            } => match (*center, *radius, *start) {
                (None, ..) => {
                    *center = Some(p);
                    return None;
                }
                (Some(c), None, _) => {
                    let r = c.distance(p);
                    if r > EPS {
                        *radius = Some(r);
                    }
                    return None;
                }
                (Some(c), Some(_), None) => {
                    if !c.approx_eq(p) {
                        *start = Some((p - c).angle());
                    }
                    return None;
                }
                (Some(c), Some(r), Some(a)) => arc(c, r, a, (p - c).angle(), *sector)?,
            },
            Curve::Circle3 { points }
            | Curve::Arc3 { points }
            | Curve::Ellipse3 { points }
            | Curve::Spline { points } => {
                if points.last().is_some_and(|l| l.approx_eq(p)) {
                    return None;
                }
                points.push(p);
                let shape = match (&*self, self.points()) {
                    (Curve::Circle3 { .. }, [a, b, c]) => {
                        let (center, radius) = circle_through(*a, *b, *c)?;
                        Shape::Circle { center, radius }
                    }
                    (Curve::Arc3 { .. }, [a, b, c]) => Shape::Arc(ArcSpan::through(*a, *c, *b)?),
                    (Curve::Ellipse3 { .. }, [a, b, c]) => ellipse3(*a, *b, *c)?,
                    (Curve::Spline { .. }, [s, e, c1, c2]) => Shape::Spline {
                        start: *s,
                        c1: *c1,
                        c2: *c2,
                        end: *e,
                    },
                    _ => return None,
                };
                // The steps are spent whether or not they made a curve.
                *self = self.fresh();
                return Some(shape);
            }
            Curve::Ellipse { center } => match center {
                None => {
                    *center = Some(p);
                    return None;
                }
                Some(c) => ellipse(*c, p)?,
            },
        };
        *self = self.fresh();
        Some(done)
    }

    fn points(&self) -> &[Point] {
        match self {
            Curve::Circle3 { points }
            | Curve::Arc3 { points }
            | Curve::Ellipse3 { points }
            | Curve::Spline { points } => points,
            _ => &[],
        }
    }
}

fn circle(center: Point, on: Point) -> Option<Shape> {
    let radius = center.distance(on);
    (radius > EPS).then_some(Shape::Circle { center, radius })
}

fn ellipse(center: Point, corner: Point) -> Option<Shape> {
    let (rx, ry) = ((corner.x - center.x).abs(), (corner.y - center.y).abs());
    (rx > EPS && ry > EPS).then_some(Shape::Ellipse {
        center,
        rx,
        ry,
        angle: 0.0,
    })
}

/// The ellipse whose major axis runs from `a` to `b` and whose minor half-axis is the
/// distance of `c` from that axis (HDOC-021).
fn ellipse3(a: Point, b: Point, c: Point) -> Option<Shape> {
    let d = b - a;
    let len = a.distance(b);
    if len < EPS {
        return None;
    }
    let ry = ((c - a).x * d.y - (c - a).y * d.x).abs() / len;
    (ry > EPS).then_some(Shape::Ellipse {
        center: Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
        rx: len / 2.0,
        ry,
        angle: d.angle(),
    })
}

/// Counter-clockwise from `from` to `to` degrees.
fn arc(center: Point, radius: f64, from: f64, to: f64, sector: bool) -> Option<Shape> {
    let sweep = (to - from).rem_euclid(360.0);
    if sweep < EPS {
        return None;
    }
    let span = ArcSpan {
        center,
        radius,
        start: from,
        sweep,
    };
    Some(if sector {
        Shape::Sector(span)
    } else {
        Shape::Arc(span)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    fn run(mut c: Curve, picks: &[Point]) -> Vec<Shape> {
        picks.iter().filter_map(|p| c.pick(*p)).collect()
    }

    #[test]
    fn a_circle_through_three_points_passes_through_them() {
        // GED-034 acceptance.
        let pts = [pt(0.0, 0.0), pt(10.0, 4.0), pt(3.0, 12.0)];
        let done = run(Curve::Circle3 { points: Vec::new() }, &pts);
        let [Shape::Circle { center, radius }] = done[..] else {
            panic!("{done:?}")
        };
        for p in pts {
            assert!((center.distance(p) - radius).abs() < 1e-9);
        }
        assert!(
            run(
                Curve::Circle3 { points: Vec::new() },
                &[pt(0.0, 0.0), pt(1.0, 1.0), pt(2.0, 2.0)]
            )
            .is_empty(),
            "no circle through points in a line"
        );
    }

    #[test]
    fn circles_arcs_sectors_and_ellipses_about_a_centre() {
        let c = run(
            Curve::Circle { center: None },
            &[pt(5.0, 5.0), pt(8.0, 9.0)],
        );
        assert_eq!(
            c,
            [Shape::Circle {
                center: pt(5.0, 5.0),
                radius: 5.0
            }]
        );
        let arc_picks = [pt(0.0, 0.0), pt(10.0, 0.0), pt(3.0, 0.0), pt(0.0, 7.0)];
        let a = run(
            Curve::ArcCenter {
                center: None,
                radius: None,
                start: None,
                sector: false,
            },
            &arc_picks,
        );
        let [Shape::Arc(s)] = a[..] else {
            panic!("{a:?}")
        };
        assert_eq!((s.radius, s.start, s.sweep), (10.0, 0.0, 90.0));
        let sec = run(
            Curve::ArcCenter {
                center: None,
                radius: None,
                start: None,
                sector: true,
            },
            &arc_picks,
        );
        assert!(matches!(sec[..], [Shape::Sector(_)]));
        let e = run(
            Curve::Ellipse { center: None },
            &[pt(0.0, 0.0), pt(-6.0, 2.0)],
        );
        assert_eq!(
            e,
            [Shape::Ellipse {
                center: pt(0.0, 0.0),
                rx: 6.0,
                ry: 2.0,
                angle: 0.0
            }]
        );
    }

    #[test]
    fn an_arc_through_three_points_runs_between_the_first_two() {
        let a = run(
            Curve::Arc3 { points: Vec::new() },
            &[pt(-10.0, 0.0), pt(10.0, 0.0), pt(0.0, 10.0)],
        );
        let [Shape::Arc(s)] = a[..] else {
            panic!("{a:?}")
        };
        assert!(
            s.start_point().approx_eq(pt(10.0, 0.0)) || s.start_point().approx_eq(pt(-10.0, 0.0))
        );
        assert!(
            s.covers(90.0) && !s.covers(270.0),
            "bulges through the third"
        );
    }

    #[test]
    fn a_spline_has_four_editable_points() {
        // GED-036 acceptance: start, end, then the two control points.
        let mut c = Curve::Spline { points: Vec::new() };
        let picks = [pt(0.0, 0.0), pt(30.0, 0.0), pt(5.0, 10.0), pt(25.0, 10.0)];
        let done: Vec<Shape> = picks.iter().filter_map(|p| c.pick(*p)).collect();
        let sp = &done[0];
        assert_eq!(
            sp,
            &Shape::Spline {
                start: pt(0.0, 0.0),
                c1: pt(5.0, 10.0),
                c2: pt(25.0, 10.0),
                end: pt(30.0, 0.0)
            }
        );
        assert_eq!(sp.element_points().len(), 4);
        // Each point moves on its own (Enter on it edits it, T2.12).
        let window = seized_geom::Rect::around([pt(5.0, 10.0)])
            .unwrap()
            .expand(0.1);
        let Shape::Spline { c1, start, .. } = sp.stretch(window, pt(0.0, 5.0)) else {
            panic!()
        };
        assert_eq!((c1, start), (pt(5.0, 15.0), pt(0.0, 0.0)));
        assert!(!c.in_progress(), "starts over");
    }

    #[test]
    fn the_third_point_of_an_ellipse_sets_its_minor_half_axis() {
        // T10.63 AC: an ellipse through 3 points takes its minor half-axis from the third.
        let got = run(
            Curve::Ellipse3 { points: Vec::new() },
            &[pt(0.0, 0.0), pt(0.0, 20.0), pt(7.0, 15.0)],
        );
        let [
            Shape::Ellipse {
                center,
                rx,
                ry,
                angle,
            },
        ] = got.as_slice()
        else {
            panic!("{got:?}");
        };
        assert!(center.approx_eq(pt(0.0, 10.0)));
        assert!((rx - 10.0).abs() < 1e-9 && (ry - 7.0).abs() < 1e-9);
        assert!((angle - 90.0).abs() < 1e-9);
    }
}
