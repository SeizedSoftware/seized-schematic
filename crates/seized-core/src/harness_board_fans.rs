//! Fan points on nailboards (T10.64, T14.24; spec HDOC-040): the wires ending at a point of
//! the harness, spread over a span with a pin and a note for each, or drawn as one line. The
//! wires are those the harness has there, so a wire added in 3D gets its line on Update.
//! What a fan point does not say itself, the display configuration does (HDOC-013).

use std::collections::BTreeMap;

use seized_geom::{Point, Shape, Transform, pt};
use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::format::Choice;
use crate::harness_board_bound::point_on_page;
use crate::harness_display::{self as hdi, DisplaySet};
use crate::harness_drawing::note;
use crate::harness_nailboard::{Layout, Pin};
use crate::harness_spot::Spot;
use crate::object::{Document, Object, ObjectId};
use crate::text::Alignment as TextAt;
use crate::value::{Lang, MlText, Value};

/// A fan point, under its nailboard.
pub const CLASS: &str = "harness_fan_point";
/// The point of the harness it is at.
pub const AT_KEY: &str = "harness_fan_point.at";
/// "fan_in" (one line) or "fan_out" (each wire at its own place).
pub const MODE_KEY: &str = "harness_fan_point.mode";
pub const SPAN_KEY: &str = "harness_fan_point.span";
/// The direction of the branches, degrees.
pub const DIRECTION_KEY: &str = "harness_fan_point.direction";
/// Its own [`Notes`], as JSON; none: the display configuration's.
pub const NOTES_KEY: &str = "harness_fan_point.notes";
/// The wires a fan point where none end is drawn with: a placeholder to be seen by.
const EMPTY: usize = 2;

/// What a fan point writes at its wires.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    /// A note at each pin, of kind `note`, `align`ed to its line.
    pub pins: bool,
    pub note: String,
    /// Middle, Top or Bottom.
    pub align: String,
    pub show_units: bool,
    /// The texts stand below each other, not along their lines.
    pub align_text: bool,
    /// A second note on each line.
    pub inner: bool,
    pub inner_note: String,
    pub inner_prefix: String,
    /// Middle, Top or Bottom, `inner_offset` mm from the line.
    pub inner_align: String,
    pub inner_offset: f64,
    /// Object names without their structure: `-X1` for `=A+B-X1`.
    pub structureless: bool,
}

impl Default for Notes {
    fn default() -> Notes {
        Notes {
            pins: true,
            note: "Pin".into(),
            align: "Middle".into(),
            show_units: true,
            align_text: false,
            inner: false,
            inner_note: "Length".into(),
            inner_prefix: String::new(),
            inner_align: "Top".into(),
            inner_offset: 1.0,
            structureless: false,
        }
    }
}

impl Notes {
    /// Those of display set `s`.
    pub fn of_set(s: &DisplaySet) -> Notes {
        Notes {
            pins: s.flag("fan_point.pin_notes"),
            note: s.text("fan_point.note"),
            align: s.text("fan_point.align"),
            inner: s.flag("fan_point.inner_notes"),
            inner_note: s.text("fan_point.inner_note"),
            inner_prefix: s.text("fan_point.inner_prefix"),
            inner_offset: s.number("fan_point.inner_offset"),
            structureless: s.flag("fan_point.structureless"),
            ..Notes::default()
        }
    }

    /// Those fan point `f` shows.
    pub fn of(f: &Object, s: &DisplaySet) -> Notes {
        serde_json::from_str(f.text(NOTES_KEY)).unwrap_or_else(|_| Notes::of_set(s))
    }

    pub fn value(&self) -> Value {
        Value::Text(serde_json::to_string(self).expect("notes serialize"))
    }

    fn text(&self, doc: &Document, p: &Pin, kind: &str) -> String {
        let mut p = p.clone();
        if self.structureless
            && let Some(k) = p.object.rfind('-')
        {
            p.object = p.object[k..].to_string();
        }
        let t = note(doc, &p, kind);
        if kind == "Length" && self.show_units && !t.is_empty() {
            format!("{t} mm")
        } else {
            t
        }
    }
}

/// The wires ending at fan point `f` of the drawing laid out as `l`.
pub fn wires<'l>(l: &'l Layout, f: &Object) -> Vec<&'l Pin> {
    let node = Spot::parse(f.text(AT_KEY)).and_then(|s| l.node_of(s));
    l.pins.iter().filter(|p| Some(p.node) == node).collect()
}

/// The fan points of nailboard `board`.
pub fn all(doc: &Document, board: ObjectId) -> Vec<&Object> {
    doc.children(board).filter(|o| o.class == CLASS).collect()
}

fn number(f: &Object, key: &str) -> f64 {
    f.get(key).and_then(Value::as_dec).unwrap_or(0.0)
}

pub fn span(f: &Object) -> f64 {
    number(f, SPAN_KEY)
}

/// The distance between two of `count` wires over `span`.
pub fn spacing(count: usize, span: f64) -> f64 {
    if count > 1 {
        span / (count - 1) as f64
    } else {
        0.0
    }
}

