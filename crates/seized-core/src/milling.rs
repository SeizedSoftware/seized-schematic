//! The path of a milling cutter along a closed contour (MD-058, MFG-006, MFG-010, ADR-0251):
//! inside the cut-out by the cutter's radius, so that the hole gets the contour's size,
//! lifted over the fins that hold the piece. Records of user outlines and the standard
//! cut-outs of the machine exports share it.

use seized_geom::{Point, pt};

use crate::outline::{Contour, Fin, Piece, on_segment};

/// A step of a milling path: where the cutter goes, along a line or an arc about `center`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Plunge at the start.
    Plunge(Point),
    Line(Point),
    /// To the point, counter-clockwise when `ccw`.
    Arc {
        to: Point,
        center: Point,
        ccw: bool,
    },
    /// Lift over a fin to the point, and plunge there.
    Lift(Point),
    Retract(Point),
}

/// Lengths below this are nothing, mm.
const EPS: f64 = 1e-6;

/// A piece of the contour moved inwards, with where the neighbours cut it off.
#[derive(Clone, Copy)]
struct Moved {
    source: usize,
    piece: Piece,
    start: Point,
    end: Point,
}

/// How the cutter gets from one piece to the next.
#[derive(Clone, Copy)]
enum Joint {
    Meet(Point),
    /// Round the vertex of a corner that points into the cut-out.
    Round(Point),
    /// The pieces do not meet: straight across.
    Across,
}

/// Its direction at the start and at the end.
fn tangents(p: &Piece) -> (Point, Point) {
    match *p {
        Piece::Straight(a, b) => {
            let d = unit(b - a);
            (d, d)
        }
        Piece::Arc(_, _, start, sweep) => {
            let turn = 90f64.copysign(sweep);
            let at = |angle: f64| Point::ORIGIN.polar(1.0, angle + turn);
            (at(start), at(start + sweep))
        }
    }
}

fn unit(d: Point) -> Point {
    d * (1.0 / d.length().max(1e-12))
}

/// Left of `d` on a contour that runs counter-clockwise (`side` 1), else right: inwards.
fn inward(d: Point, side: f64) -> Point {
    pt(-d.y * side, d.x * side)
}

/// `p` moved inwards by `r`; none when nothing of it is left.
fn moved(p: &Piece, side: f64, r: f64) -> Option<Piece> {
    match *p {
        Piece::Straight(a, b) => {
            let n = inward(unit(b - a), side) * r;
            Some(Piece::Straight(a + n, b + n))
        }
        Piece::Arc(c, radius, start, sweep) => {
            let bulges_out = sweep * side > 0.0;
            let new = if bulges_out { radius - r } else { radius + r };
            (new > EPS).then_some(Piece::Arc(c, new, start, sweep))
        }
    }
}

/// Where the lines or circles that `a` and `b` lie on cross.
fn crossings(a: &Piece, b: &Piece) -> Vec<Point> {
    let line_circle = |p: Point, q: Point, c: Point, r: f64| {
        let d = unit(q - p);
        let foot = p + d * (c - p).dot(d);
        let h = r * r - foot.distance(c).powi(2);
        if h < -EPS {
            return Vec::new();
        }
        let h = h.max(0.0).sqrt();
        vec![foot - d * h, foot + d * h]
    };
    match (*a, *b) {
        (Piece::Straight(p, q), Piece::Straight(s, t)) => {
            let (d, e) = (unit(q - p), unit(t - s));
            let det = d.cross(e);
            if det.abs() < 1e-9 {
                return Vec::new();
            }
            vec![p + d * ((s - p).cross(e) / det)]
        }
        (Piece::Straight(p, q), Piece::Arc(c, r, ..))
        | (Piece::Arc(c, r, ..), Piece::Straight(p, q)) => line_circle(p, q, c, r),
        (Piece::Arc(c, r, ..), Piece::Arc(k, s, ..)) => {
            let l = c.distance(k);
            if l < EPS {
                return Vec::new();
            }
            let along = (l * l + r * r - s * s) / (2.0 * l);
            let h = r * r - along * along;
            if h < -EPS {
                return Vec::new();
            }
            let (d, h) = (unit(k - c), h.max(0.0).sqrt());
            let foot = c + d * along;
            let n = pt(-d.y, d.x) * h;
            vec![foot + n, foot - n]
        }
    }
}

