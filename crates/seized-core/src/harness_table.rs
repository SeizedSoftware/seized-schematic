//! Tables in 2D windows (T10.24, spec HLIB-062): a table's settings and cells stored on a
//! group (ADR-0011) whose members — its border and inner lines and its cell texts — are
//! generated from them, so editing the table regenerates its drawing; and importing a range
//! of a delimited text file into its cells.

use serde::{Deserialize, Serialize};

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::graphics;
use crate::object::{Document, ObjectId};
use crate::text::{LINE_PITCH, room};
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
    #[serde(default)]
    pub look: Look,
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

    /// The rows in display order: the body between or after the header, first or last.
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
        if self.look.header_at_bottom {
            body.into_iter().chain(head).collect()
        } else {
            head.into_iter().chain(body).collect()
        }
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

/// How a part of a table's text looks: its font (as text elements number them), size in mm,
/// colour and style.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    pub font: i64,
    pub size: f64,
    pub color: i64,
    pub bold: bool,
    pub italic: bool,
}

impl Default for TextStyle {
    fn default() -> TextStyle {
        TextStyle {
            font: 1,
            size: 3.5,
            color: 0,
            bold: false,
            italic: false,
        }
    }
}

/// How a table's lines look: colour, line type's code and thickness in mm, 0 the layer's.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LineStyle {
    pub color: i64,
    pub line_type: i64,
    pub thickness: f64,
}

/// A row background (HDOC-015): fully transparent until it is given an opacity.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Background {
    pub color: i64,
    /// 0 to 100 %.
    pub opacity: f64,
}

impl Background {
    /// The colour drawn: over the white sheet, since elements themselves are opaque.
    fn drawn(self) -> Option<i64> {
        use crate::color as c;
        let k = (self.opacity / 100.0).clamp(0.0, 1.0);
        if k == 0.0 {
            return None;
        }
        if k == 1.0 {
            return Some(self.color);
        }
        let own = c::rgb(self.color.clamp(0, 255) as u8, c::Background::White);
        let mixed = own.map(|x| (f64::from(x) * k + 255.0 * (1.0 - k)).round() as u8);
        Some(i64::from(c::nearest_index(mixed)))
    }
}

/// A table's presentation (HDOC-015, HDOC-023).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// The header is the last row instead of the first.
    pub header_at_bottom: bool,
    /// Texts fill their cells whatever their size setting says.
    pub auto_size: bool,
    /// Rows and columns are as large as their texts need.
    pub auto_fit: bool,
    pub header_back: Background,
    pub odd_back: Background,
    pub even_back: Background,
    pub content: TextStyle,
    pub header: TextStyle,
    pub title: TextStyle,
    pub note: TextStyle,
    pub grid: LineStyle,
    pub border: LineStyle,
    /// The border does not show (HDOC-015: a notes table without border).
    pub no_border: bool,
    /// The lines between the cells do not show.
    pub no_grid: bool,
    /// Columns' widths as shares of the table's; none or too few: all alike.
    pub widths: Vec<f64>,
    /// The title moved from its place above the table's left corner (HDOC-023's handle).
    pub title_at: (f64, f64),
}

/// Space between a cell's border and its text, mm.
const PAD: f64 = 1.0;

fn lines_of(text: &str) -> usize {
    text.lines().count().max(1)
}

/// The height `count` lines of a font of `size` take, mm.
fn height_of(count: usize, size: f64) -> f64 {
    size * (1.0 + (count.saturating_sub(1)) as f64 * LINE_PITCH)
}

impl Table {
    /// Whether displayed row `r` of `n` is the header.
    fn is_header(&self, r: usize, n: usize) -> bool {
        self.header
            && !self.cells.is_empty()
            && r == if self.look.header_at_bottom { n - 1 } else { 0 }
    }

