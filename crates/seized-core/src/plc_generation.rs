//! PLC schematic generation (T6.10, ADR-0099; spec PLC-050…055): which devices a
//! selection lists, the macro variant each representation type takes, a row's status and
//! messages, the functions still to place, the page layout and the generated-page flag.
//!
//! The placing itself is FUN-028's placement through a macro, repeated: this module only
//! decides what is placed where.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::{Function, Representation};
use crate::object::{Document, Object, ObjectId};
use crate::page::PageType;
use crate::value::Value;
use seized_geom::{Point, Rect};

/// The page property marking a generated page (PLC-053): the [`Kind`] code it was made
/// for; empty ("No") keeps the page out of regeneration.
pub const GENERATED_KEY: &str = "plc.generated";
/// The page property naming the wiring macros placed for PLC points on a generated page
/// (PLC-051), one `<card id> <insertion>` per line, so regeneration removes them with
/// their device.
pub const WIRING_KEY: &str = "plc.wiring";
/// Project setting (PLC-025): the interruption macro of rack overviews.
pub const INTERRUPTION_SETTING: &str = "project.plc.rack_interruption_macro";

/// What a generation run makes pages of (PLC-050), in generation order: single-line,
/// multi-line, the I/O overviews, the rack overviews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    SingleLine,
    MultiLine,
    /// I/O overviews: the overview variant, once per card.
    Overview,
    /// Rack overviews: variant E, rack by rack (PLC-051).
    Rack,
}

/// The [`GENERATED_KEY`] code of rack overview pages, outside the representation codes.
const RACK_CODE: i64 = 100;

impl Kind {
    pub const ALL: [Kind; 4] = [
        Kind::SingleLine,
        Kind::MultiLine,
        Kind::Overview,
        Kind::Rack,
    ];

    /// The representation its functions are placed in.
    pub fn representation(self) -> Representation {
        match self {
            Kind::SingleLine => Representation::SingleLine,
            Kind::MultiLine => Representation::MultiLine,
            Kind::Overview | Kind::Rack => Representation::Overview,
        }
    }

    pub fn code(self) -> i64 {
        match self {
            Kind::Rack => RACK_CODE,
            k => k.representation().code(),
        }
    }

    pub fn from_code(code: i64) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.code() == code)
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Rack => "Rack overview",
            k => k.representation().label(),
        }
    }

    /// Drawn once per card rather than placed from unplaced functions (PLC-051).
    pub fn is_overview(self) -> bool {
        matches!(self, Kind::Overview | Kind::Rack)
    }

    /// The page type its pages get when the macro brings none.
    pub fn page_type(self) -> PageType {
        match self {
            Kind::SingleLine => PageType::SchematicSingleLine,
            Kind::MultiLine => PageType::SchematicMultiLine,
            Kind::Overview | Kind::Rack => PageType::Overview,
        }
    }
}

/// The PLC devices touched by functions `ids` (PLC-054: a device is listed whole), each by
/// its card: the PLC box flagged main function, else its first box. In first-touched order.
pub fn devices(doc: &Document, ids: &[ObjectId], c: &Completion) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for id in ids {
        let Some(o) = doc.get(*id) else { continue };
        if crate::plc::kind(o).is_none() {
            continue;
        }
        if let Some(card) = crate::plc::card(doc, o, c)
            && !out.contains(&card.id)
        {
            out.push(card.id);
        }
    }
    out
}

/// The PLC functions of the device of card `card` (its box and points).
pub fn functions(doc: &Document, card: ObjectId, c: &Completion) -> Vec<ObjectId> {
    crate::function::device_of(doc, card, c)
        .into_iter()
        .filter(|id| doc.get(*id).is_some_and(|o| crate::plc::kind(o).is_some()))
        .collect()
}

/// The functions of `card`'s device still to place in representation `rep` (ADR-0099):
/// its unplaced functions of that representation, the card first.
pub fn targets(
    doc: &Document,
    card: ObjectId,
    rep: Representation,
    c: &Completion,
) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = crate::function::device_of(doc, card, c)
        .into_iter()
        .filter(|id| {
            doc.get(*id).is_some_and(|o| {
                let f = Function(o);
                !f.is_placed(doc) && f.representation() == rep
            })
        })
        .collect();
    if let Some(k) = out.iter().position(|id| *id == card) {
        out[..=k].rotate_right(1);
    }
    out
}