fn joint(from: &Piece, to: &Piece, (a, b): (&Piece, &Piece), side: f64) -> Joint {
    if a.end().distance(b.start()) < EPS {
        return Joint::Meet(b.start());
    }
    let neighbours = from.end().distance(to.start()) < 0.01;
    let turn = tangents(from).1.cross(tangents(to).0) * side;
    if neighbours && turn < 0.0 {
        return Joint::Round(from.end());
    }
    let far = |p: &Point| p.distance(a.end()) + p.distance(b.start());
    crossings(a, b)
        .into_iter()
        .min_by(|p, q| far(p).total_cmp(&far(q)))
        .map_or(Joint::Across, Joint::Meet)
}

/// Whether the neighbours cut all of `m` off.
fn gone(m: &Moved) -> bool {
    match m.piece {
        Piece::Straight(a, b) => (m.end - m.start).dot(unit(b - a)) < -EPS,
        Piece::Arc(c, _, _, sweep) => {
            // The start moves on, the end moves back; past each other they go nearly round.
            let turned = |p: Point, q: Point| {
                let d = ((q - c).angle() - (p - c).angle()) * sweep.signum();
                let d = d.rem_euclid(360.0);
                if d > 360.0 - 1e-6 { 0.0 } else { d }
            };
            sweep.abs() < 360.0 - 1e-6 && turned(m.start, m.end) > sweep.abs() + 1e-3
        }
    }
}

/// The pieces of `c` moved inwards by `r` and cut off where they meet, with the joint after
/// each.
fn inside(c: &Contour, side: f64, r: f64) -> Vec<(Moved, Joint)> {
    let mut left: Vec<(usize, Piece)> = c
        .pieces
        .iter()
        .enumerate()
        .filter_map(|(k, p)| Some((k, moved(p, side, r)?)))
        .collect();
    loop {
        let n = left.len();
        let joints: Vec<Joint> = (0..n)
            .map(|k| {
                let ((i, a), (j, b)) = (&left[k], &left[(k + 1) % n]);
                joint(&c.pieces[*i], &c.pieces[*j], (a, b), side)
            })
            .collect();
        let cut: Vec<Moved> = (0..n)
            .map(|k| {
                let (source, piece) = left[k];
                let meet = |j: Joint, own: Point| match j {
                    Joint::Meet(p) => p,
                    _ => own,
                };
                Moved {
                    source,
                    piece,
                    start: meet(joints[(k + n - 1) % n], piece.start()),
                    end: meet(joints[k], piece.end()),
                }
            })
            .collect();
        match cut.iter().position(gone) {
            Some(k) if n > 1 => {
                left.remove(k);
            }
            _ => return cut.into_iter().zip(joints).collect(),
        }
    }
}

/// The path of a cutter of `radius` round closed contour `c` from beside `start`, a point on
/// it, lifted over `fins`: between two cuts a fin's whole width stays.
pub fn path(c: &Contour, start: Point, radius: f64, fins: &[Fin]) -> Result<Vec<Step>, String> {
    let side = if c.clockwise() { -1.0 } else { 1.0 };
    let pieces = inside(c, side, radius);
    let on = |p: &Piece| match *p {
        Piece::Straight(a, b) => on_segment(start, a, b),
        Piece::Arc(k, r, from, sweep) => {
            let turned = ((start - k).angle() - from) * sweep.signum();
            (start.distance(k) - r).abs() < 0.01 && turned.rem_euclid(360.0) <= sweep.abs() + 1e-6
        }
    };
    let first = pieces
        .iter()
        .position(|(m, _)| on(&c.pieces[m.source]))
        .ok_or("The milling cutter does not fit where the milling starts")?;
    // Beside the start point, on the piece as the neighbours leave it.
    let m = &pieces[first].0;
    let begin = match m.piece {
        Piece::Straight(a, b) => {
            let d = unit(b - a);
            let along = (start - m.start).dot(d);
            m.start + d * along.clamp(0.0, m.start.distance(m.end))
        }
        Piece::Arc(k, r, ..) => k.polar(r, (start - k).angle()),
    };
    let mut steps = vec![Step::Plunge(begin)];
    let n = pieces.len();
    for k in 0..=n {
        let (m, joint) = &pieces[(first + k) % n];
        // The first piece from the start point on, and up to it at the end.
        let from = if k == 0 { begin } else { m.start };
        let to = if k == n { begin } else { m.end };
        piece_steps(&mut steps, m, (from, to), radius, fins, &c.pieces[m.source]);
        if k == n {
            break;
        }
        let next = pieces[(first + k + 1) % n].0.start;
        match joint {
            Joint::Meet(_) => {}
            Joint::Round(center) => steps.push(Step::Arc {
                to: next,
                center: *center,
                ccw: side < 0.0,
            }),
            Joint::Across => steps.push(Step::Line(next)),
        }
    }
    steps.push(Step::Retract(begin));
    Ok(steps)
}

