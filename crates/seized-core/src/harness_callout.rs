//! A text in a box with a line and a pointer to what it is about (T14.24; spec HDOC-012,
//! HDOC-022): what annotations and balloons are drawn as, with the shapes, line and text
//! the display configuration gives their kind.

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::format::{self as f, Choice, LineType};
use crate::graphics;
use crate::harness_display::DisplaySet;
use crate::object::ObjectId;
use crate::value::Value;

/// How a callout looks.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Style {
    pub color: i64,
    pub line_type: i64,
    /// mm; 0 the layer's.
    pub thickness: f64,
    /// The box's shape, one of [`crate::harness_display_schema::BOXES`]; none hides it.
    pub shape: Option<String>,
    /// One of [`crate::harness_display_schema::POINTERS`].
    pub pointer: String,
    pub pointer_size: f64,
    pub font: i64,
    pub size: f64,
    pub text_color: i64,
    pub angle: f64,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
}

impl Style {
    /// The look set `s` gives `kind` (`annotation`, `balloon`).
    pub fn of(s: &DisplaySet, kind: &str) -> Style {
        let key = |k: &str| format!("{kind}.{k}");
        let line = s.text(&key("line_type"));
        Style {
            color: s.color(&key("color")),
            line_type: LineType::ALL
                .iter()
                .find(|x| x.name() == line)
                .map_or(0, |x| x.code()),
            thickness: s.number(&key("thickness")),
            shape: s.flag(&key("box_visible")).then(|| s.text(&key("box"))),
            pointer: s.text(&key("pointer")),
            pointer_size: s.number(&key("pointer_size")),
            font: s.number(&key("font")).round() as i64,
            size: s.number(&key("text_size")),
            text_color: s.color(&key("text_color")),
            angle: s.number(&key("text_angle")),
            bold: false,
            italic: false,
        }
    }

    fn line_props(&self) -> Vec<(&'static str, Value)> {
        let mut v = vec![
            (f::COLOR_KEY, Value::Int(self.color)),
            (f::LINE_TYPE_KEY, Value::Int(self.line_type)),
        ];
        if self.thickness > 0.0 {
            v.push((graphics::LINE_THICKNESS_KEY, Value::Coord(self.thickness)));
        }
        v
    }

    /// The half width and height of the box round `text`.
    pub fn half(&self, text: &str) -> (f64, f64) {
        let rows = text.lines().count().max(1) as f64;
        let (w, h) = (
            crate::text::room(text, self.size).max(self.size) / 2.0 + 1.0,
            rows * self.size * 0.65 + 1.0,
        );
        match self.shape.as_deref() {
            Some("Circle") => {
                let r = w.hypot(h).min(w.max(h) * 1.25);
                (r, r)
            }
            Some("Ellipse") => (w * 1.3, h * 1.3),
            _ => (w, h),
        }
    }
}

/// The box round a text centred at `c`.
fn frame(shape: &str, c: Point, (w, h): (f64, f64)) -> Vec<Shape> {
    let (x0, x1, y0, y1) = (c.x - w, c.x + w, c.y - h, c.y + h);
    match shape {
        "Circle" => vec![Shape::Circle {
            center: c,
            radius: w,
        }],
        "Ellipse" => vec![Shape::Ellipse {
            center: c,
            rx: w,
            ry: h,
            angle: 0.0,
        }],
        "Line" => vec![Shape::Line {
            a: pt(x0, y0),
            b: pt(x1, y0),
        }],
        "Corners" => {
            let k = (w.min(h) * 0.6).min(3.0);
            [
                (x0, y0, k, k),
                (x1, y0, -k, k),
                (x1, y1, -k, -k),
                (x0, y1, k, -k),
            ]
            .into_iter()
            .map(|(x, y, dx, dy)| Shape::Polyline {
                points: vec![pt(x + dx, y), pt(x, y), pt(x, y + dy)],
                closed: false,
                bulges: Vec::new(),
            })
            .collect()
        }
        _ => vec![Shape::rect(pt(x0, y0), pt(x1, y1))],
    }
}

/// The pointer at `at`, a line of unit direction `dir` running from it to the text: its
/// shapes and whether they are filled.
fn pointer(shape: &str, at: Point, dir: Point, size: f64) -> (Vec<Shape>, bool) {
    let r = size / 2.0;
    let line = |a: Point, b: Point| Shape::Line { a, b };
    let polar = |k: f64| {
        let (s, c) = (k * std::f64::consts::PI).sin_cos();
        pt(at.x + c * r, at.y + s * r)
    };
    let stroke = |k: f64| line(polar(k), polar(k + 1.0));
    match shape {
        "Point" => (
            vec![Shape::Circle {
                center: at,
                radius: r,
            }],
            true,
        ),
        "Square" => (
            vec![Shape::rect(pt(at.x - r, at.y - r), pt(at.x + r, at.y + r))],
            false,
        ),
        "Plus" => (vec![stroke(0.0), stroke(0.5)], false),
        "Cross" => (vec![stroke(0.25), stroke(0.75)], false),
        "Star" => (
            vec![stroke(0.0), stroke(1.0 / 3.0), stroke(2.0 / 3.0)],
            false,
        ),
        "Arrow" => {
            let base = at + dir * size;
            let side = pt(-dir.y, dir.x) * (size / 3.0);
            (
                vec![Shape::Polyline {
                    points: vec![at, base + side, base - side],
                    closed: true,
                    bulges: Vec::new(),
                }],
                true,
            )
        }
        _ => (Vec::new(), false),
    }
}

