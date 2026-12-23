//! Tables in 2D windows (T10.24, spec HLIB-062): a table's settings and cells stored on a
//! group (ADR-0011) whose members — its border and inner lines and its cell texts — are
//! generated from them, so editing the table regenerates its drawing; and importing a range
//! of a delimited text file into its cells.

use serde::{Deserialize, Serialize};

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::graphics;
use crate::object::{Document, ObjectId};
use crate::value::Value;

/// A table's settings and cells as JSON, on its group.
pub const TABLE_KEY: &str = "harness_table";

/// A table (HLIB-062).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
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

/// The cells of text `text` read as `how` says (HLIB-062: e.g. columns 5–10, rows 7–11).
/// Quoted fields keep their separators.
pub fn import(text: &str, how: &Import) -> Vec<Vec<String>> {
    let lines = text
        .lines()
        .filter(|l| how.ignore.is_none_or(|c| !l.starts_with(c)));
    let in_range = |k: usize, r: Option<(usize, usize)>| r.is_none_or(|(a, b)| k >= a && k <= b);
    lines
        .enumerate()
        .filter(|(k, _)| in_range(k + 1, how.rows))
        .map(|(_, l)| {
            split(l, how.separator)
                .into_iter()
                .enumerate()
                .filter(|(k, _)| in_range(k + 1, how.columns))
                .map(|(_, c)| c)
                .collect()
        })
        .collect()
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

/// Text height in the table, mm, and the cell padding.
const TEXT: f64 = 3.5;
const PAD: f64 = 1.0;

/// The table's drawing (HLIB-062) in the box from `a` (top-left) to `b` (bottom-right): its
/// lines (the header's lower border doubled to read as thick) and its texts with their
/// insertion points, title above and note below.
pub fn layout(t: &Table, a: Point, b: Point) -> (Vec<Shape>, Vec<(Point, String)>) {
    let rows = t.rows();
    let (n, m) = (rows.len().max(1), t.columns().max(1));
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y1, y0) = (a.y.max(b.y), a.y.min(b.y));
    let (cw, rh) = ((x1 - x0) / m as f64, (y1 - y0) / n as f64);
    let mut lines = vec![Shape::rect(pt(x0, y0), pt(x1, y1))];
    for k in 1..m {
        let x = x0 + cw * k as f64;
        lines.push(Shape::Line {
            a: pt(x, y0),
            b: pt(x, y1),
        });
    }
    for k in 1..n {
        let y = y1 - rh * k as f64;
        lines.push(Shape::Line {
            a: pt(x0, y),
            b: pt(x1, y),
        });
    }
    if t.header && n > 1 {
        // The header's border, drawn twice a little apart.
        let y = y1 - rh + 0.3;
        lines.push(Shape::Line {
            a: pt(x0, y),
            b: pt(x1, y),
        });
    }
    let mut texts = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if !cell.is_empty() {
                texts.push((
                    pt(x0 + cw * c as f64 + PAD, y1 - rh * (r as f64 + 1.0) + PAD),
                    cell.clone(),
                ));
            }
        }
    }
    if let Some(title) = t.title.as_ref().filter(|s| !s.is_empty()) {
        texts.push((pt(x0, y1 + PAD), title.clone()));
    }
    if let Some(note) = t.note.as_ref().filter(|s| !s.is_empty()) {
        texts.push((pt(x0, y0 - PAD - TEXT), note.clone()));
    }
    (lines, texts)
}

/// A new table in window `window` from `a` to `b`: its group holding the settings and the
/// generated lines and texts.
pub fn add(window: ObjectId, t: &Table, a: Point, b: Point) -> (ObjectId, Vec<Change>) {
    let (lines, texts) = layout(t, a, b);
    let mut members = Vec::new();
    let mut out = Vec::new();
    for s in lines {
        let (id, c) = graphics::new_element(window, s);
        members.push(id);
        out.push(c);
    }
    for (at, text) in texts {
        let (id, c) = crate::text::new_text(
            window,
            at,
            [
                (crate::text::CONTENT_KEY, Value::Text(text)),
                (crate::text::SIZE_KEY, Value::Coord(TEXT)),
            ],
        );
        members.push(id);
        out.push(c);
    }
    let (g, cs) = crate::groups::group(window, &members, None);
    out.extend(cs);
    out.push(Change::set(
        g,
        TABLE_KEY,
        Value::Text(serde_json::to_string(t).expect("a table serializes")),
    ));
    (g, out)
}

pub fn of(doc: &Document, group: ObjectId) -> Option<Table> {
    let t = doc.get(group)?.text(TABLE_KEY);
    serde_json::from_str(t).ok()
}

/// Table `group` with new settings or cells: its drawing replaced in the same box.
pub fn update(
    doc: &Document,
    group: ObjectId,
    t: &Table,
) -> Result<(ObjectId, Vec<Change>), String> {
    let g = doc.get(group).ok_or("No such table")?;
    of(doc, group).ok_or("Not a table")?;
    let window = g.parent.ok_or("The table is in no window")?;
    let members = crate::groups::members(doc, group);
    let r = members
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class != crate::props::class::TEXT)
        .filter_map(graphics::shape_of)
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union)
        .ok_or("The table has no border")?;
    let mut out: Vec<Change> = members.into_iter().map(Change::Remove).collect();
    out.push(Change::Remove(group));
    let (ng, cs) = add(window, t, pt(r.min.x, r.max.y), pt(r.max.x, r.min.y));
    out.extend(cs);
    Ok((ng, out))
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
            sorted: false,
            cells,
        };
        let (lines, texts) = layout(&t, pt(0.0, 50.0), pt(60.0, 20.0));
        // Border, one inner column line, two inner row lines, the header's double line.
        assert_eq!(lines.len(), 5);
        // Six cells, the title and the note.
        assert_eq!(texts.len(), 8);
        assert!(texts.iter().any(|(p, s)| s == "Accessories" && p.y > 50.0));
        assert!(texts.iter().any(|(p, s)| s == "See drawing" && p.y < 20.0));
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
        for c in cs {
            match c {
                Change::Insert(o) => {
                    doc.insert(o);
                }
                Change::SetProp {
                    id,
                    key,
                    value: Some(v),
                    ..
                } => {
                    doc.get_mut(id).unwrap().props.insert_raw(&key, 0, v);
                }
                _ => {}
            }
        }
        assert_eq!(of(&doc, g), Some(t.clone()));
        let mut t2 = t;
        t2.cells[0][0] = "A".into();
        let (_, cs) = update(&doc, g, &t2).unwrap();
        assert!(
            cs.iter()
                .any(|c| matches!(c, Change::Remove(id) if *id == g))
        );
    }
}
