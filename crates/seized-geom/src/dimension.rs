//! The geometry of dimensions (T2.19; spec GED-061..066; ADR-0012): what was picked, and the
//! lines, terminations and value positions derived from it.

use serde::{Deserialize, Serialize};

use crate::{ArcSpan, Point, Transform, pt};

/// What a dimension measures (GED-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimKind {
    /// Horizontal or vertical (the direction says which).
    Linear,
    /// Parallel to the measured points.
    Aligned,
    /// Points: vertex, start, end; counter-clockwise from start to end.
    Angular,
    /// Points: centre, end of the dimension line; with the circle's radius.
    Radius,
}

/// How further points chain onto the first dimension (GED-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chain {
    #[default]
    Single,
    /// Each segment from the previous end point.
    Continued,
    /// From the common start, all on one line, the value at each end.
    Incremental,
    /// From the common start, each a step further out.
    Baseline,
}

/// Spacing of baseline dimension lines (mm at 1:1): DIN 406 asks for 7 to 10.
pub const BASELINE_STEP: f64 = 7.0;

/// A dimension as picked (ADR-0012).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dim {
    /// Stored as `measure`: the shape's own tag is `kind` (ADR-0007).
    #[serde(rename = "measure")]
    pub kind: DimKind,
    #[serde(default)]
    pub chain: Chain,
    /// The measured points (see [`DimKind`] for angular and radius dimensions).
    pub points: Vec<Point>,
    /// Direction of the dimension line in degrees (linear and aligned).
    #[serde(default)]
    pub angle: f64,
    /// Distance of the dimension line from the first point, across the direction (left
    /// positive); for angular dimensions the radius of the dimension arc.
    pub offset: f64,
    /// Radius dimensions: the circle's radius.
    #[serde(default)]
    pub radius: f64,
    /// Where the value was moved to by hand (GED-066); `None`: in its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_at: Option<Point>,
}

/// The dimension line of one segment: straight or an arc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DimLine {
    Straight(Point, Point),
    Arc(ArcSpan),
}

/// One measured segment of a dimension, as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct DimPart {
    pub line: DimLine,
    /// Help lines from (near) the measured points to past the dimension line.
    pub help: Vec<(Point, Point)>,
    /// Terminations: where, and the direction (degrees) they point to.
    pub ends: Vec<(Point, f64)>,
    /// The measured value: mm, or degrees for angular dimensions.
    pub value: f64,
    /// Where the value text's centre goes, and its angle (readable: from below or right).
    pub text_at: Point,
    pub text_angle: f64,
}

/// How help lines are drawn (GED-069): extension past the dimension line and the
/// distances of the first and second help line from the measured points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HelpLines {
    pub extension: f64,
    pub gaps: (f64, f64),
}

impl Default for HelpLines {
    fn default() -> Self {
        HelpLines {
            extension: 2.0,
            gaps: (0.0, 0.0),
        }
    }
}

/// An angle turned so text along it reads from below or from the right: in (-90, 90].
pub fn readable(angle: f64) -> f64 {
    let a = (angle + 90.0).rem_euclid(180.0) - 90.0;
    if a <= -90.0 + 1e-9 { a + 180.0 } else { a }
}

impl Dim {
    /// The segments as drawn, with `help` lines and the value `text_gap` mm off the line.
    pub fn parts(&self, help: HelpLines, text_gap: f64) -> Vec<DimPart> {
        match self.kind {
            DimKind::Linear | DimKind::Aligned => self.straight_parts(help, text_gap),
            DimKind::Angular => self.angular_part(help, text_gap).into_iter().collect(),
            DimKind::Radius => self.radius_part(text_gap).into_iter().collect(),
        }
    }