/// The elements of a callout on `page`: `text` centred at `to`, its box, and unless `at` is
/// none, the line from the box to `at` and the pointer there.
pub fn draw(page: ObjectId, at: Option<Point>, to: Point, text: &str, s: &Style) -> Vec<Change> {
    let mut out = Vec::new();
    let mut shape = |x: Shape, filled: bool| {
        if let (_, Change::Insert(mut o)) = graphics::new_element(page, x) {
            for (k, v) in s.line_props() {
                o.props.insert_raw(k, 0, v);
            }
            if filled {
                for (k, v) in [
                    (f::FILL_KEY, Value::Int(f::Fill::Solid.code())),
                    (f::FILL_OWN_COLOR_KEY, Value::Bool(true)),
                    (f::FILL_COLOR_KEY, Value::Int(s.color)),
                ] {
                    o.props.insert_raw(k, 0, v);
                }
            }
            out.push(Change::Insert(o));
        }
    };
    let half = s.half(text);
    if let Some(b) = &s.shape {
        for x in frame(b, to, half) {
            shape(x, false);
        }
    }
    if let Some(at) = at {
        let (dx, dy) = (at.x - to.x, at.y - to.y);
        let length = dx.hypot(dy);
        if length > 1e-9 {
            // Where the line meets the box: round shapes by their radius, others by the
            // nearer side.
            let round = matches!(s.shape.as_deref(), Some("Circle" | "Ellipse"));
            let k = if round {
                1.0 / (dx / half.0).hypot(dy / half.1)
            } else {
                (half.0 / dx.abs()).min(half.1 / dy.abs())
            };
            let dir = pt(-dx / length, -dy / length);
            if k < 1.0 {
                shape(
                    Shape::Line {
                        a: at,
                        b: pt(to.x + dx * k, to.y + dy * k),
                    },
                    false,
                );
            }
            let (shapes, filled) = pointer(&s.pointer, at, dir, s.pointer_size);
            for x in shapes {
                shape(x, filled);
            }
        }
    }
    if !text.is_empty() {
        out.push(
            crate::text::new_text(
                page,
                to,
                [
                    (crate::text::CONTENT_KEY, Value::Text(text.to_string())),
                    (
                        crate::text::ALIGNMENT_KEY,
                        Value::Int(crate::text::Alignment::MiddleCentre.code()),
                    ),
                    (crate::text::SIZE_KEY, Value::Coord(s.size)),
                    (crate::text::FONT_KEY, Value::Int(s.font)),
                    (crate::text::ANGLE_KEY, Value::Dec(s.angle)),
                    (crate::text::BOLD_KEY, Value::Bool(s.bold)),
                    (crate::text::ITALIC_KEY, Value::Bool(s.italic)),
                    (f::COLOR_KEY, Value::Int(s.text_color)),
                ],
            )
            .1,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_display::Setting;
    use crate::harness_display_schema::{BOXES, POINTERS};

    fn shapes(out: &[Change]) -> Vec<Shape> {
        out.iter()
            .filter_map(|c| match c {
                Change::Insert(o) => graphics::shape_of(o).cloned(),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_box_and_pointer_draws_its_own_shape() {
        let page = ObjectId::new();
        let mut s = DisplaySet::new("S");
        let mut seen: Vec<Vec<Shape>> = Vec::new();
        for (key, all) in [
            ("annotation.box", &BOXES[..]),
            ("annotation.pointer", &POINTERS),
        ] {
            seen.clear();
            for v in all {
                s.set(key, Setting::Text((*v).into())).unwrap();
                let style = Style::of(&s, "annotation");
                let x = shapes(&draw(
                    page,
                    Some(pt(0.0, 0.0)),
                    pt(40.0, 20.0),
                    "Note",
                    &style,
                ));
                assert!(!seen.contains(&x), "{key} {v}");
                seen.push(x);
            }
        }
    }

    #[test]
    fn the_line_ends_at_the_box() {
        let page = ObjectId::new();
        let mut s = DisplaySet::new("S");
        s.set("balloon.box", Setting::Text("Circle".into()))
            .unwrap();
        let style = Style::of(&s, "balloon");
        let (r, _) = style.half("12");
        let all = shapes(&draw(
            page,
            Some(pt(0.0, 0.0)),
            pt(30.0, 40.0),
            "12",
            &style,
        ));
        let line = all
            .iter()
            .find_map(|x| match x {
                Shape::Line { a, b } => Some((*a, *b)),
                _ => None,
            })
            .unwrap();
        assert_eq!(line.0, pt(0.0, 0.0));
        let to_centre = (line.1.x - 30.0).hypot(line.1.y - 40.0);
        assert!((to_centre - r).abs() < 1e-9);
    }
}