    /// The widths of the columns and height of the rows their texts need (HDOC-023: Fit).
    pub fn fitted(&self) -> (Vec<f64>, f64) {
        let rows = self.rows();
        let mut widths = vec![2.0 * PAD; self.columns().max(1)];
        let mut height: f64 = 0.0;
        for (r, row) in rows.iter().enumerate() {
            let size = if self.is_header(r, rows.len()) {
                self.look.header.size
            } else {
                self.look.content.size
            };
            for (c, cell) in row.iter().enumerate() {
                let w = match sampled(cell) {
                    Some(_) => 15.0,
                    None => room(cell, size),
                };
                widths[c] = widths[c].max(w + 2.0 * PAD);
                height = height.max(height_of(lines_of(cell), size));
            }
        }
        (widths, height.max(self.look.content.size) + 2.0 * PAD)
    }

    /// The table's size when it is drawn as large as its texts need.
    pub fn fitted_size(&self) -> (f64, f64) {
        let (w, h) = self.fitted();
        (w.iter().sum(), h * self.cells.len().max(1) as f64)
    }

    /// The columns' widths in a table `width` wide.
    pub fn column_widths(&self, width: f64) -> Vec<f64> {
        let m = self.columns().max(1);
        let shares = if self.look.auto_fit {
            self.fitted().0
        } else if self.look.widths.len() == m && self.look.widths.iter().all(|w| *w > 0.0) {
            self.look.widths.clone()
        } else {
            vec![1.0; m]
        };
        let sum: f64 = shares.iter().sum();
        shares.iter().map(|s| s / sum * width).collect()
    }
}

/// What marks a cell that shows a line instead of a text.
const SAMPLE: char = '\u{1}';

/// The cell content that draws a line in style `s`, as a legend's sample.
pub fn sample(s: LineStyle) -> String {
    format!("{SAMPLE}{} {} {}", s.color, s.line_type, s.thickness)
}

fn sampled(cell: &str) -> Option<LineStyle> {
    let mut v = cell.strip_prefix(SAMPLE)?.split(' ');
    Some(LineStyle {
        color: v.next()?.parse().ok()?,
        line_type: v.next()?.parse().ok()?,
        thickness: v.next()?.parse().ok()?,
    })
}

/// A piece of a table's drawing and its look.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Line(Shape, LineStyle),
    /// The border of a table without lines: there, so the table has its box, but not drawn.
    Hidden(Shape),
    Fill(Shape, i64),
    Text(Point, String, TextStyle),
}

/// The table's drawing (HLIB-062, HDOC-023) in the box from `a` (top-left) to `b`
/// (bottom-right): backgrounds, grid, border (the header's lower edge doubled to read as
/// thick) and texts, title above and note below.
pub fn layout(t: &Table, a: Point, b: Point) -> Vec<Piece> {
    let rows = t.rows();
    let n = rows.len().max(1);
    let look = &t.look;
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y1, y0) = (a.y.max(b.y), a.y.min(b.y));
    let rh = (y1 - y0) / n as f64;
    let mut xs = vec![x0];
    for w in t.column_widths(x1 - x0) {
        xs.push(xs[xs.len() - 1] + w);
    }
    let m = xs.len() - 1;
    let mut out = Vec::new();
    // Rows after the header count from one: the first is odd.
    let mut body = 0;
    for r in 0..rows.len() {
        let back = if t.is_header(r, rows.len()) {
            look.header_back
        } else {
            body += 1;
            if body % 2 == 1 {
                look.odd_back
            } else {
                look.even_back
            }
        };
        if let Some(c) = back.drawn() {
            let top = y1 - rh * r as f64;
            out.push(Piece::Fill(Shape::rect(pt(x0, top - rh), pt(x1, top)), c));
        }
    }
    let line = |a, b| Piece::Line(Shape::Line { a, b }, look.grid);
    let lines = !look.no_grid;
    for x in xs[1..m].iter().filter(|_| lines) {
        out.push(line(pt(*x, y0), pt(*x, y1)));
    }
    for k in (1..n).filter(|_| lines) {
        let y = y1 - rh * k as f64;
        out.push(line(pt(x0, y), pt(x1, y)));
    }
    if t.header && n > 1 && lines {
        // The header's border, drawn twice a little apart.
        let y = if look.header_at_bottom {
            y0 + rh - 0.3
        } else {
            y1 - rh + 0.3
        };
        out.push(line(pt(x0, y), pt(x1, y)));
    }
    let border = Shape::rect(pt(x0, y0), pt(x1, y1));
    out.push(if look.no_border {
        Piece::Hidden(border)
    } else {
        Piece::Line(border, look.border)
    });
    for (r, row) in rows.iter().enumerate() {
        let style = if t.is_header(r, rows.len()) {
            look.header
        } else {
            look.content
        };
        for (c, cell) in row.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            if let Some(s) = sampled(cell) {
                let y = y1 - rh * (r as f64 + 0.5);
                out.push(Piece::Line(
                    Shape::Line {
                        a: pt(xs[c] + PAD, y),
                        b: pt(xs[c + 1] - PAD, y),
                    },
                    s,
                ));
                continue;
            }
            let mut style = style;
            let count = lines_of(cell);
            if look.auto_size {
                let across = room(cell, 1.0).max(1e-6);
                style.size = ((xs[c + 1] - xs[c] - 2.0 * PAD) / across)
                    .min((rh - 2.0 * PAD) / height_of(count, 1.0))
                    .max(0.5);
            }
            // The last line stands on the cell's padding.
            out.push(Piece::Text(
                pt(xs[c] + PAD, y1 - rh * (r as f64 + 1.0) + PAD),
                cell.clone(),
                style,
            ));
        }
    }
    if let Some(title) = t.title.as_ref().filter(|s| !s.is_empty()) {
        let (dx, dy) = look.title_at;
        out.push(Piece::Text(
            pt(x0 + dx, y1 + PAD + dy),
            title.clone(),
            look.title,
        ));
    }
    if let Some(note) = t.note.as_ref().filter(|s| !s.is_empty()) {
        out.push(Piece::Text(
            pt(x0, y0 - PAD - look.note.size),
            note.clone(),
            look.note,
        ));
    }
    out
}