/// The steps along `m` between the two points, over the fins on `source`.
fn piece_steps(
    steps: &mut Vec<Step>,
    m: &Moved,
    (from, to): (Point, Point),
    radius: f64,
    fins: &[Fin],
    source: &Piece,
) {
    if from.distance(to) < EPS && !matches!(m.piece, Piece::Arc(_, _, _, s) if s.abs() > 180.0) {
        return;
    }
    let (Piece::Straight(a, b), Piece::Straight(s, e)) = (m.piece, *source) else {
        if let Piece::Arc(center, _, _, sweep) = m.piece {
            steps.push(Step::Arc {
                to,
                center,
                ccw: sweep > 0.0,
            });
        }
        return;
    };
    let d = unit(b - a);
    let length = from.distance(to);
    // Where the cutter stops before each fin and goes on after it, along the path.
    let mut gaps: Vec<(f64, f64)> = fins
        .iter()
        .filter(|f| on_segment(f.at, s, e))
        .map(|f| {
            let (at, half) = ((f.at - from).dot(d), f.width / 2.0 + radius);
            (at - half, at + half)
        })
        .filter(|(lo, hi)| *hi > EPS && *lo < length - EPS)
        .collect();
    gaps.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut at = 0.0;
    for (lo, hi) in gaps {
        if lo > at + EPS {
            steps.push(Step::Line(from + d * lo));
        }
        at = hi.min(length).max(at);
        steps.push(Step::Lift(from + d * at));
    }
    if at < length - EPS {
        steps.push(Step::Line(to));
    }
}

