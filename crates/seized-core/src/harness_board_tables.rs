//! Tables and balloons on nailboards (T10.67, T10.68; spec HDOC-019, HDOC-023, HDOC-025,
//! HDOC-026, HDOC-027, HDOC-028, HLIB-076).
//!
//! A board table is a table (HLIB-062's group with its generated lines and texts) whose
//! cells come from the board's harnesses, by its kind: the bills of materials, the
//! accessory list, the wire list (with each wire's raster cells), the wire harnesses, the
//! content at a control point, a connectable object's pins and wires, or drawing notes
//! from a text file. It remembers its kind, its subject (the control point, the object or
//! the notes), its hidden columns and its filter, and Update fills it again. Hiding a
//! column in several tables of one kind hides it in each.
//!
//! A balloon is a circle beside a part's symbol with the part's number in the bill of
//! materials: its project BOM ID when it has one, else its row in the aggregated bill. A
//! part kept out of bills of materials gets an empty balloon (HLIB-076). Running the
//! command again adds the balloons that are missing, so a deleted one comes back.

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_nailboard as nb;
use crate::harness_path_parts::{self as pp, Line};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_table::{self as ht, Table};
use crate::object::{Document, Object, ObjectId};
use crate::table_filter::Filter;
use crate::value::Value;

/// A board table's kind, [`Kind::key`], on its group.
pub const KIND_KEY: &str = "harness_board_table.kind";
/// Its hidden columns, space-separated keys.
pub const HIDDEN_KEY: &str = "harness_board_table.hidden";
/// Its subject: the control point of a content table, the placement of a connectable
/// object table.
pub const SUBJECT_KEY: &str = "harness_board_table.subject";
/// Its filter (HDOC-019), as text.
pub const FILTER_KEY: &str = "harness_board_table.filter";
/// A notes table's file, its text as last read and its column separator (HDOC-027).
pub const NOTES_FILE_KEY: &str = "harness_board_table.notes_file";
pub const NOTES_TEXT_KEY: &str = "harness_board_table.notes_text";
pub const NOTES_SEPARATOR_KEY: &str = "harness_board_table.notes_separator";
/// A drawing header's unlocked fields (HDOC-033): `field<TAB>value` per line.
pub const HEADER_KEY: &str = "harness_board_table.header";
/// A balloon's part placement.
pub const BALLOON_KEY: &str = "harness_board.balloon_of";
const BALLOON_RADIUS: f64 = 4.0;
const COLUMN_WIDTH: f64 = 30.0;
const ROW_HEIGHT: f64 = 6.0;

/// The board tables (HDOC-026, HDOC-027, HDOC-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One row per part, with its quantity.
    Bom,
    /// One row per placed object.
    BomSingleLine,
    /// The accessories of the drawing's parts.
    Accessories,
    /// Every wire of the drawing, from and to, with its raster cells.
    WireList,
    /// The wire harnesses the drawing was built from.
    Harnesses,
    /// What leaves a control point.
    Content,
    /// A connectable object's pins and their wires.
    Connector,
    /// Notes from a text file.
    Notes,
    /// The drawing header: the General info's fields (HDOC-033).
    Header,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Bom,
        Kind::BomSingleLine,
        Kind::Accessories,
        Kind::WireList,
        Kind::Harnesses,
        Kind::Content,
        Kind::Connector,
        Kind::Notes,
        Kind::Header,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Bom => "bom",
            Kind::BomSingleLine => "bom_single_line",
            Kind::Accessories => "accessories",
            Kind::WireList => "wire_list",
            Kind::Harnesses => "harnesses",
            Kind::Content => "content",
            Kind::Connector => "connector",
            Kind::Notes => "notes",
            Kind::Header => "header",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Bom => "Bill of materials",
            Kind::BomSingleLine => "Bill of materials (single line)",
            Kind::Accessories => "Accessory list",
            Kind::WireList => "Wire list",
            Kind::Harnesses => "Wire harnesses",
            Kind::Content => "Bundle content",
            Kind::Connector => "Connectable object",
            Kind::Notes => "Drawing notes",
            Kind::Header => "Drawing header",
        }
    }

    pub fn of(k: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|x| x.key() == k)
    }

    /// Whether the kind needs a subject: a control point (content) or a placement
    /// (connectable object).
    pub fn needs_subject(self) -> bool {
        matches!(self, Kind::Content | Kind::Connector)
    }

    /// Its columns: key and caption.
    pub fn columns(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Kind::Bom => &[
                ("no", "No."),
                ("part", "Part number"),
                ("variant", "Variant"),
                ("quantity", "Quantity"),
            ],
            Kind::BomSingleLine => &[
                ("no", "No."),
                ("name", "Name"),
                ("part", "Part number"),
                ("variant", "Variant"),
            ],
            Kind::Accessories => &[
                ("host", "Host"),
                ("part", "Part number"),
                ("variant", "Variant"),
                ("amount", "Amount"),
            ],
            Kind::WireList => &[
                ("name", "Name"),
                ("from_object", "From object"),
                ("from_pin", "From pin"),
                ("to_object", "To object"),
                ("to_pin", "To pin"),
                ("length", "Length"),
                ("color", "Color"),
                ("position", "Raster position"),
            ],
            Kind::Harnesses => &[("name", "Name"), ("members", "Members")],
            Kind::Content => &[("name", "Name"), ("kind", "Kind"), ("part", "Part number")],
            Kind::Connector => &[
                ("pin", "Pin"),
                ("wire", "Wire"),
                ("to_object", "To object"),
                ("to_pin", "To pin"),
            ],
            Kind::Notes => &[("no", "No."), ("name", "Name"), ("note", "Note")],
            Kind::Header => &[("field", "Field"), ("value", "Value")],
        }
    }
}

