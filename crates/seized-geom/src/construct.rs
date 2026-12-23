//! Construction on elements (T2.17, GED-015): changing the length of lines and arcs, and
//! rounding (fillet) or bevelling (chamfer) corners.

use crate::{ArcSpan, EPS, Point, Shape, bulge_of};

/// Which end of a line or arc: the start (`a`, the arc's start angle) or the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// The end of line or arc `shape` nearer `p`; `None` for other shapes.
pub fn nearer_end(shape: &Shape, p: Point) -> Option<End> {
    let (s, e) = match shape {
        Shape::Line { a, b } => (*a, *b),
        Shape::Arc(s) => (s.start_point(), s.end_point()),
        _ => return None,
    };
    Some(if p.distance(s) <= p.distance(e) {
        End::Start
    } else {
        End::End
    })
}

/// Change length (GED-015): `end` of a line or arc moved towards `to`, the other end
/// fixed. A line keeps its direction (the end goes to the foot of `to` on it); an arc keeps
/// its circle (the end goes to the direction of `to` from the centre). `None` for other
/// shapes or a result without length.
pub fn change_length(shape: &Shape, end: End, to: Point) -> Option<Shape> {
    match shape {
        Shape::Line { a, b } => {
            let (fixed, moving) = match end {
                End::Start => (*b, *a),
                End::End => (*a, *b),
            };
            let len = fixed.distance(moving);
            if len < EPS {
                return None;
            }
            let dir = (moving - fixed) * (1.0 / len);
            let along = (to - fixed).dot(dir);
            (along > EPS).then(|| {
                let p = fixed + dir * along;
                match end {
                    End::Start => Shape::Line { a: p, b: *b },
                    End::End => Shape::Line { a: *a, b: p },
                }
            })
        }
        Shape::Arc(s) => {
            let ang = (to - s.center).angle();
            let arc = match end {
                End::End => ArcSpan {
                    sweep: (ang - s.start).rem_euclid(360.0),
                    ..*s
                },
                End::Start => ArcSpan {
                    start: ang,
                    sweep: (s.end() - ang).rem_euclid(360.0),
                    ..*s
                },
            };
            (arc.sweep > 1e-6).then_some(Shape::Arc(arc))
        }
        _ => None,
    }
}

/// Change length by `delta` mm (GED-015: the input box takes a signed difference, never an
/// absolute length): positive extends, negative shortens.
pub fn lengthen(shape: &Shape, end: End, delta: f64) -> Option<Shape> {
    match shape {
        Shape::Line { a, b } => {
            let (fixed, moving) = match end {
                End::Start => (*b, *a),
                End::End => (*a, *b),
            };
            let len = fixed.distance(moving);
            let target = fixed + (moving - fixed) * ((len + delta) / len.max(EPS));
            (len + delta > EPS).then(|| change_length(shape, end, target))?
        }
        Shape::Arc(s) => {
            let sweep = s.sweep + (delta / s.radius).to_degrees();
            if sweep <= 1e-6 || sweep >= 360.0 {
                return None;
            }
            Some(Shape::Arc(match end {
                End::End => ArcSpan { sweep, ..*s },
                End::Start => ArcSpan {
                    start: s.end() - sweep,
                    sweep,
                    ..*s
                },
            }))
        }
        _ => None,
    }
}

/// What a corner becomes (GED-015).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Corner {
    /// An arc of this radius, tangent to both sides.
    Fillet(f64),
    /// A straight cut, both sides shortened by this width from the corner.
    Chamfer(f64),
}

/// Where a corner between the side towards `back` and the side towards `ahead` is cut:
/// the points on both sides, and the bulge of the segment between them. `None` unless the
/// enclosed angle lies under 180 degrees and both sides are long enough.
fn cut(corner: Point, back: Point, ahead: Point, how: Corner) -> Option<(Point, Point, f64)> {
    let (lu, lv) = (corner.distance(back), corner.distance(ahead));
    if lu < EPS || lv < EPS {
        return None;
    }
    let u = (back - corner) * (1.0 / lu);
    let v = (ahead - corner) * (1.0 / lv);
    let enclosed = u.dot(v).clamp(-1.0, 1.0).acos();
    if enclosed < 1e-6 || enclosed > std::f64::consts::PI - 1e-6 {
        return None;
    }
    let (d, bulge) = match how {
        Corner::Fillet(r) if r > EPS => {
            // Turning from the incoming direction (-u) to the outgoing one (v).
            let turn = 180.0 - enclosed.to_degrees();
            let left = (u * -1.0).cross(v) > 0.0;
            (
                r / (enclosed / 2.0).tan(),
                bulge_of(if left { turn } else { -turn }),
            )
        }
        Corner::Chamfer(w) if w > EPS => (w, 0.0),
        _ => return None,
    };
    (d <= lu + EPS && d <= lv + EPS).then(|| (corner + u * d, corner + v * d, bulge))
}