/// Where the cutter of path `steps` goes down into the workpiece: its pilot holes.
pub fn plunges(steps: &[Step]) -> Vec<Point> {
    steps
        .iter()
        .filter_map(|s| match s {
            Step::Plunge(p) | Step::Lift(p) => Some(*p),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(f64, f64)]) -> Contour {
        let p: Vec<Point> = points.iter().map(|(x, y)| pt(*x, *y)).collect();
        Contour {
            pieces: (0..p.len())
                .map(|k| Piece::Straight(p[k], p[(k + 1) % p.len()]))
                .collect(),
            closed: true,
        }
    }

    fn near(a: Point, b: Point) -> bool {
        a.distance(b) < 1e-6
    }

    /// The end points of the steps, their kinds as letters.
    fn told(steps: &[Step]) -> (String, Vec<(f64, f64)>) {
        let round = |p: Point| ((p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3);
        steps
            .iter()
            .map(|s| match *s {
                Step::Plunge(p) => ('P', round(p)),
                Step::Line(p) => ('L', round(p)),
                Step::Arc { to, .. } => ('A', round(to)),
                Step::Lift(p) => ('F', round(p)),
                Step::Retract(p) => ('R', round(p)),
            })
            .unzip()
    }

    #[test]
    fn a_square_hole_gets_its_size() {
        // The cutter's middle runs 3 mm inside, in either direction, corner to corner.
        let ccw = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];
        let steps = path(&ring(&ccw), pt(20.0, 0.0), 3.0, &[]).unwrap();
        let (kinds, at) = told(&steps);
        assert_eq!(kinds, "PLLLLLR");
        let inner = [(37.0, 3.0), (37.0, 27.0), (3.0, 27.0), (3.0, 3.0)];
        assert_eq!(at[1..5], inner);
        assert_eq!(
            (at[0], at[5], at[6]),
            ((20.0, 3.0), (20.0, 3.0), (20.0, 3.0))
        );
        let mut cw = ccw;
        cw.reverse();
        let steps = path(&ring(&cw), pt(20.0, 0.0), 3.0, &[]).unwrap();
        assert_eq!(told(&steps).1[1], (3.0, 3.0));
    }

    #[test]
    fn a_fin_stays_as_wide_as_it_is() {
        // MFG-006, MFG-010: 1 mm stays between two cuts of a 6 mm cutter, so its middle stops
        // 3.5 mm before and goes on 3.5 mm after the fin's.
        let c = ring(&[(0.0, 0.0), (120.0, 0.0), (120.0, 60.0), (0.0, 60.0)]);
        let fin = Fin {
            at: pt(80.0, 0.0),
            width: 1.0,
        };
        let steps = path(&c, pt(20.0, 0.0), 3.0, &[fin]).unwrap();
        let (kinds, at) = told(&steps);
        assert_eq!(kinds, "PLFLLLLLR");
        assert_eq!((at[1], at[2]), ((76.5, 3.0), (83.5, 3.0)));
        assert_eq!(plunges(&steps).len(), 2);
    }

    #[test]
    fn corners_pointing_in_are_gone_round_and_tight_ones_left_out() {
        // An L: its inner corner (20, 20) is rounded about, which keeps it sharp.
        let c = ring(&[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 20.0),
            (20.0, 20.0),
            (20.0, 40.0),
            (0.0, 40.0),
        ]);
        let steps = path(&c, pt(10.0, 0.0), 2.0, &[]).unwrap();
        assert!(steps.iter().any(|s| matches!(
            s,
            Step::Arc { to, center, ccw: false }
                if near(*center, pt(20.0, 20.0)) && near(*to, pt(18.0, 20.0))
        )));
        // A 1 mm chamfer is shorter than the cutter reaches: the sides meet beyond it.
        let c = ring(&[
            (0.0, 0.0),
            (39.0, 0.0),
            (40.0, 1.0),
            (40.0, 30.0),
            (0.0, 30.0),
        ]);
        let (kinds, at) = told(&path(&c, pt(10.0, 0.0), 3.0, &[]).unwrap());
        assert_eq!((kinds.as_str(), at[1]), ("PLLLLLR", (37.0, 3.0)));
    }

    #[test]
    fn round_holes_and_roundings() {
        let half = |from: f64| Piece::Arc(pt(5.0, 5.0), 10.0, from, 180.0);
        let circle = Contour {
            pieces: vec![half(180.0), half(0.0)],
            closed: true,
        };
        let steps = path(&circle, pt(5.0, -5.0), 3.0, &[]).unwrap();
        let (kinds, at) = told(&steps);
        assert_eq!(kinds, "PAAAR");
        assert_eq!((at[0], at[1]), ((5.0, -2.0), (12.0, 5.0)));
        assert!(path(&circle, pt(5.0, -5.0), 10.0, &[]).is_err());
        // A rounding narrower than the cutter is left out.
        let rounded = |r: f64| Contour {
            pieces: vec![
                Piece::Straight(pt(0.0, 0.0), pt(40.0 - r, 0.0)),
                Piece::Arc(pt(40.0 - r, r), r, 270.0, 90.0),
                Piece::Straight(pt(40.0, r), pt(40.0, 30.0)),
                Piece::Straight(pt(40.0, 30.0), pt(0.0, 30.0)),
                Piece::Straight(pt(0.0, 30.0), pt(0.0, 0.0)),
            ],
            closed: true,
        };
        let kinds = |r| told(&path(&rounded(r), pt(10.0, 0.0), 3.0, &[]).unwrap()).0;
        assert_eq!(
            (kinds(8.0).as_str(), kinds(2.0).as_str()),
            ("PLALLLLR", "PLLLLLR")
        );
    }
}