/// The variant of a macro file that `kind` takes (ADR-0099): variant E for a rack overview
/// (PLC-051), else the first, by letter, whose representation is the kind's. `variants` are
/// (letter, representation code).
pub fn variant_for(variants: &[(char, Option<i64>)], kind: Kind) -> Option<char> {
    if kind == Kind::Rack {
        return variants.iter().find(|(l, _)| *l == 'E').map(|(l, _)| *l);
    }
    let rep = kind.representation();
    let mut v: Vec<&(char, Option<i64>)> = variants
        .iter()
        .filter(|(_, r)| *r == Some(rep.code()))
        .collect();
    v.sort_by_key(|(l, _)| *l);
    v.first().map(|(l, _)| *l)
}

/// A row's state (PLC-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// A file and a variant for every requested type.
    Green,
    /// A variant missing only for a type not requested.
    Yellow,
    /// No file, an unreadable one, or no variant for a requested type: skipped.
    Red,
}

/// One macro assignment message (PLC-055): the device's DT, the kind of pages concerned
/// (none: the whole row) and the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub object: String,
    pub representation: Option<Kind>,
    pub text: String,
}

/// The status of a row whose macro file has `variants` (`None`: no file or unreadable,
/// with `error` saying why), for the requested types `wanted`; the messages explaining it.
pub fn status(
    dt: &str,
    variants: Option<&[(char, Option<i64>)]>,
    error: &str,
    wanted: &[Kind],
) -> (Status, Vec<Message>) {
    let Some(variants) = variants else {
        return (
            Status::Red,
            vec![Message {
                object: dt.to_string(),
                representation: None,
                text: error.to_string(),
            }],
        );
    };
    let mut status = Status::Green;
    let mut messages = Vec::new();
    for kind in Kind::ALL {
        if variant_for(variants, kind).is_some() {
            continue;
        }
        if wanted.contains(&kind) {
            status = Status::Red;
            messages.push(Message {
                object: dt.to_string(),
                representation: Some(kind),
                text: match kind {
                    Kind::Rack => "The macro has no variant E for the rack overview".to_string(),
                    k => format!(
                        "The representation type {} does not exist in the macro",
                        k.label()
                    ),
                },
            });
        } else if status == Status::Green {
            status = Status::Yellow;
        }
    }
    (status, messages)
}

/// Where macros go on the pages of one representation type (ADR-0099): the first on a page
/// with its handle at the page origin, each further one past the extent of the one before,
/// rightwards when the plot frame reports vertically, downwards otherwise, while it stays
/// within the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// The sheet's width and height in mm.
    pub sheet: (f64, f64),
    pub vertical: bool,
    /// Where the next handle goes on the current page; none: the page is new and empty.
    next: Option<Point>,
}

impl Layout {
    pub fn new(sheet: (f64, f64), vertical: bool) -> Layout {
        Layout {
            sheet,
            vertical,
            next: None,
        }
    }

    /// Starts a new page.
    pub fn new_page(&mut self) {
        self.next = None;
    }

    /// The handle position of a macro of `extent` (relative to its handle) on the current
    /// page, and the page advanced past it; `None` when it does not fit on what is left of
    /// the page, which then needs a new one. A macro on an empty page always goes in.
    pub fn place(&mut self, extent: Rect) -> Option<Point> {
        let at = self.next.unwrap_or(Point::new(0.0, 0.0));
        let fresh = self.next.is_none();
        let inside = |p: Point| {
            let tol = 1e-6;
            p.x + extent.min.x >= -tol
                && p.y + extent.min.y >= -tol
                && p.x + extent.max.x <= self.sheet.0 + tol
                && p.y + extent.max.y <= self.sheet.1 + tol
        };
        if !fresh && !inside(at) {
            return None;
        }
        self.next = Some(if self.vertical {
            Point::new(at.x + extent.max.x - extent.min.x, at.y)
        } else {
            Point::new(at.x, at.y - (extent.max.y - extent.min.y))
        });
        Some(at)
    }
}

/// Prepares a macro's `objects` as the I/O overview of a device whose identifying blocks
/// are `dt` (PLC-051): overview functions are not placed from unplaced ones but drawn
/// once per card, so its functions take the device's DT, are overview functions whatever
/// they were drawn as, and none of them is main.
pub fn as_overview(objects: &mut [Object], dt: &[(crate::identifier::Block, Option<Value>)]) {
    for o in objects
        .iter_mut()
        .filter(|o| o.class == crate::function::CLASS)
    {
        for (b, v) in dt {
            match v {
                Some(v) => {
                    o.props.insert_raw(b.key(), 0, v.clone());
                }
                None => {
                    o.props.remove(b.key(), 0);
                }
            }
        }
        o.props
            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(false));
        o.props.insert_raw(
            crate::function::REPRESENTATION_KEY,
            0,
            Value::Int(Representation::Overview.code()),
        );
    }
}

