//! The raster of a nailboard (T10.68; spec HDOC-034): one labelled grid per drawing, whose
//! fields have names, so a place on the board reads as a cell such as "B3". The wire list's position column shows where each
//! wire starts and ends in it, "OUT" outside it (HDOC-028).

use serde::{Deserialize, Serialize};

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::harness_nailboard as nb;
use crate::harness_table::{LineStyle, TextStyle};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_raster";
/// Its [`Raster`] as JSON.
pub const SPEC_KEY: &str = "harness_raster.spec";

/// How the fields are named (HDOC-034: label type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Labels {
    /// Every field a letter, counted row by row.
    Letters,
    /// Every field a number, counted row by row.
    Numbers,
    /// Rows by letter from the top, columns by number.
    #[default]
    Grid,
    /// Columns by letter, rows by number from the bottom.
    Chessboard,
}

impl Labels {
    pub const ALL: [(Labels, &'static str); 4] = [
        (Labels::Letters, "Letters"),
        (Labels::Numbers, "Numbers"),
        (Labels::Grid, "Basic grid"),
        (Labels::Chessboard, "Chessboard"),
    ];
}

/// Where a label stands along its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

impl Align {
    pub const ALL: [(Align, &'static str); 3] = [
        (Align::Left, "Left"),
        (Align::Center, "Center"),
        (Align::Right, "Right"),
    ];
}

/// A raster: its place, fields and look.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Raster {
    /// Its lower left corner.
    pub at: (f64, f64),
    pub size: (f64, f64),
    pub columns: u32,
    pub rows: u32,
    pub labels: Labels,
    /// The order's direction swapped.
    pub reverse: bool,
    pub align: Align,
    pub show_label: bool,
    pub show_border: bool,
    pub line: LineStyle,
    pub text: TextStyle,
}

impl Default for Raster {
    fn default() -> Raster {
        Raster {
            at: (10.0, 10.0),
            size: (800.0, 400.0),
            columns: 8,
            rows: 4,
            labels: Labels::default(),
            reverse: false,
            align: Align::default(),
            show_label: true,
            show_border: true,
            line: LineStyle::default(),
            text: TextStyle::default(),
        }
    }
}

impl Raster {
    pub fn of(o: &Object) -> Raster {
        serde_json::from_str(o.text(SPEC_KEY)).unwrap_or_default()
    }

    /// The name of the field in column `c` from the left and row `r` from the top.
    fn name(&self, c: u32, r: u32) -> String {
        let flip = |k: u32, n: u32, on: bool| if on { n - 1 - k } else { k };
        match self.labels {
            Labels::Letters | Labels::Numbers => {
                let k = flip(r * self.columns + c, self.columns * self.rows, self.reverse);
                match self.labels {
                    Labels::Letters => letters(k),
                    _ => (k + 1).to_string(),
                }
            }
            Labels::Grid => format!("{}{}", letters(flip(r, self.rows, self.reverse)), c + 1),
            Labels::Chessboard => {
                format!("{}{}", letters(c), flip(r, self.rows, !self.reverse) + 1)
            }
        }
    }

    /// The field holding `p` ("B3"), none outside the raster.
    pub fn cell(&self, p: Point) -> Option<String> {
        let (w, h) = self.size;
        let (dx, dy) = (p.x - self.at.0, p.y - self.at.1);
        if w <= 0.0 || h <= 0.0 || dx < 0.0 || dy < 0.0 || dx > w || dy > h {
            return None;
        }
        let col = ((dx / w * f64::from(self.columns)).floor() as u32).min(self.columns - 1);
        let below = ((dy / h * f64::from(self.rows)).floor() as u32).min(self.rows - 1);
        Some(self.name(col, self.rows - 1 - below))
    }