/// What a board table shows: its kind, subject, notes and filter.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spec {
    pub kind: Option<Kind>,
    pub subject: Option<ObjectId>,
    /// A notes table's file, its text and its separator.
    pub notes: Option<(String, String, char)>,
    pub filter: Option<Filter>,
    /// A header's unlocked fields and their own values.
    pub header: Vec<(String, String)>,
}

impl Spec {
    pub fn new(kind: Kind) -> Spec {
        Spec {
            kind: Some(kind),
            ..Spec::default()
        }
    }

    /// The spec a table group carries.
    pub fn of(g: &Object) -> Spec {
        let file = g.text(NOTES_FILE_KEY);
        Spec {
            kind: Kind::of(g.text(KIND_KEY)),
            subject: ObjectId::parse(g.text(SUBJECT_KEY)),
            notes: (!file.is_empty()).then(|| {
                (
                    file.to_string(),
                    g.text(NOTES_TEXT_KEY).to_string(),
                    g.text(NOTES_SEPARATOR_KEY).chars().next().unwrap_or(';'),
                )
            }),
            filter: crate::table_filter::parse(g.text(FILTER_KEY))
                .ok()
                .flatten(),
            header: g
                .text(HEADER_KEY)
                .lines()
                .filter_map(|l| l.split_once('\t'))
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        }
    }

    /// The changes writing this spec onto group `g`.
    fn store(&self, g: ObjectId, hidden: &[String]) -> Vec<Change> {
        let text = |v: String| Value::Text(v);
        let (file, notes, sep) = self.notes.clone().unwrap_or_default();
        vec![
            Change::set(g, KIND_KEY, text(self.kind.map_or("", Kind::key).into())),
            Change::set(g, HIDDEN_KEY, text(hidden.join(" "))),
            Change::set(
                g,
                SUBJECT_KEY,
                text(self.subject.map(|s| s.to_string()).unwrap_or_default()),
            ),
            Change::set(
                g,
                FILTER_KEY,
                text(self.filter.as_ref().map(Filter::text).unwrap_or_default()),
            ),
            Change::set(g, NOTES_FILE_KEY, text(file)),
            Change::set(g, NOTES_TEXT_KEY, text(notes)),
            Change::set(
                g,
                HEADER_KEY,
                text(
                    self.header
                        .iter()
                        .map(|(a, b)| format!("{a}\t{b}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
            ),
            Change::set(
                g,
                NOTES_SEPARATOR_KEY,
                text(if sep == '\0' {
                    String::new()
                } else {
                    sep.to_string()
                }),
            ),
        ]
    }
}

/// The objects of `board`'s harnesses: their members and the accessories on them.
fn objects<'d>(doc: &'d Document, board: &Object) -> Vec<&'d Object> {
    nb::source_objects(doc, &nb::sources(board))
}

/// The aggregated bill of materials of `board`'s harnesses.
pub fn bom(doc: &Document, board: &Object) -> Vec<Line> {
    pp::bill_of_materials_of(doc, &objects(doc, board))
}

/// The numbers of the bill's lines on `board` (HDOC-015, HDOC-025): by the display set's
/// numbering of the part's type when it has one (its own counter per type, a range over the
/// quantity when a delimiter is set, with prefix and suffix), else the project BOM ID, else
/// the line's row.
pub fn numbers(doc: &Document, board: &Object, lines: &[Line]) -> Vec<String> {
    let set = crate::harness_display::active(doc, board);
    let mut counters: std::collections::BTreeMap<String, usize> = Default::default();
    lines
        .iter()
        .enumerate()
        .map(|(row, l)| {
            let t = crate::part_reference::stored(doc, &l.number, &l.variant)
                .and_then(crate::harness_library::item_type)
                .map(|t| t.key().to_string());
            match t.as_ref().and_then(|t| Some((t, set.numbering.get(t)?))) {
                Some((t, n)) => {
                    let next = counters.entry(t.clone()).or_insert(1);
                    let first = *next;
                    let span = if n.delimiter.is_empty() {
                        1
                    } else {
                        l.quantity.max(1)
                    };
                    *next += span;
                    let body = if span > 1 {
                        format!("{first}{}{}", n.delimiter, first + span - 1)
                    } else {
                        first.to_string()
                    };
                    format!("{}{body}{}", n.prefix, n.suffix)
                }
                None => crate::harness_bom::id_of(doc, &l.number, &l.variant)
                    .unwrap_or_else(|| (row + 1).to_string()),
            }
        })
        .collect()
}

/// The number part `number` (`variant`) goes by on `board` (HDOC-025): its line's in
/// [`numbers`]; none when it is not in the bill.
pub fn number_of(
    doc: &Document,
    board: &Object,
    lines: &[Line],
    number: &str,
    variant: &str,
) -> Option<String> {
    let row = lines
        .iter()
        .position(|l| l.number == number && l.variant == variant)?;
    numbers(doc, board, lines).into_iter().nth(row)
}

/// A wire end's object and pin names.
fn end_names(doc: &Document, e: End) -> (String, String) {
    match e {
        End::Pin { placement, pin } => (
            doc.get(placement)
                .map(|o| o.text(hd::NAME_KEY).to_string())
                .unwrap_or_default(),
            doc.get(pin)
                .map(|o| o.text(crate::harness_pins::DESIGNATION_KEY).to_string())
                .unwrap_or_default(),
        ),
        End::Aux(a) => (
            doc.get(a)
                .map(|o| o.text(hd::NAME_KEY).to_string())
                .unwrap_or_default(),
            String::new(),
        ),
        End::Free(_) => (String::new(), String::new()),
    }
}

/// `drawing notes` text read as rows: name and note per line, split at `sep`.
pub fn notes(text: &str, sep: char) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| match l.split_once(sep) {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
            None => (String::new(), l.trim().to_string()),
        })
        .collect()
}