/// Wire spacing (HDOC-040): set by the span it makes with `count` wires.
pub fn set_spacing(f: ObjectId, count: usize, spacing: f64) -> Change {
    let span = spacing * count.saturating_sub(1) as f64;
    Change::set(f, SPAN_KEY, Value::Dec(span))
}

/// Add fan point (HDOC-040): one at `at` of `board`, laid out as `l`, spread out of the
/// harness as the display configuration has it. One point takes one.
pub fn add(doc: &Document, board: &Object, l: &Layout, at: Spot) -> Result<Change, String> {
    let n = l
        .node_of(at)
        .ok_or("The control point is not on this board")?;
    if all(doc, board.id)
        .iter()
        .any(|f| Spot::parse(f.text(AT_KEY)).and_then(|s| l.node_of(s)) == Some(n))
    {
        return Err("There is a fan point already".into());
    }
    Ok(new(board.id, l, n, at, &hdi::active(doc, board)))
}

fn new(board: ObjectId, l: &Layout, n: usize, at: Spot, set: &DisplaySet) -> Change {
    let mut f = Object::new(CLASS);
    f.parent = Some(board);
    let mode = if set.flag("fan_point.fan_in") {
        "fan_in"
    } else {
        "fan_out"
    };
    for (k, v) in [
        (AT_KEY, Value::Text(at.to_string())),
        (MODE_KEY, Value::Text(mode.into())),
        (SPAN_KEY, Value::Dec(set.number("fan_point.span"))),
        (DIRECTION_KEY, Value::Dec(l.direction(n).rem_euclid(360.0))),
    ] {
        f.props.insert_raw(k, 0, v);
    }
    Change::Insert(f)
}

/// The ends of fan point `f`'s lines from `at`: one fanning in, or one per wire spread over
/// the span across the direction.
fn tips(f: &Object, at: Point, count: usize, length: f64) -> Vec<Point> {
    let (sin, cos) = number(f, DIRECTION_KEY).to_radians().sin_cos();
    let tip = |k: f64| at + pt(cos, sin) * length + pt(-sin, cos) * k;
    if f.text(MODE_KEY) == "fan_in" {
        return vec![tip(0.0)];
    }
    let (span, step) = (span(f), spacing(count, span(f)));
    (0..count)
        .map(|k| {
            tip(if count > 1 {
                span / 2.0 - step * k as f64
            } else {
                0.0
            })
        })
        .collect()
}

/// The fan points of `board` drawn on `page`, laid out as `l`; with the display
/// configuration's place switch on, one is made wherever several wires end and there is
/// none.
pub(crate) fn draw(doc: &Document, board: &Object, page: ObjectId, l: &Layout) -> Vec<Change> {
    let set = hdi::active(doc, board);
    let mut out = Vec::new();
    let mut fans: Vec<Object> = all(doc, board.id).into_iter().cloned().collect();
    if set.flag("fan_point.place") {
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for p in &l.pins {
            *count.entry(p.node).or_default() += 1;
        }
        let have: Vec<usize> = nodes(doc, board.id, l);
        for (n, _) in count.iter().filter(|(n, c)| **c > 1 && !have.contains(n)) {
            if let Some(at) = l.spots(*n).first()
                && let Change::Insert(f) = new(board.id, l, *n, *at, &set)
            {
                fans.push(f.clone());
                out.push(Change::Insert(f));
            }
        }
    }
    let (length, size) = (
        set.number("fan_point.length"),
        set.number("fan_point.text_size"),
    );
    for f in &fans {
        let Some(n) = Spot::parse(f.text(AT_KEY)).and_then(|s| l.node_of(s)) else {
            continue;
        };
        let at = l.point(n);
        let pins = wires(l, f);
        let count = if pins.is_empty() { EMPTY } else { pins.len() };
        let notes = Notes::of(f, &set);
        let ends = tips(f, at, count, length);
        let mut add = |c: Change, own: Vec<(&'static str, Value)>| {
            out.push(hdi::tagged(c, f.id, "fan", &set, own));
        };
        for end in &ends {
            let line = Shape::Line { a: at, b: *end };
            add(crate::graphics::new_element(page, line).1, Vec::new());
            if set.flag("fan_point.pin_symbol") {
                let radius = set.number("fan_point.pin_size") / 2.0;
                let circle = Shape::Circle {
                    center: *end,
                    radius,
                };
                add(crate::graphics::new_element(page, circle).1, Vec::new());
            }
        }
        let text = |at: Point, t: &str| {
            let content = Value::MlText(MlText::single(Lang::new("en"), t));
            crate::text::new_text(page, at, [(crate::text::CONTENT_KEY, content)]).1
        };
        for (k, p) in pins.iter().enumerate() {
            // Fanned in, the wires' notes stand below each other at the one line's end.
            let (from, end) = match ends[..] {
                [one] if count > 1 => (at, one - pt(0.0, size * 1.4 * k as f64)),
                _ => (at, ends[k]),
            };
            let along = (end - from).angle();
            let flipped = along.to_radians().cos() < -1e-9;
            let angle = match (notes.align_text, flipped) {
                (true, _) => 0.0,
                (_, true) => along + 180.0,
                _ => along,
            }
            .rem_euclid(360.0);
            let side = |align: &str, right: bool| match (align, right) {
                ("Top", false) => TextAt::LowerLeft,
                ("Top", true) => TextAt::LowerRight,
                ("Bottom", false) => TextAt::UpperLeft,
                ("Bottom", true) => TextAt::UpperRight,
                (_, false) => TextAt::MiddleLeft,
                (_, true) => TextAt::MiddleRight,
            };
            let own = |a: TextAt| {
                vec![
                    (crate::text::ALIGNMENT_KEY, Value::Int(a.code())),
                    (crate::text::ANGLE_KEY, Value::Dec(angle)),
                ]
            };
            if notes.pins {
                let t = notes.text(doc, p, &notes.note);
                if !t.is_empty() {
                    let gap = set.number("fan_point.pin_size") / 2.0 + 1.0;
                    let to = end + Point::ORIGIN.polar(gap, along);
                    add(text(to, &t), own(side(&notes.align, flipped)));
                }
            }
            if notes.inner && ends.len() == count {
                let t = notes.text(doc, p, &notes.inner_note);
                if !t.is_empty() {
                    let up = Point::ORIGIN.polar(notes.inner_offset, angle + 90.0);
                    let (by, a) = match notes.inner_align.as_str() {
                        "Bottom" => (up * -1.0, TextAt::UpperCentre),
                        "Middle" => (Point::ORIGIN, TextAt::MiddleCentre),
                        _ => (up, TextAt::LowerCentre),
                    };
                    let t = format!("{}{t}", notes.inner_prefix);
                    add(text(from.mid(end) + by, &t), own(a));
                }
            }
        }
    }
    out
}

