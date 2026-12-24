//! What a harness 2D document shows (T10.12, T14.24; ADR-0158, ADR-0283; spec HDOC-003,
//! HDOC-012 to HDOC-016, HDOC-018, HDOC-050): Update draws the layout of a nailboard or a
//! cable drawing as page elements, each tagged with the object it is of and its role, in the
//! look of the drawing's display configuration set. What the user added stays; what follows
//! a control point follows it.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::{ArcSpan, Dim, DimKind, Point, Shape, Transform, pt};

use crate::command::Change;
use crate::format::{Choice, LineType};
use crate::harness_board_move as hbm;
use crate::harness_cable_drawing as cd;
use crate::harness_display::{self as hdi, DisplaySet, Orientation};
use crate::harness_display_schema as schema;
use crate::harness_doc as hd;
use crate::harness_drawing_layout::{self as hl, Layout, Pin, Segment};
use crate::harness_nailboard::{self as nb, OF_KEY, PAGE_KEY, SIGNATURE_KEY, UPDATED_KEY};
use crate::harness_paths as hpa;
use crate::harness_protection as hpr;
use crate::harness_routing as hr;
use crate::harness_spot::Spot;
use crate::harness_window2d as hw;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::text::Alignment as TextAt;
use crate::value::{Lang, Value};

/// The dimension line's distance from what it measures, and between two levels, mm.
const DIM_OFFSET: f64 = 8.0;
const DIM_LEVEL: f64 = 7.0;
/// How far apart stacked decorations sit, as a multiple of their text size.
const LINE: f64 = 1.4;
/// The size of the texts the set has no setting for, the text layer's own, mm.
const NAME: f64 = 3.5;
/// Half the length of a gap's strokes, mm.
const GAP_STROKE: f64 = 4.0;
/// How far wires shown individually run apart before they meet, and their pitch, mm.
const FAN: f64 = 12.0;
const FAN_PITCH: f64 = 4.0;
/// A cable drawing's band width: schematic, whatever the true diameter.
const BAND: f64 = 4.0;
/// The box a connectable object without a 2D symbol gets on a cable drawing, mm.
const BOX: [f64; 2] = [14.0, 10.0];
/// The size of a part without a symbol of its own on a path, mm.
const MARK: f64 = 6.0;

/// The part stored in the project for placement `o`.
fn part_of<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
}

fn dec(o: &Object, key: &str) -> f64 {
    o.get(key)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
        .unwrap_or(0.0)
}

fn unit(d: Point) -> Point {
    let l = d.length();
    if l > 1e-9 {
        d * (1.0 / l)
    } else {
        pt(1.0, 0.0)
    }
}

fn across(d: Point) -> Point {
    pt(-d.y, d.x)
}

fn closed(points: Vec<Point>) -> Shape {
    Shape::Polyline {
        points,
        closed: true,
        bulges: Vec::new(),
    }
}

fn open(points: Vec<Point>) -> Shape {
    Shape::Polyline {
        points,
        closed: false,
        bulges: Vec::new(),
    }
}

/// The band `width` wide along `a` to `b`.
fn band(a: Point, b: Point, width: f64) -> Shape {
    let n = across(unit(b - a)) * (width / 2.0);
    closed(vec![a + n, b + n, b - n, a - n])
}

/// The page colour nearest to a 3D document's colour; one too light to read on paper is
/// drawn black.
pub(crate) fn page_color(text: &str) -> Option<i64> {
    let c = crate::connection_data::rgba(text)?;
    let rgb = [c[0], c[1], c[2]].map(|x| (x * 255.0).round() as u8);
    if rgb.iter().all(|x| *x > 225) {
        return Some(0);
    }
    Some(i64::from(crate::color::nearest_index(rgb)))
}

/// The surface protections of 3D documents `documents` on `l`, each with the segments it
/// covers there.
pub(crate) fn protections(
    doc: &Document,
    l: &Layout,
    documents: &[ObjectId],
) -> Vec<(ObjectId, Vec<usize>)> {
    documents
        .iter()
        .flat_map(|d| doc.children(*d))
        .filter(|o| o.class == hpr::CLASS)
        .filter_map(|o| {
            let covers = hpr::covers(o);
            let on: Vec<usize> = l
                .segments
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    covers
                        .iter()
                        .any(|c| c.organizer == s.source && c.index == s.index)
                })
                .map(|(k, _)| k)
                .collect();
            (!on.is_empty()).then_some((o.id, on))
        })
        .collect()
}

/// The text a label on a path shows: its part's with the variables resolved, else its name.
fn label_text(doc: &Document, o: &Object) -> String {
    let text = crate::harness_ties::label_text(doc, o);
    if text.trim().is_empty() {
        o.text(hd::NAME_KEY).to_string()
    } else {
        text
    }
}

/// The default drawing of part `o` on a path, about the origin with the path along x, as
/// HDOC-014's "show drawing".
fn default_mark(doc: &Document, o: &Object, set: &DisplaySet) -> Vec<Shape> {
    let rect = |w: f64, h: f64| Shape::rect(pt(-w / 2.0, -h / 2.0), pt(w / 2.0, h / 2.0));
    match hl::mark_kind(o) {
        "cable_tie" => {
            let w = part_of(doc, o)
                .map(|p| dec(p, crate::harness_special::TIE_WIDTH_KEY))
                .filter(|w| *w > 0.0)
                .unwrap_or(3.0);
            vec![
                rect(w, BAND + 6.0),
                Shape::rect(
                    pt(-w / 2.0 - 0.5, BAND / 2.0 + 3.0),
                    pt(w / 2.0 + 0.5, BAND / 2.0 + 5.0),
                ),
            ]
        }
        "clip" => vec![
            rect(MARK, BAND + 4.0),
            Shape::Circle {
                center: pt(0.0, -BAND / 2.0 - 4.0),
                radius: 2.0,
            },
        ],
        "label" => {
            let h = set.number("label.height").max(1.0);
            let w = 2.0 + crate::text::room(&label_text(doc, o), set.number("label.text_size"));
            vec![rect(w.max(h), h)]
        }
        "special" => vec![rect(MARK * 2.0, MARK)],
        _ => vec![rect(MARK, MARK)],
    }
}

/// What part `o` on a path is drawn as at `at`, the path running along `direction`: the
/// shapes of its 2D symbol and of its default drawing, either of them or both, as the set
/// says. One of the two is always drawn: with both off, or no symbol to show, it is the
/// drawing.
fn mark_shapes(
    doc: &Document,
    o: &Object,
    set: &DisplaySet,
    at: Point,
    direction: f64,
) -> [Vec<Shape>; 2] {
    let kind = hl::mark_kind(o);
    let has = |s: &str| kind == "part" || set.flag(&format!("{kind}.{s}"));
    let symbol = if has("symbol") {
        part_of(doc, o)
            .map(|p| hw::symbol_shapes(doc, p.id, hw::Use::Nailboard, at, direction))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    // A label's own flag carries its text, so it stays with a symbol beside it.
    let drawing = symbol.is_empty() || (kind != "part" && has("drawing") && kind == "label");
    let drawn = drawing.then(|| {
        let t = Transform::rotate(direction, pt(0.0, 0.0)).then(Transform::translate(at));
        default_mark(doc, o, set)
            .into_iter()
            .map(|s| s.transform(&t))
            .collect()
    });
    [symbol, drawn.unwrap_or_default()]
}

/// How long part `m` is along its path on the drawing, mm.
pub(crate) fn mark_width(doc: &Document, m: ObjectId, set: &DisplaySet) -> f64 {
    doc.get(m)
        .and_then(|o| {
            mark_shapes(doc, o, set, pt(0.0, 0.0), 0.0)
                .iter()
                .flatten()
                .map(Shape::bounds)
                .reduce(seized_geom::Rect::union)
        })
        .map_or(0.0, |r| r.max.x - r.min.x)
}

/// One drawing being made.
struct Draw<'a> {
    doc: &'a Document,
    board: &'a Object,
    page: ObjectId,
    cable: bool,
    set: DisplaySet,
    l: Layout,
    settings: &'a crate::settings::Settings,
    documents: Vec<ObjectId>,
    out: Vec<Change>,
    /// Where the notes at a node go: above the connectable object's symbol, then above each
    /// other.
    notes: BTreeMap<usize, Point>,
    /// How the texts of symbols show numbers.
    format: crate::value::DisplayFormat,
    /// The 2D pins of the symbols drawn so far.
    pins2d: Vec<Pin2d>,
}

/// A 2D pin drawn: of placed `object` its `pin`, in an additional `view` or its symbol.
struct Pin2d {
    object: ObjectId,
    pin: ObjectId,
    view: bool,
    at: Point,
}

/// A 2D window of a part and where it is placed.
type Placed<'a> = (&'a Object, Transform);

/// Between a symbol and its additional views, mm.
const VIEW_GAP: f64 = 5.0;

/// The placed objects whose symbols on `board` show no wire symbols (HDOC-029), by id.
pub const NO_WIRE_SYMBOLS_KEY: &str = "harness_drawing.no_wire_symbols";

pub fn without_wire_symbols(board: &Object) -> BTreeSet<ObjectId> {
    board
        .text(NO_WIRE_SYMBOLS_KEY)
        .split_whitespace()
        .filter_map(ObjectId::parse)
        .collect()
}

/// Whether the display configuration of `board` places wire symbols at all.
pub fn shows_wire_symbols(doc: &Document, board: &Object) -> bool {
    hdi::active(doc, board).flag("wire_symbol.place")
}

/// Whether what `board` draws as `role` can have wire symbols in it: on a nailboard the
/// symbols, on a cable drawing only their additional views.
pub fn holds_wire_symbols(board: &Object, role: &str) -> bool {
    if nb::is_cable_drawing(board) {
        role.ends_with(hdi::VIEW)
    } else {
        matches!(role, "symbol" | "special")
    }
}

/// Shows or hides the wire symbols in the symbols of `objects` on `board`.
pub fn show_wire_symbols(board: &Object, objects: &[ObjectId], show: bool) -> Change {
    let mut hidden = without_wire_symbols(board);
    for o in objects {
        if show {
            hidden.remove(o);
        } else {
            hidden.insert(*o);
        }
    }
    let text: Vec<String> = hidden.iter().map(ToString::to_string).collect();
    Change::set(board.id, NO_WIRE_SYMBOLS_KEY, Value::Text(text.join(" ")))
}