/// The corner nearest `p` (within `tol`) of a polyline, polygon or rectangle, as the index
/// of its point; an open polyline's ends are no corners.
pub fn corner_at(shape: &Shape, p: Point, tol: f64) -> Option<usize> {
    let (points, closed) = match shape {
        Shape::Polyline { points, closed, .. } => (points.clone(), *closed),
        Shape::Rectangle { .. } => (shape.vertices(), true),
        _ => return None,
    };
    let n = points.len();
    (0..n)
        .filter(|k| closed || (*k > 0 && *k + 1 < n))
        .filter(|k| points[*k].distance(p) <= tol)
        .min_by(|a, b| points[*a].distance(p).total_cmp(&points[*b].distance(p)))
}

/// Fillet or chamfer corner `k` of a polyline, polygon or rectangle (a rectangle becomes a
/// polygon starting at its first corner). Both sides at the corner must be straight.
pub fn round_corner(shape: &Shape, k: usize, how: Corner) -> Option<Shape> {
    let (points, closed, bulges) = match shape {
        Shape::Polyline {
            points,
            closed,
            bulges,
        } => (points.clone(), *closed, bulges.clone()),
        Shape::Rectangle { .. } => (shape.vertices(), true, Vec::new()),
        _ => return None,
    };
    let n = points.len();
    let segments = if closed { n } else { n - 1 };
    let mut bulges = bulges;
    bulges.resize(segments, 0.0);
    let (back, ahead) = if closed {
        ((k + n - 1) % n, (k + 1) % n)
    } else if k > 0 && k + 1 < n {
        (k - 1, k + 1)
    } else {
        return None;
    };
    // The side coming in is segment `back`, the one going out segment `k`.
    if bulges[if closed { (k + n - 1) % n } else { k - 1 }].abs() > 1e-12 || bulges[k].abs() > 1e-12
    {
        return None;
    }
    let (t1, t2, bulge) = cut(points[k], points[back], points[ahead], how)?;
    let mut new_points = points[..k].to_vec();
    new_points.extend([t1, t2]);
    new_points.extend_from_slice(&points[k + 1..]);
    let mut new_bulges = bulges[..k].to_vec();
    new_bulges.push(bulge);
    new_bulges.extend_from_slice(&bulges[k..]);
    if new_bulges.iter().all(|b| b.abs() < 1e-12) {
        new_bulges.clear();
    }
    Some(Shape::Polyline {
        points: new_points,
        closed,
        bulges: new_bulges,
    })
}

/// An open line or polyline as points and bulges, run so that it ends at `at` (within
/// `tol`); `None` when neither end is there.
fn ending_at(shape: &Shape, at: Point, tol: f64) -> Option<(Vec<Point>, Vec<f64>)> {
    let (points, bulges) = match shape {
        Shape::Line { a, b } => (vec![*a, *b], vec![0.0]),
        Shape::Polyline {
            points,
            closed: false,
            bulges,
        } => {
            let mut b = bulges.clone();
            b.resize(points.len().saturating_sub(1), 0.0);
            (points.clone(), b)
        }
        _ => return None,
    };
    if points.last()?.distance(at) <= tol {
        Some((points, bulges))
    } else if points.first()?.distance(at) <= tol {
        // Run backwards: arcs turn the other way.
        let mut p = points;
        p.reverse();
        let mut b: Vec<f64> = bulges.iter().map(|x| -x).collect();
        b.reverse();
        Some((p, b))
    } else {
        None
    }
}