/// The extent of `objects` (a macro's, relative to its handle): their shapes' bounds.
pub fn extent(objects: &[Object]) -> Option<Rect> {
    objects
        .iter()
        .filter_map(crate::graphics::shape_of)
        .map(|s| s.bounds())
        .reduce(|a, b| Rect {
            min: Point::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
            max: Point::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
        })
}

/// The kind page `p` was generated for; none for a page not generated or whose flag was
/// cleared (PLC-053).
pub fn generated(p: &Object) -> Option<Kind> {
    match p.get(GENERATED_KEY) {
        Some(Value::Int(c)) => Kind::from_code(*c),
        _ => None,
    }
}

/// Where the handle of a wiring macro of point `o` on `page` can lie (PLC-050): on the point,
/// and last on the next grid point in its direction, where generation puts it. A point whose
/// symbol gives no connection point has its insertion point only.
pub fn wiring_spots(doc: &Document, o: &Object, page: &Object) -> Vec<Point> {
    match crate::connection::object_points(doc, o).first() {
        Some(p) => {
            let grid = crate::page::PageRef(page).grid_mm();
            vec![p.at, wiring_handle(p.at, p.direction, grid)]
        }
        None => crate::component::insertion_point(o).into_iter().collect(),
    }
}

/// Where a wiring macro's handle goes for a point at `at` facing `direction` (PLC-051): the
/// next grid point beyond it in that direction, on the page's `grid`.
fn wiring_handle(at: Point, direction: crate::symbol::Direction, grid: f64) -> Point {
    let v = direction.vector();
    let step = |x: f64, d: f64| {
        if d == 0.0 || grid <= 0.0 {
            return x;
        }
        let k = x / grid;
        let n = if d > 0.0 {
            (k + 1e-6).floor() + 1.0
        } else {
            (k - 1e-6).ceil() - 1.0
        };
        n * grid
    };
    Point::new(step(at.x, v.x), step(at.y, v.y))
}

/// A wiring macro generation placed on a page (PLC-051): for which card, as which macro
/// insertion, at which point and from which file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wiring {
    pub card: String,
    pub instance: String,
    /// The point's connection point designation; it can hold spaces.
    pub point: String,
    pub file: String,
}

/// The wiring insertions page `p` records (PLC-051): one a line, the card, the insertion and
/// the point separated by spaces, the file behind a tab.
pub fn wiring_of(p: &Object) -> Vec<Wiring> {
    p.text(WIRING_KEY)
        .lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, ' ');
            let (card, instance) = (parts.next()?, parts.next()?);
            let (point, file) = parts.next().and_then(|r| r.split_once('\t'))?;
            Some(Wiring {
                card: card.into(),
                instance: instance.into(),
                point: point.into(),
                file: file.into(),
            })
        })
        .collect()
}

/// The change making `wiring` the wiring record of page `p`.
pub fn set_wiring(p: ObjectId, wiring: &[Wiring]) -> Change {
    let lines: Vec<String> = wiring
        .iter()
        .map(|w| format!("{} {} {}\t{}", w.card, w.instance, w.point, w.file))
        .collect();
    Change::SetProp {
        id: p,
        key: WIRING_KEY.into(),
        slot: 0,
        value: (!lines.is_empty()).then(|| Value::Text(lines.join("\n"))),
    }
}

/// The wiring macros already placed at the points of `card` (PLC-050): the macro file by
/// connection point designation. Generation's own are recorded on their page, while one of
/// their objects is still there; one placed by hand is found by its macro box, whose handle
/// lies on the point or on the next grid point in its direction, and `file_of` finds the
/// file of the box's macro name.
pub fn placed_wiring(
    doc: &Document,
    card: ObjectId,
    c: &Completion,
    file_of: impl Fn(&str) -> Option<String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let id = card.to_string();
    for f in functions(doc, card, c) {
        let Some(o) = doc.get(f).filter(|o| crate::plc::is_point(o)) else {
            continue;
        };
        let point = o
            .props
            .get(crate::symbol::POINT_DESIGNATION, 1)
            .and_then(Value::as_text)
            .map_or("", str::trim);
        let page = o
            .parent
            .and_then(|p| doc.get(p))
            .filter(|p| p.class == crate::props::class::PAGE);
        let (false, Some(page)) = (point.is_empty() || out.contains_key(point), page) else {
            continue;
        };
        let recorded = wiring_of(page).into_iter().find(|w| {
            w.card == id
                && w.point == point
                && doc
                    .children(page.id)
                    .any(|x| x.text(crate::macros::INSTANCE_KEY) == w.instance)
        });
        let by_hand = || {
            let spots = wiring_spots(doc, o, page);
            crate::macro_box::on_page(doc, page.id)
                .into_iter()
                .filter(|b| {
                    let handle = crate::macro_box::settings(b)
                        .handle
                        .map(|(x, y)| Point::new(x, y))
                        .or_else(|| crate::macro_box::default_handle(b));
                    handle
                        .is_some_and(|h| spots.iter().any(|q| (q.x - h.x).hypot(q.y - h.y) < 1e-6))
                })
                .find_map(|b| file_of(b.text(crate::macro_box::NAME_KEY)))
        };
        if let Some(file) = recorded.map(|w| w.file).or_else(by_hand) {
            out.insert(point.to_string(), file);
        }
    }
    out
}

