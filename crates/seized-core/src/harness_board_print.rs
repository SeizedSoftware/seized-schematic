//! Print frames of a nailboard or cable drawing (T14.24; ADR-0285, spec HDOC-047): the part of
//! the drawing a printer gets, spread over as many sheets as the frame has columns and rows.
//!
//! A frame is an object under the drawing's document. The editor shows it by elements derived
//! from it, as a raster is, so that selecting, moving and hiding it need nothing of their
//! own; those elements are never output.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::harness_board_raster::Align;
use crate::harness_nailboard as nb;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const CLASS: &str = "harness_print_frame";
/// Its [`PrintFrame`] as JSON.
pub const SPEC_KEY: &str = "harness_print_frame.spec";

/// What a print frame made new starts with (HDOC-066).
pub const PAPER_SETTING: &str = "user.harness.print_frame.paper";
pub const LANDSCAPE_SETTING: &str = "user.harness.print_frame.landscape";
/// Left, right, top and bottom.
pub const MARGIN_SETTINGS: [&str; 4] = [
    "user.harness.print_frame.margin_left",
    "user.harness.print_frame.margin_right",
    "user.harness.print_frame.margin_top",
    "user.harness.print_frame.margin_bottom",
];

/// The largest number of columns or rows: a hundred sheets each way is a typing error.
pub const MAX_TILES: u32 = 50;
/// The colour a frame is shown in (the palette's blue), and its line type (dashed).
const COLOR: i64 = 5;
const LINE_TYPE: i64 = 1;
/// The height of the page number and the scale, where the margin has room for it (mm).
const NOTE_MM: f64 = 3.0;

/// A print frame's settings (HDOC-047).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintFrame {
    pub name: String,
    /// Whether a click in the drawing takes it.
    pub selectable: bool,
    /// The lower left corner of what it prints, on the drawing.
    pub at: (f64, f64),
    /// The paper upright (mm): its short side first.
    pub paper: (f64, f64),
    pub landscape: bool,
    /// Left, right, top and bottom (mm).
    pub margins: [f64; 4],
    pub columns: u32,
    pub rows: u32,
    /// Paper mm per drawing mm.
    pub scale: f64,
    pub page_numbers: bool,
    pub page_align: Align,
    pub show_scale: bool,
    pub scale_align: Align,
    /// The printer it goes to; empty for the one chosen in the print dialog.
    pub printer: String,
    /// What its driver's options are set to.
    pub driver: BTreeMap<String, String>,
}

impl Default for PrintFrame {
    fn default() -> PrintFrame {
        PrintFrame {
            name: String::new(),
            selectable: true,
            at: (0.0, 0.0),
            paper: (210.0, 297.0),
            landscape: true,
            margins: [10.0; 4],
            columns: 1,
            rows: 1,
            scale: 1.0,
            page_numbers: true,
            page_align: Align::Right,
            show_scale: false,
            scale_align: Align::Left,
            printer: String::new(),
            driver: BTreeMap::new(),
        }
    }
}

/// One sheet of a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    /// What of the drawing it holds: lower left and upper right.
    pub area: (Point, Point),
    pub notes: Vec<Note>,
}

/// A text in a sheet's margin.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// Its upper left corner, in mm from the paper's lower left.
    pub at: Point,
    pub em: f64,
    pub text: String,
}

impl PrintFrame {
    /// A new frame as the settings want it.
    pub fn new(settings: &crate::settings::Settings) -> PrintFrame {
        let d = PrintFrame::default();
        PrintFrame {
            paper: crate::paper::size_of(&settings.text(PAPER_SETTING)).unwrap_or(d.paper),
            landscape: settings.bool(LANDSCAPE_SETTING),
            margins: MARGIN_SETTINGS.map(|k| settings.dec(k).max(0.0)),
            ..d
        }
    }

    pub fn of(o: &Object) -> PrintFrame {
        serde_json::from_str(o.text(SPEC_KEY)).unwrap_or_default()
    }

    /// The paper as it lies.
    pub fn sheet(&self) -> (f64, f64) {
        let (w, h) = self.paper;
        if self.landscape { (h, w) } else { (w, h) }
    }