/// A drawing header's fields and their values from the General info (HDOC-002, HDOC-033).
pub fn header_fields(board: &Object) -> Vec<(&'static str, String)> {
    use crate::harness_project as hpj;
    let settings = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
    let fmt = crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
    let v = |k: &str| board.get(k).map(|v| v.display(&fmt)).unwrap_or_default();
    vec![
        ("Name", board.text(hpj::NAME_KEY).to_string()),
        ("Creation date", v(hpj::CREATED_KEY)),
        ("Last modification", v(hpj::MODIFIED_KEY)),
        ("Creator", board.text(hpj::CREATOR_KEY).to_string()),
        ("Revision", board.text(hd::REVISION_KEY).to_string()),
        (
            "Scale",
            board.text(crate::harness_board::SCALE_KEY).to_string(),
        ),
        ("Description", board.text(hpj::DESCRIPTION_KEY).to_string()),
    ]
}

/// Lock value (HDOC-033): header `g`'s field `field` unlocked with its own `value`, or
/// locked again to the General info's (`None`). The General info is never changed.
pub fn set_header_field(
    doc: &Document,
    board: &Object,
    g: ObjectId,
    field: &str,
    value: Option<&str>,
) -> Result<Vec<Change>, String> {
    let o = doc.get(g).ok_or("The header is gone")?;
    let mut spec = Spec::of(o);
    if spec.kind != Some(Kind::Header) {
        return Err("Not a drawing header".into());
    }
    spec.header.retain(|(f, _)| f != field);
    if let Some(v) = value {
        spec.header
            .push((field.to_string(), v.replace(['\n', '\t'], " ")));
    }
    Ok(redraw(doc, board, o, &spec, &hidden(o)))
}

