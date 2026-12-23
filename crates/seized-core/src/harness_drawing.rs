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
use crate::value::{Lang, MlText, Value};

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
fn page_color(text: &str) -> Option<i64> {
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
    let carrier =
        ObjectId::parse(o.text(crate::harness_ties::ON_PATH_KEY)).and_then(|p| doc.get(p));
    let end = |side| match carrier.map(|c| hpa::end(c, side)) {
        Some(hpa::End::Pin { placement, pin }) => (
            doc.get(placement)
                .map(|x| x.text(hd::NAME_KEY).to_string())
                .unwrap_or_default(),
            doc.get(pin)
                .map(|x| x.text(crate::harness_pins::DESIGNATION_KEY).to_string())
                .unwrap_or_default(),
        ),
        _ => Default::default(),
    };
    let ((connector_1, pin_1), (connector_2, pin_2)) = (end(hpa::EndSide::A), end(hpa::EndSide::B));
    let place = crate::harness_special::LabelPlace {
        name: carrier
            .map(|c| c.text(hd::NAME_KEY).to_string())
            .unwrap_or_default(),
        parent_cable: carrier
            .and_then(crate::harness_cable_place::cable_of)
            .and_then(|c| doc.get(c))
            .map(|c| c.text(hd::NAME_KEY).to_string())
            .unwrap_or_default(),
        connector_1,
        connector_2,
        pin_1,
        pin_2,
        ..Default::default()
    };
    let text = part_of(doc, o)
        .map(|p| crate::harness_special::resolve_label(doc, p, &place))
        .unwrap_or_default();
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

/// What part `o` on a path is drawn as at `at`, the path running along `direction`: its
/// default drawing, its 2D symbol, or both, as the set says. One of the two is always
/// drawn: with both off, or no symbol to show, it is the drawing.
fn mark_shapes(
    doc: &Document,
    o: &Object,
    set: &DisplaySet,
    at: Point,
    direction: f64,
) -> Vec<Shape> {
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
    let mut out = symbol;
    if drawing {
        let t = Transform::rotate(direction, pt(0.0, 0.0)).then(Transform::translate(at));
        out.extend(
            default_mark(doc, o, set)
                .into_iter()
                .map(|s| s.transform(&t)),
        );
    }
    out
}

/// How long part `m` is along its path on the drawing, mm.
pub(crate) fn mark_width(doc: &Document, m: ObjectId, set: &DisplaySet) -> f64 {
    doc.get(m)
        .and_then(|o| {
            mark_shapes(doc, o, set, pt(0.0, 0.0), 0.0)
                .iter()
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
}

/// An object a decoration can stand beside: its kind, itself, where it is and half its size
/// along and across the sheet.
type Decorated = (&'static str, ObjectId, Point, [f64; 2]);

impl Draw<'_> {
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
        let content = Value::MlText(MlText::single(Lang::new("en"), text));
        let (_, c) = crate::text::new_text(self.page, at, [(crate::text::CONTENT_KEY, content)]);
        self.add(c, of, role, own);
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

    /// The hatch of `o`: the set's own for its kind, else the object's.
    fn hatch(&self, kind: &str, o: &Object) -> Option<crate::harness_style::Hatch> {
        use crate::harness_style as hs;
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
            if !self.cable && self.set.flag("pin.show_terminal") {
                self.terminal(&p, at);
            }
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

    /// The 2D symbol of the wire terminal at wire end `p` (HDOC-013).
    fn terminal(&mut self, p: &Pin, at: Point) {
        use crate::harness_attached as ha;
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
            for s in hw::symbol_shapes(self.doc, part.id, hw::Use::Nailboard, at, dir) {
                self.shape(s, p.wire, "pin");
            }
        }
    }

    /// Each connectable object's 2D symbol, its connecting point on the longest wire's end,
    /// turned to the direction that wire comes in (HPRT-042, HPRT-044). A cable drawing shows
    /// a box for one without a symbol, and the name.
    fn symbols(&mut self) {
        let place = self.set.flag("connectable_symbol.place");
        for (pl, n, _) in self.l.symbols.clone() {
            let Some(o) = self.doc.get(pl) else { continue };
            let at = self.l.point(n);
            let moved = hbm::moved_of(self.doc, self.page, pl, "symbol");
            let by = moved.map_or(Transform::IDENTITY, |t| hbm::about(&t, at));
            let shapes: Vec<Shape> = symbol_places(self.doc, self.cable, &self.l, pl)
                .into_iter()
                .filter(|p| place || p.boxed)
                .flat_map(|p| p.shapes)
                .map(|s| s.transform(&by))
                .collect();
            let bounds = shapes
                .iter()
                .map(Shape::bounds)
                .reduce(seized_geom::Rect::union);
            for s in shapes {
                let own = moved.map(|t| (hbm::MOVED_KEY, hbm::moved_value(&t, at)));
                self.shape_as(s, pl, "symbol", own);
            }
            let Some(r) = bounds else { continue };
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
            let keep = moved.map(|t| (hbm::MOVED_KEY, hbm::moved_value(&t, at)));
            for s in mark_shapes(self.doc, o, &self.set, at, dir) {
                self.shape_as(s.transform(&by), m, kind, keep.clone());
            }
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

    /// The configuration's wire symbol on every wire (HDOC-013).
    fn wire_symbols(&mut self) {
        if !self.set.flag("wire_symbol.place") {
            return;
        }
        let number = self.set.text("wire_symbol.part");
        let Some(part) = crate::part_reference::stored(self.doc, &number, "").map(|p| p.id) else {
            return;
        };
        for (kind, o, on) in self.carriers() {
            let Some(at) = self.middle(&on).filter(|_| kind == "wire") else {
                continue;
            };
            for s in hw::symbol_shapes(self.doc, part, hw::Use::Nailboard, at, 0.0) {
                self.shape(s, o, "wire_symbol");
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
        let fmt = crate::value::DisplayFormat::from_settings(self.settings, Lang::new("en"));
        let project = self
            .doc
            .of_class(class::PROJECT)
            .find(|o| o.parent.is_none());
        for (kind, id, at, half) in self.decorated() {
            let Some(o) = self.doc.get(id) else { continue };
            let env = crate::formula::Env {
                doc: self.doc,
                object: Some(o),
                part: part_of(self.doc, o).or_else(|| {
                    crate::part_reference::stored(
                        self.doc,
                        o.text(hpa::PART_KEY),
                        o.text(hpa::VARIANT_KEY),
                    )
                }),
                document: o.parent.and_then(|d| self.doc.get(d)),
                project,
                format: &fmt,
            };
            let mut stacked: BTreeMap<Orientation, f64> = BTreeMap::new();
            for (d, shown) in set.decorate(kind, &env) {
                let used = stacked.entry(d.orientation).or_insert(0.0);
                let (dx, dy) = d.orientation.direction();
                let off = d.margin + *used;
                let to = at + pt(dx * (half[0] + off), dy * (half[1] + off));
                let mut height: f64 = 0.0;
                if let Some(part) = shown
                    .symbol
                    .then(|| crate::part_reference::stored(self.doc, &d.symbol, ""))
                    .flatten()
                {
                    let shapes =
                        hw::symbol_shapes(self.doc, part.id, hw::Use::Nailboard, to, d.rotation);
                    if let Some(r) = shapes
                        .iter()
                        .map(Shape::bounds)
                        .reduce(seized_geom::Rect::union)
                    {
                        height = r.max.y - r.min.y;
                    }
                    for s in shapes {
                        let color = (crate::format::COLOR_KEY, Value::Int(d.color));
                        self.shape_as(s, id, "decoration", [color]);
                    }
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

/// One of the symbols a connectable object is drawn by.
pub(crate) struct SymbolPlace {
    /// The assembly's or device's part it is of, counted among its graphical ones; none for
    /// the object's own symbol.
    pub item: Option<usize>,
    /// Its connecting point.
    pub at: Point,
    pub shapes: Vec<Shape>,
    /// A cable drawing's box for a part without a symbol.
    pub boxed: bool,
}

/// The symbols of connectable object `pl` on the drawing laid out as `l`: its own, or, for
/// an assembly or device not drawn by its own symbol (HWS-011), those of its parts, one
/// behind the other along the wire as they are inserted.
pub(crate) fn symbol_places(
    doc: &Document,
    cable: bool,
    l: &Layout,
    pl: ObjectId,
) -> Vec<SymbolPlace> {
    let Some((_, n, from)) = l.symbols.iter().find(|(o, ..)| *o == pl) else {
        return Vec::new();
    };
    let (a, b) = (l.point(*from), l.point(*n));
    let dir = if cable {
        l.direction(*n)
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
        let larger = Transform::scale(l.scale_at(*n), at);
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
    let Draw {
        set, l, mut out, ..
    } = d;
    // HDOC-032, HDOC-050: board dimensions measured again; HDOC-035: spider diagrams drawn
    // again (their old lines went with the derived content).
    out.extend(crate::harness_board_dims::refresh_dimensions(
        doc, page, &l, &set,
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