/// An object a decoration can stand beside: its kind, itself, where it is and half its size
/// along and across the sheet.
type Decorated = (&'static str, ObjectId, Point, [f64; 2]);

impl<'a> Draw<'a> {
    /// Adds element `c` of object `of` as `role`, in the set's look, `own` values over it.
    fn add(
        &mut self,
        c: Change,
        of: ObjectId,
        role: &str,
        own: impl IntoIterator<Item = (&'static str, Value)>,
    ) {
        self.out.push(hdi::tagged(c, of, role, &self.set, own));
    }

    fn shape(&mut self, s: Shape, of: ObjectId, role: &str) {
        self.shape_as(s, of, role, []);
    }

    fn shape_as(
        &mut self,
        s: Shape,
        of: ObjectId,
        role: &str,
        own: impl IntoIterator<Item = (&'static str, Value)>,
    ) {
        let (_, c) = crate::graphics::new_element(self.page, s);
        self.add(c, of, role, own);
    }

    fn text(
        &mut self,
        at: Point,
        text: &str,
        of: ObjectId,
        role: &str,
        own: impl IntoIterator<Item = (&'static str, Value)>,
    ) {
        let content = crate::text::neutral(text);
        let (_, c) = crate::text::new_text(self.page, at, [(crate::text::CONTENT_KEY, content)]);
        self.add(c, of, role, own);
    }

    /// What a formula reads that stands for `object`, whose part is `part`.
    fn env<'e>(
        &'e self,
        object: Option<&'e Object>,
        part: Option<&'e Object>,
    ) -> crate::formula::Env<'e> {
        formula_env(self.doc, self.board, object, part, &self.format)
    }

    /// `part`'s 2D window for `used`, its connecting point at `at` in `direction`.
    fn placed(
        &self,
        part: &Object,
        used: hw::Use,
        at: Point,
        direction: f64,
    ) -> Option<Placed<'a>> {
        hw::placed_window(self.doc, part.id, used, at, direction)
    }

    /// 2D window `placed` of `part`, standing for `object`, as `role`: its elements in the
    /// set's look, over that `own`, over that what the library gave them.
    fn symbol(
        &mut self,
        part: &Object,
        object: &Object,
        placed: Option<Placed<'a>>,
        role: &str,
        own: &[(&'static str, Value)],
    ) -> Option<seized_geom::Rect> {
        // A wire symbol's formulas read the wire's part, not the symbol's.
        let of = if role == "wire_symbol" {
            part_of(self.doc, object)
        } else {
            Some(part)
        };
        let env = self.env(Some(object), of);
        let (window, by) = placed?;
        let mut area: Option<seized_geom::Rect> = None;
        for (_, p) in hw::drawing(self.doc, window, self.page, &by, &env) {
            if let Some(s) = crate::graphics::shape_of(&p) {
                area = Some(area.map_or(s.bounds(), |r| r.union(s.bounds())));
            }
            let own = own.iter().cloned();
            let c = hdi::tagged(Change::Insert(p.clone()), object.id, role, &self.set, own);
            let Change::Insert(mut o) = c else { continue };
            for (k, slot, v) in p.props.iter() {
                o.props.insert_raw(k, slot, v.clone());
            }
            // Drawn again on Update, the text needs no formula of its own.
            o.props.remove(crate::formula::FORMULA_KEY, 0);
            self.out.push(Change::Insert(o));
        }
        area
    }

    /// How much is drawn so far: the elements and the 2D pins.
    fn drawn(&self) -> (usize, usize) {
        (self.out.len(), self.pins2d.len())
    }

    /// Moves what is drawn since `first` (a [`Self::drawn`]) by `by`: how the user placed it
    /// by hand is kept in `moved`.
    fn move_since(&mut self, first: (usize, usize), by: &Transform, moved: Option<Value>) {
        if *by == Transform::IDENTITY && moved.is_none() {
            return;
        }
        let layers = crate::layers::Layers::of(self.doc);
        for c in &mut self.out[first.0..] {
            let Change::Insert(o) = c else { continue };
            let Some(s) = crate::graphics::shape_of(o).map(|s| s.transform(by)) else {
                continue;
            };
            for (k, v) in crate::text::transform_props(o, layers.of_element(o), by) {
                o.props.insert_raw(k, 0, v);
            }
            o.props
                .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(s));
            if let Some(v) = &moved {
                o.props.insert_raw(hbm::MOVED_KEY, 0, v.clone());
            }
        }
        for p in &mut self.pins2d[first.1..] {
            p.at = by.apply(p.at);
        }
    }

    /// The 2D pins of `object`'s symbol (HPRT-041), in their own colours.
    fn symbol_pins(&mut self, object: &Object, placed: Option<Placed<'a>>, role: &str) {
        let Some(placed) = placed else { return };
        for (pin, o, at) in crate::harness_points2d::placed_pins(self.doc, &placed) {
            let own = page_color(o.text(crate::harness_points2d::COLOR_KEY))
                .map(|c| (crate::format::COLOR_KEY, Value::Int(c)));
            let s = crate::harness_points2d::pin_shape(o, at);
            self.shape_as(s, object.id, role, own);
            self.pins2d.push(Pin2d {
                object: object.id,
                pin,
                view: role.ends_with(hdi::VIEW),
                at,
            });
        }
    }

    /// A dimension showing `value` mm, whatever the drawn distance.
    fn dimension(&mut self, a: Point, b: Point, offset: f64, value: f64, of: ObjectId, role: &str) {
        let dim = Dim {
            kind: DimKind::Aligned,
            chain: Default::default(),
            points: vec![a, b],
            angle: (b.y - a.y).atan2(b.x - a.x).to_degrees(),
            offset,
            radius: 0.0,
            value_at: None,
        };
        let text = shown_length(&self.set, value);
        let (_, c) = crate::dimension::new_dimension(self.page, dim, self.settings);
        self.add(
            c,
            of,
            role,
            [
                (crate::dimension::AUTOMATIC_KEY, Value::Bool(false)),
                (crate::dimension::MANUAL_KEY, Value::Text(text)),
            ],
        );
    }

    /// The colour path or protection `o` has in the 3D document, when the set applies it.
    fn own_color(&self, kind: &str, o: &Object) -> Option<(&'static str, Value)> {
        if !self.set.flag(&format!("{kind}.apply_color")) {
            return None;
        }
        let text = Some(o.text(hpa::COLOR_KEY).to_string())
            .filter(|t| !t.is_empty())
            .or_else(|| {
                let (part, variant) = if o.class == hpr::CLASS {
                    (hpr::PART_KEY, hpr::VARIANT_KEY)
                } else {
                    (hpa::PART_KEY, hpa::VARIANT_KEY)
                };
                crate::part_reference::stored(self.doc, o.text(part), o.text(variant))
                    .map(|p| p.text(crate::harness_special::COLOR_KEY).to_string())
            })?;
        Some((crate::format::COLOR_KEY, Value::Int(page_color(&text)?)))
    }

    /// The hatch of `o`: the one it has on this drawing (HDOC-045), else the set's own for
    /// its kind, else the object's.
    fn hatch(&self, kind: &str, o: &Object) -> Option<crate::harness_style::Hatch> {
        use crate::harness_style as hs;
        if let Some(here) = hs::on_drawing(self.doc, self.board.id, o.id) {
            return hs::hatch_of(self.doc, here);
        }
        let name = self.set.text(&format!("{kind}.hatch"));
        hs::find(self.doc, hs::HATCH_CLASS, &name)
            .and_then(hs::hatch)
            .or_else(|| hs::hatch_of(self.doc, o))
    }

    /// The width a bundle or cable is drawn with: its true one on a nailboard, as much
    /// larger as its part is.
    fn width(&self, o: &Object, scale: f64) -> f64 {
        if self.cable {
            BAND
        } else {
            hr::outside(self.doc, o).max(0.5) * scale
        }
    }

    /// Where a shrunk way's gap is drawn: the segment it breaks, and the gap's two ends.
    fn gap_at(&self, a: usize, b: usize, gap: f64) -> Option<(usize, [Point; 2])> {
        let (_, way) = self.l.way(a, b)?;
        let drawn = |k: usize| {
            let r = self.l.run(&self.l.segments[k]);
            (r[r.len() - 1] - r[r.len() - 2]).length()
        };
        let k = way
            .windows(2)
            .filter_map(|w| {
                self.l
                    .segments
                    .iter()
                    .position(|s| (s.a, s.b) == (w[0], w[1]) || (s.b, s.a) == (w[0], w[1]))
            })
            .max_by(|x, y| drawn(*x).total_cmp(&drawn(*y)))?;
        let r = self.l.run(&self.l.segments[k]);
        let (p, q) = (r[r.len() - 2], r[r.len() - 1]);
        let half = unit(q - p) * (gap.min((q - p).length()) / 2.0);
        let mid = p.mid(q);
        Some((k, [mid - half, mid + half]))
    }

    /// The points inside a shrunk stretch: the gap hides them (HDOC-046).
    fn inside_gaps(&self) -> BTreeSet<usize> {
        self.l
            .gaps
            .iter()
            .filter(|(.., s, _)| s.shrinking > 0.0)
            .filter_map(|(a, b, ..)| self.l.way(*a, *b))
            .flat_map(|(_, w)| w[1..w.len() - 1].to_vec())
            .collect()
    }

    /// Bundles, cables, wires: their centre lines, hatches and rounded bends.
    fn paths(&mut self) {
        let undersized: BTreeSet<usize> = if crate::harness_board_segments::checking(self.board) {
            crate::harness_board_segments::undersized(self.doc, self.board)
                .iter()
                .filter_map(|cp| self.l.node_of(*cp))
                .collect()
        } else {
            BTreeSet::new()
        };
        let gaps: BTreeMap<usize, [Point; 2]> = self
            .l
            .gaps
            .iter()
            .filter(|(.., s, _)| s.shrinking > 0.0)
            .filter_map(|(a, b, s, _)| self.gap_at(*a, *b, s.gap))
            .collect();
        for (k, s) in self.l.segments.clone().iter().enumerate() {
            let Some(o) = self.doc.get(s.source) else {
                continue;
            };
            let kind = path_kind(o);
            let mut own: Vec<(&'static str, Value)> = self.own_color(kind, o).into_iter().collect();
            // HDOC-038: with the check on, segments at an undersized bend red and dashed.
            if undersized.contains(&s.a) || undersized.contains(&s.b) {
                use crate::harness_board_segments as bs;
                own = vec![
                    (crate::format::COLOR_KEY, Value::Int(bs::CHECK_COLOR)),
                    (
                        crate::format::LINE_TYPE_KEY,
                        Value::Int(bs::CHECK_LINE_TYPE),
                    ),
                ];
            }
            let run = self.l.run(s);
            if self.fanned(s, &run) {
                continue;
            }
            for w in run.windows(2) {
                let last = w[1] == run[run.len() - 1];
                let pieces = match gaps.get(&k).filter(|_| last) {
                    Some(g) => vec![[w[0], g[0]], [g[1], w[1]]],
                    None => vec![[w[0], w[1]]],
                };
                for [a, b] in pieces {
                    self.shape_as(Shape::Line { a, b }, s.source, kind, own.clone());
                    if kind != "wire" {
                        self.body(o, kind, [a, b], self.l.scale_at(s.a), &own);
                    }
                }
            }
        }
        for (n, (r, t)) in self.l.bends.clone() {
            let at: Vec<Segment> = self
                .l
                .segments
                .iter()
                .filter(|s| s.a == n || s.b == n)
                .cloned()
                .collect();
            let [s, other] = &at[..] else { continue };
            let p = self.l.point(n);
            let away = |s: &Segment| unit(self.l.point(if s.a == n { s.b } else { s.a }) - p);
            let (d, e) = (away(s), away(other));
            let half = ((d.x * e.x + d.y * e.y).clamp(-1.0, 1.0).acos()) / 2.0;
            let center = p + unit(d + e) * (r / half.sin().max(1e-9));
            let angle = |q: Point| (q.y - center.y).atan2(q.x - center.x).to_degrees();
            let (from, to) = (angle(p + d * t), angle(p + e * t));
            let sweep = (to - from + 540.0).rem_euclid(360.0) - 180.0;
            let kind = self.doc.get(s.source).map_or("bundle", path_kind);
            let color = self.doc.get(s.source).and_then(|o| self.own_color(kind, o));
            self.shape_as(
                Shape::Arc(ArcSpan {
                    center,
                    radius: r,
                    start: from,
                    sweep,
                }),
                s.source,
                kind,
                color,
            );
        }
    }

    /// A cable drawing's wires shown individually (HDOC-014): each its own line in its own
    /// colour to its own place on the connectable object. Whether segment `s` is such.
    fn fanned(&mut self, s: &Segment, run: &[Point]) -> bool {
        if !self.cable || self.set.text("connectable.wires") == schema::WIRES[0] {
            return false;
        }
        let at = |n: usize| -> Vec<ObjectId> {
            self.l
                .pins
                .iter()
                .filter(|p| p.node == n)
                .map(|p| p.wire)
                .collect()
        };
        let (a, b) = (at(s.a), at(s.b));
        let wires = if a.is_empty() { b.clone() } else { a.clone() };
        if wires.is_empty() {
            return false;
        }
        let (p, q) = (run[run.len() - 2], run[run.len() - 1]);
        let (d, n) = (unit(q - p), across(unit(q - p)));
        let reach = ((q - p).length() / 3.0).min(FAN);
        for w in &wires {
            let off = |end: &[ObjectId]| {
                end.iter()
                    .position(|x| x == w)
                    .map(|k| n * fan_offset(k, end.len()))
            };
            let mut points: Vec<Point> = run[..run.len() - 1].to_vec();
            if let Some(o) = off(&a) {
                points.pop();
                points.extend([p + o, p + o + d * reach]);
            }
            match off(&b) {
                Some(o) => points.extend([q + o - d * reach, q + o]),
                None => points.push(q),
            }
            let color = self.doc.get(*w).and_then(|o| self.own_color("wire", o));
            self.shape_as(open(points), *w, "wire", color);
        }
        true
    }

    /// The body of bundle or cable `o` along `a` to `b`: its hatch, and on a cable drawing
    /// the cable's insulation, shield and twist (HDOC-014).
    fn body(
        &mut self,
        o: &Object,
        kind: &str,
        [a, b]: [Point; 2],
        scale: f64,
        own: &[(&'static str, Value)],
    ) {
        let width = self.width(o, scale);
        if let Some(h) = self.hatch(kind, o) {
            self.hatched(&h, a, b, width, o.id, kind, own);
        }
        if !self.cable || kind != "cable" {
            return;
        }
        let nodes = self.cable_nodes(o);
        use crate::harness_cable::Node;
        if nodes.contains(&Node::Insulator) && self.set.flag("cable.insulation") {
            self.shape_as(band(a, b, width), o.id, kind, own.to_vec());
        }
        if nodes.contains(&Node::Shield) && self.set.flag("cable.shield") {
            let mut own = own.to_vec();
            own.push((
                crate::format::LINE_TYPE_KEY,
                Value::Int(LineType::Dashed.code()),
            ));
            self.shape_as(band(a, b, width * 0.7), o.id, kind, own);
        }
        if nodes.contains(&Node::Twisted) && self.set.flag("cable.twist") {
            let (d, len) = (unit(b - a), (b - a).length());
            let n = across(d) * (width * 0.3);
            let count = (len / width).floor().max(1.0) as usize;
            let points = (0..=count)
                .map(|k| {
                    let side = if k % 2 == 0 { n } else { n * -1.0 };
                    a + d * (len * k as f64 / count as f64) + side
                })
                .collect();
            self.shape_as(open(points), o.id, kind, own.to_vec());
        }
    }

    /// The kinds of component in cable `o`'s part, at any depth.
    fn cable_nodes(&self, o: &Object) -> Vec<crate::harness_cable::Node> {
        let mut out = Vec::new();
        let mut stack: Vec<ObjectId> = crate::part_reference::stored(
            self.doc,
            o.text(hpa::PART_KEY),
            o.text(hpa::VARIANT_KEY),
        )
        .map(|p| p.id)
        .into_iter()
        .collect();
        while let Some(id) = stack.pop() {
            for c in crate::harness_cable::children(self.doc, id) {
                out.extend(crate::harness_cable::node_kind(c));
                stack.push(c.id);
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn hatched(
        &mut self,
        h: &crate::harness_style::Hatch,
        a: Point,
        b: Point,
        width: f64,
        of: ObjectId,
        role: &str,
        own: &[(&'static str, Value)],
    ) {
        for (s, thickness) in crate::harness_style::hatch_shapes(h, a, b, width) {
            let mut own = own.to_vec();
            if thickness > 0.0 {
                own.push((crate::graphics::LINE_THICKNESS_KEY, Value::Coord(thickness)));
            }
            self.shape_as(s, of, role, own);
        }
    }

    /// Surface protections: a band round what they cover, with their hatch.
    fn protections(&mut self) {
        for (p, on) in protections(self.doc, &self.l, &self.documents) {
            let Some(o) = self.doc.get(p) else { continue };
            let own: Vec<_> = self.own_color("protection", o).into_iter().collect();
            let hatch = self.hatch("protection", o);
            for k in on {
                let s = self.l.segments[k].clone();
                let width = self
                    .doc
                    .get(s.source)
                    .map_or(BAND, |b| self.width(b, self.l.scale_at(s.a)))
                    + 2.0;
                let r = self.l.run(&s);
                let (a, b) = (r[r.len() - 2], r[r.len() - 1]);
                self.shape_as(band(a, b, width), p, "protection", own.clone());
                if let Some(h) = &hatch {
                    self.hatched(h, a, b, width, p, "protection", &own);
                }
            }
        }
    }

    /// Each gap as two strokes across its segment, with its label (HDOC-046).
    fn gaps(&mut self) {
        for (a, b, s, drawn) in self.l.gaps.clone() {
            // A stretch drawn longer has no gap.
            if s.shrinking < 0.0 {
                continue;
            }
            let Some((_, ends)) = self.gap_at(a, b, s.gap) else {
                continue;
            };
            let n = across(unit(self.l.point(b) - self.l.point(a)));
            for c in ends {
                let stroke = Shape::Line {
                    a: c - n * GAP_STROKE,
                    b: c + n * GAP_STROKE,
                };
                self.shape(stroke, self.board.id, "gap");
            }
            if let Some(text) = s.label.text(&s, drawn) {
                let at = ends[0].mid(ends[1]) + n * (GAP_STROKE + 2.0);
                self.text(at, &text, self.board.id, "gap", []);
            }
        }
    }

    /// Control points (HDOC-012). Not shown, one is drawn with no size rather than left out:
    /// what is bound to it reads its place, and the user's own Hide stays the user's.
    fn points(&mut self) {
        let size = match self.set.number("control_point.size") {
            _ if !self.set.flag("control_point.show") => 0.0,
            r => r,
        };
        let inside = self.inside_gaps();
        // One circle for each control point; where only paths end, one for the place. It
        // names every point there, so whichever is asked for is found.
        let mut nodes: BTreeMap<usize, Vec<Spot>> = BTreeMap::new();
        for (n, _) in &self.l.points {
            nodes.entry(*n).or_insert_with(|| self.l.spots(*n));
        }
        for (n, spots) in nodes {
            let names = |first: Spot| {
                let rest = spots.iter().filter(|s| **s != first);
                let all: Vec<String> = [first]
                    .iter()
                    .chain(rest)
                    .map(ToString::to_string)
                    .collect();
                all.join(" ")
            };
            let pin = self.l.pins.iter().any(|p| p.node == n);
            let center = self.l.point(n);
            let own = spots.iter().filter(|s| matches!(s, Spot::At(_)));
            let drawn: Vec<Spot> = match own.copied().collect::<Vec<_>>() {
                v if v.is_empty() => vec![spots[0]],
                v => v,
            };
            for s in drawn {
                let mark = self.l.marks.iter().any(|(m, _)| *m == s.id());
                let end = matches!(s, Spot::End(..));
                let radius =
                    if mark || inside.contains(&n) || (self.cable && self.inner(n)) || (end && pin)
                    {
                        0.0
                    } else {
                        size
                    };
                let named = Value::Text(names(s));
                self.shape_as(
                    Shape::Circle { center, radius },
                    s.id(),
                    "control_point",
                    [(crate::harness_board_bound::SPOTS_KEY, named)],
                );
            }
        }
    }

    /// Whether node `n` lies inside one path with nothing branching off: a cable drawing
    /// shows only the ends of its components.
    fn inner(&self, n: usize) -> bool {
        let at: Vec<&Segment> = self
            .l
            .segments
            .iter()
            .filter(|s| s.a == n || s.b == n)
            .collect();
        matches!(at[..], [s, t] if s.source == t.source)
    }

    /// What pin note `kind` says of wire end `p`.
    fn note(&self, p: &Pin, kind: &str) -> String {
        note(self.doc, p, kind)
    }

    /// Wire ends (HDOC-012, HDOC-013).
    fn pins(&mut self) {
        let radius = self.set.number("pin.size");
        let size = self.set.number("pin.text_size");
        let kind = self.set.text("pin.note");
        let fanned = self.cable && self.set.text("connectable.wires") != schema::WIRES[0];
        let fans = crate::harness_board_fans::nodes(self.doc, self.board.id, &self.l);
        let mut circles: Vec<usize> = Vec::new();
        for p in self.l.pins.clone() {
            let at = self.l.point(p.node);
            if fanned {
                // Each wire has its pin and its note on its own line.
                let here: Vec<&Pin> = self.l.pins.iter().filter(|x| x.node == p.node).collect();
                let k = here.iter().position(|x| **x == p).unwrap_or(0);
                let (_, back) = self.back(p.node);
                let own = at - across(back) * fan_offset(k, here.len());
                let r = radius.min(FAN_PITCH / 3.0);
                let circle = Shape::Circle {
                    center: own,
                    radius: r,
                };
                self.shape(circle, p.wire, "pin");
                self.terminal(&p, own);
                let text = self.note(&p, &kind);
                if self.set.flag("pin.notes") && !text.is_empty() {
                    let small = size.min(FAN_PITCH * 0.7);
                    let (x, side) = if back.x > 0.0 {
                        (r + 1.0, TextAt::LowerLeft)
                    } else {
                        (-r - 1.0, TextAt::LowerRight)
                    };
                    let to = own + pt(x, 0.4);
                    let own = [
                        (crate::text::SIZE_KEY, Value::Coord(small)),
                        (crate::text::ALIGNMENT_KEY, Value::Int(side.code())),
                    ];
                    self.text(to, &text, p.wire, "pin_label", own);
                }
                continue;
            }
            // Several wires in one place are one pin mark with several notes.
            if !circles.contains(&p.node) {
                circles.push(p.node);
                self.shape(Shape::Circle { center: at, radius }, self.board.id, "pin");
            }
            self.terminal(&p, at);
            // A fan point has its own notes.
            if !self.set.flag("pin.notes") || fans.contains(&p.node) {
                continue;
            }
            let text = self.note(&p, &kind);
            if text.is_empty() {
                continue;
            }
            let next = self
                .notes
                .entry(p.node)
                .or_insert(at + pt(radius + 1.0, radius + 1.0));
            let to = *next;
            next.y += size * LINE;
            self.text(to, &text, self.board.id, "pin_label", []);
        }
    }

    /// The 2D symbol of the wire terminal at wire end `p`: on a nailboard as its settings
    /// say (HDOC-013), in a cable drawing where the terminal belongs to a cable unit and the
    /// object it goes in does not (HWS-018).
    fn terminal(&mut self, p: &Pin, at: Point) {
        use crate::harness_attached as ha;
        if !self.cable && !self.set.flag("pin.show_terminal") {
            return;
        }
        let shown = |d: ObjectId, o: &Object| {
            let unit = |id| crate::harness_cable_units::unit_of(self.doc, d, id);
            !self.cable || unit(o.id).is_some_and(|u| p.placement.and_then(unit) != Some(u))
        };
        let side = match p.side {
            hpa::EndSide::A => "a",
            hpa::EndSide::B => "b",
        };
        let key = p.wire.to_string();
        let part = self.documents.iter().find_map(|d| {
            ha::all(self.doc, *d)
                .into_iter()
                .find(|o| {
                    ha::Kind::of(o) == Some(ha::Kind::Terminal)
                        && o.text(ha::WIRE_KEY) == key
                        && o.text(ha::SIDE_KEY) == side
                        && shown(*d, o)
                })
                .and_then(|o| {
                    crate::part_reference::stored(
                        self.doc,
                        o.text(ha::PART_KEY),
                        o.text(ha::VARIANT_KEY),
                    )
                })
        });
        if let Some(part) = part {
            let dir = self.l.direction(p.node);
            if let Some(wire) = self.doc.get(p.wire) {
                let placed = self.placed(part, hw::Use::Nailboard, at, dir);
                self.symbol(part, wire, placed, "pin", &[]);
            }
        }
    }

    /// Each connectable object's 2D symbol, its connecting point on the longest wire's end,
    /// turned to the direction that wire comes in (HPRT-042, HPRT-044). A cable drawing shows
    /// a box for one without a symbol, and the name.
    fn symbols(&mut self) {
        let place = self.set.flag("connectable_symbol.place");
        for end in self.l.symbols.clone() {
            let (pl, n, _) = end;
            let Some(o) = self.doc.get(pl) else { continue };
            let at = self.l.point(n);
            let moved = hbm::moved_of(self.doc, self.page, pl, "symbol");
            let first = self.drawn();
            let mut bounds: Option<seized_geom::Rect> = None;
            for p in symbol_places(self.doc, self.cable, &self.l, end) {
                let area = match p.part.and_then(|id| self.doc.get(id)) {
                    _ if p.boxed => {
                        let area = p.shapes.iter().map(Shape::bounds).next();
                        for s in p.shapes {
                            self.shape(s, pl, "symbol");
                        }
                        area
                    }
                    Some(part) if place => {
                        let placed = self.placed(part, p.used, p.at, p.direction);
                        let area = self.symbol(part, o, placed, "symbol", &[]);
                        if self.set.flag("connectable_symbol.pins") {
                            self.symbol_pins(o, placed, "symbol");
                        }
                        area
                    }
                    _ => None,
                };
                bounds = match (bounds, area) {
                    (Some(a), Some(b)) => Some(a.union(b)),
                    (a, b) => a.or(b),
                };
            }
            if let Some(t) = moved {
                let by = hbm::about(&t, at);
                self.move_since(first, &by, Some(hbm::moved_value(&t, at)));
                // The box round the four corners, a turned symbol's included.
                bounds = bounds.map(|r| Shape::rect(r.min, r.max).transform(&by).bounds());
            }
            let Some(r) = bounds else { continue };
            self.views(o, "connectable_symbol", at, r);
            let mut above = pt(r.min.x, r.max.y + 1.5);
            if self.cable && self.set.flag("connectable.name") {
                self.text(above, o.text(hd::NAME_KEY), pl, "name", []);
                above.y += NAME * LINE;
            }
            self.notes.insert(n, above);
        }
    }

    /// Ties, clips, labels and special components on the paths (HDOC-013, HDOC-014).
    fn marks(&mut self) {
        for (m, n) in self.l.marks.clone() {
            let Some(o) = self.doc.get(m) else { continue };
            let kind = hl::mark_kind(o);
            if kind != "part" && !self.set.flag(&format!("{kind}.place")) {
                continue;
            }
            let (at, dir) = (self.l.point(n), self.l.direction(n));
            // Its text is in its frame: they move as one, however either was taken hold of.
            let moved = hbm::moved_of(self.doc, self.page, m, kind);
            let by = moved.map_or(Transform::IDENTITY, |t| hbm::about(&t, at));
            let by = Transform::scale(self.l.scale_at(n), at).then(by);
            let keep = moved.map(|t| hbm::moved_value(&t, at));
            let first = self.drawn();
            let [symbol, drawing] = mark_shapes(self.doc, o, &self.set, at, dir);
            if let Some(p) = part_of(self.doc, o).filter(|_| !symbol.is_empty()) {
                let placed = self.placed(p, hw::Use::Nailboard, at, dir);
                self.symbol(p, o, placed, kind, &[]);
                if kind == "special" && self.set.flag("special.pins") {
                    self.symbol_pins(o, placed, kind);
                }
            }
            for s in drawing {
                self.shape(s, m, kind);
            }
            self.move_since(first, &by, keep.clone());
            if kind != "part" {
                let r = self.bounds_since(first.0);
                self.views(
                    o,
                    kind,
                    at,
                    r.unwrap_or(seized_geom::Rect::from_corners(at, at)),
                );
            }
            let keep = keep.map(|v| (hbm::MOVED_KEY, v));
            if kind == "label" {
                let text = label_text(self.doc, o);
                let middle = Value::Int(TextAt::MiddleCentre.code());
                let mut own = vec![(crate::text::ALIGNMENT_KEY, middle)];
                // The text runs with its label unless the set turns it.
                let turned = self.set.number("label.text_angle");
                let angle = if turned == 0.0 { dir } else { turned };
                let angle = by.angle_of(angle);
                // Never upside down.
                let angle = if angle.to_radians().cos() < -1e-9 {
                    angle + 180.0
                } else {
                    angle
                };
                if angle.rem_euclid(360.0) != 0.0 {
                    own.push((crate::text::ANGLE_KEY, Value::Dec(angle.rem_euclid(360.0))));
                }
                let k = by.scale_factor();
                if (k - 1.0).abs() > 1e-9 {
                    let size = self.set.number("label.text_size") * k;
                    own.push((crate::text::SIZE_KEY, Value::Coord(size)));
                }
                own.extend(keep);
                self.text(by.apply(at), &text, m, "label", own);
            }
        }
    }

    /// What was drawn since `first` covers.
    fn bounds_since(&self, first: usize) -> Option<seized_geom::Rect> {
        self.out[first..]
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) => crate::graphics::shape_of(o).map(Shape::bounds),
                _ => None,
            })
            .reduce(seized_geom::Rect::union)
    }

    /// A cable drawing's additional views of `o`, which stands at `at` and covers `r`
    /// (HDOC-014): the 2D windows of its part that are no side's default, upright in a row
    /// below it, or where the user moved them.
    fn views(&mut self, o: &Object, kind: &str, at: Point, r: seized_geom::Rect) {
        if !self.cable || !self.set.flag(&format!("{kind}.views")) {
            return;
        }
        let Some(part) = part_of(self.doc, o) else {
            return;
        };
        let role = format!("{kind}{}", hdi::VIEW);
        let moved = hbm::moved_of(self.doc, self.page, o.id, &role);
        let by = moved.map_or(Transform::IDENTITY, |t| hbm::about(&t, at));
        let own: Vec<(&'static str, Value)> = moved
            .map(|t| (hbm::MOVED_KEY, hbm::moved_value(&t, at)))
            .into_iter()
            .collect();
        let mut corner = pt(r.min.x, r.min.y - VIEW_GAP);
        for w in hw::windows(self.doc, part.id) {
            let sides = hw::defaults_of(self.doc, w.id);
            if sides.iter().any(|u| *u != hw::Use::Nailboard) {
                continue;
            }
            let Some(b) = crate::graphics::elements(self.doc, w.id)
                .into_iter()
                .filter_map(crate::graphics::shape_of)
                .map(Shape::bounds)
                .reduce(seized_geom::Rect::union)
            else {
                continue;
            };
            let to = Transform::translate(corner - pt(b.min.x, b.max.y)).then(by);
            corner.x += b.width() + VIEW_GAP;
            self.symbol(part, o, Some((w, to)), &role, &own);
            let first = self.out.len();
            self.symbol_pins(o, Some((w, to)), &role);
            for c in &mut self.out[first..] {
                let Change::Insert(p) = c else { continue };
                for (k, v) in &own {
                    p.props.insert_raw(k, 0, v.clone());
                }
            }
        }
    }

    /// Loops beside their control point (HDOC-012).
    fn loops(&mut self) {
        if !self.set.flag("loop.place") {
            return;
        }
        use crate::harness_loops as lo;
        let loops: Vec<&Object> = self
            .documents
            .iter()
            .flat_map(|d| self.doc.children(*d))
            .filter(|o| o.class == lo::CLASS)
            .collect();
        for o in loops {
            let Some(at) = ObjectId::parse(o.text(lo::AT_KEY))
                .and_then(|cp| self.l.node_of(cp))
                .map(|n| self.l.point(n))
            else {
                continue;
            };
            let d = if self.cable {
                self.set.number("loop.diameter")
            } else {
                dec(o, lo::DIAMETER_KEY)
            };
            let up = if self.set.text("loop.position") == "Below" {
                -1.0
            } else {
                1.0
            };
            let center = at + pt(0.0, up * d / 2.0);
            self.shape(
                Shape::Circle {
                    center,
                    radius: d / 2.0,
                },
                o.id,
                "loop",
            );
        }
    }

    /// Coatings on wire ends (HDOC-014): a filled stretch of the wire.
    fn coatings(&mut self) {
        if !self.cable || !self.set.flag("coating.place") {
            return;
        }
        for p in self.l.pins.clone() {
            let Some((length, _)) = self
                .doc
                .get(p.wire)
                .and_then(|w| crate::harness_connections::coating(w, p.side))
            else {
                continue;
            };
            let length = match self.set.number("coating.length") {
                x if x > 0.0 => x,
                _ => length,
            };
            let (at, back) = self.back(p.node);
            let end = at + back * length;
            self.shape(
                band(at, end, self.set.number("coating.width")),
                p.wire,
                "coating",
            );
        }
    }

    /// Node `n` and the direction back along the drawing from it.
    fn back(&self, n: usize) -> (Point, Point) {
        let r = self.l.direction(n).to_radians();
        (self.l.point(n), pt(-r.cos(), -r.sin()))
    }

    /// Shrink tubing overlaps at connectable objects (HDOC-014): the outer one continuous,
    /// the inner one dashed, both from the object's edge along the wires; a negative inner
    /// overlap in the set is the 3D document's.
    fn shrinks(&mut self) {
        if !self.cable || !self.set.flag("shrink.place") {
            return;
        }
        let all: Vec<&Object> = self
            .documents
            .iter()
            .flat_map(|d| self.doc.children(*d))
            .filter(|o| o.class == hpr::SHRINK_CLASS)
            .collect();
        for o in all {
            let Some((_, n, _)) = ObjectId::parse(o.text(hpr::HOST_KEY))
                .and_then(|h| self.l.symbols.iter().find(|(p, ..)| *p == h).copied())
            else {
                continue;
            };
            let (inner, outer) = hpr::drawn_overlaps(o);
            let or_own = |key: &str, own: f64| match self.set.number(key) {
                x if x >= 0.0 => x,
                _ => own,
            };
            let (inner, outer) = (or_own("shrink.inner", inner), or_own("shrink.outer", outer));
            let (at, back) = self.back(n);
            if outer > 0.0 {
                self.shape(band(at, at + back * outer, BAND * 2.0), o.id, "shrink");
            }
            if inner > 0.0 && self.set.flag("shrink.show_inner") {
                let dashed = Value::Int(LineType::Dashed.code());
                self.shape_as(
                    band(at, at - back * inner, BAND * 1.6),
                    o.id,
                    "shrink",
                    [(crate::format::LINE_TYPE_KEY, dashed)],
                );
            }
        }
    }

    /// Where the tag and the decorations of a bundle, cable, wire or protection stand: the
    /// middle of its longest drawn segment.
    fn middle(&self, segments: &[usize]) -> Option<Point> {
        segments
            .iter()
            .map(|k| {
                let r = self.l.run(&self.l.segments[*k]);
                (r[r.len() - 2], r[r.len() - 1])
            })
            .max_by(|x, y| (x.1 - x.0).length().total_cmp(&(y.1 - y.0).length()))
            .map(|(a, b)| a.mid(b))
    }

    /// The paths and protections drawn, with their kind and segments.
    fn carriers(&self) -> Vec<(&'static str, ObjectId, Vec<usize>)> {
        let mut of: BTreeMap<ObjectId, Vec<usize>> = BTreeMap::new();
        for (k, s) in self.l.segments.iter().enumerate() {
            of.entry(s.source).or_default().push(k);
        }
        let mut out: Vec<_> = of
            .into_iter()
            .filter_map(|(o, on)| Some((path_kind(self.doc.get(o)?), o, on)))
            .collect();
        out.extend(
            protections(self.doc, &self.l, &self.documents)
                .into_iter()
                .map(|(p, on)| ("protection", p, on)),
        );
        out
    }

    /// The tags of bundles, cables and protections (HDOC-013): the name at the end of a
    /// leader.
    fn tags(&mut self) {
        let mut taken: Vec<Point> = Vec::new();
        for (kind, o, on) in self.carriers() {
            if kind == "wire" || !self.set.flag(&format!("{kind}.place")) {
                continue;
            }
            let (Some(at), Some(name)) = (
                self.middle(&on),
                self.doc.get(o).map(|o| o.text(hd::NAME_KEY).to_string()),
            ) else {
                continue;
            };
            // A protection on a whole bundle has its middle: its tag leans the other way.
            let lean = taken.iter().filter(|t| t.approx_eq(at)).count() % 2 == 1;
            taken.push(at);
            let angle = self.set.number(&format!("{kind}.leader_angle"));
            let a = if lean { 180.0 - angle } else { angle }.to_radians();
            let to = at + pt(a.cos(), a.sin()) * self.set.number(&format!("{kind}.distance"));
            let role = format!("{kind}_tag");
            // Moved by hand, the text takes the end of its leader along.
            let moved = hbm::moved_of(self.doc, self.page, o, &role);
            let keep = moved.map(|t| (hbm::MOVED_KEY, hbm::moved_value(&t, to)));
            let to = moved.map_or(to, |t| hbm::about(&t, to).apply(to));
            if self.set.flag(&format!("{kind}.show_leader")) {
                self.shape_as(Shape::Line { a: at, b: to }, o, &role, keep.clone());
            }
            let (x, side) = if to.x < at.x {
                (-1.0, TextAt::LowerRight)
            } else {
                (1.0, TextAt::LowerLeft)
            };
            let side = (crate::text::ALIGNMENT_KEY, Value::Int(side.code()));
            self.text(
                to + pt(x, 0.0),
                &name,
                o,
                &role,
                [side].into_iter().chain(keep),
            );
        }
    }

    /// The configuration's wire symbol for every wire (HDOC-013, HPRT-039): in each 2D pin it
    /// connects to, once where several wires share one; on the middle of a wire outside
    /// bundles whose pins are not shown.
    fn wire_symbols(&mut self) {
        if !self.set.flag("wire_symbol.place") {
            return;
        }
        let number = self.set.text("wire_symbol.part");
        let Some(part) = crate::part_reference::stored_by_number(self.doc, &number) else {
            return;
        };
        let hidden = without_wire_symbols(self.board);
        let mut shown: BTreeSet<ObjectId> = BTreeSet::new();
        let mut taken: BTreeSet<(ObjectId, ObjectId)> = BTreeSet::new();
        for p in self.l.pins.clone() {
            let (Some(object), Some(pin)) = (p.placement, p.of) else {
                continue;
            };
            // A wire on a member of a grouped pin is in the group's 2D pin.
            let group = self.doc.get(pin).and_then(|o| o.parent);
            // HDOC-029: a cable drawing's schematic symbols have none, its additional views do.
            let at = |x: ObjectId| -> Vec<Point> {
                self.pins2d
                    .iter()
                    .filter(|p| p.object == object && p.pin == x && p.view == self.cable)
                    .map(|p| p.at)
                    .collect()
            };
            let spot = [Some(pin), group]
                .into_iter()
                .flatten()
                .map(|x| (x, at(x)))
                .find(|(_, at)| !at.is_empty());
            let (Some((pin, spots)), Some(wire)) = (spot, self.doc.get(p.wire)) else {
                continue;
            };
            // Hidden in its symbol, it does not come up elsewhere instead.
            shown.insert(p.wire);
            if taken.insert((object, pin)) && !hidden.contains(&object) {
                for at in spots {
                    let placed = self.placed(part, hw::Use::Nailboard, at, 0.0);
                    self.symbol(part, wire, placed, "wire_symbol", &[]);
                }
            }
        }
        for (kind, o, on) in self.carriers() {
            let at = self.middle(&on);
            let (Some(at), Some(wire)) = (at, self.doc.get(o)) else {
                continue;
            };
            if kind == "wire" && !shown.contains(&o) {
                let placed = self.placed(part, hw::Use::Nailboard, at, 0.0);
                self.symbol(part, wire, placed, "wire_symbol", &[]);
            }
        }
    }

    /// A nailboard's dimension per path segment, across the parts that sit on it
    /// (ADR-0158), or a cable drawing's automatic ones with the units' names and totals
    /// (HDOC-014).
    fn dimensions(&mut self) {
        if self.cable {
            let (dims, totals) = cd::auto_dimensions(self.doc, self.board, &self.l);
            for d in dims {
                let [a, b] = d.points;
                let offset = -(DIM_OFFSET + DIM_LEVEL * f64::from(d.level - 1));
                self.dimension(a, b, offset, d.value, d.of, "auto_dimension");
            }
            for u in self.l.units.clone() {
                self.text(pt(u.at[0], u.at[1]), &u.name, u.unit, "name", []);
            }
            for (unit, text) in totals {
                if let Some(u) = self.l.units.iter().find(|u| u.unit == unit) {
                    let at = pt(u.at[0] + 60.0, u.at[1]);
                    for (k, line) in text.lines().enumerate() {
                        self.text(at + pt(60.0 * k as f64, 0.0), line, unit, "total", []);
                    }
                }
            }
            return;
        }
        let mut of: Vec<((ObjectId, usize), Vec<usize>)> = Vec::new();
        for (k, s) in self.l.segments.iter().enumerate() {
            match of.iter_mut().find(|(key, _)| *key == (s.source, s.index)) {
                Some((_, v)) => v.push(k),
                None => of.push(((s.source, s.index), vec![k])),
            }
        }
        for ((source, _), on) in of {
            let (first, last) = (&self.l.segments[on[0]], &self.l.segments[on[on.len() - 1]]);
            let (a, b) = (self.l.point(first.a), self.l.point(last.b));
            let length = on.iter().map(|k| self.l.segments[*k].length).sum();
            self.dimension(a, b, DIM_OFFSET, length, source, "dimension");
        }
    }

    /// Everything a decoration can stand beside.
    fn decorated(&self) -> Vec<Decorated> {
        let mut out: Vec<Decorated> = Vec::new();
        for (pl, n, _) in &self.l.symbols {
            out.push(("connector", *pl, self.l.point(*n), [0.0; 2]));
        }
        for (kind, o, on) in self.carriers() {
            if let Some(at) = self.middle(&on) {
                let s = if kind == "wire" {
                    0.0
                } else {
                    self.set.number(&format!("{kind}.spacing"))
                };
                out.push((kind, o, at, [s, s]));
            }
        }
        for (m, n) in &self.l.marks {
            let Some(o) = self.doc.get(*m) else { continue };
            out.push((hl::mark_kind(o), *m, self.l.point(*n), [0.0; 2]));
        }
        for c in &self.out {
            if let Change::Insert(o) = c
                && o.text(hdi::ROLE_KEY) == "loop"
                && let Some(Shape::Circle { center, radius }) = crate::graphics::shape_of(o)
                && let Some(of) = crate::harness_board::source_of(o)
            {
                out.push(("loop", of, *center, [*radius; 2]));
            }
        }
        out
    }

    /// The set's decorations beside each object whose conditions hold, stacked per
    /// orientation, the highest priority nearest (HDOC-016).
    fn decorations(&mut self) {
        if self.set.decorations.values().all(Vec::is_empty) {
            return;
        }
        let set = self.set.clone();
        for (kind, id, at, half) in self.decorated() {
            let Some(o) = self.doc.get(id) else { continue };
            let part = part_of(self.doc, o).or_else(|| {
                crate::part_reference::stored(
                    self.doc,
                    o.text(hpa::PART_KEY),
                    o.text(hpa::VARIANT_KEY),
                )
            });
            let decorations = set.decorate(kind, &self.env(Some(o), part));
            let mut stacked: BTreeMap<Orientation, f64> = BTreeMap::new();
            for (d, shown) in decorations {
                let used = stacked.entry(d.orientation).or_insert(0.0);
                let (dx, dy) = d.orientation.direction();
                let off = d.margin + *used;
                let to = at + pt(dx * (half[0] + off), dy * (half[1] + off));
                let mut height: f64 = 0.0;
                if let Some(part) = shown
                    .symbol
                    .then(|| crate::part_reference::stored_by_number(self.doc, &d.symbol))
                    .flatten()
                {
                    let own = [(crate::format::COLOR_KEY, Value::Int(d.color))];
                    let placed = self.placed(part, hw::Use::Nailboard, to, d.rotation);
                    let area = self.symbol(part, o, placed, "decoration", &own);
                    height = area.map_or(0.0, |r| r.max.y - r.min.y);
                }
                if !shown.text.is_empty() {
                    height = height.max(d.size);
                    let side = match d.alignment {
                        hdi::Alignment::Left => TextAt::LowerLeft,
                        hdi::Alignment::Center => TextAt::LowerCentre,
                        hdi::Alignment::Right => TextAt::LowerRight,
                    };
                    let own = [
                        (crate::format::COLOR_KEY, Value::Int(d.color)),
                        (crate::text::SIZE_KEY, Value::Coord(d.size)),
                        (crate::text::FONT_KEY, Value::Int(d.font)),
                        (crate::text::ANGLE_KEY, Value::Dec(d.rotation)),
                        (crate::text::ALIGNMENT_KEY, Value::Int(side.code())),
                    ];
                    self.text(to, &shown.text, id, "decoration", own);
                }
                *used += height * LINE;
            }
        }
    }
}

/// What the formulas of a symbol in 2D document `board` read (HDOC-017): `object`, which it
/// stands for, and its library part `part`.
pub fn formula_env<'e>(
    doc: &'e Document,
    board: &'e Object,
    object: Option<&'e Object>,
    part: Option<&'e Object>,
    format: &'e crate::value::DisplayFormat,
) -> crate::formula::Env<'e> {
    crate::formula::Env {
        doc,
        object,
        part,
        document: Some(board),
        project: doc.of_class(class::PROJECT).find(|o| o.parent.is_none()),
        format,
    }
}

/// A custom dimension point of a symbol on a drawing (HPRT-043).
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolPoint {
    /// The placed object, and the point in its part.
    pub object: ObjectId,
    pub point: ObjectId,
    /// `X1: D1`.
    pub label: String,
    /// The object's node, how far the point counts from it, mm, and where it is drawn.
    pub node: usize,
    pub length: f64,
    pub at: Point,
}

/// The custom dimension points of the symbols on `board`, laid out as `l`.
pub fn symbol_points(doc: &Document, board: &Object, l: &Layout) -> Vec<SymbolPoint> {
    use crate::harness_points2d as p2;
    let cable = nb::is_cable_drawing(board);
    let connected = l.symbols.iter().flat_map(|end| {
        let (o, n, _) = *end;
        symbol_places(doc, cable, l, *end)
            .into_iter()
            .filter_map(move |p| Some((o, n, p.part?, (p.used, p.at, p.direction))))
    });
    let marks = l.marks.iter().filter_map(|(o, n)| {
        let part = part_of(doc, doc.get(*o)?)?.id;
        let at = (hw::Use::Nailboard, l.point(*n), l.direction(*n));
        Some((*o, *n, part, at))
    });
    connected
        .chain(marks)
        .filter_map(|(object, node, part, (used, at, dir))| {
            let o = doc.get(object)?;
            let placed = hw::placed_window(doc, part, used, at, dir)?;
            Some((o, node, p2::placed_dimension_points(doc, &placed, cable)))
        })
        .flat_map(|(o, node, points)| {
            points.into_iter().map(move |(p, at)| SymbolPoint {
                object: o.id,
                point: p.id,
                label: format!("{}: {}", o.text(hd::NAME_KEY), p.text(p2::NAME_KEY)),
                node,
                length: p2::placed_length(doc, p),
                at,
            })
        })
        .collect()
}

/// One of the symbols a connectable object is drawn by.
pub(crate) struct SymbolPlace {
    /// The assembly's or device's part it is of, counted among its graphical ones; none for
    /// the object's own symbol.
    pub item: Option<usize>,
    /// The library part drawn, its window and the direction the wire comes in.
    pub part: Option<ObjectId>,
    pub used: hw::Use,
    pub direction: f64,
    /// Its connecting point.
    pub at: Point,
    pub shapes: Vec<Shape>,
    /// A cable drawing's box for a part without a symbol.
    pub boxed: bool,
}

/// The symbols of a connectable object at one of its places on the drawing laid out as `l`,
/// an entry of [`Layout::symbols`]: its own, or, for an assembly or device not drawn by its
/// own symbol (HWS-011), those of its parts, one behind the other along the wire as they are
/// inserted. A cable drawing has a place for every path that ends at the object.
pub(crate) fn symbol_places(
    doc: &Document,
    cable: bool,
    l: &Layout,
    (pl, n, from): (ObjectId, usize, usize),
) -> Vec<SymbolPlace> {
    let (a, b) = (l.point(from), l.point(n));
    let dir = if cable {
        l.direction(n)
    } else {
        (b.y - a.y).atan2(b.x - a.x).to_degrees()
    };
    let along = pt(dir.to_radians().cos(), dir.to_radians().sin());
    let right = along.x >= 0.0;
    let used = match (cable, right) {
        (false, _) => hw::Use::Nailboard,
        (true, true) => hw::Use::CableRight,
        (true, false) => hw::Use::CableLeft,
    };
    let symbol = |part: Option<ObjectId>, item: Option<usize>, at: Point| {
        let larger = Transform::scale(l.scale_at(n), at);
        let mut shapes: Vec<Shape> = part
            .map(|p| hw::symbol_shapes(doc, p, used, at, dir))
            .unwrap_or_default()
            .iter()
            .map(|s| s.transform(&larger))
            .collect();
        let boxed = cable && shapes.is_empty();
        if boxed {
            let x = if right { at.x } else { at.x - BOX[0] };
            shapes.push(Shape::rect(
                pt(x, at.y - BOX[1] / 2.0),
                pt(x + BOX[0], at.y + BOX[1] / 2.0),
            ));
        }
        SymbolPlace {
            item,
            part,
            used,
            direction: dir,
            at,
            shapes,
            boxed,
        }
    };
    let part = doc.get(pl).and_then(|o| part_of(doc, o));
    let inside: Vec<Option<ObjectId>> = part
        .filter(|p| crate::harness_board_tables::is_assembly(p))
        .filter(|p| !crate::harness_board_tables::prefers_symbol(p))
        .map(|p| crate::harness_part_logic::contents(doc, p.id))
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, i)| i.graphical)
        .map(|(_, i)| crate::part_reference::stored(doc, &i.number, &i.variant).map(|p| p.id))
        .collect();
    if inside.is_empty() {
        return vec![symbol(part.map(|p| p.id), None, b)];
    }
    let mut at = b;
    let mut out = Vec::new();
    for (k, part) in inside.into_iter().enumerate() {
        let s = symbol(part, Some(k), at);
        // The next stands where this one ends along the wire.
        let end = s
            .shapes
            .iter()
            .map(Shape::bounds)
            .flat_map(|r| [r.min, r.max, pt(r.min.x, r.max.y), pt(r.max.x, r.min.y)])
            .map(|c| (c.x - b.x) * along.x + (c.y - b.y) * along.y)
            .fold((at.x - b.x) * along.x + (at.y - b.y) * along.y, f64::max);
        out.push(s);
        at = b + along * end;
    }
    out
}

/// Where the `k`-th of `count` wires shown individually stands across its path.
fn fan_offset(k: usize, count: usize) -> f64 {
    (k as f64 - (count as f64 - 1.0) / 2.0) * -FAN_PITCH
}

/// A path's display kind.
pub(crate) fn path_kind(o: &Object) -> &'static str {
    match o.text(hd::PATH_KIND_KEY) {
        "cable" => "cable",
        "wire" => "wire",
        // A twist is an organizer like a bundle.
        _ => "bundle",
    }
}

/// Length `v` as the set's dimensions show it.
pub(crate) fn shown_length(set: &DisplaySet, v: f64) -> String {
    let unit = if set.flag("dimension.show_units") {
        " mm"
    } else {
        ""
    };
    format!("{}{unit}", cd::mm(v))
}

/// What note `kind` (one of the display schema's note types) says of wire end `p`.
pub(crate) fn note(doc: &Document, p: &Pin, kind: &str) -> String {
    let wire = || {
        doc.get(p.wire)
            .map(|w| w.text(hd::NAME_KEY).to_string())
            .unwrap_or_default()
    };
    match kind {
        "Pin" => p.pin.clone(),
        "Wire" => wire(),
        "Pin and wire" => format!("{} {}", p.pin, wire()).trim().to_string(),
        "Length" => doc
            .get(p.wire)
            .map(|w| cd::mm(hr::length(doc, w)))
            .unwrap_or_default(),
        "Color" => doc
            .get(p.wire)
            .map(|w| w.text(hpa::COLOR_KEY).to_string())
            .unwrap_or_default(),
        _ => p.label(),
    }
}

/// Update (ADR-0158): the changes replacing the generated page content of nailboard or cable
/// drawing `board` with the current derivation, its signature and time stamped.
pub fn update(
    doc: &Document,
    board: &Object,
    settings: &crate::settings::Settings,
    now: i64,
) -> Result<Vec<Change>, String> {
    let page = ObjectId::parse(board.text(PAGE_KEY)).ok_or("The drawing has no page")?;
    doc.get(page).ok_or("The drawing's page is gone")?;
    // HDOC-050: what the user hid, made unselectable or highlighted stays so. HDOC-018: what
    // avoids the display set keeps its look.
    let kept = crate::harness_board::kept_states(doc, page);
    let avoided = hdi::avoided(doc, page);
    // HDOC-042: what the user moved stands there again.
    let moved = hbm::all_moved(doc, page);
    // HDOC-006: what the user put on another layer than its type's stays there.
    let assigned = crate::harness_board_layers::assigned(doc, board.id, page);
    let layers = crate::layers::Layers::of(doc);
    let cable = nb::is_cable_drawing(board);
    let skipped = if cable {
        crate::harness_cable_drawing::skipped(doc, board)
    } else {
        Default::default()
    };
    let skips = |o: &Object| {
        crate::harness_board::source_of(o).is_some_and(|s| {
            // A control point goes with its path.
            let path = doc
                .get(s)
                .filter(|c| c.class == hpa::CONTROL_POINT_CLASS)
                .and_then(|c| c.parent);
            skipped.contains(&path.unwrap_or(s))
        })
    };
    let removed: Vec<Change> = doc
        .children(page)
        .filter(|o| !o.text(OF_KEY).is_empty() && !skips(o))
        .map(|o| Change::Remove(o.id))
        .collect();
    let mut documents: Vec<ObjectId> = nb::sources(board).iter().map(|s| s.document).collect();
    documents.sort();
    documents.dedup();
    let mut d = Draw {
        doc,
        board,
        page,
        cable,
        set: hdi::active(doc, board),
        l: nb::layout(doc, board),
        settings,
        documents,
        out: removed,
        notes: BTreeMap::new(),
        format: crate::value::DisplayFormat::from_settings(settings, Lang::new("en")),
        pins2d: Vec::new(),
    };
    d.paths();
    d.protections();
    d.shrinks();
    d.coatings();
    d.loops();
    d.dimensions();
    d.points();
    d.symbols();
    d.pins();
    d.marks();
    d.wire_symbols();
    d.tags();
    d.gaps();
    d.decorations();
    // HPRT-038: placed headers and symbols show what the documents say now.
    let texts = hw::refresh_texts(doc, page, &d.env(None, None));
    d.out.extend(texts);
    let Draw {
        set, l, mut out, ..
    } = d;
    // HDOC-032, HDOC-050: board dimensions measured again; HDOC-035: spider diagrams drawn
    // again (their old lines went with the derived content).
    out.extend(crate::harness_board_dims::refresh_dimensions(
        doc, board, page, &l, &set,
    ));
    // HDOC-034: the raster drawn again (its old drawing went with the derived content).
    if let Some(r) = crate::harness_board_raster::of_board(doc, board.id) {
        out.extend(crate::harness_board_raster::draw(
            page,
            r.id,
            &crate::harness_board_raster::Raster::of(r),
        ));
    }
    // HDOC-033: borders and headers, their fields worked out again.
    let format = crate::value::DisplayFormat::from_settings(settings, Lang::new("en"));
    for o in crate::harness_board_sheet::of_board(doc, board.id) {
        out.extend(crate::harness_board_sheet::draw(
            doc, board, page, o, &format,
        ));
    }
    // HDOC-047: the print frames likewise.
    for (o, f) in crate::harness_board_print::of_board(doc, board.id) {
        out.extend(crate::harness_board_print::draw(page, o.id, &f));
    }
    // HDOC-050: board tables filled again from the harnesses.
    let symbols: Vec<(ObjectId, Point)> = l
        .symbols
        .iter()
        .map(|(o, n, _)| (*o, l.point(*n)))
        .chain(l.marks.iter().map(|(o, n)| (*o, l.point(*n))))
        .collect();
    out.extend(crate::harness_board_tables::refresh(
        doc, board, page, &symbols,
    ));
    out.extend(crate::harness_board_balloons::refresh(doc, board, page, &l));
    // HDOC-024, HDOC-040: what is bound to a control point follows it; fan points are drawn
    // at theirs.
    let positions = l.positions();
    out.extend(crate::harness_board_bound::follow(doc, page, &positions));
    out.extend(crate::harness_board_dims::draw_spiders(
        doc, board, page, &l,
    ));
    out.extend(crate::harness_board_fans::draw(doc, board, page, &l));
    out.extend(crate::harness_board_annotations::draw(
        doc, board, page, &positions, settings,
    ));
    out.retain(|c| !matches!(c, Change::Insert(o) if skips(o)));
    // Each new element's slot, counted in the order they are made, which is their drawing
    // order.
    let slots: BTreeMap<ObjectId, hdi::Slot> = hdi::slots(out.iter().filter_map(|c| match c {
        Change::Insert(o) => Some(o),
        _ => None,
    }))
    .into_iter()
    .collect();
    for c in &mut out {
        let Change::Insert(o) = c else { continue };
        let Some(src) = crate::harness_board::source_of(o) else {
            continue;
        };
        for (k, v) in kept.get(&src).into_iter().flatten() {
            o.props.insert_raw(k, 0, v.clone());
        }
        if o.text(hbm::MOVED_KEY).is_empty()
            && let Some(t) = slots.get(&o.id).and_then(|slot| moved.get(slot))
        {
            hbm::apply(o, t, &layers);
        }
        if let Some(l) = slots.get(&o.id).and_then(|slot| assigned.get(slot)) {
            let key = crate::harness_board_layers::ELEMENT_KEY;
            o.props.insert_raw(key, 0, Value::Text(l.to_string()));
        }
        if let Some(keep) = slots.get(&o.id).and_then(|slot| avoided.get(slot)) {
            for (k, v) in keep {
                o.props.insert_raw(k, 0, v.clone());
            }
        }
    }
    out.extend(nb::drop_gone(doc, board));
    out.push(Change::set(
        board.id,
        SIGNATURE_KEY,
        Value::Text(nb::next_signature(doc, board)),
    ));
    out.push(Change::set(board.id, UPDATED_KEY, Value::DateTime(now)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_project::DocKind;
    use crate::harness_sample as sample;

    fn settings() -> crate::settings::Settings {
        crate::settings::Settings::new(crate::settings::SettingsRegistry::standard())
    }

    fn of_role<'a>(doc: &'a Document, page: ObjectId, role: &str) -> Vec<&'a Object> {
        crate::graphics::elements(doc, page)
            .into_iter()
            .filter(|e| e.text(hdi::ROLE_KEY) == role)
            .collect()
    }

    fn with(s: &mut sample::Sample, values: &[(&str, hdi::Setting)]) {
        let mut set = hdi::named(&s.doc, hdi::STANDARD).unwrap();
        for (k, v) in values {
            set.set(k, v.clone()).unwrap();
        }
        let cs = hdi::put(&s.doc, set).unwrap();
        crate::command::apply_raw(&mut s.doc, cs);
    }

    fn dims(doc: &Document, page: ObjectId, role: &str) -> Vec<f64> {
        let mut v: Vec<f64> = of_role(doc, page, role)
            .iter()
            .map(|e| e.text(crate::dimension::MANUAL_KEY).parse().unwrap())
            .collect();
        v.sort_by(f64::total_cmp);
        v
    }

    #[test]
    fn a_branched_cable_drawing_runs_straight_and_shows_true_lengths() {
        // HDOC-008, HDOC-014: rows run straight, branches do not cross them, and each branch
        // shows its true length with the connectors at its ends.
        let mut s = sample::build(Document::new());
        let (cd, page) = s.drawing(DocKind::CableDrawing, None, &settings());
        let l = nb::layout(&s.doc, s.doc.get(cd).unwrap());
        for g in &l.segments {
            let r = l.run(g);
            let (a, b) = (r[r.len() - 2], r[r.len() - 1]);
            assert!((a.y - b.y).abs() < 1e-9 && b.x > a.x, "{g:?}");
        }
        let runs: Vec<Vec<Point>> = l.segments.iter().map(|g| l.run(g)).collect();
        for (i, r) in runs.iter().enumerate() {
            for t in &runs[i + 1..] {
                for (p, q) in r.windows(2).flat_map(|p| t.windows(2).map(move |q| (p, q))) {
                    let cross = Shape::Line { a: p[0], b: p[1] }
                        .intersections(&Shape::Line { a: q[0], b: q[1] });
                    assert!(
                        cross
                            .iter()
                            .all(|x| [p[0], p[1]].iter().any(|e| e.approx_eq(*x))),
                        "{p:?} {q:?}"
                    );
                }
            }
        }
        // X1 to the branch 30 + 60 + 340, on to X2 293.7 + 63.2 + 30, X3's 200 + 60 + 18, the
        // cable's 417.1.
        assert_eq!(
            dims(&s.doc, page, "auto_dimension"),
            [278.0, 387.0, 417.1, 430.0]
        );
        // X2 is where two paths end, the trunk's and the cable's: its symbol at each.
        let x2 = s.connectors[1];
        let at: Vec<Point> = (l.symbols.iter())
            .filter(|(o, ..)| *o == x2)
            .map(|(_, n, _)| l.point(*n))
            .collect();
        assert_eq!(at.len(), 2);
        let drawn: Vec<seized_geom::Rect> = (s.doc.children(page))
            .filter(|e| crate::harness_board::source_of(e) == Some(x2))
            .filter(|e| e.text(hdi::ROLE_KEY) == "symbol")
            .filter_map(crate::graphics::shape_of)
            .map(|x| x.bounds())
            .collect();
        for p in at {
            assert!(
                drawn.iter().any(|r| r.expand(1e-6).contains(p)),
                "{p:?} {drawn:?}"
            );
        }
        // HDOC-014 AC: without the connectors, by their lengths less.
        crate::command::apply_raw(
            &mut s.doc,
            vec![Change::set(cd, cd::MODE_KEY, Value::Text("without".into()))],
        );
        s.update(cd, &settings());
        assert_eq!(
            dims(&s.doc, page, "auto_dimension"),
            [260.0, 357.0, 369.1, 400.0]
        );
    }

    /// Adds an object under `parent`.
    fn put(doc: &mut Document, parent: ObjectId, class: &str, props: &[(&str, Value)]) -> ObjectId {
        let mut o = Object::new(class);
        o.parent = Some(parent);
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        let id = o.id;
        doc.insert(o);
        id
    }

    #[test]
    fn a_symbol_shows_its_texts_its_pins_and_in_them_the_wire_symbols() {
        // HDOC-017 AC: the formatted text in a symbol; HPRT-041: its 2D pins; HPRT-039: a
        // wire symbol in the 2D pin its wire connects to, in the colour of the wire's part.
        use crate::command::apply_raw;
        use crate::formula::{Formula, Scope, Step, Type};
        use crate::harness_points2d as p2;
        let mut s = sample::build(Document::new());
        let six = part_of(&s.doc, s.doc.get(s.connectors[0]).unwrap())
            .unwrap()
            .id;
        let store = s.doc.get(six).unwrap().parent.unwrap();
        let window = hw::windows(&s.doc, six)[0].id;
        let property = |scope, key: &str| Step::Property {
            scope,
            key: key.into(),
            name: key.into(),
            ty: Type::Text,
        };
        let name = Formula {
            steps: vec![
                property(Scope::Object, hd::NAME_KEY),
                Step::Prefix("Plug ".into()),
            ],
        };
        let look = [
            (crate::formula::FORMULA_KEY, name.to_value()),
            (crate::format::COLOR_KEY, Value::Int(6)),
        ];
        let (_, c) = crate::text::new_text(window, pt(2.0, 2.0), look);
        apply_raw(&mut s.doc, vec![c]);
        let first = crate::harness_pins::top_pins(&s.doc, six)[0].id;
        let pin = [
            (p2::KIND_KEY, Value::Text(p2::PIN.into())),
            (p2::SOURCE_KEY, Value::Text(first.to_string())),
            (p2::X_KEY, Value::Dec(6.0)),
            (p2::Y_KEY, Value::Dec(5.0)),
            (p2::SHAPE_KEY, Value::Text("square".into())),
            (p2::SIZE_KEY, Value::Dec(1.25)),
        ];
        let pin = put(&mut s.doc, window, p2::CLASS, &pin);
        // A wire symbol filled in its wire's colour, and that wire's part.
        let number = |n: &str| (crate::parts::NUMBER_KEY, Value::Text(n.into()));
        let symbol = put(&mut s.doc, store, crate::parts::CLASS, &[number("WS-1")]);
        let red = (
            crate::harness_special::COLOR_KEY,
            crate::text::neutral("RD"),
        );
        put(
            &mut s.doc,
            store,
            crate::parts::CLASS,
            &[number("FLRY"), red],
        );
        let (w, c) = hw::add_window(&s.doc, symbol);
        apply_raw(&mut s.doc, vec![c]);
        for k in [hw::CP_X_KEY, hw::CP_Y_KEY] {
            apply_raw(&mut s.doc, vec![Change::set(w, k, Value::Dec(0.0))]);
        }
        let circle = Shape::Circle {
            center: pt(0.0, 0.0),
            radius: 1.0,
        };
        let (e, c) = crate::graphics::new_element(w, circle);
        apply_raw(&mut s.doc, vec![c]);
        let color = Formula {
            steps: vec![property(Scope::Part, crate::harness_special::COLOR_KEY)],
        };
        let e = s.doc.get(e).unwrap();
        let c = crate::harness_symbol::set_formula(e, "fill_color", Some(color)).unwrap();
        let w1 = s.wires[0];
        let of_part = Change::set(w1, hd::PART_KEY, Value::Text("FLRY".into()));
        apply_raw(&mut s.doc, vec![c, of_part]);
        with(
            &mut s,
            &[
                ("wire_symbol.place", hdi::Setting::Bool(true)),
                ("wire_symbol.part", hdi::Setting::Text("WS-1".into())),
            ],
        );
        let (nail, page) = s.drawing(DocKind::Nailboard, None, &settings());
        let of = |doc: &Document, role: &str, x: ObjectId| -> Vec<Object> {
            of_role(doc, page, role)
                .into_iter()
                .filter(|e| crate::harness_board::source_of(e) == Some(x))
                .cloned()
                .collect()
        };
        for (k, text) in [(0, "Plug X1"), (1, "Plug X2")] {
            let texts: Vec<Object> = of(&s.doc, "symbol", s.connectors[k])
                .into_iter()
                .filter(|e| e.class == class::TEXT)
                .collect();
            assert_eq!(texts.len(), 1);
            assert_eq!(crate::text::content_of(&texts[0], &Lang::new("en")), text);
            // The library's own colour, not the configuration's.
            assert_eq!(texts[0].get(crate::format::COLOR_KEY), Some(&Value::Int(6)));
        }
        // The square pin of each of the two, and in them one wire symbol, on W1 alone.
        let squares = |doc: &Document, x| -> Vec<Point> {
            of(doc, "symbol", x)
                .iter()
                .filter_map(crate::graphics::shape_of)
                .map(Shape::bounds)
                .filter(|b| (b.width() * b.height() - 6.25).abs() < 1e-6)
                .map(|b| b.min.mid(b.max))
                .collect()
        };
        let mut pins = squares(&s.doc, s.connectors[0]);
        pins.extend(squares(&s.doc, s.connectors[1]));
        assert_eq!(pins.len(), 2);
        let shown = of(&s.doc, "wire_symbol", w1);
        assert_eq!(shown.len(), 2);
        for e in &shown {
            let b = crate::graphics::shape_of(e).unwrap().bounds();
            assert!(pins.iter().any(|p| p.approx_eq(b.min.mid(b.max))));
            assert!(e.get(crate::format::FILL_COLOR_KEY).is_some());
        }
        // A wire inside a bundle whose pins are not shown has no place for one.
        assert!(of(&s.doc, "wire_symbol", s.wires[1]).is_empty());
        // Hidden in the window, a pin is not drawn.
        let hide = Change::set(pin, p2::VISIBLE_KEY, Value::Bool(false));
        apply_raw(&mut s.doc, vec![hide]);
        s.update(nail, &settings());
        assert!(squares(&s.doc, s.connectors[0]).is_empty());
        // The wire has a stretch of its own, and its symbol goes to the middle of that.
        assert_eq!(of(&s.doc, "wire_symbol", w1).len(), 1);
    }

    #[test]
    fn a_cable_drawing_places_the_other_views_with_the_wire_symbols_in_them() {
        // HDOC-014: additional views; HDOC-029: their wire symbols, hidden for one object.
        use crate::command::apply_raw;
        use crate::harness_points2d as p2;
        let mut s = sample::build(Document::new());
        let x1 = s.connectors[0];
        let six = part_of(&s.doc, s.doc.get(x1).unwrap()).unwrap().id;
        let store = s.doc.get(six).unwrap().parent.unwrap();
        let (front, c) = hw::add_window(&s.doc, six);
        apply_raw(&mut s.doc, vec![c]);
        let (_, c) = crate::graphics::new_element(front, Shape::rect(pt(0.0, 0.0), pt(12.0, 8.0)));
        apply_raw(&mut s.doc, vec![c]);
        let first = crate::harness_pins::top_pins(&s.doc, six)[0].id;
        let pin = [
            (p2::KIND_KEY, Value::Text(p2::PIN.into())),
            (p2::SOURCE_KEY, Value::Text(first.to_string())),
            (p2::X_KEY, Value::Dec(6.0)),
            (p2::Y_KEY, Value::Dec(5.0)),
        ];
        put(&mut s.doc, front, p2::CLASS, &pin);
        let number = (crate::parts::NUMBER_KEY, Value::Text("WS-1".into()));
        let symbol = put(&mut s.doc, store, crate::parts::CLASS, &[number]);
        let (w, c) = hw::add_window(&s.doc, symbol);
        apply_raw(&mut s.doc, vec![c]);
        let dot = Shape::rect(pt(-1.0, -1.0), pt(1.0, 1.0));
        let (_, c) = crate::graphics::new_element(w, dot);
        apply_raw(&mut s.doc, vec![c]);
        let on = hdi::Setting::Bool(true);
        with(
            &mut s,
            &[
                ("connectable_symbol.views", on.clone()),
                ("wire_symbol.place", on),
                ("wire_symbol.part", hdi::Setting::Text("WS-1".into())),
            ],
        );
        let bounds = |doc: &Document, page, role: &str, x: ObjectId| {
            of_role(doc, page, role)
                .into_iter()
                .filter(|e| crate::harness_board::source_of(e) == Some(x))
                .filter_map(crate::graphics::shape_of)
                .map(Shape::bounds)
                .reduce(seized_geom::Rect::union)
        };
        let view = "connectable_symbol_view";
        let (_, nail) = s.drawing(DocKind::Nailboard, None, &settings());
        assert!(of_role(&s.doc, nail, view).is_empty());
        let (cd, page) = s.drawing(DocKind::CableDrawing, None, &settings());
        let shown = bounds(&s.doc, page, view, x1).unwrap();
        assert!((shown.width() - 12.0).abs() < 1e-9 && (shown.height() - 8.0).abs() < 1e-9);
        let drawn = bounds(&s.doc, page, "symbol", x1).unwrap();
        assert!((drawn.min.y - shown.max.y - VIEW_GAP).abs() < 1e-9);
        // Its wire's symbol is in the view's pin.
        let in_view = |doc: &Document, r: seized_geom::Rect| {
            of_role(doc, page, "wire_symbol")
                .into_iter()
                .filter_map(crate::graphics::shape_of)
                .filter(|s| r.contains(s.bounds().min.mid(s.bounds().max)))
                .count()
        };
        assert_eq!(in_view(&s.doc, shown), 1);
        // Moved by hand it stands there after an update, its pin and wire symbol with it.
        let line = of_role(&s.doc, page, view)
            .into_iter()
            .find(|e| crate::harness_board::source_of(e) == Some(x1))
            .unwrap()
            .id;
        let by = Transform::translate(pt(-40.0, -60.0));
        let board = s.doc.get(cd).unwrap();
        let m = hbm::transform(&s.doc, board, page, &[line], &by).unwrap();
        apply_raw(&mut s.doc, m.changes);
        s.update(cd, &settings());
        let now = bounds(&s.doc, page, view, x1).unwrap();
        assert!(now.min.approx_eq(by.apply(shown.min)));
        assert_eq!(in_view(&s.doc, now), 1);
        let hide = show_wire_symbols(s.doc.get(cd).unwrap(), &[x1], false);
        apply_raw(&mut s.doc, vec![hide]);
        s.update(cd, &settings());
        assert_eq!(in_view(&s.doc, now), 0);
        let show = show_wire_symbols(s.doc.get(cd).unwrap(), &[x1], true);
        apply_raw(&mut s.doc, vec![show]);
        s.update(cd, &settings());
        assert_eq!(in_view(&s.doc, now), 1);
    }

    #[test]
    fn a_cable_drawing_shows_a_terminal_whose_object_is_outside_the_unit() {
        // HWS-018.
        use crate::command::apply_raw;
        use crate::harness_attached as ha;
        use crate::harness_cable_units as hcu;
        let mut s = sample::build(Document::new());
        let far = s.connectors[3];
        let six = part_of(&s.doc, s.doc.get(far).unwrap()).unwrap().id;
        let store = s.doc.get(six).unwrap().parent.unwrap();
        let number = (crate::parts::NUMBER_KEY, Value::Text("T-1".into()));
        let part = put(&mut s.doc, store, crate::parts::CLASS, &[number]);
        let (w, c) = hw::add_window(&s.doc, part);
        apply_raw(&mut s.doc, vec![c]);
        let (_, c) = crate::graphics::new_element(w, Shape::rect(pt(-1.0, -1.0), pt(1.0, 1.0)));
        apply_raw(&mut s.doc, vec![c]);
        // A wire of the cable, at its far end.
        let (wire, side) = [hpa::EndSide::A, hpa::EndSide::B]
            .into_iter()
            .flat_map(|e| s.doc.of_class(hd::PATH_CLASS).map(move |o| (o, e)))
            .find(|(o, e)| {
                let of = crate::harness_cable_place::cable_of(o);
                of == Some(s.cable)
                    && matches!(hpa::end(o, *e), hpa::End::Pin { placement, .. } if placement == far)
            })
            .map(|(o, e)| (o.id, e))
            .unwrap();
        let t = put(
            &mut s.doc,
            s.workspace,
            ha::CLASS,
            &[
                (ha::KIND_KEY, Value::Text(ha::Kind::Terminal.key().into())),
                (ha::WIRE_KEY, Value::Text(wire.to_string())),
                (ha::SIDE_KEY, Value::Text(ha::side_text(side).into())),
                (ha::PART_KEY, Value::Text("T-1".into())),
            ],
        );
        let (cd, page) = s.drawing(DocKind::CableDrawing, None, &settings());
        let shown = |doc: &Document| {
            of_role(doc, page, "pin")
                .into_iter()
                .filter_map(crate::graphics::shape_of)
                .filter(|x| !matches!(x, Shape::Circle { .. }))
                .count()
        };
        // Not while the terminal is outside the unit, nor while the object it goes in is inside.
        assert_eq!(shown(&s.doc), 0);
        let c = hcu::add(&s.doc, s.workspace, s.unit, &[t]).unwrap();
        apply_raw(&mut s.doc, vec![c]);
        s.update(cd, &settings());
        assert_eq!(shown(&s.doc), 0);
        let c = hcu::remove(&s.doc, s.unit, &[far]).unwrap();
        apply_raw(&mut s.doc, vec![c]);
        s.update(cd, &settings());
        assert_eq!(shown(&s.doc), 1);
    }

    #[test]
    fn a_hatch_of_one_drawing_leaves_the_object_and_the_other_drawings_as_they_are() {
        // HDOC-045.
        use crate::command::apply_raw;
        use crate::harness_style as hs;
        let mut s = sample::build(Document::new());
        let settings = settings();
        let (board, page) = s.drawing(DocKind::Nailboard, None, &settings);
        let (second, other) = s.drawing(DocKind::Nailboard, None, &settings);
        let bundle = s.bundles[0];
        let drawn = |doc: &Document, page| of_role(doc, page, "bundle").len();
        let before = (drawn(&s.doc, page), drawn(&s.doc, other));
        let c = hs::add_to_drawing(&s.doc, board, bundle).unwrap();
        apply_raw(&mut s.doc, vec![c]);
        assert!(hs::add_to_drawing(&s.doc, board, bundle).is_err());
        let here = hs::on_drawing(&s.doc, board, bundle).unwrap().id;
        let hatch = hs::Hatch {
            first: Some(hs::HatchLine {
                angle: 45.0,
                distance: 5.0,
                thickness: 0.25,
                offset: 0.0,
            }),
            ..hs::Hatch::default()
        };
        let c = hs::edit_own_hatch(here, &hatch).unwrap();
        apply_raw(&mut s.doc, vec![c]);
        for b in [board, second] {
            s.update(b, &settings);
        }
        assert!(drawn(&s.doc, page) > before.0);
        assert_eq!(drawn(&s.doc, other), before.1);
        assert!(hs::hatch_of(&s.doc, s.doc.get(bundle).unwrap()).is_none());
    }

    #[test]
    fn a_custom_dimension_point_is_measured_to_in_a_cable_drawing_only() {
        // HPRT-043: the customized length is added to the placed dimension.
        use crate::harness_board_dims::{DIM_A_KEY, dimension};
        use crate::harness_points2d as p2;
        let mut s = sample::build(Document::new());
        let two = part_of(&s.doc, s.doc.get(s.connectors[3]).unwrap())
            .unwrap()
            .id;
        let window = hw::windows(&s.doc, two)[0].id;
        let d1 = [
            (p2::KIND_KEY, Value::Text(p2::DIMENSION.into())),
            (p2::NAME_KEY, Value::Text("D1".into())),
            (p2::X_KEY, Value::Dec(18.0)),
            (p2::Y_KEY, Value::Dec(0.0)),
            (p2::CUSTOM_LENGTH_KEY, Value::Dec(25.0)),
        ];
        put(&mut s.doc, window, p2::CLASS, &d1);
        let points = |s: &sample::Sample, b: ObjectId| {
            let b = s.doc.get(b).unwrap();
            symbol_points(&s.doc, b, &nb::layout(&s.doc, b))
        };
        let (nail, _) = s.drawing(DocKind::Nailboard, None, &settings());
        assert!(points(&s, nail).is_empty());
        let (cd, page) = s.drawing(DocKind::CableDrawing, None, &settings());
        let before = of_role(&s.doc, page, "auto_dimension").len();
        let found = points(&s, cd);
        let x4 = found.iter().find(|p| p.object == s.connectors[3]).unwrap();
        assert_eq!(x4.label, "X4: D1");
        let l = nb::layout(&s.doc, s.doc.get(cd).unwrap());
        let (cp, way) = l
            .points
            .iter()
            .find_map(|(n, cp)| Some((*cp, l.way(*n, x4.node).filter(|w| w.0 > 1.0)?.0)))
            .unwrap();
        let end = crate::harness_spot::Spot::Symbol {
            object: x4.object,
            point: x4.point,
        };
        let board = s.doc.get(cd).unwrap();
        let from = cp;
        let cs = dimension(&s.doc, board, from, end, false, 15.0, &settings()).unwrap();
        crate::command::apply_raw(&mut s.doc, cs);
        s.update(cd, &settings());
        let shown: f64 = crate::graphics::elements(&s.doc, page)
            .into_iter()
            .find(|e| !e.text(DIM_A_KEY).is_empty())
            .unwrap()
            .text(crate::dimension::MANUAL_KEY)
            .parse()
            .unwrap();
        assert!((shown - (way + 25.0)).abs() < 0.06, "{shown} {way}");
        // No dimension is made for it by itself.
        assert_eq!(of_role(&s.doc, page, "auto_dimension").len(), before);
    }

    #[test]
    fn a_dragged_control_point_lengthens_its_branch_and_no_dimension() {
        // HDOC-001: branches are shortened or extended by dragging; dimensions keep the real
        // lengths.
        let mut s = sample::build(Document::new());
        let (cd, page) = s.drawing(DocKind::CableDrawing, None, &settings());
        let before = nb::layout(&s.doc, s.doc.get(cd).unwrap());
        let shown = dims(&s.doc, page, "auto_dimension");
        let c = cd::stretch(&s.doc, s.doc.get(cd).unwrap(), s.tie.into(), 25.0).unwrap();
        crate::command::apply_raw(&mut s.doc, vec![c]);
        s.update(cd, &settings());
        let after = nb::layout(&s.doc, s.doc.get(cd).unwrap());
        for m in [s.tie, s.label] {
            let x = |l: &Layout| l.point(l.node_of(m).unwrap()).x;
            assert!((x(&after) - x(&before) - 25.0).abs() < 1e-9);
        }
        assert_eq!(dims(&s.doc, page, "auto_dimension"), shown);
    }

    #[test]
    fn each_kind_of_part_is_drawn_and_its_place_switch_leaves_it_out() {
        // HDOC-013 AC: with "place" off for labels, a derived nailboard has no label symbols.
        for kind in [DocKind::Nailboard, DocKind::CableDrawing] {
            let mut s = sample::build(Document::new());
            let (b, page) = s.drawing(kind, None, &settings());
            let of = |s: &sample::Sample, id: ObjectId, role: &str| {
                of_role(&s.doc, page, role)
                    .iter()
                    .filter(|e| crate::harness_board::source_of(e) == Some(id))
                    .count()
            };
            for (id, role) in [
                (s.tie, "cable_tie"),
                (s.label, "label"),
                (s.splice, "special"),
                (s.protection, "protection"),
                (s.looped, "loop"),
                (s.bundles[0], "bundle"),
                (s.cable, "cable"),
                (s.connectors[0], "symbol"),
            ] {
                assert!(of(&s, id, role) > 0, "{role} on a {}", kind.key());
            }
            with(
                &mut s,
                &[
                    ("label.place", hdi::Setting::Bool(false)),
                    ("loop.place", hdi::Setting::Bool(false)),
                ],
            );
            s.update(b, &settings());
            assert_eq!(of(&s, s.label, "label") + of(&s, s.looped, "loop"), 0);
            assert!(of(&s, s.tie, "cable_tie") > 0);
        }
    }

    #[test]
    fn the_set_s_line_and_text_settings_reach_every_kind() {
        let mut s = sample::build(Document::new());
        with(
            &mut s,
            &[
                ("bundle.color", hdi::Setting::Color(3)),
                ("bundle.line_type", hdi::Setting::Text("Dashed".into())),
                ("bundle.thickness", hdi::Setting::Number(0.7)),
                ("wire.apply_color", hdi::Setting::Bool(true)),
                ("pin.text_size", hdi::Setting::Number(5.0)),
                ("pin.note", hdi::Setting::Text("Pin and wire".into())),
                ("dimension.show_units", hdi::Setting::Bool(true)),
            ],
        );
        let (_, page) = s.drawing(DocKind::Nailboard, None, &settings());
        let b = of_role(&s.doc, page, "bundle")[0];
        assert_eq!(b.get(crate::format::COLOR_KEY), Some(&Value::Int(3)));
        assert_eq!(b.get(crate::format::LINE_TYPE_KEY), Some(&Value::Int(1)));
        assert_eq!(
            b.get(crate::graphics::LINE_THICKNESS_KEY),
            Some(&Value::Coord(0.7))
        );
        let red = page_color("RD").unwrap();
        assert!(
            of_role(&s.doc, page, "wire")
                .iter()
                .any(|e| e.get(crate::format::COLOR_KEY) == Some(&Value::Int(red)))
        );
        let label = of_role(&s.doc, page, "pin_label")[0];
        assert_eq!(label.get(crate::text::SIZE_KEY), Some(&Value::Coord(5.0)));
        assert_eq!(crate::harness_board_tables::tests::content(label), "1 W1");
        assert!(
            of_role(&s.doc, page, "dimension")
                .iter()
                .all(|e| e.text(crate::dimension::MANUAL_KEY).ends_with(" mm"))
        );
    }

    #[test]
    fn a_rounded_bend_keeps_the_true_length_along_its_arc() {
        // HDOC-031: a bending radius rounds the bend; the way along it stays true.
        let mut s = sample::build(Document::new());
        let (b, page) = s.drawing(DocKind::Nailboard, None, &settings());
        let bend = hpa::control_points(&s.doc, s.cable)[0].id;
        let c = nb::set_radius(&s.doc, s.doc.get(b).unwrap(), bend, 60.0).unwrap();
        crate::command::apply_raw(&mut s.doc, vec![c]);
        s.update(b, &settings());
        let way: f64 = of_role(&s.doc, page, "cable")
            .iter()
            .filter(|e| crate::harness_board::source_of(e) == Some(s.cable))
            .map(|e| match crate::graphics::shape_of(e) {
                Some(Shape::Line { a, b }) => (*b - *a).length(),
                Some(Shape::Arc(x)) => x.radius * x.sweep.abs().to_radians(),
                _ => 0.0,
            })
            .sum();
        let sharp: f64 = nb::layout(&s.doc, s.doc.get(b).unwrap())
            .segments
            .iter()
            .filter(|g| g.source == s.cable)
            .map(|g| g.length)
            .sum();
        assert!((way - sharp).abs() < 1e-6, "{way} {sharp}");
    }

    #[test]
    fn a_look_set_by_hand_a_layer_and_a_gone_source_are_handled_by_update() {
        // HDOC-006, HDOC-050 AC: update, and user hatches remain; removed sources go.
        use crate::command::Session;
        let mut s = sample::build(Document::new());
        let (board, page) = s.drawing(DocKind::Nailboard, None, &settings());
        let mut session = Session::new(s.doc, crate::props::PropertyRegistry::standard());
        let bundle = |doc: &Document| of_role(doc, page, "bundle")[0].id;
        let e = bundle(&session.doc);
        let (low, c) = crate::harness_board_layers::add(&session.doc, board, "Low").unwrap();
        session.commit("layer", vec![c]).unwrap();
        let (high, c) = crate::harness_board_layers::add(&session.doc, board, "High").unwrap();
        session.commit("layer", vec![c]).unwrap();
        let fill = crate::format::FILL_PATTERN_KEY;
        let cs = vec![
            Change::set(e, fill, Value::Text("brick".into())),
            Change::set(
                e,
                crate::harness_board_layers::ELEMENT_KEY,
                Value::Text(high.to_string()),
            ),
        ];
        session.commit("hatch", cs).unwrap();
        let refresh = |session: &mut Session| {
            let b = session.doc.get(board).unwrap();
            let cs = update(&session.doc, b, &settings(), 7).unwrap();
            session.commit("update", cs).unwrap();
        };
        refresh(&mut session);
        // The drawing order follows the layers, so it is looked for by its look.
        let (hatched, plain): (Vec<&Object>, Vec<&Object>) = of_role(&session.doc, page, "bundle")
            .into_iter()
            .partition(|e| e.get(fill) == Some(&Value::Text("brick".into())));
        assert_eq!(hatched.len(), 1);
        assert_ne!(hatched[0].id, e);
        let on = |e: &Object| {
            crate::harness_board_layers::layer_of(&session.doc, e)
                .unwrap()
                .id
        };
        assert_eq!(on(hatched[0]), high);
        assert!(plain.iter().all(|e| on(e) == low));
        // One harness deleted: outdated by it alone, and off the list after Update.
        let b = session.doc.get(board).unwrap();
        let all = nb::sources(b);
        let gone = all[0];
        let cs = vec![Change::Remove(gone.harness)];
        session.commit("delete", cs).unwrap();
        let b = session.doc.get(board).unwrap();
        assert!(nb::gone(&session.doc, &gone) && nb::source_outdated(&session.doc, b, &gone));
        refresh(&mut session);
        let b = session.doc.get(board).unwrap();
        assert!(!nb::sources(b).contains(&gone));
        assert!(!nb::outdated(&session.doc, b));
    }
}