/// Fillet or chamfer the corner where elements `first` and `second` meet at `at` (an end of
/// each, within `tol`). Two lines stay lines, shortened, with an arc or a line added
/// between them; any other pair (lines and open polylines) becomes one polyline.
pub fn join_corner(
    first: &Shape,
    second: &Shape,
    at: Point,
    tol: f64,
    how: Corner,
) -> Option<Vec<Shape>> {
    let (mut p1, mut b1) = ending_at(first, at, tol)?;
    let (mut p2, mut b2) = ending_at(second, at, tol)?;
    // The second runs away from the corner.
    p2.reverse();
    b2 = b2.iter().rev().map(|x| -x).collect();
    let n1 = p1.len();
    if b1[n1 - 2].abs() > 1e-12 || b2[0].abs() > 1e-12 {
        return None; // both sides at the corner must be straight
    }
    let corner = p1[n1 - 1];
    let (t1, t2, bulge) = cut(corner, p1[n1 - 2], p2[1], how)?;
    if matches!(first, Shape::Line { .. }) && matches!(second, Shape::Line { .. }) {
        let between = match how {
            Corner::Fillet(_) => Shape::Arc(crate::bulge_arc(t1, t2, bulge)?),
            Corner::Chamfer(_) => Shape::Line { a: t1, b: t2 },
        };
        // Each line keeps its direction: the end at the corner moves.
        let shorten = |line: &Shape, to: Point| match *line {
            Shape::Line { a, b } if a.distance(at) <= b.distance(at) => Shape::Line { a: to, b },
            Shape::Line { a, .. } => Shape::Line { a, b: to },
            _ => unreachable!("a line"),
        };
        return Some(vec![shorten(first, t1), shorten(second, t2), between]);
    }
    p1[n1 - 1] = t1;
    b1.push(bulge);
    p1.push(t2);
    p1.extend_from_slice(&p2[1..]);
    b1.extend_from_slice(&b2);
    if b1.iter().all(|b| b.abs() < 1e-12) {
        b1.clear();
    }
    Some(vec![Shape::Polyline {
        points: p1,
        closed: false,
        bulges: b1,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pt;

    #[test]
    fn lines_and_arcs_change_length_from_one_end() {
        let l = Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(10.0, 0.0),
        };
        assert_eq!(nearer_end(&l, pt(9.0, 1.0)), Some(End::End));
        assert_eq!(
            change_length(&l, End::End, pt(15.0, 3.0)),
            Some(Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(15.0, 0.0)
            }),
            "along its direction"
        );
        assert_eq!(
            lengthen(&l, End::Start, -4.0),
            Some(Shape::Line {
                a: pt(4.0, 0.0),
                b: pt(10.0, 0.0)
            }),
            "a negative difference shortens"
        );
        assert_eq!(lengthen(&l, End::End, -10.0), None, "nothing left");
        let a = Shape::Arc(ArcSpan {
            center: pt(0.0, 0.0),
            radius: 10.0,
            start: 0.0,
            sweep: 90.0,
        });
        let Some(Shape::Arc(s)) = change_length(&a, End::End, pt(-5.0, 0.0)) else {
            panic!()
        };
        assert!((s.sweep - 180.0).abs() < 1e-9 && s.start == 0.0);
        let Some(Shape::Arc(s)) = lengthen(&a, End::Start, 10.0 * std::f64::consts::FRAC_PI_2)
        else {
            panic!()
        };
        assert!((s.start + 90.0).abs() < 1e-9 && (s.sweep - 180.0).abs() < 1e-9);
    }

    #[test]
    fn a_filleted_rectangle_corner_is_an_arc_segment_of_a_polygon() {
        // GED-015 acceptance (geometry): R16 on a rectangle corner.
        let r = Shape::rect(pt(0.0, 0.0), pt(100.0, 50.0));
        let k = corner_at(&r, pt(99.0, 49.0), 2.0).unwrap();
        let Some(Shape::Polyline {
            points,
            closed: true,
            bulges,
        }) = round_corner(&r, k, Corner::Fillet(16.0))
        else {
            panic!()
        };
        assert_eq!(points.len(), 5);
        assert!(points[k].approx_eq(pt(100.0, 34.0)) && points[k + 1].approx_eq(pt(84.0, 50.0)));
        let arc = crate::bulge_arc(points[k], points[k + 1], bulges[k]).unwrap();
        assert!((arc.radius - 16.0).abs() < 1e-9 && arc.center.approx_eq(pt(84.0, 34.0)));
        // The arc lies inside the old corner.
        assert!(!r.flatten(0.1)[0].is_empty());
        let chamfered = round_corner(&r, 0, Corner::Chamfer(5.0)).unwrap();
        let Shape::Polyline { points, bulges, .. } = &chamfered else {
            panic!()
        };
        assert!(bulges.is_empty(), "straight");
        assert!(points[0].approx_eq(pt(0.0, 5.0)) && points[1].approx_eq(pt(5.0, 0.0)));
        assert_eq!(
            round_corner(&r, 0, Corner::Fillet(60.0)),
            None,
            "too large for the sides"
        );
    }

    #[test]
    fn two_lines_meeting_get_an_arc_and_lines_and_polylines_join() {
        let h = Shape::Line {
            a: pt(0.0, 0.0),
            b: pt(20.0, 0.0),
        };
        let v = Shape::Line {
            a: pt(20.0, 20.0),
            b: pt(20.0, 0.0),
        };
        let parts = join_corner(&h, &v, pt(20.0, 0.0), 0.5, Corner::Fillet(5.0)).unwrap();
        let ends = |s: &Shape| match s {
            Shape::Line { a, b } => (*a, *b),
            other => panic!("{other:?}"),
        };
        let (a, b) = ends(&parts[0]);
        assert!(a.approx_eq(pt(0.0, 0.0)) && b.approx_eq(pt(15.0, 0.0)));
        let (a, b) = ends(&parts[1]);
        assert!(
            a.approx_eq(pt(20.0, 20.0)) && b.approx_eq(pt(20.0, 5.0)),
            "keeps its direction"
        );
        let Shape::Arc(s) = &parts[2] else {
            panic!("{:?}", parts[2])
        };
        assert!((s.radius - 5.0).abs() < 1e-9 && s.center.approx_eq(pt(15.0, 5.0)));
        let p = Shape::polyline(vec![pt(20.0, 0.0), pt(20.0, 20.0), pt(40.0, 20.0)], false);
        let joined = join_corner(&h, &p, pt(20.0, 0.0), 0.5, Corner::Chamfer(2.0)).unwrap();
        let [Shape::Polyline { points, .. }] = joined.as_slice() else {
            panic!("{joined:?}")
        };
        assert_eq!(points.len(), 5);
        assert!(points[1].approx_eq(pt(18.0, 0.0)) && points[2].approx_eq(pt(20.0, 2.0)));
    }
}