    fn straight_parts(&self, help: HelpLines, text_gap: f64) -> Vec<DimPart> {
        let Some(&p0) = self.points.first() else {
            return Vec::new();
        };
        let u = Point::ORIGIN.polar(1.0, self.angle);
        let n = pt(-u.y, u.x);
        let side = if self.offset >= 0.0 { 1.0 } else { -1.0 };
        // The segments: which points they measure between and how high their line is.
        let pairs: Vec<(Point, Point, f64)> = self
            .points
            .iter()
            .skip(1)
            .enumerate()
            .map(|(k, p)| match self.chain {
                Chain::Single | Chain::Incremental => (p0, *p, self.offset),
                Chain::Continued => (self.points[k], *p, self.offset),
                Chain::Baseline => (p0, *p, self.offset + side * BASELINE_STEP * k as f64),
            })
            .take(if self.chain == Chain::Single {
                1
            } else {
                usize::MAX
            })
            .collect();
        let base = p0;
        pairs
            .into_iter()
            .enumerate()
            .map(|(k, (a, b, height))| {
                // The dimension line lies `height` across from the first point.
                let line_point = |p: Point| base + n * height + u * (p - base).dot(u);
                let (fa, fb) = (line_point(a), line_point(b));
                let help_line = |p: Point, foot: Point, gap: f64| {
                    let d = foot - p;
                    let len = d.length();
                    let dir = if len > 1e-9 {
                        d * (1.0 / len)
                    } else {
                        n * side
                    };
                    (p + dir * gap, foot + dir * help.extension)
                };
                let value = (b - a).dot(u).abs();
                let mid = fa.mid(fb);
                let text_angle = readable(self.angle);
                let text_at = match self.chain {
                    // Incremental: the value at the segment's end.
                    Chain::Incremental => fb + n * (side * text_gap),
                    _ => mid + Point::ORIGIN.polar(1.0, text_angle + 90.0) * text_gap,
                };
                let toward = |from: Point, to: Point| (to - from).angle();
                DimPart {
                    line: DimLine::Straight(fa, fb),
                    help: vec![help_line(a, fa, help.gaps.0), help_line(b, fb, help.gaps.1)],
                    ends: vec![(fa, toward(fb, fa)), (fb, toward(fa, fb))],
                    value,
                    text_at: if k == 0 {
                        self.value_at.unwrap_or(text_at)
                    } else {
                        text_at
                    },
                    text_angle,
                }
            })
            .collect()
    }

    fn angular_part(&self, help: HelpLines, text_gap: f64) -> Option<DimPart> {
        let [vertex, start, end] = self.points[..] else {
            return None;
        };
        let (sa, ea) = ((start - vertex).angle(), (end - vertex).angle());
        let sweep = (ea - sa).rem_euclid(360.0);
        let r = self.offset.abs().max(1e-6);
        let arc = ArcSpan {
            center: vertex,
            radius: r,
            start: sa,
            sweep,
        };
        let help_line = |p: Point, a: f64, gap: f64| {
            let d = vertex.distance(p);
            let out = if r >= d { 1.0 } else { -1.0 };
            (
                vertex.polar(d + out * gap, a),
                vertex.polar(r + out * help.extension, a),
            )
        };
        let mid = sa + sweep / 2.0;
        Some(DimPart {
            line: DimLine::Arc(arc),
            help: vec![
                help_line(start, sa, help.gaps.0),
                help_line(end, ea, help.gaps.1),
            ],
            // Pointing along the arc, outwards at both ends.
            ends: vec![(arc.start_point(), sa - 90.0), (arc.end_point(), ea + 90.0)],
            value: sweep,
            text_at: self
                .value_at
                .unwrap_or_else(|| vertex.polar(r + text_gap, mid)),
            text_angle: readable(mid - 90.0),
        })
    }

    fn radius_part(&self, text_gap: f64) -> Option<DimPart> {
        let [center, end] = self.points[..] else {
            return None;
        };
        let dir = (end - center).angle();
        let edge = center.polar(self.radius, dir);
        // Inside the circle: a short line with the arrow on the edge; outside: from the end
        // point to the edge.
        let from = if center.distance(end) < self.radius {
            center.polar((self.radius * 0.5).max(self.radius - 5.0), dir)
        } else {
            end
        };
        Some(DimPart {
            line: DimLine::Straight(from, edge),
            help: Vec::new(),
            ends: vec![(edge, (edge - from).angle())],
            value: self.radius,
            text_at: self
                .value_at
                .unwrap_or_else(|| end + Point::ORIGIN.polar(1.0, readable(dir) + 90.0) * text_gap),
            text_angle: readable(dir),
        })
    }

    /// Where the value is grabbed to move it alone (GED-066): where it was moved to, else the
    /// middle of the first dimension line.
    pub fn value_handle(&self) -> Option<Point> {
        self.value_at.or_else(|| {
            let part = self.parts(HelpLines::default(), 0.0).into_iter().next()?;
            Some(match part.line {
                DimLine::Straight(a, b) => a.mid(b),
                DimLine::Arc(s) => s.point_at(s.start + s.sweep / 2.0),
            })
        })
    }

    /// The dimension moved, rotated, mirrored or scaled.
    pub fn transform(&self, t: &Transform) -> Dim {
        let s = t.scale_factor();
        Dim {
            kind: self.kind,
            chain: self.chain,
            points: self.points.iter().map(|p| t.apply(*p)).collect(),
            angle: t.angle_of(self.angle),
            // A mirror swaps left and right of the direction.
            offset: self.offset
                * s
                * if t.mirrors() && self.kind != DimKind::Angular {
                    -1.0
                } else {
                    1.0
                },
            radius: self.radius * s,
            value_at: self.value_at.map(|p| t.apply(p)),
        }
    }