/// The rows of `spec`, each as column key and value.
fn rows<'a>(doc: &Document, board: &Object, spec: &Spec) -> Vec<Vec<(&'a str, String)>> {
    let lines = bom(doc, board);
    let mut rows: Vec<Vec<(&str, String)>> = Vec::new();
    match spec.kind {
        None => {}
        Some(Kind::Bom) => {
            for l in &lines {
                rows.push(vec![
                    (
                        "no",
                        number_of(doc, board, &lines, &l.number, &l.variant).unwrap_or_default(),
                    ),
                    ("part", l.number.clone()),
                    ("variant", l.variant.clone()),
                    ("quantity", l.quantity.to_string()),
                ]);
            }
        }
        Some(Kind::BomSingleLine) => {
            for o in objects(doc, board)
                .into_iter()
                .filter(|o| o.class == hd::PLACEMENT_CLASS)
            {
                let (n, v) = (o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY));
                rows.push(vec![
                    (
                        "no",
                        number_of(doc, board, &lines, n, v).unwrap_or_default(),
                    ),
                    ("name", o.text(hd::NAME_KEY).to_string()),
                    ("part", n.to_string()),
                    ("variant", v.to_string()),
                ]);
            }
        }
        Some(Kind::Accessories) => {
            use crate::harness_accessories as ha;
            for a in objects(doc, board)
                .into_iter()
                .filter(|o| o.class == ha::CLASS)
            {
                let host = ObjectId::parse(a.text(ha::HOST_KEY))
                    .and_then(|h| doc.get(h))
                    .map(|h| h.text(hd::NAME_KEY).to_string())
                    .unwrap_or_default();
                rows.push(vec![
                    ("host", host),
                    ("part", a.text(ha::PART_KEY).to_string()),
                    ("variant", a.text(ha::VARIANT_KEY).to_string()),
                    (
                        "amount",
                        match a.text(ha::AMOUNT_KEY) {
                            "" => "1".to_string(),
                            t => t.to_string(),
                        },
                    ),
                ]);
            }
        }
        Some(Kind::WireList) => {
            // HDOC-028: where each end lies on the board, in the raster's cells.
            let raster = crate::harness_board_raster::of_board(doc, board.id)
                .map(crate::harness_board_raster::Raster::of);
            let l = nb::layout(doc, board);
            let at = |wire: ObjectId, side: EndSide| {
                l.pins
                    .iter()
                    .find(|p| p.wire == wire && p.side == side)
                    .map(|p| l.point(p.node))
            };
            for w in objects(doc, board)
                .into_iter()
                .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire")
            {
                let (fo, fp) = end_names(doc, hpa::end(w, EndSide::A));
                let (to, tp) = end_names(doc, hpa::end(w, EndSide::B));
                let position = raster
                    .map(|r| {
                        crate::harness_board_raster::span(
                            &r,
                            at(w.id, EndSide::A),
                            at(w.id, EndSide::B),
                        )
                    })
                    .unwrap_or_default();
                rows.push(vec![
                    ("name", w.text(hd::NAME_KEY).to_string()),
                    ("from_object", fo),
                    ("from_pin", fp),
                    ("to_object", to),
                    ("to_pin", tp),
                    (
                        "length",
                        format!(
                            "{} mm",
                            (crate::harness_routing::length(doc, w) * 10.0).round() / 10.0
                        ),
                    ),
                    ("color", w.text(hpa::COLOR_KEY).to_string()),
                    ("position", position),
                ]);
            }
        }
        Some(Kind::Harnesses) => {
            for s in nb::sources(board) {
                let n = crate::harness_groups::members(doc, s.document, s.harness).len();
                rows.push(vec![
                    (
                        "name",
                        doc.get(s.harness)
                            .map(|h| h.text(hd::NAME_KEY).to_string())
                            .unwrap_or_default(),
                    ),
                    ("members", n.to_string()),
                ]);
            }
        }
        Some(Kind::Content) => {
            // HDOC-027: the paths running through the control point's place on the board.
            let Some(cp) = spec.subject.and_then(|c| doc.get(c)) else {
                return rows;
            };
            let at =
                hpa::CP_POSITION_KEYS.map(|k| cp.get(k).and_then(Value::as_dec).unwrap_or(0.0));
            for p in objects(doc, board)
                .into_iter()
                .filter(|o| o.class == hd::PATH_CLASS)
            {
                let through = hpa::points(doc, p).iter().any(|q| {
                    (q.at.x - at[0]).abs() < 1e-6
                        && (q.at.y - at[1]).abs() < 1e-6
                        && (q.at.z - at[2]).abs() < 1e-6
                }) || crate::harness_routing::routed(p)
                    .iter()
                    .any(|r| Some(r.organizer) == cp.parent);
                if through {
                    rows.push(vec![
                        ("name", p.text(hd::NAME_KEY).to_string()),
                        ("kind", p.text(hd::PATH_KIND_KEY).to_string()),
                        ("part", p.text(hpa::PART_KEY).to_string()),
                    ]);
                }
            }
        }
        Some(Kind::Connector) => {
            let Some(pl) = spec.subject else { return rows };
            for w in objects(doc, board)
                .into_iter()
                .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire")
            {
                for (mine, other) in [(EndSide::A, EndSide::B), (EndSide::B, EndSide::A)] {
                    if let End::Pin { placement, .. } = hpa::end(w, mine)
                        && placement == pl
                    {
                        let (_, pin) = end_names(doc, hpa::end(w, mine));
                        let (to, tp) = end_names(doc, hpa::end(w, other));
                        rows.push(vec![
                            ("pin", pin),
                            ("wire", w.text(hd::NAME_KEY).to_string()),
                            ("to_object", to),
                            ("to_pin", tp),
                        ]);
                    }
                }
            }
            rows.sort_by(|a, b| a[0].1.cmp(&b[0].1));
        }
        Some(Kind::Header) => {
            for (field, value) in header_fields(board) {
                let own = spec
                    .header
                    .iter()
                    .find(|(f, _)| *f == field)
                    .map(|(_, v)| v.clone());
                rows.push(vec![
                    ("field", field.to_string()),
                    ("value", own.unwrap_or(value)),
                ]);
            }
        }
        Some(Kind::Notes) => {
            if let Some((_, text, sep)) = &spec.notes {
                for (k, (name, note)) in notes(text, *sep).into_iter().enumerate() {
                    rows.push(vec![
                        ("no", (k + 1).to_string()),
                        ("name", name),
                        ("note", note),
                    ]);
                }
            }
        }
    }
    rows
}

