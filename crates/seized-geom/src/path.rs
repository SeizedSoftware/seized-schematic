//! Outlines as paths of oriented pieces, for the construction commands (T2.17, GED-015):
//! where a click lies along an outline, the stretch between two boundaries, and paths back
//! to shapes.

use crate::{ArcSpan, EPS, EllipseSpan, Point, Shape, bulge_arc, bulge_of, segment_nearest};

/// A straight or circular piece of an outline, in the direction the outline runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Segment(Point, Point),
    /// From `start` degrees, `sweep` degrees: counter-clockwise when positive.
    Arc {
        center: Point,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

impl Step {
    /// The arc of span `s` run from its start (`forward`) or from its end.
    fn arc(s: &ArcSpan, forward: bool) -> Step {
        let (start, sweep) = if forward {
            (s.start, s.sweep)
        } else {
            (s.start + s.sweep, -s.sweep)
        };
        Step::Arc {
            center: s.center,
            radius: s.radius,
            start,
            sweep,
        }
    }

    /// The point at `t` from 0 (start) to 1 (end).
    pub fn at(&self, t: f64) -> Point {
        match *self {
            Step::Segment(a, b) => a.lerp(b, t),
            Step::Arc {
                center,
                radius,
                start,
                sweep,
            } => center.polar(radius, start + sweep * t),
        }
    }

    pub fn start(&self) -> Point {
        self.at(0.0)
    }

    pub fn end(&self) -> Point {
        self.at(1.0)
    }

    /// Where along the step (0 to 1) the point nearest `p` lies.
    pub fn param(&self, p: Point) -> f64 {
        match *self {
            Step::Segment(a, b) => {
                let ab = b - a;
                let len2 = ab.dot(ab);
                if len2 < EPS * EPS {
                    0.0
                } else {
                    ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
                }
            }
            Step::Arc {
                center,
                start,
                sweep,
                ..
            } => {
                if sweep.abs() < EPS {
                    return 0.0;
                }
                let ang = (p - center).angle();
                let along = ((ang - start) * sweep.signum()).rem_euclid(360.0);
                if along <= sweep.abs() {
                    along / sweep.abs()
                } else {
                    // Beyond the arc: the nearer end.
                    let (s, e) = (self.start(), self.end());
                    if p.distance(s) <= p.distance(e) {
                        0.0
                    } else {
                        1.0
                    }
                }
            }
        }
    }

    /// Distance from `p` to the step.
    fn distance(&self, p: Point) -> f64 {
        match self {
            Step::Segment(a, b) => segment_nearest(p, *a, *b).0,
            Step::Arc { .. } => p.distance(self.at(self.param(p))),
        }
    }

    /// The part from `t0` to `t1` (0 to 1, `t0` before `t1`).
    pub fn part(&self, t0: f64, t1: f64) -> Step {
        match *self {
            Step::Segment(..) => Step::Segment(self.at(t0), self.at(t1)),
            Step::Arc {
                center,
                radius,
                start,
                sweep,
            } => Step::Arc {
                center,
                radius,
                start: start + sweep * t0,
                sweep: sweep * (t1 - t0),
            },
        }
    }

    pub fn length(&self) -> f64 {
        match *self {
            Step::Segment(a, b) => a.distance(b),
            Step::Arc { radius, sweep, .. } => radius * sweep.abs().to_radians(),
        }
    }

    /// The step run the other way.
    pub fn reversed(&self) -> Step {
        match *self {
            Step::Segment(a, b) => Step::Segment(b, a),
            Step::Arc {
                center,
                radius,
                start,
                sweep,
            } => Step::Arc {
                center,
                radius,
                start: start + sweep,
                sweep: -sweep,
            },
        }
    }
}

/// An outline as steps, open or closed. Positions along it run from 0 to the number of
/// steps: the integer part picks the step, the rest is the place on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub steps: Vec<Step>,
    pub closed: bool,
    /// The joints between steps are corners (a circle's single step has none).
    pub corners: bool,
}