    /// Each point changed by `f` (stretch, align on grid): the dimension follows its points.
    pub fn map_points(&self, f: impl Fn(Point) -> Point) -> Dim {
        Dim {
            points: self.points.iter().map(|p| f(*p)).collect(),
            value_at: self.value_at.map(&f),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_horizontal_dimension_measures_along_x_above_its_points() {
        // GED-062 acceptance (geometry): a 100 mm edge; the value centred above it.
        let d = Dim {
            kind: DimKind::Linear,
            chain: Chain::Single,
            points: vec![pt(0.0, 0.0), pt(100.0, 0.0)],
            angle: 0.0,
            offset: 10.0,
            radius: 0.0,
            value_at: None,
        };
        let parts = d.parts(HelpLines::default(), 1.0);
        let [p] = &parts[..] else { panic!() };
        assert!(close(p.value, 100.0));
        assert_eq!(p.line, DimLine::Straight(pt(0.0, 10.0), pt(100.0, 10.0)));
        assert!(p.text_at.approx_eq(pt(50.0, 11.0)), "{:?}", p.text_at);
        // Help lines from the points to 2 mm past the line.
        assert!(p.help[0].1.approx_eq(pt(0.0, 12.0)));
        assert!(
            close(p.ends[0].1.rem_euclid(360.0), 180.0),
            "the left end points left"
        );
    }

    #[test]
    fn chains_continue_increment_and_stack() {
        let points = vec![pt(0.0, 0.0), pt(30.0, 0.0), pt(50.0, 0.0), pt(90.0, 0.0)];
        let make = |chain| Dim {
            kind: DimKind::Linear,
            chain,
            points: points.clone(),
            angle: 0.0,
            offset: 10.0,
            radius: 0.0,
            value_at: None,
        };
        let values = |c| -> Vec<f64> {
            make(c)
                .parts(HelpLines::default(), 1.0)
                .iter()
                .map(|p| p.value)
                .collect()
        };
        assert_eq!(values(Chain::Continued), [30.0, 20.0, 40.0]);
        assert_eq!(values(Chain::Incremental), [30.0, 50.0, 90.0]);
        assert_eq!(values(Chain::Baseline), [30.0, 50.0, 90.0]);
        // GED-063 acceptance (geometry): baseline lines at increasing heights.
        let heights: Vec<f64> = make(Chain::Baseline)
            .parts(HelpLines::default(), 1.0)
            .iter()
            .map(|p| match p.line {
                DimLine::Straight(a, _) => a.y,
                DimLine::Arc(_) => panic!(),
            })
            .collect();
        assert_eq!(heights, [10.0, 17.0, 24.0]);
    }

    #[test]
    fn angular_and_radius_dimensions() {
        let ang = Dim {
            kind: DimKind::Angular,
            chain: Chain::Single,
            points: vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(0.0, 10.0)],
            angle: 0.0,
            offset: 8.0,
            radius: 0.0,
            value_at: None,
        };
        assert!(close(ang.parts(HelpLines::default(), 1.0)[0].value, 90.0));
        // GED-064 acceptance (geometry): radius 10 from an outside point.
        let rad = Dim {
            kind: DimKind::Radius,
            chain: Chain::Single,
            points: vec![pt(0.0, 0.0), pt(20.0, 0.0)],
            angle: 0.0,
            offset: 0.0,
            radius: 10.0,
            value_at: None,
        };
        let p = &rad.parts(HelpLines::default(), 1.0)[0];
        assert!(close(p.value, 10.0));
        assert_eq!(p.line, DimLine::Straight(pt(20.0, 0.0), pt(10.0, 0.0)));
    }

    #[test]
    fn a_dimension_shape_round_trips_through_json() {
        let shape = crate::Shape::Dimension(Dim {
            kind: DimKind::Angular,
            chain: Chain::Baseline,
            points: vec![pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)],
            angle: 0.0,
            offset: 5.0,
            radius: 0.0,
            value_at: Some(pt(2.0, 2.0)),
        });
        let json = serde_json::to_string(&shape).unwrap();
        assert_eq!(
            serde_json::from_str::<crate::Shape>(&json).unwrap(),
            shape,
            "{json}"
        );
    }

    #[test]
    fn readable_angles() {
        assert_eq!(readable(0.0), 0.0);
        assert_eq!(readable(180.0), 0.0);
        assert_eq!(readable(90.0), 90.0);
        assert_eq!(readable(270.0), 90.0);
        assert_eq!(readable(-90.0), 90.0);
    }
}