/// The page per representation type (in [`Kind::ALL`] order) that `card`'s functions are
/// placed on already (PLC-054), the first of `pages`, which is the project's page order.
/// A rack overview is told from an I/O overview by the generated page it lies on.
pub fn placed_pages(
    doc: &Document,
    card: ObjectId,
    pages: &[ObjectId],
    c: &Completion,
) -> [Option<ObjectId>; 4] {
    let placed: Vec<(ObjectId, Representation)> = functions(doc, card, c)
        .into_iter()
        .filter_map(|f| doc.get(f))
        .filter_map(|o| Some((o.parent?, crate::function::Function(o).representation())))
        .collect();
    Kind::ALL.map(|kind| {
        pages.iter().copied().find(|p| {
            let on_rack = doc.get(*p).and_then(generated) == Some(Kind::Rack);
            on_rack == (kind == Kind::Rack) && placed.contains(&(*p, kind.representation()))
        })
    })
}

/// What regenerating `rep` for `devices` gives up (PLC-053): the generated pages of `rep`
/// holding their placed functions, those functions, and the other objects on these pages
/// that came with the same macro insertions or with their wiring macros (graphics, texts,
/// placeholder objects, the functions of other devices a macro brings).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Regeneration {
    pub pages: Vec<ObjectId>,
    pub functions: Vec<ObjectId>,
    pub others: Vec<ObjectId>,
}