/// The table's cells: the header and a row per item passing the filter, hidden columns
/// left out (the filter sees only the shown ones, HDOC-019).
pub fn cells(doc: &Document, board: &Object, spec: &Spec, hidden: &[String]) -> Vec<Vec<String>> {
    let Some(kind) = spec.kind else {
        return Vec::new();
    };
    let cols: Vec<(&str, &str)> = kind
        .columns()
        .iter()
        .copied()
        .filter(|(k, _)| !hidden.iter().any(|h| h == k))
        .collect();
    let mut out = vec![cols.iter().map(|(_, c)| c.to_string()).collect::<Vec<_>>()];
    for r in rows(doc, board, spec) {
        out.push(
            cols.iter()
                .map(|(k, _)| {
                    r.iter()
                        .find(|(rk, _)| rk == k)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default()
                })
                .collect(),
        );
    }
    match &spec.filter {
        Some(f) => f.apply(out),
        None => out,
    }
}

/// A table group's hidden columns.
pub fn hidden(g: &Object) -> Vec<String> {
    g.text(HIDDEN_KEY)
        .split_whitespace()
        .map(String::from)
        .collect()
}

/// The board table `spec` drawn with its top left corner at `at`, its size from its cells.
fn draw(
    page: ObjectId,
    spec: &Spec,
    cells: Vec<Vec<String>>,
    hidden: &[String],
    at: Point,
) -> Vec<Change> {
    let columns = cells.first().map_or(1, Vec::len).max(1);
    let size = (
        COLUMN_WIDTH * columns as f64,
        ROW_HEIGHT * cells.len().max(1) as f64,
    );
    let t = Table {
        title: spec.kind.map(|k| k.label().to_string()),
        header: true,
        cells,
        ..Table::default()
    };
    let (g, mut out) = ht::add(page, &t, at, pt(at.x + size.0, at.y - size.1));
    out.extend(spec.store(g, hidden));
    out
}

/// Place a board table (HDOC-026, HDOC-027, HDOC-028) of `spec` with its top left corner at
/// `at`.
pub fn place(
    doc: &Document,
    board: &Object,
    spec: &Spec,
    at: Point,
) -> Result<Vec<Change>, String> {
    place_hiding(doc, board, spec, &[], at)
}

/// [`place`] with columns `hidden` (a template's tables, HDOC-009).
pub fn place_hiding(
    doc: &Document,
    board: &Object,
    spec: &Spec,
    hidden: &[String],
    at: Point,
) -> Result<Vec<Change>, String> {
    let kind = spec.kind.ok_or("Choose a table")?;
    if kind.needs_subject() && spec.subject.is_none() {
        return Err(match kind {
            Kind::Content => "Choose the control point".into(),
            _ => "Choose the connectable object".into(),
        });
    }
    if kind == Kind::Notes && spec.notes.is_none() {
        return Err("Choose the notes file".into());
    }
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    Ok(draw(
        page,
        spec,
        cells(doc, board, spec, hidden),
        hidden,
        at,
    ))
}

/// The board tables on `page`.
pub fn tables(doc: &Document, page: ObjectId) -> Vec<&Object> {
    doc.children(page)
        .filter(|g| Kind::of(g.text(KIND_KEY)).is_some())
        .collect()
}

/// The top left corner of table group `g`.
pub(crate) fn corner(doc: &Document, g: ObjectId) -> Option<Point> {
    crate::groups::members(doc, g)
        .iter()
        .filter_map(|m| doc.get(*m))
        .filter(|o| o.class != crate::props::class::TEXT)
        .filter_map(crate::graphics::shape_of)
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union)
        .map(|r| pt(r.min.x, r.max.y))
}

/// The changes drawing board table `g` again from `board`'s harnesses with `spec` and
/// `hidden` columns, at the same top left corner (HDOC-050: Update refreshes tables fully).
fn redraw(
    doc: &Document,
    board: &Object,
    g: &Object,
    spec: &Spec,
    hidden: &[String],
) -> Vec<Change> {
    let (Some(page), Some(at)) = (g.parent, corner(doc, g.id)) else {
        return Vec::new();
    };
    let mut out: Vec<Change> = crate::groups::members(doc, g.id)
        .into_iter()
        .map(Change::Remove)
        .collect();
    out.push(Change::Remove(g.id));
    out.extend(draw(
        page,
        spec,
        cells(doc, board, spec, hidden),
        hidden,
        at,
    ));
    out
}

/// Update (HDOC-050): every board table of `board`'s page filled again.
pub fn refresh(doc: &Document, board: &Object, page: ObjectId) -> Vec<Change> {
    tables(doc, page)
        .into_iter()
        .flat_map(|g| redraw(doc, board, g, &Spec::of(g), &hidden(g)))
        .collect()
}

/// Columns (HDOC-023): column `column` hidden or shown in each of `groups` that has it, so
/// several tables of one kind change together.
pub fn set_column(
    doc: &Document,
    board: &Object,
    groups: &[ObjectId],
    column: &str,
    shown: bool,
) -> Vec<Change> {
    let mut out = Vec::new();
    for g in groups.iter().filter_map(|g| doc.get(*g)) {
        let spec = Spec::of(g);
        let Some(kind) = spec.kind else { continue };
        if !kind.columns().iter().any(|(k, _)| *k == column) {
            continue;
        }
        let mut h = hidden(g);
        h.retain(|x| x != column);
        if !shown {
            h.push(column.to_string());
        }
        out.extend(redraw(doc, board, g, &spec, &h));
    }
    out
}