    /// The room for the drawing on one sheet (paper mm).
    fn room(&self) -> (f64, f64) {
        let (w, h) = self.sheet();
        let [l, r, t, b] = self.margins;
        (w - l - r, h - t - b)
    }

    /// How much of the drawing one sheet holds.
    pub fn tile(&self) -> (f64, f64) {
        let (w, h) = self.room();
        (w / self.scale, h / self.scale)
    }

    pub fn check(&self) -> Result<(), String> {
        let numbers = [self.paper.0, self.paper.1, self.scale];
        if numbers.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err("A print frame needs a paper size and a scale above 0".into());
        }
        if self.margins.iter().any(|m| !m.is_finite() || *m < 0.0) {
            return Err("A margin cannot be below 0".into());
        }
        let (w, h) = self.room();
        if w < 1.0 || h < 1.0 {
            return Err("The margins leave no room on the paper".into());
        }
        let ok = 1..=MAX_TILES;
        if !ok.contains(&self.columns) || !ok.contains(&self.rows) {
            return Err(format!(
                "A print frame has 1 to {MAX_TILES} columns and rows"
            ));
        }
        Ok(())
    }

    /// The scale as it is printed ("1:2", "2:1").
    pub fn scale_text(&self) -> String {
        let n = |v: f64| {
            let t = format!("{v:.2}");
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        if self.scale >= 1.0 {
            format!("{}:1", n(self.scale))
        } else {
            format!("1:{}", n(1.0 / self.scale))
        }
    }

    /// Its sheets, row by row from the top left, as the pages are laid side by side.
    pub fn tiles(&self) -> Vec<Tile> {
        let (tw, th) = self.tile();
        let count = self.columns * self.rows;
        let mut out = Vec::new();
        for r in 0..self.rows {
            for c in 0..self.columns {
                let x = self.at.0 + tw * f64::from(c);
                let y = self.at.1 + th * f64::from(self.rows - 1 - r);
                let n = r * self.columns + c + 1;
                let mut notes = Vec::new();
                if self.page_numbers {
                    notes.extend(self.note(format!("{n}/{count}"), self.page_align, false));
                }
                if self.show_scale {
                    notes.extend(self.note(self.scale_text(), self.scale_align, true));
                }
                out.push(Tile {
                    area: (pt(x, y), pt(x + tw, y + th)),
                    notes,
                });
            }
        }
        out
    }

    /// `text` in the top or the bottom margin; none when the margin has no room for it.
    fn note(&self, text: String, align: Align, top: bool) -> Option<Note> {
        let [l, r, t, b] = self.margins;
        let margin = if top { t } else { b };
        let em = NOTE_MM.min(margin * 0.6);
        // Less than a millimetre cannot be read.
        if em < 1.0 {
            return None;
        }
        let (w, h) = self.sheet();
        let long = crate::text::room(&text, em);
        let x = match align {
            Align::Left => l,
            Align::Center => (w - long) / 2.0,
            Align::Right => w - r - long,
        };
        let middle = if top { h - margin / 2.0 } else { margin / 2.0 };
        Some(Note {
            at: pt(x, middle + em / 2.0),
            em,
            text,
        })
    }

    fn stored(&self) -> Value {
        Value::Text(serde_json::to_string(self).expect("a print frame serializes"))
    }
}

/// The print frames of drawing `board`, by name.
pub fn of_board(doc: &Document, board: ObjectId) -> Vec<(&Object, PrintFrame)> {
    let mut all: Vec<(&Object, PrintFrame)> = doc
        .children(board)
        .filter(|o| o.class == CLASS)
        .map(|o| (o, PrintFrame::of(o)))
        .collect();
    all.sort_by(|a, b| {
        crate::config_formula::natural_cmp(&a.1.name, &b.1.name).then_with(|| a.0.id.cmp(&b.0.id))
    });
    all
}

/// The print frames of the drawing that owns `page`; empty for every other page.
pub fn of_page(doc: &Document, page: ObjectId) -> Vec<(ObjectId, PrintFrame)> {
    let Some(board) = nb::of_page(doc, page) else {
        return Vec::new();
    };
    of_board(doc, board)
        .into_iter()
        .map(|(o, f)| (o.id, f))
        .collect()
}

fn page_of(board: &Object) -> Result<ObjectId, String> {
    ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or_else(|| "The nailboard has no page".into())
}