    /// The grid's lines, and its labels with the middle of each.
    pub fn shapes(&self) -> (Vec<Shape>, Vec<(Point, String)>) {
        let (w, h) = self.size;
        let (x0, y0) = self.at;
        let (cw, rh) = (w / f64::from(self.columns), h / f64::from(self.rows));
        let mut lines = Vec::new();
        if self.show_border {
            lines.push(Shape::rect(pt(x0, y0), pt(x0 + w, y0 + h)));
        }
        for k in 1..self.columns {
            let x = x0 + cw * f64::from(k);
            lines.push(Shape::Line {
                a: pt(x, y0),
                b: pt(x, y0 + h),
            });
        }
        for k in 1..self.rows {
            let y = y0 + rh * f64::from(k);
            lines.push(Shape::Line {
                a: pt(x0, y),
                b: pt(x0 + w, y),
            });
        }
        let mut labels = Vec::new();
        if !self.show_label {
            return (lines, labels);
        }
        let size = self.text.size;
        let within = |text: &str, from: f64, width: f64| {
            let half = crate::text::room(text, size) / 2.0;
            match self.align {
                Align::Left => from + half + 1.0,
                Align::Center => from + width / 2.0,
                Align::Right => from + width - half - 1.0,
            }
        };
        let top = |r: u32| y0 + h - rh * f64::from(r);
        if matches!(self.labels, Labels::Letters | Labels::Numbers) {
            for r in 0..self.rows {
                for c in 0..self.columns {
                    let t = self.name(c, r);
                    let x = within(&t, x0 + cw * f64::from(c), cw);
                    labels.push((pt(x, top(r) - rh / 2.0), t));
                }
            }
            return (lines, labels);
        }
        // A field's name is its letter and its number: one from each edge.
        let part = |c: u32, r: u32, letter: bool| -> String {
            let n = self.name(c, r);
            n.chars()
                .filter(|x| x.is_ascii_alphabetic() == letter)
                .collect()
        };
        let by_letter = self.labels == Labels::Chessboard;
        for c in 0..self.columns {
            let t = part(c, 0, by_letter);
            let x = within(&t, x0 + cw * f64::from(c), cw);
            labels.push((pt(x, y0 + h + 1.0 + size / 2.0), t));
        }
        for r in 0..self.rows {
            labels.push((
                pt(x0 - 1.0 - size, top(r) - rh / 2.0),
                part(0, r, !by_letter),
            ));
        }
        (lines, labels)
    }

    fn check(&self) -> Result<(), String> {
        if self.size.0 <= 0.0 || self.size.1 <= 0.0 || self.columns == 0 || self.rows == 0 {
            return Err("A raster needs a size".into());
        }
        Ok(())
    }

    fn stored(&self) -> Value {
        Value::Text(serde_json::to_string(self).expect("a raster serializes"))
    }
}

/// Row `k` as letters: A … Z, AA, AB, …
fn letters(k: u32) -> String {
    let mut n = k + 1;
    let mut s = Vec::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.push(char::from(b'A' + r as u8));
        n = (n - 1) / 26;
    }
    s.iter().rev().collect()
}

/// The raster of nailboard `board`, if it has one.
pub fn of_board(doc: &Document, board: ObjectId) -> Option<&Object> {
    doc.children(board).find(|o| o.class == CLASS)
}

/// Place a raster (HDOC-034) on `board`: refused when it has one.
pub fn place(doc: &Document, board: &Object, r: Raster) -> Result<Vec<Change>, String> {
    if of_board(doc, board.id).is_some() {
        return Err("A drawing has one raster; change the one it has".into());
    }
    r.check()?;
    let mut o = Object::new(CLASS);
    o.parent = Some(board.id);
    o.props.insert_raw(SPEC_KEY, 0, r.stored());
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let mut out = draw(page, o.id, &r);
    out.insert(0, Change::Insert(o));
    Ok(out)
}

/// `board`'s raster changed to `r` and drawn again.
pub fn change(doc: &Document, board: &Object, r: Raster) -> Result<Vec<Change>, String> {
    r.check()?;
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let id = of_board(doc, board.id)
        .ok_or("The drawing has no raster")?
        .id;
    let mut out = crate::harness_board::remove_own(doc, page, id);
    // Its elements go; it stays.
    out.pop();
    out.push(Change::set(id, SPEC_KEY, r.stored()));
    out.extend(draw(page, id, &r));
    Ok(out)
}

/// The raster of `board` moved or scaled by `t` (HDOC-034, HDOC-042); it stays level.
pub fn transform(
    doc: &Document,
    board: &Object,
    t: &seized_geom::Transform,
) -> Result<Vec<Change>, String> {
    let o = of_board(doc, board.id).ok_or("The drawing has no raster")?;
    if t.turns() {
        return Err("The raster stays level".into());
    }
    let mut r = Raster::of(o);
    let at = t.apply(pt(r.at.0, r.at.1));
    let k = t.scale_factor();
    r.at = (at.x, at.y);
    r.size = (r.size.0 * k, r.size.1 * k);
    r.text.size *= k;
    change(doc, board, r)
}

/// `board` without its raster.
pub fn remove(doc: &Document, board: &Object) -> Result<Vec<Change>, String> {
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let id = of_board(doc, board.id)
        .ok_or("The drawing has no raster")?
        .id;
    Ok(crate::harness_board::remove_own(doc, page, id))
}