pub fn regeneration(
    doc: &Document,
    devices: &[ObjectId],
    kind: Kind,
    c: &Completion,
) -> Regeneration {
    let mut out = Regeneration::default();
    let mut instances: Vec<String> = Vec::new();
    for card in devices {
        for f in functions(doc, *card, c) {
            let Some(o) = doc.get(f) else { continue };
            let Some(page) = o.parent.and_then(|p| doc.get(p)) else {
                continue;
            };
            if page.class == crate::props::class::PAGE && generated(page) == Some(kind) {
                out.functions.push(f);
                if !out.pages.contains(&page.id) {
                    out.pages.push(page.id);
                }
                let i = o.text(crate::macros::INSTANCE_KEY);
                if !i.is_empty() && !instances.iter().any(|x| x == i) {
                    instances.push(i.to_string());
                }
            }
        }
    }
    for page in &out.pages {
        // PLC-051: the wiring macros placed for these devices go with them.
        if let Some(p) = doc.get(*page) {
            for w in wiring_of(p) {
                if devices.iter().any(|d| d.to_string() == w.card)
                    && !instances.contains(&w.instance)
                {
                    instances.push(w.instance);
                }
            }
        }
        for o in doc.children(*page) {
            if !out.functions.contains(&o.id)
                && instances
                    .iter()
                    .any(|i| i == o.text(crate::macros::INSTANCE_KEY))
            {
                out.others.push(o.id);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_by_representation_and_status() {
        // PLC-055 AC: a card lacking a multi-line variant lists one message naming the card
        // and multi-line; not asked for, it is only yellow. PLC-051: a rack overview takes
        // variant E.
        let single = Some(Representation::SingleLine.code());
        let multi = Some(Representation::MultiLine.code());
        let vs = [('C', multi), ('B', single), ('A', multi)];
        assert_eq!(variant_for(&vs, Kind::MultiLine), Some('A'));
        assert_eq!(variant_for(&vs, Kind::SingleLine), Some('B'));
        assert_eq!(variant_for(&vs, Kind::Rack), None);
        let only_single = [('A', single)];
        let (s, m) = status("-A1", Some(&only_single), "", &[Kind::MultiLine]);
        assert_eq!(s, Status::Red);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].object, "-A1");
        assert!(m[0].text.contains("Multi-line"), "{}", m[0].text);
        let (s, m) = status("-A1", Some(&only_single), "", &[Kind::SingleLine]);
        assert_eq!((s, m.len()), (Status::Yellow, 0));
        let both = [Kind::SingleLine, Kind::MultiLine];
        assert_eq!(
            status("-A1", Some(&vs), "", &both).0,
            Status::Yellow,
            "no overview"
        );
        let overview = Some(Representation::Overview.code());
        let all = [
            ('A', overview),
            ('B', single),
            ('C', multi),
            ('E', overview),
        ];
        assert_eq!(variant_for(&all, Kind::Rack), Some('E'));
        assert_eq!(variant_for(&all, Kind::Overview), Some('A'));
        assert_eq!(status("-A1", Some(&all), "", &Kind::ALL).0, Status::Green);
        let (s, m) = status("-A1", None, "No macro", &Kind::ALL);
        assert_eq!((s, m[0].text.as_str()), (Status::Red, "No macro"));
        // Rack pages are told apart from I/O overview pages.
        for k in Kind::ALL {
            assert_eq!(Kind::from_code(k.code()), Some(k));
        }
    }

    #[test]
    fn a_wiring_handle_goes_on_the_next_grid_point_in_the_points_direction() {
        use crate::symbol::Direction;
        let p = Point::new(40.0, 200.0);
        assert_eq!(
            wiring_handle(p, Direction::Down, 4.0),
            Point::new(40.0, 196.0)
        );
        assert_eq!(
            wiring_handle(p, Direction::Right, 4.0),
            Point::new(44.0, 200.0)
        );
        // Off the grid: the next grid line beyond it.
        let q = Point::new(41.0, 201.0);
        assert_eq!(
            wiring_handle(q, Direction::Up, 4.0),
            Point::new(41.0, 204.0)
        );
        assert_eq!(
            wiring_handle(q, Direction::Left, 4.0),
            Point::new(40.0, 201.0)
        );
    }

    #[test]
    fn macros_follow_one_another_until_the_page_is_full() {
        let r = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(150.0, 100.0),
        };
        let mut l = Layout::new((420.0, 297.0), true);
        assert_eq!(l.place(r), Some(Point::new(0.0, 0.0)));
        assert_eq!(l.place(r), Some(Point::new(150.0, 0.0)));
        assert_eq!(l.place(r), None, "450 mm leave the sheet");
        l.new_page();
        assert_eq!(l.place(r), Some(Point::new(0.0, 0.0)));
        // Horizontal reporting goes downwards, from a handle at the top.
        let top = Rect {
            min: Point::new(0.0, -100.0),
            max: Point::new(150.0, 0.0),
        };
        let mut l = Layout::new((420.0, 297.0), false);
        l.next = Some(Point::new(0.0, 297.0));
        assert_eq!(l.place(top), Some(Point::new(0.0, 297.0)));
        assert_eq!(l.place(top), Some(Point::new(0.0, 197.0)));
        assert_eq!(l.place(top), None, "97 mm less 100 leave the sheet");
        // A macro larger than the sheet still goes on an empty page.
        l.new_page();
        let big = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(900.0, 900.0),
        };
        assert_eq!(l.place(big), Some(Point::new(0.0, 0.0)));
    }

    #[test]
    fn a_wiring_macro_placed_by_hand_is_found_by_its_macro_box() {
        // PLC-050: the box's handle lies on the point, or on the next grid point; the macro
        // of a box elsewhere is another's.
        use crate::plc::tests::{DI, P, c};
        use seized_geom::{Shape, pt};
        let file = |name: &str| Some(format!("{name}.file"));
        for (at, found) in [(pt(40.0, 200.0), true), (pt(100.0, 100.0), false)] {
            let mut p = P::new(PageType::SchematicMultiLine);
            let card = p.add(crate::plc::BOX_DEFINITION, "A1", None, &[]);
            p.point(DI, "A1", pt(40.0, 200.0), "1", &[]);
            let outline = Shape::Rectangle {
                corner: pt(at.x, at.y - 10.0),
                width: 10.0,
                height: 10.0,
                angle: 0.0,
            };
            let (id, insert) =
                crate::macro_box::new(p.page, outline, crate::macro_box::Usage::Referencing);
            let name = Change::set(id, crate::macro_box::NAME_KEY, Value::Text("Wire".into()));
            p.s.commit("box", vec![insert, name]).unwrap();
            let wiring = placed_wiring(&p.s.doc, card, &c(), file);
            let expected: Vec<(String, String)> = found
                .then(|| ("1".to_string(), "Wire.file".to_string()))
                .into_iter()
                .collect();
            assert_eq!(wiring.into_iter().collect::<Vec<_>>(), expected);
        }
    }
}