/// The element drawing piece `p` in `window`, moved by `placed`.
fn element(window: ObjectId, p: Piece, placed: &Transform) -> (ObjectId, Change) {
    use crate::format as f;
    let (shape, props): (Shape, Vec<(&str, Value)>) = match p {
        Piece::Text(at, text, s) => {
            let along = placed.apply_vector(pt(1.0, 0.0));
            return crate::text::new_text(
                window,
                placed.apply(at),
                [
                    (crate::text::CONTENT_KEY, Value::Text(text)),
                    (crate::text::SIZE_KEY, Value::Coord(s.size)),
                    (crate::text::FONT_KEY, Value::Int(s.font)),
                    // The baseline on the point, so a cell needs no room for a line's pitch.
                    (
                        crate::text::ALIGNMENT_KEY,
                        Value::Int(f::Choice::code(crate::text::Alignment::BasisLeft)),
                    ),
                    (f::COLOR_KEY, Value::Int(s.color)),
                    (crate::text::BOLD_KEY, Value::Bool(s.bold)),
                    (crate::text::ITALIC_KEY, Value::Bool(s.italic)),
                    (
                        crate::text::ANGLE_KEY,
                        Value::Dec(along.y.atan2(along.x).to_degrees()),
                    ),
                ],
            );
        }
        Piece::Line(shape, l) => {
            let mut props = vec![
                (f::COLOR_KEY, Value::Int(l.color)),
                (f::LINE_TYPE_KEY, Value::Int(l.line_type)),
            ];
            if l.thickness > 0.0 {
                props.push((graphics::LINE_THICKNESS_KEY, Value::Coord(l.thickness)));
            }
            (shape, props)
        }
        Piece::Hidden(shape) => (
            shape,
            vec![(
                f::VISIBILITY_KEY,
                Value::Int(f::Choice::code(f::Visibility::Invisible)),
            )],
        ),
        Piece::Fill(shape, color) => (
            shape,
            vec![
                (f::COLOR_KEY, Value::Int(color)),
                (f::FILL_KEY, Value::Int(f::Choice::code(f::Fill::Solid))),
                (f::FILL_OWN_COLOR_KEY, Value::Bool(true)),
                (f::FILL_COLOR_KEY, Value::Int(color)),
            ],
        ),
    };
    let (id, c) = graphics::new_element(window, shape.transform(placed));
    let Change::Insert(mut o) = c else {
        return (id, c);
    };
    for (k, v) in props {
        o.props.insert_raw(k, 0, v);
    }
    (id, Change::Insert(o))
}