/// The raster `id`'s drawing on `page`, tagged as derived from it.
pub fn draw(page: ObjectId, id: ObjectId, r: &Raster) -> Vec<Change> {
    use crate::format as f;
    let key = id.0.to_string();
    let (lines, labels) = r.shapes();
    let mut out = Vec::new();
    let mut tag = |c: Change, look: Vec<(&str, Value)>| {
        if let Change::Insert(mut o) = c {
            o.props.insert_raw(nb::OF_KEY, 0, Value::Text(key.clone()));
            for (k, v) in look {
                o.props.insert_raw(k, 0, v);
            }
            out.push(Change::Insert(o));
        }
    };
    for s in lines {
        let mut look = vec![
            (f::COLOR_KEY, Value::Int(r.line.color)),
            (f::LINE_TYPE_KEY, Value::Int(r.line.line_type)),
        ];
        if r.line.thickness > 0.0 {
            look.push((
                crate::graphics::LINE_THICKNESS_KEY,
                Value::Coord(r.line.thickness),
            ));
        }
        tag(crate::graphics::new_element(page, s).1, look);
    }
    for (at, text) in labels {
        let look = vec![
            (f::COLOR_KEY, Value::Int(r.text.color)),
            (crate::text::FONT_KEY, Value::Int(r.text.font)),
            (crate::text::SIZE_KEY, Value::Coord(r.text.size)),
            (
                crate::text::ALIGNMENT_KEY,
                Value::Int(f::Choice::code(crate::text::Alignment::MiddleCentre)),
            ),
        ];
        let t = crate::text::new_text(page, at, [(crate::text::CONTENT_KEY, Value::Text(text))]);
        tag(t.1, look);
    }
    out
}

/// "start - end" for a wire whose ends lie at `a` and `b` (HDOC-028), "OUT" outside.
pub fn span(r: &Raster, a: Option<Point>, b: Option<Point>) -> String {
    let cell = |p: Option<Point>| p.and_then(|p| r.cell(p)).unwrap_or_else(|| "OUT".into());
    format!("{} - {}", cell(a), cell(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_lettered_from_the_top_and_numbered_from_the_left() {
        let r = Raster {
            at: (0.0, 0.0),
            size: (400.0, 300.0),
            columns: 4,
            rows: 3,
            ..Raster::default()
        };
        assert_eq!(r.cell(pt(10.0, 290.0)).as_deref(), Some("A1"));
        assert_eq!(r.cell(pt(390.0, 10.0)).as_deref(), Some("C4"));
        assert_eq!(r.cell(pt(150.0, 150.0)).as_deref(), Some("B2"));
        assert_eq!(r.cell(pt(-1.0, 10.0)), None);
        assert_eq!(
            span(&r, Some(pt(500.0, 0.0)), Some(pt(150.0, 150.0))),
            "OUT - B2"
        );
        let rev = Raster { reverse: true, ..r };
        assert_eq!(rev.cell(pt(10.0, 290.0)).as_deref(), Some("C1"));
        assert_eq!(letters(26), "AA");
        let (lines, labels) = r.shapes();
        assert_eq!(lines.len(), 1 + 3 + 2);
        assert_eq!(labels.len(), 4 + 3);
    }

    #[test]
    fn each_label_type_names_the_fields_its_way() {
        // HDOC-034: letters, numbers, basic grid, chessboard, each with its order reversed.
        let named = |labels, reverse| {
            let r = Raster {
                at: (0.0, 0.0),
                size: (40.0, 30.0),
                columns: 4,
                rows: 3,
                labels,
                reverse,
                ..Raster::default()
            };
            // The top left field and the one right of it, below.
            let at = |x, y| r.cell(pt(x, y)).unwrap();
            let shown: Vec<String> = r.shapes().1.into_iter().map(|(_, t)| t).collect();
            assert!(shown.iter().all(|t| !t.is_empty()));
            (at(5.0, 25.0), at(15.0, 15.0), shown.len())
        };
        let is = |a: &str, b: &str, n: usize| (a.to_string(), b.to_string(), n);
        assert_eq!(named(Labels::Letters, false), is("A", "F", 12));
        assert_eq!(named(Labels::Letters, true), is("L", "G", 12));
        assert_eq!(named(Labels::Numbers, false), is("1", "6", 12));
        assert_eq!(named(Labels::Grid, false), is("A1", "B2", 7));
        assert_eq!(named(Labels::Grid, true), is("C1", "B2", 7));
        assert_eq!(named(Labels::Chessboard, false), is("A3", "B2", 7));
        assert_eq!(named(Labels::Chessboard, true), is("A1", "B2", 7));
    }
}