/// `f`'s name, or the first free one when it has none; a name another frame has is refused.
fn named(
    doc: &Document,
    board: ObjectId,
    id: Option<ObjectId>,
    f: &mut PrintFrame,
) -> Result<(), String> {
    let taken: Vec<String> = of_board(doc, board)
        .into_iter()
        .filter(|(o, _)| Some(o.id) != id)
        .map(|(_, f)| f.name)
        .collect();
    f.name = f.name.trim().to_string();
    if f.name.is_empty() {
        f.name = (1..)
            .map(|n| format!("Print frame {n}"))
            .find(|n| !taken.contains(n))
            .expect("numbers do not end");
    } else if taken.contains(&f.name) {
        return Err(format!("There is a print frame {} already", f.name));
    }
    Ok(())
}

/// Place a print frame on `board` (HDOC-047).
pub fn place(
    doc: &Document,
    board: &Object,
    mut f: PrintFrame,
) -> Result<(ObjectId, Vec<Change>), String> {
    f.check()?;
    named(doc, board.id, None, &mut f)?;
    let page = page_of(board)?;
    let mut o = Object::new(CLASS);
    o.parent = Some(board.id);
    o.props.insert_raw(SPEC_KEY, 0, f.stored());
    let id = o.id;
    let mut out = vec![Change::Insert(o)];
    out.extend(draw(page, id, &f));
    Ok((id, out))
}

/// Frame `id` of `board` changed to `f`.
pub fn change(
    doc: &Document,
    board: &Object,
    id: ObjectId,
    mut f: PrintFrame,
) -> Result<Vec<Change>, String> {
    f.check()?;
    named(doc, board.id, Some(id), &mut f)?;
    let page = page_of(board)?;
    let mut out = crate::harness_board::remove_own(doc, page, id);
    // Its elements go; it stays.
    out.pop();
    out.push(Change::set(id, SPEC_KEY, f.stored()));
    out.extend(draw(page, id, &f));
    Ok(out)
}

pub fn remove(doc: &Document, board: &Object, id: ObjectId) -> Result<Vec<Change>, String> {
    Ok(crate::harness_board::remove_own(doc, page_of(board)?, id))
}

/// Frame `id` moved or scaled by `t`: a larger frame holds more of the drawing on the same
/// paper, so its scale falls. It stays level.
pub fn transform(
    doc: &Document,
    board: &Object,
    id: ObjectId,
    t: &Transform,
) -> Result<Vec<Change>, String> {
    if t.turns() {
        return Err("A print frame stays level".into());
    }
    let mut f = PrintFrame::of(doc.get(id).ok_or("The print frame is gone")?);
    let at = t.apply(pt(f.at.0, f.at.1));
    f.at = (at.x, at.y);
    f.scale /= t.scale_factor();
    change(doc, board, id, f)
}

/// Whether element `e` shows a print frame that clicks do not take.
pub fn passed_over(doc: &Document, e: &Object) -> bool {
    crate::harness_board::source_of(e)
        .and_then(|s| doc.get(s))
        .is_some_and(|s| s.class == CLASS && !PrintFrame::of(s).selectable)
}

/// The outlines of the frame's sheets.
pub fn shapes(f: &PrintFrame) -> Vec<Shape> {
    f.tiles()
        .iter()
        .map(|t| Shape::rect(t.area.0, t.area.1))
        .collect()
}

