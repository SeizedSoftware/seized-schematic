//! Tables in 2D windows (T10.24, spec HLIB-062): a table's settings and cells stored on a
//! group (ADR-0011) whose members — its border and inner lines and its cell texts — are
//! generated from them, so editing the table regenerates its drawing; and importing a range
//! of a delimited text file into its cells.

use serde::{Deserialize, Serialize};

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::graphics;
use crate::object::{Document, ObjectId};
use crate::value::Value;

/// A table's settings and cells as JSON, on its group.
pub const TABLE_KEY: &str = "harness_table";

/// The font of a table's title, headers, cells or note (HLIB-062).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Font {
    /// The height of capitals, mm.
    pub size: f64,
    /// One of the fonts texts have (GED-053).
    pub font: i64,
    pub bold: bool,
    pub italic: bool,
}

impl Default for Font {
    fn default() -> Font {
        Font {
            size: 3.5,
            font: 1,
            bold: false,
            italic: false,
        }
    }
}

/// The border or the inner lines of a table (HLIB-062).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub shown: bool,
    /// Line thickness, mm.
    pub thickness: f64,
}

impl Default for Rule {
    fn default() -> Rule {
        Rule {
            shown: true,
            thickness: 0.25,
        }
    }
}

/// A table (HLIB-062).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Table {
    /// Shown above the table when set.
    pub title: Option<String>,
    /// Shown below the table when set.
    pub note: Option<String>,
    /// The first row holds the column headers, drawn with a thick border.
    pub header: bool,
    /// Rows sorted by the first column, numerically rather than alphabetically.
    pub numeric_sort: bool,
    pub sorted: bool,
    pub cells: Vec<Vec<String>>,
    /// Texts too large for their cell are made to fit it.
    pub auto_size: bool,
    pub title_font: Font,
    pub header_font: Font,
    pub content_font: Font,
    pub note_font: Font,
    pub border: Rule,
    pub inner: Rule,
}

impl Table {
    /// A table of `rows` × `columns` empty cells.
    pub fn empty(rows: usize, columns: usize) -> Table {
        Table {
            cells: vec![vec![String::new(); columns]; rows],
            ..Table::default()
        }
    }

    pub fn columns(&self) -> usize {
        self.cells.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// The body rows in display order (the header stays first).
    pub fn rows(&self) -> Vec<&Vec<String>> {
        let (head, body) = if self.header && !self.cells.is_empty() {
            (Some(&self.cells[0]), &self.cells[1..])
        } else {
            (None, &self.cells[..])
        };
        let mut body: Vec<&Vec<String>> = body.iter().collect();
        if self.sorted {
            let first = |r: &Vec<String>| r.first().cloned().unwrap_or_default();
            if self.numeric_sort {
                let n = |r: &Vec<String>| first(r).trim().replace(',', ".").parse::<f64>().ok();
                body.sort_by(|a, b| match (n(a), n(b)) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => first(a).cmp(&first(b)),
                });
            } else {
                body.sort_by_key(|r| first(r).to_lowercase());
            }
        }
        head.into_iter().chain(body).collect()
    }
}

/// How a delimited file is read (HLIB-062's import steps).
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub separator: char,
    /// Lines starting with this are skipped.
    pub ignore: Option<char>,
    /// The columns and rows taken, 1-based and inclusive; none takes all.
    pub columns: Option<(usize, usize)>,
    pub rows: Option<(usize, usize)>,
}

impl Import {
    /// The cells of `rows` this takes (HLIB-062: e.g. columns 5–10, rows 7–11).
    pub fn take(&self, rows: impl Iterator<Item = Vec<String>>) -> Vec<Vec<String>> {
        fn within<T>(all: impl Iterator<Item = T>, r: Option<(usize, usize)>) -> Vec<T> {
            let (from, to) = r.unwrap_or((1, usize::MAX));
            all.enumerate()
                .filter(|(k, _)| (from..=to).contains(&(k + 1)))
                .map(|(_, x)| x)
                .collect()
        }
        within(rows, self.rows)
            .into_iter()
            .map(|r| within(r.into_iter(), self.columns))
            .collect()
    }
}