/// The nodes of `l` with a fan point.
pub(crate) fn nodes(doc: &Document, board: ObjectId, l: &Layout) -> Vec<usize> {
    all(doc, board)
        .iter()
        .filter_map(|f| Spot::parse(f.text(AT_KEY)).and_then(|s| l.node_of(s)))
        .collect()
}

/// Fan point `f` turned by dragging its line `e` by `t`: its direction follows.
pub(crate) fn turn(
    doc: &Document,
    page: ObjectId,
    f: &Object,
    e: &Object,
    t: &Transform,
) -> Option<Change> {
    let at = Spot::parse(f.text(AT_KEY)).and_then(|cp| point_on_page(doc, page, cp))?;
    let r = crate::graphics::shape_of(e)?.bounds();
    let hold = r.min.mid(r.max);
    let turned = (t.apply(hold) - at).angle() - (hold - at).angle();
    let to = (number(f, DIRECTION_KEY) + turned).rem_euclid(360.0);
    Some(Change::set(f.id, DIRECTION_KEY, Value::Dec(to)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_nailboard as nb;
    use crate::harness_project::DocKind;
    use crate::harness_sample as sample;

    #[test]
    fn a_fan_point_has_a_line_and_a_note_for_each_wire_ending_there() {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let mut s = sample::build(Document::new());
        let (b, page) = s.drawing(DocKind::Nailboard, None, &settings);
        let l = nb::layout(&s.doc, s.doc.get(b).unwrap());
        // Where most wires end.
        let n = (0..l.nodes.len())
            .max_by_key(|n| l.pins.iter().filter(|p| p.node == *n).count())
            .unwrap();
        let count = l.pins.iter().filter(|p| p.node == n).count();
        let c = add(&s.doc, s.doc.get(b).unwrap(), &l, l.spots(n)[0]).unwrap();
        let Change::Insert(f) = &c else { panic!() };
        let f = f.id;
        apply_raw(&mut s.doc, vec![c]);
        assert!(add(&s.doc, s.doc.get(b).unwrap(), &l, l.spots(n)[0]).is_err());
        s.update(b, &settings);
        let of = |doc: &Document, text: bool| {
            let key = f.to_string();
            crate::graphics::elements(doc, page)
                .into_iter()
                .filter(|e| e.text(nb::OF_KEY) == key)
                .filter(|e| match crate::graphics::shape_of(e) {
                    Some(Shape::Line { .. }) => !text,
                    _ => text && e.class == crate::props::class::TEXT,
                })
                .count()
        };
        assert_eq!((of(&s.doc, false), of(&s.doc, true)), (count, count));
        // HDOC-040 AC: the spacing follows the span, and the other way round.
        assert_eq!(spacing(5, 40.0), 10.0);
        apply_raw(&mut s.doc, vec![set_spacing(f, 5, 2.5)]);
        assert_eq!(span(s.doc.get(f).unwrap()), 10.0);
        // Fanned in it is one line with every note.
        let mode = Change::set(f, MODE_KEY, Value::Text("fan_in".into()));
        apply_raw(&mut s.doc, vec![mode]);
        s.update(b, &settings);
        assert_eq!((of(&s.doc, false), of(&s.doc, true)), (1, count));
    }
}