impl Path {
    /// The outline of lines, polylines and polygons (with arc segments), rectangles,
    /// circles, arcs and sectors; `None` for points, ellipses and splines.
    pub fn of(shape: &Shape) -> Option<Path> {
        let open = |steps| Path {
            steps,
            closed: false,
            corners: true,
        };
        Some(match shape {
            Shape::Line { a, b } => open(vec![Step::Segment(*a, *b)]),
            Shape::Polyline { closed, .. } => Path {
                steps: shape
                    .segments()
                    .into_iter()
                    .map(|(a, b, bulge)| match bulge_arc(a, b, bulge) {
                        Some(s) => Step::arc(&s, bulge > 0.0),
                        None => Step::Segment(a, b),
                    })
                    .collect(),
                closed: *closed,
                corners: true,
            },
            Shape::Rectangle { .. } => {
                let c = shape.vertices();
                Path {
                    steps: (0..4)
                        .map(|k| Step::Segment(c[k], c[(k + 1) % 4]))
                        .collect(),
                    closed: true,
                    corners: true,
                }
            }
            Shape::Circle { center, radius } => Path {
                steps: vec![Step::Arc {
                    center: *center,
                    radius: *radius,
                    start: 0.0,
                    sweep: 360.0,
                }],
                closed: true,
                corners: false,
            },
            Shape::Arc(s) => open(vec![Step::arc(s, true)]),
            Shape::Sector(s) => Path {
                steps: vec![
                    Step::Segment(s.center, s.start_point()),
                    Step::arc(s, true),
                    Step::Segment(s.end_point(), s.center),
                ],
                closed: true,
                corners: true,
            },
            Shape::Point { .. }
            | Shape::Ellipse { .. }
            | Shape::EllipticArc(_)
            | Shape::Spline { .. }
            | Shape::Dimension(_) => return None,
        })
    }

    /// The end of the path: the number of steps.
    pub fn end(&self) -> f64 {
        self.steps.len() as f64
    }

    /// The point at position `s`.
    pub fn at(&self, s: f64) -> Point {
        let n = self.steps.len();
        let k = (s.floor() as usize).min(n.saturating_sub(1));
        self.steps[k].at(s - k as f64)
    }

    /// The position of the point nearest `p`.
    pub fn param(&self, p: Point) -> f64 {
        self.steps
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.distance(p).total_cmp(&b.distance(p)))
            .map_or(0.0, |(k, step)| k as f64 + step.param(p))
    }

    /// The steps from position `s0` to `s1` (`s0` before `s1`, no wrapping).
    pub fn between(&self, s0: f64, s1: f64) -> Vec<Step> {
        let mut out = Vec::new();
        for (k, step) in self.steps.iter().enumerate() {
            let (lo, hi) = (k as f64, k as f64 + 1.0);
            let (a, b) = (s0.max(lo), s1.min(hi));
            if b - a > 1e-12 {
                out.push(step.part(a - lo, b - lo));
            }
        }
        out
    }

    /// The steps from `s0` onwards to `s1`, wrapping past the start of a closed path when
    /// `s1` comes before `s0`.
    pub fn around(&self, s0: f64, s1: f64) -> Vec<Step> {
        if s0 <= s1 {
            return self.between(s0, s1);
        }
        let mut out = self.between(s0, self.end());
        out.extend(self.between(0.0, s1));
        out
    }
}

/// Steps joined end to start as one shape: a line, an arc, or a polyline with arc
/// segments; `closed` when the last step returns to the first.
pub fn shape_of(steps: &[Step], closed: bool) -> Option<Shape> {
    let steps: Vec<&Step> = steps.iter().filter(|s| s.length() > EPS).collect();
    match steps.as_slice() {
        [] => None,
        [Step::Segment(a, b)] if !closed => Some(Shape::Line { a: *a, b: *b }),
        [
            Step::Arc {
                center,
                radius,
                start,
                sweep,
            },
        ] if !closed => Some(Shape::Arc(if *sweep >= 0.0 {
            ArcSpan {
                center: *center,
                radius: *radius,
                start: *start,
                sweep: *sweep,
            }
        } else {
            ArcSpan {
                center: *center,
                radius: *radius,
                start: start + sweep,
                sweep: -sweep,
            }
        })),
        _ => {
            let mut points: Vec<Point> = steps.iter().map(|s| s.start()).collect();
            if !closed {
                points.push(steps.last().expect("steps").end());
            }
            let bulges: Vec<f64> = steps
                .iter()
                .map(|s| match s {
                    Step::Segment(..) => 0.0,
                    Step::Arc { sweep, .. } => bulge_of(*sweep),
                })
                .collect();
            let bulges = if bulges.iter().all(|b| b.abs() < 1e-12) {
                Vec::new()
            } else {
                bulges
            };
            Some(Shape::Polyline {
                points,
                closed,
                bulges,
            })
        }
    }
}