/// The cells of text `text` read as `how` says. Quoted fields keep their separators.
pub fn import(text: &str, how: &Import) -> Vec<Vec<String>> {
    how.take(
        text.lines()
            .filter(|l| how.ignore.is_none_or(|c| !l.starts_with(c)))
            .map(|l| split(l, how.separator)),
    )
}

fn split(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

/// The cell padding, mm.
const PAD: f64 = 1.0;
/// The header's border is this many times as thick as the table's.
const HEADER: f64 = 3.0;

/// A table drawn: its border, its other lines and its texts.
#[derive(Debug, Clone, PartialEq)]
struct Drawing {
    border: Shape,
    /// With their thickness, mm.
    lines: Vec<(Shape, f64)>,
    texts: Vec<(Point, String, Font)>,
}

/// The table's drawing (HLIB-062) in the box from `a` (top-left) to `b` (bottom-right): the
/// header row in a thick border, the title above and the note below.
fn layout(t: &Table, a: Point, b: Point) -> Drawing {
    let rows = t.rows();
    let (n, m) = (rows.len().max(1), t.columns().max(1));
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y1, y0) = (a.y.max(b.y), a.y.min(b.y));
    let (cw, rh) = ((x1 - x0) / m as f64, (y1 - y0) / n as f64);
    let mut lines = Vec::new();
    if t.inner.shown {
        let down = (1..m).map(|k| x0 + cw * k as f64).map(|x| Shape::Line {
            a: pt(x, y0),
            b: pt(x, y1),
        });
        let across = (1..n).map(|k| y1 - rh * k as f64).map(|y| Shape::Line {
            a: pt(x0, y),
            b: pt(x1, y),
        });
        lines.extend(down.chain(across).map(|l| (l, t.inner.thickness)));
    }
    if t.header {
        let head = Shape::rect(pt(x0, y1 - rh), pt(x1, y1));
        lines.push((head, t.border.thickness.max(0.1) * HEADER));
    }
    let mut texts = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        let mut font = if t.header && r == 0 {
            t.header_font
        } else {
            t.content_font
        };
        for (c, cell) in row.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            let own = font.size;
            if t.auto_size {
                font.size = fitted(cell, own, cw - 2.0 * PAD, rh - 2.0 * PAD);
            }
            let at = pt(x0 + cw * c as f64 + PAD, y1 - rh * (r as f64 + 1.0) + PAD);
            texts.push((at, cell.clone(), font));
            font.size = own;
        }
    }
    if let Some(title) = t.title.as_ref().filter(|s| !s.is_empty()) {
        texts.push((pt(x0, y1 + PAD), title.clone(), t.title_font));
    }
    if let Some(note) = t.note.as_ref().filter(|s| !s.is_empty()) {
        let at = pt(x0, y0 - PAD - t.note_font.size);
        texts.push((at, note.clone(), t.note_font));
    }
    Drawing {
        border: Shape::rect(pt(x0, y0), pt(x1, y1)),
        lines,
        texts,
    }
}

/// The size, at most `size`, at which `text` fits a cell `width` × `height`.
fn fitted(text: &str, size: f64, width: f64, height: f64) -> f64 {
    let ems: f64 = text.chars().map(crate::text::glyph_width).sum();
    size.min(height).min(width / ems.max(1e-9)).max(0.1)
}

