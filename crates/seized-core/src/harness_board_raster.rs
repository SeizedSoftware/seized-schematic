//! The raster of a nailboard (T10.68; spec HDOC-034): one labelled grid per drawing, its
//! columns numbered left to right and its rows lettered from the top, so a place on the
//! board reads as a cell such as "B3". The wire list's position column shows where each
//! wire starts and ends in it, "OUT" outside it (HDOC-028).

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::harness_nailboard as nb;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_raster";
/// Its lower left corner, its size (mm) and its fields across and down.
pub const AT_KEYS: [&str; 2] = ["harness_raster.x", "harness_raster.y"];
pub const SIZE_KEYS: [&str; 2] = ["harness_raster.width", "harness_raster.height"];
pub const COLUMNS_KEY: &str = "harness_raster.columns";
pub const ROWS_KEY: &str = "harness_raster.rows";
/// The rows lettered from the bottom instead (HDOC-034's reverse).
pub const REVERSE_KEY: &str = "harness_raster.reverse";
const LABEL: f64 = 3.5;

/// A raster's geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Raster {
    pub at: Point,
    pub size: (f64, f64),
    pub columns: u32,
    pub rows: u32,
    pub reverse: bool,
}

impl Raster {
    pub fn of(o: &Object) -> Raster {
        let v = |k: &str| o.get(k).and_then(Value::as_dec).unwrap_or(0.0);
        let n = |k: &str| o.get(k).and_then(Value::as_int).unwrap_or(1).max(1) as u32;
        Raster {
            at: pt(v(AT_KEYS[0]), v(AT_KEYS[1])),
            size: (v(SIZE_KEYS[0]), v(SIZE_KEYS[1])),
            columns: n(COLUMNS_KEY),
            rows: n(ROWS_KEY),
            reverse: o.get(REVERSE_KEY).and_then(Value::as_bool) == Some(true),
        }
    }

    /// The cell holding `p` ("B3"), none outside the raster.
    pub fn cell(&self, p: Point) -> Option<String> {
        let (w, h) = self.size;
        let (dx, dy) = (p.x - self.at.x, p.y - self.at.y);
        if w <= 0.0 || h <= 0.0 || dx < 0.0 || dy < 0.0 || dx > w || dy > h {
            return None;
        }
        let col = ((dx / w * self.columns as f64).floor() as u32).min(self.columns - 1);
        let from_bottom = ((dy / h * self.rows as f64).floor() as u32).min(self.rows - 1);
        let row = if self.reverse {
            from_bottom
        } else {
            self.rows - 1 - from_bottom
        };
        Some(format!("{}{}", letters(row), col + 1))
    }

    /// The grid's lines and labels.
    pub fn shapes(&self) -> (Vec<Shape>, Vec<(Point, String)>) {
        let (w, h) = self.size;
        let (x0, y0) = (self.at.x, self.at.y);
        let mut lines = vec![Shape::rect(pt(x0, y0), pt(x0 + w, y0 + h))];
        let (cw, rh) = (w / self.columns as f64, h / self.rows as f64);
        for k in 1..self.columns {
            let x = x0 + cw * k as f64;
            lines.push(Shape::Line {
                a: pt(x, y0),
                b: pt(x, y0 + h),
            });
        }
        for k in 1..self.rows {
            let y = y0 + rh * k as f64;
            lines.push(Shape::Line {
                a: pt(x0, y),
                b: pt(x0 + w, y),
            });
        }
        let mut labels = Vec::new();
        for k in 0..self.columns {
            labels.push((
                pt(x0 + cw * (k as f64 + 0.5), y0 + h + 1.0),
                (k + 1).to_string(),
            ));
        }
        for k in 0..self.rows {
            let row = if self.reverse { k } else { self.rows - 1 - k };
            labels.push((
                pt(x0 - LABEL - 1.0, y0 + rh * (k as f64 + 0.5)),
                letters(row),
            ));
        }
        (lines, labels)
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
    if r.size.0 <= 0.0 || r.size.1 <= 0.0 {
        return Err("A raster needs a size".into());
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(board.id);
    for (k, v) in [
        (AT_KEYS[0], Value::Dec(r.at.x)),
        (AT_KEYS[1], Value::Dec(r.at.y)),
        (SIZE_KEYS[0], Value::Dec(r.size.0)),
        (SIZE_KEYS[1], Value::Dec(r.size.1)),
        (COLUMNS_KEY, Value::Int(r.columns.max(1) as i64)),
        (ROWS_KEY, Value::Int(r.rows.max(1) as i64)),
        (REVERSE_KEY, Value::Bool(r.reverse)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let mut out = draw(page, o.id, &r);
    out.insert(0, Change::Insert(o));
    Ok(out)
}

/// The raster `id`'s drawing on `page`, tagged as derived from it.
pub fn draw(page: ObjectId, id: ObjectId, r: &Raster) -> Vec<Change> {
    let key = id.0.to_string();
    let (lines, labels) = r.shapes();
    let mut out = Vec::new();
    let mut tag = |c: Change| {
        if let Change::Insert(mut o) = c {
            o.props.insert_raw(nb::OF_KEY, 0, Value::Text(key.clone()));
            out.push(Change::Insert(o));
        }
    };
    for s in lines {
        tag(crate::graphics::new_element(page, s).1);
    }
    for (at, text) in labels {
        tag(crate::text::new_text(page, at, [(crate::text::CONTENT_KEY, Value::Text(text))]).1);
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
            at: pt(0.0, 0.0),
            size: (400.0, 300.0),
            columns: 4,
            rows: 3,
            reverse: false,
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
}