/// Filter (HDOC-019): table `g` shows only the rows `filter` passes; none shows them all.
pub fn set_filter(
    doc: &Document,
    board: &Object,
    g: ObjectId,
    filter: Option<Filter>,
) -> Result<Vec<Change>, String> {
    let o = doc.get(g).ok_or("The table is gone")?;
    let spec = Spec {
        filter,
        ..Spec::of(o)
    };
    Ok(redraw(doc, board, o, &spec, &hidden(o)))
}

/// The notes text of every notes table of `page` read again by `read` (HDOC-027: the file
/// may change after placing): the changes for those whose text changed.
pub fn reread_notes(
    doc: &Document,
    page: ObjectId,
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<Change> {
    tables(doc, page)
        .into_iter()
        .filter_map(|g| {
            let file = g.text(NOTES_FILE_KEY);
            let text = read(file).filter(|_| !file.is_empty())?;
            (text != g.text(NOTES_TEXT_KEY))
                .then(|| Change::set(g.id, NOTES_TEXT_KEY, Value::Text(text)))
        })
        .collect()
}

/// Balloons (HDOC-025): one beside each part symbol of `board`'s page that has none, or only
/// beside those of `only`. A part kept out of bills of materials gets an empty balloon.
pub fn balloons(
    doc: &Document,
    board: &Object,
    only: Option<&[ObjectId]>,
) -> Result<Vec<Change>, String> {
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let have: Vec<ObjectId> = crate::graphics::elements(doc, page)
        .into_iter()
        .filter_map(|e| ObjectId::parse(e.text(BALLOON_KEY)))
        .collect();
    let l = nb::layout(doc, board);
    let lines = bom(doc, board);
    let mut out = Vec::new();
    for (pl, n, _) in &l.symbols {
        if have.contains(pl) || only.is_some_and(|o| !o.contains(pl)) {
            continue;
        }
        let Some(o) = doc.get(*pl) else { continue };
        let at = l.nodes[*n];
        let center = pt(at[0] + 12.0, at[1] + 12.0);
        let mut tag = |c: Change| {
            if let Change::Insert(mut e) = c {
                e.props
                    .insert_raw(BALLOON_KEY, 0, Value::Text(pl.to_string()));
                out.push(Change::Insert(e));
            }
        };
        tag(crate::graphics::new_element(
            page,
            Shape::Circle {
                center,
                radius: BALLOON_RADIUS,
            },
        )
        .1);
        if let Some(no) = number_of(
            doc,
            board,
            &lines,
            o.text(hd::PART_KEY),
            o.text(hd::VARIANT_KEY),
        ) {
            tag(crate::text::new_text(
                page,
                pt(
                    center.x - BALLOON_RADIUS / 2.0,
                    center.y - BALLOON_RADIUS / 2.0,
                ),
                [(crate::text::CONTENT_KEY, Value::Text(no))],
            )
            .1);
        }
    }
    Ok(out)
}

/// The text of the balloon of placement `pl` on `page`, if it has one.
pub fn balloon_text(doc: &Document, page: ObjectId, pl: ObjectId) -> Option<String> {
    let key = pl.to_string();
    let mut found = false;
    let mut text = None;
    for e in crate::graphics::elements(doc, page) {
        if e.text(BALLOON_KEY) != key {
            continue;
        }
        found = true;
        if e.class == crate::props::class::TEXT {
            text = e
                .get(crate::text::CONTENT_KEY)
                .and_then(Value::as_text)
                .map(String::from);
        }
    }
    found.then(|| text.unwrap_or_default())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_groups as hg;
    use crate::harness_library::ItemType;
    use crate::harness_nailboard::tests::document;
    use crate::harness_paths::{self as hpa, Draft, End, PathKind};
    use crate::harness_project::DocKind;
    use seized_geom::harness_path::Interpolation;

    /// Connectors X1 and X2 (part C) and X3 (part D, kept out of bills of materials), wired
    /// X1–X2 and X1–X3 in harness WH1, and its nailboard, updated.
    pub(crate) fn board() -> (Document, ObjectId, ObjectId, [ObjectId; 3]) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(rid);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut pins = Vec::new();
        for (n, suppressed) in [("C", false), ("D", true)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props.insert_raw(
                crate::harness_library::TYPE_KEY,
                0,
                Value::Text(ItemType::Connector.key().into()),
            );
            if suppressed {
                p.props
                    .insert_raw("part.suppress_in_bill_of_materials", 0, Value::Bool(true));
            }
            let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
            pin.parent = Some(p.id);
            pin.props.insert_raw(
                crate::harness_pins::DESIGNATION_KEY,
                0,
                Value::Text("1".into()),
            );
            pins.push(pin.id);
            doc.insert(p);
            doc.insert(pin);
        }
        let ws = document(&mut doc, DocKind::Workspace);
        let (h, c) = hg::create(&doc, ws, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let mut placed = Vec::new();
        for (name, part, x) in [("X1", "C", 0.0), ("X2", "C", 300.0), ("X3", "D", -300.0)] {
            let (id, c) = hd::new_placement(ws, part, "", ItemType::Connector, name, [x, 0.0, 0.0]);
            apply_raw(&mut doc, vec![c]);
            placed.push(id);
        }
        for (to, pin) in [(placed[1], pins[0]), (placed[2], pins[1])] {
            let mut d = Draft::new(PathKind::Wire, Interpolation::RoundedCorners);
            d.start = Some(End::Pin {
                placement: placed[0],
                pin: pins[0],
            });
            let (w, cs) = hpa::finish(&doc, ws, &d, End::Pin { placement: to, pin }, None).unwrap();
            apply_raw(&mut doc, cs);
            let cs = hg::assign(&doc, ws, w, Some(h), false);
            apply_raw(&mut doc, cs);
        }
        for p in &placed {
            let cs = hg::assign(&doc, ws, *p, Some(h), false);
            apply_raw(&mut doc, cs);
        }
        let n = document(&mut doc, DocKind::Nailboard);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(rid);
        let pid = page.id;
        doc.insert(page);
        let c = nb::set_sources(
            &doc,
            doc.get(n).unwrap(),
            &[nb::Source {
                document: ws,
                harness: h,
            }],
        )
        .unwrap();
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(n, nb::PAGE_KEY, Value::Text(pid.0.to_string())),
            ],
        );
        update(&mut doc, n);
        (doc, n, pid, [placed[0], placed[1], placed[2]])
    }

    pub(crate) fn update(doc: &mut Document, n: ObjectId) {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let cs = nb::update(doc, doc.get(n).unwrap(), &settings, 0).unwrap();
        apply_raw(doc, cs);
    }

    /// Text element `e`'s content.
    pub(crate) fn content(e: &Object) -> String {
        match e.get(crate::text::CONTENT_KEY) {
            Some(Value::MlText(m)) => m.0.values().next().cloned().unwrap_or_default(),
            v => v.and_then(Value::as_text).unwrap_or_default().to_string(),
        }
    }

    fn header(doc: &Document, g: ObjectId) -> Vec<String> {
        ht::of(doc, g).unwrap().cells[0].clone()
    }

    #[test]
    fn hiding_a_column_once_in_two_bom_tables_hides_it_in_both() {
        // T10.67 AC: hiding a column once in two selected BOM tables hides it in both.
        let (mut doc, n, page, _) = board();
        for y in [200.0, 100.0] {
            let cs = place(&doc, doc.get(n).unwrap(), &Spec::new(Kind::Bom), pt(0.0, y)).unwrap();
            apply_raw(&mut doc, cs);
        }
        let groups: Vec<ObjectId> = tables(&doc, page).iter().map(|g| g.id).collect();
        assert_eq!(groups.len(), 2);
        let t = ht::of(&doc, groups[0]).unwrap();
        assert_eq!(t.cells[0], ["No.", "Part number", "Variant", "Quantity"]);
        // C twice; D kept out of the bill.
        assert_eq!(t.cells.len(), 2);
        assert_eq!(t.cells[1], ["1", "C", "", "2"]);
        let cs = set_column(&doc, doc.get(n).unwrap(), &groups, "variant", false);
        apply_raw(&mut doc, cs);
        let after: Vec<ObjectId> = tables(&doc, page).iter().map(|g| g.id).collect();
        assert_eq!(after.len(), 2);
        for g in &after {
            assert_eq!(header(&doc, *g), ["No.", "Part number", "Quantity"]);
        }
        // Update fills them again and keeps the hidden column hidden.
        update(&mut doc, n);
        for g in tables(&doc, page) {
            assert_eq!(header(&doc, g.id), ["No.", "Part number", "Quantity"]);
        }
    }

    #[test]
    fn a_deleted_balloon_returns_with_its_number_and_a_suppressed_part_gets_an_empty_one() {
        // T10.67 AC: a deleted balloon returns with its number when the command is rerun;
        // clearing the BOM flag shows an empty balloon.
        let (mut doc, n, page, [x1, x2, x3]) = board();
        let cs = balloons(&doc, doc.get(n).unwrap(), None).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(balloon_text(&doc, page, x1).as_deref(), Some("1"));
        assert_eq!(balloon_text(&doc, page, x2).as_deref(), Some("1"));
        assert_eq!(
            balloon_text(&doc, page, x3).as_deref(),
            Some(""),
            "kept out of the bill"
        );
        let key = x2.to_string();
        let gone: Vec<Change> = crate::graphics::elements(&doc, page)
            .into_iter()
            .filter(|e| e.text(BALLOON_KEY) == key)
            .map(|e| Change::Remove(e.id))
            .collect();
        apply_raw(&mut doc, gone);
        assert_eq!(balloon_text(&doc, page, x2), None);
        let cs = balloons(&doc, doc.get(n).unwrap(), None).unwrap();
        assert_eq!(cs.len(), 2, "only the missing balloon: circle and number");
        apply_raw(&mut doc, cs);
        assert_eq!(balloon_text(&doc, page, x2).as_deref(), Some("1"));
        // For selected objects only.
        assert!(
            balloons(&doc, doc.get(n).unwrap(), Some(&[x1]))
                .unwrap()
                .is_empty()
        );
    }

    fn body(doc: &Document, page: ObjectId, kind: Kind) -> Vec<Vec<String>> {
        let g = tables(doc, page)
            .into_iter()
            .find(|g| Kind::of(g.text(KIND_KEY)) == Some(kind))
            .unwrap()
            .id;
        ht::of(doc, g).unwrap().cells
    }

    #[test]
    fn an_edited_notes_file_shows_after_update() {
        // T10.68 AC: an edited notes file shows after Update.
        let (mut doc, n, page, _) = board();
        let spec = Spec {
            notes: Some((
                "notes.txt".into(),
                "Tape;Wrap every 50 mm\nLabel;Print white".into(),
                ';',
            )),
            ..Spec::new(Kind::Notes)
        };
        let cs = place(&doc, doc.get(n).unwrap(), &spec, pt(0.0, 100.0)).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(body(&doc, page, Kind::Notes).len(), 3);
        let edited = "Tape;Wrap every 50 mm\nLabel;Print white\nClip;Every 200 mm".to_string();
        let cs = reread_notes(&doc, page, &|f| (f == "notes.txt").then(|| edited.clone()));
        assert_eq!(cs.len(), 1);
        apply_raw(&mut doc, cs);
        update(&mut doc, n);
        let rows = body(&doc, page, Kind::Notes);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[3], ["3", "Clip", "Every 200 mm"]);
        // Unchanged: nothing to do.
        assert!(reread_notes(&doc, page, &|_| Some(edited.clone())).is_empty());
    }

    #[test]
    fn a_wire_beyond_the_raster_shows_out_and_a_second_raster_is_refused() {
        // T10.68 AC: a wire list with raster positions shows "OUT" for wires beyond it; a
        // second raster is refused.
        use crate::harness_board_raster::{self as br, Raster};
        let (mut doc, n, page, _) = board();
        let l = nb::layout(&doc, doc.get(n).unwrap());
        // A raster round the board's lower left quarter only.
        let xs: Vec<f64> = l.nodes.iter().map(|p| p[0]).collect();
        let (lo, hi) = (
            xs.iter().cloned().fold(f64::INFINITY, f64::min),
            xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
        );
        let r = Raster {
            at: pt(lo - 5.0, -1000.0),
            size: ((hi - lo) / 2.0 + 5.0, 2000.0),
            columns: 2,
            rows: 2,
            reverse: false,
        };
        let cs = br::place(&doc, doc.get(n).unwrap(), r).unwrap();
        apply_raw(&mut doc, cs);
        assert!(br::place(&doc, doc.get(n).unwrap(), r).is_err());
        let cs = place(
            &doc,
            doc.get(n).unwrap(),
            &Spec::new(Kind::WireList),
            pt(0.0, 500.0),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let rows = body(&doc, page, Kind::WireList);
        assert_eq!(rows.len(), 3);
        let position: Vec<&str> = rows[1..].iter().map(|r| r[7].as_str()).collect();
        assert!(position.iter().any(|p| p.contains("OUT")), "{position:?}");
        assert!(
            position.iter().any(|p| !p.starts_with("OUT")),
            "{position:?}"
        );
        // Update draws the raster again.
        update(&mut doc, n);
        let key = br::of_board(&doc, n).unwrap().id.0.to_string();
        assert!(
            crate::graphics::elements(&doc, page)
                .iter()
                .any(|e| e.text(nb::OF_KEY) == key)
        );
    }

    #[test]
    fn a_filtered_table_keeps_its_filter() {
        let (mut doc, n, page, [x1, ..]) = board();
        let spec = Spec {
            subject: Some(x1),
            ..Spec::new(Kind::Connector)
        };
        let cs = place(&doc, doc.get(n).unwrap(), &spec, pt(0.0, 100.0)).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(
            body(&doc, page, Kind::Connector).len(),
            3,
            "two wires on X1"
        );
        let g = tables(&doc, page)[0].id;
        let f = crate::table_filter::parse("\"To object\" = X2").unwrap();
        let cs = set_filter(&doc, doc.get(n).unwrap(), g, f).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(body(&doc, page, Kind::Connector).len(), 2);
        update(&mut doc, n);
        assert_eq!(
            body(&doc, page, Kind::Connector).len(),
            2,
            "kept through Update"
        );
        assert!(
            place(
                &doc,
                doc.get(n).unwrap(),
                &Spec::new(Kind::Connector),
                pt(0.0, 0.0)
            )
            .is_err()
        );
    }
}