/// Where a table stands that is not turned.
fn still() -> Transform {
    Transform::translate(pt(0.0, 0.0))
}

/// A new table in window `window` from `a` to `b`: its group holding the settings and the
/// generated lines and texts.
pub fn add(window: ObjectId, t: &Table, a: Point, b: Point) -> (ObjectId, Vec<Change>) {
    let mut members = Vec::new();
    let mut out = Vec::new();
    for p in layout(t, a, b) {
        let (id, c) = element(window, p, &still());
        members.push(id);
        out.push(c);
    }
    let (g, cs) = crate::groups::group(window, &members, None);
    out.extend(cs);
    out.push(stored(g, t));
    (g, out)
}

/// The box of table `group`: what its lines and backgrounds span, not its title and note.
pub fn bounds(doc: &Document, group: ObjectId) -> Option<seized_geom::Rect> {
    crate::groups::members(doc, group)
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class != crate::props::class::TEXT)
        .filter_map(graphics::shape_of)
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union)
}

pub fn of(doc: &Document, group: ObjectId) -> Option<Table> {
    let t = doc.get(group)?.text(TABLE_KEY);
    serde_json::from_str(t).ok()
}

/// What a table's elements keep when it is drawn again: their layer and states.
const KEPT: [&str; 4] = [
    crate::harness_board_layers::ELEMENT_KEY,
    crate::harness_doc::HIDDEN_KEY,
    crate::harness_doc::UNSELECTABLE_KEY,
    crate::harness_doc::HIGHLIGHTED_KEY,
];

/// Table `group` with new settings or cells drawn from `a` to `b`: its drawing replaced,
/// the group and what the user set on it kept.
pub fn redraw(doc: &Document, group: ObjectId, t: &Table, a: Point, b: Point) -> Vec<Change> {
    redraw_at(doc, group, t, (a, b), &still())
}

/// Table `group` with new settings or cells, drawn where it stands and turned as it is.
pub fn update(doc: &Document, group: ObjectId, t: &Table) -> Result<Vec<Change>, String> {
    of(doc, group).ok_or("Not a table")?;
    // The border is the largest of its rectangles; backgrounds are the others.
    let (corner, width, height, angle) = crate::groups::members(doc, group)
        .into_iter()
        .filter_map(|id| graphics::shape_of(doc.get(id)?))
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
    let (a, b) = (
        pt(corner.x, corner.y + height),
        pt(corner.x + width, corner.y),
    );
    let turned = Transform::rotate(angle, corner);
    Ok(redraw_at(doc, group, t, (a, b), &turned))
}

fn redraw_at(
    doc: &Document,
    group: ObjectId,
    t: &Table,
    (a, b): (Point, Point),
    placed: &Transform,
) -> Vec<Change> {
    let Some(window) = doc.get(group).and_then(|g| g.parent) else {
        return Vec::new();
    };
    let members = crate::groups::members(doc, group);
    let kept: Vec<(&str, Value)> = members
        .first()
        .and_then(|m| doc.get(*m))
        .map(|m| {
            KEPT.iter()
                .filter_map(|k| Some((*k, m.get(k)?.clone())))
                .collect()
        })
        .unwrap_or_default();
    let mut out: Vec<Change> = members.into_iter().map(Change::Remove).collect();
    for p in layout(t, a, b) {
        if let (_, Change::Insert(mut o)) = element(window, p, placed) {
            for (k, v) in &kept {
                o.props.insert_raw(k, 0, v.clone());
            }
            o.props
                .insert_raw(crate::groups::GROUP_KEY, 0, Value::Text(group.to_string()));
            out.push(Change::Insert(o));
        }
    }
    out.push(stored(group, t));
    out
}