/// The members drawing `t` from `a` to `b` in `window`, moved by `t0`, each with what
/// inserts it.
fn members(
    window: ObjectId,
    t: &Table,
    a: Point,
    b: Point,
    placed: &Transform,
) -> (Vec<ObjectId>, Vec<Change>) {
    let d = layout(t, a, b);
    let mut ids = Vec::new();
    let mut out = Vec::new();
    let border = (d.border, t.border.thickness);
    for (k, (s, thickness)) in std::iter::once(border).chain(d.lines).enumerate() {
        let (id, c) = graphics::new_element(window, s.transform(placed));
        ids.push(id);
        out.push(c);
        out.push(Change::set(
            id,
            graphics::LINE_THICKNESS_KEY,
            Value::Coord(thickness),
        ));
        // The border says where the table is, so it is kept when it does not show.
        if k == 0 && !t.border.shown {
            let hidden = crate::format::Choice::code(crate::format::Visibility::Invisible);
            out.push(Change::set(
                id,
                crate::format::VISIBILITY_KEY,
                Value::Int(hidden),
            ));
        }
    }
    let turned = placed.apply_vector(pt(1.0, 0.0));
    let angle = turned.y.atan2(turned.x).to_degrees();
    for (at, text, f) in d.texts {
        use crate::text as tx;
        let (id, c) = tx::new_text(
            window,
            placed.apply(at),
            [
                (tx::CONTENT_KEY, Value::Text(text)),
                (tx::SIZE_KEY, Value::Coord(f.size)),
                (tx::FONT_KEY, Value::Int(f.font)),
                (tx::BOLD_KEY, Value::Bool(f.bold)),
                (tx::ITALIC_KEY, Value::Bool(f.italic)),
                (tx::ANGLE_KEY, Value::Dec(angle)),
            ],
        );
        ids.push(id);
        out.push(c);
    }
    (ids, out)
}

fn stored(t: &Table) -> Value {
    Value::Text(serde_json::to_string(t).expect("a table serializes"))
}

/// A new table in window `window` from `a` to `b`: its group holding the settings and the
/// generated lines and texts.
pub fn add(window: ObjectId, t: &Table, a: Point, b: Point) -> (ObjectId, Vec<Change>) {
    let (ids, mut out) = members(window, t, a, b, &Transform::translate(pt(0.0, 0.0)));
    let (g, cs) = crate::groups::group(window, &ids, None);
    out.extend(cs);
    out.push(Change::set(g, TABLE_KEY, stored(t)));
    (g, out)
}

pub fn of(doc: &Document, group: ObjectId) -> Option<Table> {
    let t = doc.get(group)?.text(TABLE_KEY);
    serde_json::from_str(t).ok()
}