/// The elements that show frame `id` on `page`, tagged as derived from it and never output.
pub fn draw(page: ObjectId, id: ObjectId, f: &PrintFrame) -> Vec<Change> {
    shapes(f)
        .into_iter()
        .filter_map(|s| {
            let Change::Insert(mut o) = crate::graphics::new_element(page, s).1 else {
                return None;
            };
            for (k, v) in [
                (nb::OF_KEY, Value::Text(id.to_string())),
                (crate::format::COLOR_KEY, Value::Int(COLOR)),
                (crate::format::LINE_TYPE_KEY, Value::Int(LINE_TYPE)),
                (crate::format::NOT_PRINTED_KEY, Value::Bool(true)),
            ] {
                o.props.insert_raw(k, 0, v);
            }
            Some(Change::Insert(o))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_board_tables::tests::{board, update};

    #[test]
    fn a_frame_two_wide_has_two_sheets_side_by_side_with_their_numbers() {
        // HDOC-047 AC.
        let f = PrintFrame {
            at: (100.0, 50.0),
            columns: 2,
            scale: 0.5,
            show_scale: true,
            ..PrintFrame::default()
        };
        // A4 landscape less 10 mm all round, at 1:2.
        assert_eq!(f.tile(), (554.0, 380.0));
        let t = f.tiles();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].area, (pt(100.0, 50.0), pt(654.0, 430.0)));
        assert_eq!(t[1].area.0, pt(654.0, 50.0));
        let texts: Vec<&str> = t[1].notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, ["2/2", "1:2"]);
        assert!(t[0].notes[0].at.y < 10.0, "in the bottom margin");
        assert!(t[0].notes[1].at.y > 200.0, "in the top margin");
        // Two rows: the first sheet is the upper one.
        let f = PrintFrame {
            rows: 2,
            columns: 1,
            ..f
        };
        assert!(f.tiles()[0].area.0.y > f.tiles()[1].area.0.y);
        // No margin, no room for a number.
        let f = PrintFrame {
            margins: [0.0; 4],
            ..f
        };
        assert!(f.tiles()[0].notes.is_empty());
    }

    #[test]
    fn what_cannot_print_is_refused() {
        let bad = |f: PrintFrame| f.check().unwrap_err();
        let d = PrintFrame::default;
        bad(PrintFrame { scale: 0.0, ..d() });
        bad(PrintFrame { columns: 0, ..d() });
        bad(PrintFrame {
            rows: MAX_TILES + 1,
            ..d()
        });
        bad(PrintFrame {
            margins: [100.0, 200.0, 0.0, 0.0],
            ..d()
        });
        bad(PrintFrame {
            margins: [-1.0, 0.0, 0.0, 0.0],
            ..d()
        });
        assert!(d().check().is_ok());
    }

    #[test]
    fn frames_are_named_shown_but_not_printed_and_survive_update() {
        let (mut doc, n, page, _) = board();
        let before = crate::graphics::elements(&doc, page).len();
        for _ in 0..2 {
            let (_, cs) = place(&doc, doc.get(n).unwrap(), PrintFrame::default()).unwrap();
            apply_raw(&mut doc, cs);
        }
        let names: Vec<String> = of_board(&doc, n).into_iter().map(|(_, f)| f.name).collect();
        assert_eq!(names, ["Print frame 1", "Print frame 2"]);
        let taken = PrintFrame {
            name: "Print frame 1".into(),
            ..PrintFrame::default()
        };
        assert!(place(&doc, doc.get(n).unwrap(), taken).is_err());
        update(&mut doc, n);
        assert_eq!(of_page(&doc, page).len(), 2);
        let layers = crate::layers::Layers::of(&doc);
        let mine: Vec<&Object> = crate::graphics::elements(&doc, page)
            .into_iter()
            .filter(|e| {
                crate::harness_board::source_of(e)
                    .and_then(|s| doc.get(s))
                    .is_some_and(|s| s.class == CLASS)
            })
            .collect();
        assert_eq!(mine.len(), 2);
        let general = layers.get(crate::layers::GRAPHICS).unwrap();
        assert!(
            mine.iter()
                .all(|e| !crate::format::Format::of(e, general).print)
        );
        // Not selectable: a click passes over it.
        let (id, mut f) = of_page(&doc, page)[0].clone();
        f.selectable = false;
        let cs = change(&doc, doc.get(n).unwrap(), id, f).unwrap();
        apply_raw(&mut doc, cs);
        let through = crate::graphics::elements(&doc, page)
            .into_iter()
            .filter(|e| !crate::harness_board_layers::reachable(&doc, e))
            .count();
        assert_eq!(through, 1);
        // Moved.
        let t = Transform::translate(pt(5.0, 6.0));
        let cs = transform(&doc, doc.get(n).unwrap(), id, &t).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(PrintFrame::of(doc.get(id).unwrap()).at, (5.0, 6.0));
        for (id, _) in of_page(&doc, page) {
            let cs = remove(&doc, doc.get(n).unwrap(), id).unwrap();
            apply_raw(&mut doc, cs);
        }
        assert_eq!(crate::graphics::elements(&doc, page).len(), before);
    }
}