/// Cut off (GED-015): `shape` without the section clicked at `click`. Sections end at the
/// crossings with `others` and at corners and ends; what is left comes back as zero (a
/// shape that crosses nothing and has no corners, such as a lone line), one or two shapes.
/// A closed outline opens where the section was; an ellipse leaves an elliptical arc.
/// `None` for shapes that cannot be cut (points, splines).
pub fn cut_off(shape: &Shape, click: Point, others: &[Shape]) -> Option<Vec<Shape>> {
    match *shape {
        Shape::Ellipse {
            center,
            rx,
            ry,
            angle,
        } => {
            let whole = EllipseSpan {
                center,
                rx,
                ry,
                angle,
                start: 0.0,
                sweep: 360.0,
            };
            return Some(cut_ellipse(shape, whole, true, click, others));
        }
        Shape::EllipticArc(e) => return Some(cut_ellipse(shape, e, false, click, others)),
        _ => {}
    }
    let path = Path::of(shape)?;
    let end = path.end();
    let mut bounds: Vec<f64> = others
        .iter()
        .flat_map(|o| shape.intersections(o))
        .map(|p| path.param(p))
        .collect();
    if path.corners {
        bounds.extend((0..=path.steps.len()).map(|k| k as f64));
    }
    if !path.closed {
        bounds.extend([0.0, end]);
    }
    if path.closed {
        // Positions on a closed path go round: the end is the start.
        for b in &mut bounds {
            if *b >= end - 1e-9 {
                *b = 0.0;
            }
        }
    }
    bounds.sort_by(f64::total_cmp);
    bounds.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let s = path.param(click);
    if !path.closed {
        let lo = bounds
            .iter()
            .copied()
            .filter(|b| *b <= s)
            .fold(0.0, f64::max);
        let hi = bounds
            .iter()
            .copied()
            .filter(|b| *b >= s)
            .fold(end, f64::min);
        return Some(
            [path.between(0.0, lo), path.between(hi, end)]
                .iter()
                .filter_map(|steps| shape_of(steps, false))
                .collect(),
        );
    }
    if bounds.len() < 2 {
        return Some(Vec::new()); // nothing to cut it at: it goes wholly
    }
    let lo = bounds
        .iter()
        .copied()
        .rfind(|b| *b <= s)
        .unwrap_or(*bounds.last().expect("bounds"));
    let hi = bounds.iter().copied().find(|b| *b > s).unwrap_or(bounds[0]);
    Some(shape_of(&path.around(hi, lo), false).into_iter().collect())
}