/// Table `group` with new settings or cells: its drawing replaced where it stands, turned as
/// it is.
pub fn update(doc: &Document, group: ObjectId, t: &Table) -> Result<Vec<Change>, String> {
    let g = doc.get(group).ok_or("No such table")?;
    of(doc, group).ok_or("Not a table")?;
    let window = g.parent.ok_or("The table is in no window")?;
    let old = crate::groups::members(doc, group);
    // The border is the largest of its rectangles; the header's is the other one.
    let (corner, width, height, angle) = old
        .iter()
        .filter_map(|id| graphics::shape_of(doc.get(*id)?))
        .filter_map(|s| match s {
            Shape::Rectangle {
                corner,
                width,
                height,
                angle,
            } => Some((*corner, *width, *height, *angle)),
            _ => None,
        })
        .max_by(|a, b| (a.1 * a.2).total_cmp(&(b.1 * b.2)))
        .ok_or("The table has no border")?;
    let mut out: Vec<Change> = old.into_iter().map(Change::Remove).collect();
    let (ids, cs) = members(
        window,
        t,
        pt(corner.x, corner.y + height),
        pt(corner.x + width, corner.y),
        &Transform::rotate(angle, corner),
    );
    out.extend(cs);
    out.extend(ids.into_iter().map(|id| {
        let g = Value::Text(group.to_string());
        Change::set(id, crate::groups::GROUP_KEY, g)
    }));
    out.push(Change::set(group, TABLE_KEY, stored(t)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_range_imported_into_a_table_with_header_and_note() {
        let csv = "# exported\nNo;Name;Qty;Extra\n1;\"Pin; red\";4;x\n2;Seal;10;y\n3;Plug;2;z\n";
        // T10.24 AC: columns 2–3 of rows 1–3 (the comment line ignored).
        let cells = import(
            csv,
            &Import {
                separator: ';',
                ignore: Some('#'),
                columns: Some((2, 3)),
                rows: Some((1, 3)),
            },
        );
        assert_eq!(
            cells,
            vec![
                vec!["Name".to_string(), "Qty".to_string()],
                vec!["Pin; red".to_string(), "4".to_string()],
                vec!["Seal".to_string(), "10".to_string()],
            ]
        );
        let t = Table {
            title: Some("Accessories".into()),
            note: Some("See drawing".into()),
            header: true,
            numeric_sort: true,
            cells,
            auto_size: true,
            ..Table::default()
        };
        let d = layout(&t, pt(0.0, 50.0), pt(60.0, 20.0));
        // One inner column line, two inner row lines, the header's thick border.
        assert_eq!(d.lines.len(), 4);
        assert!(d.lines[3].1 > d.lines[0].1);
        // Six cells, the title and the note.
        assert_eq!(d.texts.len(), 8);
        let texts = &d.texts;
        assert!(
            texts
                .iter()
                .any(|(p, s, _)| s == "Accessories" && p.y > 50.0)
        );
        assert!(
            texts
                .iter()
                .any(|(p, s, _)| s == "See drawing" && p.y < 20.0)
        );
        // Auto size text: the same table in narrow columns has smaller texts.
        let narrow = layout(&t, pt(0.0, 50.0), pt(12.0, 20.0));
        let size = |d: &Drawing| d.texts.iter().find(|x| x.1 == "Pin; red").unwrap().2.size;
        assert!(size(&d) == 3.5 && size(&narrow) < 1.5);
        // Numeric sorting keeps the header first.
        let sorted = Table {
            cells: vec![vec!["No".into()], vec!["10".into()], vec!["9".into()]],
            header: true,
            numeric_sort: true,
            sorted: true,
            ..Table::default()
        };
        let firsts: Vec<&str> = sorted.rows().iter().map(|r| r[0].as_str()).collect();
        assert_eq!(firsts, ["No", "9", "10"]);
        let alpha = Table {
            numeric_sort: false,
            ..sorted
        };
        let firsts: Vec<&str> = alpha.rows().iter().map(|r| r[0].as_str()).collect();
        assert_eq!(firsts, ["No", "10", "9"]);
    }

    #[test]
    fn a_table_is_a_group_regenerated_on_update() {
        let mut doc = Document::new();
        let w = crate::object::Object::new("harness_w2d");
        let wid = w.id;
        doc.insert(w);
        let t = Table::empty(2, 2);
        let (g, cs) = add(wid, &t, pt(0.0, 20.0), pt(20.0, 0.0));
        crate::command::apply_raw(&mut doc, cs);
        assert_eq!(of(&doc, g), Some(t.clone()));
        let turn = Transform::rotate(90.0, pt(0.0, 0.0));
        let cs = crate::harness_window2d::transform(&doc, &[g], &turn);
        crate::command::apply_raw(&mut doc, cs);
        let mut t2 = t;
        t2.cells[0][0] = "A".into();
        t2.border.shown = false;
        let cs = update(&doc, g, &t2).unwrap();
        crate::command::apply_raw(&mut doc, cs);
        assert_eq!(of(&doc, g), Some(t2));
        // Still the same group, still where it was turned to.
        let texts: Vec<_> = crate::groups::members(&doc, g)
            .into_iter()
            .filter_map(|id| doc.get(id))
            .filter(|o| o.class == crate::props::class::TEXT)
            .filter_map(graphics::shape_of)
            .collect();
        assert_eq!(*texts[0], Shape::Point { at: pt(-11.0, 1.0) });
    }
}