fn stored(group: ObjectId, t: &Table) -> Change {
    Change::set(
        group,
        TABLE_KEY,
        Value::Text(serde_json::to_string(t).expect("a table serializes")),
    )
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
            ..Table::default()
        };
        let pieces = layout(&t, pt(0.0, 50.0), pt(60.0, 20.0));
        let lines = pieces.iter().filter(|p| matches!(p, Piece::Line(..)));
        let texts: Vec<(&Point, &str)> = pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Text(at, s, _) => Some((at, s.as_str())),
                _ => None,
            })
            .collect();
        // Border, one inner column line, two inner row lines, the header's double line.
        assert_eq!(lines.count(), 5);
        // Six cells, the title and the note.
        assert_eq!(texts.len(), 8);
        assert!(texts.iter().any(|(p, s)| *s == "Accessories" && p.y > 50.0));
        assert!(texts.iter().any(|(p, s)| *s == "See drawing" && p.y < 20.0));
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
    fn a_table_s_look_reaches_its_drawing() {
        // HDOC-015, HDOC-023.
        let mut t = Table {
            header: true,
            title: Some("Bill".into()),
            cells: vec![
                vec!["No".into(), "Part".into()],
                vec!["1".into(), "A long part number".into()],
                vec!["2".into(), "B".into()],
            ],
            ..Table::default()
        };
        let texts = |t: &Table| -> Vec<(Point, String, TextStyle)> {
            layout(t, pt(0.0, 30.0), pt(80.0, 0.0))
                .into_iter()
                .filter_map(|p| match p {
                    Piece::Text(a, s, k) => Some((a, s, k)),
                    _ => None,
                })
                .collect()
        };
        let at = |t: &Table, s: &str| texts(t).into_iter().find(|x| x.1 == s).unwrap();
        // The header at the bottom, the title moved.
        assert!(at(&t, "No").0.y > at(&t, "1").0.y);
        t.look.header_at_bottom = true;
        assert!(at(&t, "No").0.y < at(&t, "2").0.y);
        t.look.title_at = (5.0, 0.0);
        assert_eq!(at(&t, "Bill").0.x, 5.0);
        // Fitted columns: the second needs more than the first.
        assert_eq!(t.column_widths(80.0), [40.0, 40.0]);
        t.look.auto_fit = true;
        let w = t.column_widths(80.0);
        assert!(w[0] < w[1] && (w[0] + w[1] - 80.0).abs() < 1e-9);
        // Auto size: a text grows to fill its cell.
        t.look.auto_size = true;
        assert!(at(&t, "B").2.size > 3.5);
        // Backgrounds stay out until they have an opacity.
        let fills = |t: &Table| -> Vec<i64> {
            layout(t, pt(0.0, 30.0), pt(80.0, 0.0))
                .into_iter()
                .filter_map(|p| match p {
                    Piece::Fill(_, c) => Some(c),
                    _ => None,
                })
                .collect()
        };
        t.look.odd_back.color = 1;
        assert!(fills(&t).is_empty());
        t.look.odd_back.opacity = 100.0;
        assert_eq!(fills(&t), [1]);
        t.look.odd_back.opacity = 50.0;
        assert_eq!(fills(&t).len(), 1);
        assert_ne!(fills(&t), [1]);
    }

    #[test]
    fn a_turned_table_is_drawn_again_where_it_stands() {
        let mut doc = Document::new();
        let w = crate::object::Object::new("harness_w2d");
        let wid = w.id;
        doc.insert(w);
        let t = Table::empty(2, 2);
        let (g, cs) = add(wid, &t, pt(0.0, 20.0), pt(20.0, 0.0));
        crate::command::apply_raw(&mut doc, cs);
        let turn = Transform::rotate(90.0, pt(0.0, 0.0));
        let cs = crate::harness_window2d::transform(&doc, &[g], &turn);
        crate::command::apply_raw(&mut doc, cs);
        let mut t2 = t;
        t2.cells[0][0] = "A".into();
        t2.look.no_border = true;
        t2.look.odd_back.opacity = 100.0;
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
        let r = bounds(&doc, g).unwrap();
        let before = crate::groups::members(&doc, g);
        let cs = redraw(&doc, g, &t2, pt(r.min.x, r.max.y), pt(r.max.x, r.min.y));
        crate::command::apply_raw(&mut doc, cs);
        // The same group in the same box, its members new.
        assert_eq!(of(&doc, g), Some(t2));
        assert_eq!(bounds(&doc, g), Some(r));
        let after = crate::groups::members(&doc, g);
        assert_eq!(after.len(), before.len() + 1);
        assert!(before.iter().all(|m| !after.contains(m)));
    }
}