/// Cut off on an ellipse (`closed`) or elliptical arc `e`: sections end at the crossings
/// with `others` (ellipses have no corners) and at the arc's ends.
fn cut_ellipse(
    shape: &Shape,
    e: EllipseSpan,
    closed: bool,
    click: Point,
    others: &[Shape],
) -> Vec<Shape> {
    let dir = if e.sweep < 0.0 { -1.0 } else { 1.0 };
    let length = e.sweep.abs();
    // Positions along the span from its start, in degrees of the parameter.
    let along = |t: f64| ((t - e.start) * dir).rem_euclid(360.0);
    let mut bounds: Vec<f64> = others
        .iter()
        .flat_map(|o| shape.intersections(o))
        .map(|p| along(e.param_of(p)))
        .filter(|a| closed || *a <= length + 1e-9)
        .collect();
    if !closed {
        bounds.extend([0.0, length]);
    }
    bounds.sort_by(f64::total_cmp);
    bounds.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let s = along(e.param_of(click));
    let span = |from: f64, to: f64| {
        (to - from > 1e-6).then_some(Shape::EllipticArc(EllipseSpan {
            start: e.start + dir * from,
            sweep: dir * (to - from),
            ..e
        }))
    };
    if !closed {
        let lo = bounds
            .iter()
            .copied()
            .filter(|b| *b <= s)
            .fold(0.0, f64::max);
        let hi = bounds
            .iter()
            .copied()
            .filter(|b| *b >= s)
            .fold(length, f64::min);
        return [span(0.0, lo), span(hi, length)]
            .into_iter()
            .flatten()
            .collect();
    }
    if bounds.len() < 2 {
        return Vec::new(); // nothing to cut it at: it goes wholly
    }
    let lo = bounds
        .iter()
        .copied()
        .rfind(|b| *b <= s)
        .unwrap_or(*bounds.last().expect("bounds"));
    let hi = bounds.iter().copied().find(|b| *b > s).unwrap_or(bounds[0]);
    // What is left runs from the section's end round to its start.
    let to = if lo <= hi { lo + 360.0 } else { lo };
    span(hi, to).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pt;

    #[test]
    fn an_ellipse_is_cut_into_an_elliptical_arc() {
        // GED-015: cutting off a part of an ellipse between two crossings leaves the rest as
        // an elliptical arc; cutting that again shortens it.
        let ellipse = Shape::Ellipse {
            center: pt(0.0, 0.0),
            rx: 20.0,
            ry: 10.0,
            angle: 0.0,
        };
        let wall = Shape::Line {
            a: pt(0.0, -30.0),
            b: pt(0.0, 30.0),
        };
        let left = cut_off(&ellipse, pt(20.0, 0.0), std::slice::from_ref(&wall)).unwrap();
        let [Shape::EllipticArc(e)] = left.as_slice() else {
            panic!("{left:?}")
        };
        assert!(e.start_point().approx_eq(pt(0.0, 10.0)), "{e:?}");
        assert!(e.end_point().approx_eq(pt(0.0, -10.0)));
        assert!(
            e.point_at(e.start + e.sweep / 2.0)
                .approx_eq(pt(-20.0, 0.0)),
            "the left half stays"
        );
        let across = Shape::Line {
            a: pt(-30.0, 0.0),
            b: pt(30.0, 0.0),
        };
        let rest = cut_off(&left[0], pt(-10.0, 9.0), &[across]).unwrap();
        let [Shape::EllipticArc(r)] = rest.as_slice() else {
            panic!("{rest:?}")
        };
        assert!(
            r.start_point().approx_eq(pt(-20.0, 0.0)) && r.end_point().approx_eq(pt(0.0, -10.0)),
            "{r:?}"
        );
        assert!(
            cut_off(&ellipse, pt(20.0, 0.0), &[]).unwrap().is_empty(),
            "crossing nothing, it goes wholly"
        );
    }

    #[test]
    fn a_line_is_cut_between_its_crossings() {
        // GED-015: a line crossed twice loses the middle part clicked; one crossing nothing
        // goes wholly.
        let line = Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(30.0, 0.0),
        };
        let walls = [10.0, 20.0].map(|x| Shape::Line {
            a: pt(x, -5.0),
            b: pt(x, 5.0),
        });
        let left = cut_off(&line, pt(15.0, 0.5), &walls).unwrap();
        assert_eq!(
            left,
            [
                Shape::Line {
                    a: pt(0.0, 0.0),
                    b: pt(10.0, 0.0)
                },
                Shape::Line {
                    a: pt(20.0, 0.0),
                    b: pt(30.0, 0.0)
                }
            ]
        );
        let end = cut_off(&line, pt(25.0, 0.0), &walls).unwrap();
        assert_eq!(end.len(), 1, "from a crossing to the end");
        assert!(cut_off(&line, pt(15.0, 0.0), &[]).unwrap().is_empty());
    }

    #[test]
    fn a_rectangle_opens_where_a_side_is_cut_off() {
        // Corners are boundaries: clicking a side of a rectangle removes that side; what is
        // left is an open polyline of the other three.
        let r = Shape::rect(pt(0.0, 0.0), pt(10.0, 5.0));
        let left = cut_off(&r, pt(5.0, 0.0), &[]).unwrap();
        let [Shape::Polyline { points, closed, .. }] = left.as_slice() else {
            panic!("{left:?}")
        };
        assert!(!closed);
        assert_eq!(points.len(), 4);
        assert!(points[0].approx_eq(pt(10.0, 0.0)) && points[3].approx_eq(pt(0.0, 0.0)));
    }

    #[test]
    fn a_circle_cut_between_two_crossings_becomes_an_arc() {
        let c = Shape::Circle {
            center: pt(0.0, 0.0),
            radius: 10.0,
        };
        let wall = Shape::Line {
            a: pt(5.0, -20.0),
            b: pt(5.0, 20.0),
        };
        let left = cut_off(&c, pt(10.0, 0.0), std::slice::from_ref(&wall)).unwrap();
        let [Shape::Arc(s)] = left.as_slice() else {
            panic!("{left:?}")
        };
        assert!(!s.covers(0.0) && s.covers(180.0), "the right part is gone");
        assert!(
            cut_off(&c, pt(10.0, 0.0), &[]).unwrap().is_empty(),
            "nothing crossing it"
        );
    }

    #[test]
    fn an_arc_segment_of_a_polyline_is_cut_on_its_arc() {
        let p = Shape::Polyline {
            points: vec![pt(0.0, 0.0), pt(10.0, 0.0)],
            closed: false,
            bulges: vec![-1.0], // a half circle above
        };
        let wall = Shape::Line {
            a: pt(5.0, 0.0),
            b: pt(5.0, 20.0),
        };
        let left = cut_off(&p, pt(8.0, 4.0), std::slice::from_ref(&wall)).unwrap();
        let [Shape::Arc(s)] = left.as_slice() else {
            panic!("{left:?}")
        };
        assert!(s.start_point().approx_eq(pt(5.0, 5.0)) || s.end_point().approx_eq(pt(5.0, 5.0)));
        assert!(s.covers(180.0) && !s.covers(30.0));
    }
}
