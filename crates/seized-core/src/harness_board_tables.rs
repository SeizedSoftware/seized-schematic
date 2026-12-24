//! Tables on nailboards and cable drawings (T10.67, T10.68, T14.24, ADR-0284; spec HDOC-015,
//! HDOC-019, HDOC-023, HDOC-026, HDOC-027, HDOC-028, HDOC-033).
//!
//! A board table is a table (HLIB-062's group with its generated lines and texts) whose
//! rows are the entries the reports have for the drawing's own harnesses
//! ([`crate::harness_report_types`]), with the item number and the raster position as
//! columns only a drawing has; or the drawing's notes or header. Its group keeps what it
//! shows as a [`Spec`], and Update fills it again.
//!
//! How a table looks and which columns, order and filter it has are its [`Settings`]: those
//! the display configuration gives its kind, until the table is given its own.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use seized_geom::{Point, pt};

use crate::command::Change;
use crate::harness_attached as at;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_nailboard as nb;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::harness_protection as pr;
use crate::harness_report_cells::{self as cells, Entry};
use crate::harness_report_types::{self as types, Query};
use crate::harness_reports::{Column, ReportType, RowKind, natural};
pub use crate::harness_reports::{Shown, Sort};
use crate::harness_table::{self as ht, LineStyle, Look, Table};
use crate::object::{Document, Object, ObjectId};
use crate::table_filter::Filter;
use crate::value::Value;

/// A board table's kind, [`Kind::key`], on its group.
pub const KIND_KEY: &str = "harness_board_table.kind";
/// What it shows, a [`Spec`] as JSON.
pub const SPEC_KEY: &str = "harness_board_table.spec";
const COLUMN_WIDTH: f64 = 30.0;
const ROW_HEIGHT: f64 = 6.0;
/// The accessory list's category for the accessories of an assembly its parts replace
/// (HDOC-026).
pub const OTHERS: &str = "Others";

/// The board tables (HDOC-026, HDOC-027, HDOC-028).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// One row per part, with its quantity.
    #[default]
    Bom,
    /// One row per piece.
    BomSingleLine,
    /// The assemblies and devices with their parts, accessories and total weight.
    Assemblies,
    /// The accessories of the drawing's parts by category.
    Accessories,
    /// The accessories of one part.
    PartAccessories,
    /// Every wire of the drawing, from and to, with its raster cells.
    WireList,
    /// The wire harnesses the drawing was built from.
    Harnesses,
    /// The cable units the drawing was built from.
    CableUnits,
    /// What leaves a control point.
    Content,
    /// The surface protections and what they pass through.
    Protections,
    /// How each surface protection is drawn.
    ProtectionLegend,
    /// A connectable object's pins and their wires.
    Connector,
    /// A special component's pins and their wires.
    Special,
    /// Notes from a text file.
    Notes,
    /// The drawing header: the General info's fields (HDOC-033).
    Header,
}

const fn col(key: &'static str, caption: &'static str) -> Column {
    Column {
        key: std::borrow::Cow::Borrowed(key),
        caption: std::borrow::Cow::Borrowed(caption),
    }
}

impl Kind {
    pub const ALL: [Kind; 15] = [
        Kind::Bom,
        Kind::BomSingleLine,
        Kind::Assemblies,
        Kind::Accessories,
        Kind::PartAccessories,
        Kind::WireList,
        Kind::Harnesses,
        Kind::CableUnits,
        Kind::Content,
        Kind::Protections,
        Kind::ProtectionLegend,
        Kind::Connector,
        Kind::Special,
        Kind::Notes,
        Kind::Header,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Bom => "bom",
            Kind::BomSingleLine => "bom_single_line",
            Kind::Assemblies => "assemblies",
            Kind::Accessories => "accessories",
            Kind::PartAccessories => "part_accessories",
            Kind::WireList => "wire_list",
            Kind::Harnesses => "harnesses",
            Kind::CableUnits => "cable_units",
            Kind::Content => "content",
            Kind::Protections => "protections",
            Kind::ProtectionLegend => "protection_legend",
            Kind::Connector => "connector",
            Kind::Special => "special",
            Kind::Notes => "notes",
            Kind::Header => "header",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Bom => "Bill of materials",
            Kind::BomSingleLine => "Bill of materials (single line)",
            Kind::Assemblies => "Assembly and device content",
            Kind::Accessories => "Accessory list",
            Kind::PartAccessories => "Part accessories",
            Kind::WireList => "Wire list",
            Kind::Harnesses => "Wire harnesses",
            Kind::CableUnits => "Cable units",
            Kind::Content => "Bundle content",
            Kind::Protections => "Surface protections",
            Kind::ProtectionLegend => "Surface protection legend",
            Kind::Connector => "Connectable object",
            Kind::Special => "Special component",
            Kind::Notes => "Drawing notes",
            Kind::Header => "Drawing header",
        }
    }

    pub fn of(k: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|x| x.key() == k)
    }

    /// The kinds a nailboard, or with `cable_drawing` a cable drawing, offers (HDOC-027).
    pub fn offered(cable_drawing: bool) -> impl Iterator<Item = Kind> {
        Kind::ALL.into_iter().filter(move |k| match k {
            Kind::Harnesses => !cable_drawing,
            Kind::CableUnits => cable_drawing,
            _ => true,
        })
    }

    /// What the kind is about, when it is about one thing: said when none is chosen.
    pub fn subject(self) -> Option<&'static str> {
        match self {
            Kind::Content => Some("Choose the control point"),
            Kind::Connector => Some("Choose the connectable object"),
            Kind::Special => Some("Choose the special component"),
            Kind::PartAccessories => Some("Choose the part"),
            _ => None,
        }
    }

    /// Whether placement `p` can be what a table of the kind is about.
    pub fn takes(self, doc: &Document, p: &Object) -> bool {
        let Some(t) = hd::item_type(p) else {
            return false;
        };
        match self {
            Kind::Connector => !t.is_special_component() && !pins_of(doc, p).is_empty(),
            Kind::Special => t.is_special_component(),
            Kind::PartAccessories => true,
            _ => false,
        }
    }

    /// The report whose columns and entries the kind has.
    fn report(self) -> Option<ReportType> {
        Some(match self {
            Kind::Bom => ReportType::BomAggregated,
            Kind::BomSingleLine => ReportType::BomSingleLine,
            Kind::Assemblies => ReportType::AssemblyDevice,
            Kind::Accessories | Kind::PartAccessories => ReportType::Accessory,
            Kind::WireList | Kind::Content => ReportType::WireList,
            Kind::Harnesses => ReportType::WireHarnesses,
            Kind::CableUnits => ReportType::CableUnits,
            Kind::Protections | Kind::ProtectionLegend => ReportType::SurfaceProtection,
            Kind::Connector => ReportType::ConnectableObject,
            Kind::Special => ReportType::SpecialComponents,
            Kind::Notes | Kind::Header => return None,
        })
    }

    /// Its columns: those a drawing adds, then its report's.
    pub fn columns(self) -> &'static [Column] {
        static ALL: LazyLock<Vec<Vec<Column>>> =
            LazyLock::new(|| Kind::ALL.into_iter().map(Kind::registry).collect());
        &ALL[self as usize]
    }

    fn registry(self) -> Vec<Column> {
        let number = col("no", "No.");
        let mut out = match self {
            Kind::Notes => return vec![number, col("name", "Name"), col("note", "Note")],
            Kind::Header => return vec![col("field", "Field"), col("value", "Value")],
            Kind::Accessories => vec![number, col("category", "Category")],
            Kind::WireList => vec![number, col("position", "Raster position")],
            Kind::Content | Kind::Protections => vec![number, col("kind", "Kind")],
            Kind::ProtectionLegend => vec![number, col("sample", "Sample")],
            Kind::Connector | Kind::Special => vec![
                number,
                col("to_object", "To object"),
                col("to_pin", "To pin"),
                col("color", "Color"),
                col("cross_section", "Cross-section"),
                col("length", "Length"),
                col("stripping_length", "Stripping length"),
            ],
            _ => vec![number],
        };
        for c in self.report().map_or(&[][..], ReportType::columns) {
            if !out.iter().any(|x| x.key == c.key) {
                out.push(c.clone());
            }
        }
        out
    }

    /// The columns it shows until it is told others.
    pub fn default_columns(self) -> &'static [&'static str] {
        match self {
            Kind::Bom => &["no", "part_number", "variant", "quantity_length"],
            Kind::BomSingleLine => &["no", "name", "part_number", "variant", "length"],
            Kind::Assemblies => &["name", "part_number", "variant", "type", "total_weight"],
            Kind::Accessories => &["category", "part_number", "variant", "amount"],
            Kind::PartAccessories => &["no", "part_number", "variant", "amount"],
            Kind::WireList => &[
                "name",
                "from_object",
                "from_pin",
                "to_object",
                "to_pin",
                "length",
                "color",
                "position",
            ],
            Kind::Harnesses | Kind::CableUnits => &["name", "part_number", "quantity"],
            Kind::Content => &["name", "kind", "part_number"],
            Kind::Protections => &["name", "kind", "part_number", "length"],
            Kind::ProtectionLegend => &["sample", "part_number", "part_description"],
            Kind::Connector | Kind::Special => &["pin", "wire", "to_object", "to_pin"],
            Kind::Notes => &["no", "name", "note"],
            Kind::Header => &["field", "value"],
        }
    }

    /// Column `key` of the kind: its own, or a free property's or master data's.
    pub fn column(self, key: &str) -> Option<Column> {
        let own = self.columns().iter().find(|c| c.key == key).cloned();
        own.or_else(|| crate::harness_reports::column(self.report()?, key))
    }

    /// The switches of its report type that a table of the kind has too (HDOC-028: show
    /// cables, show cable content; HDOC-056).
    pub fn options(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Kind::Bom => ReportType::BomAggregated.settings(),
            Kind::WireList => ReportType::WireList.settings(),
            _ => &[],
        }
    }
}

/// What a table's kind has by the display configuration, or a table of its own (HDOC-015,
/// HDOC-023).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// A table of a connectable object or special component is placed by Update beside each
    /// that has none (HDOC-015: place).
    pub place: bool,
    /// The columns shown, in order, those that sort in that order too; none: the kind's.
    pub columns: Vec<Shown>,
    /// The rows shown (HDOC-019).
    pub filter: Option<Filter>,
    /// Part types ([`ItemType::key`]) whose rows stand first, in this order, before any
    /// column sorts (HDOC-015: sort by types).
    pub types_first: Vec<String>,
    pub use_title: bool,
    /// The title; empty: the kind's name.
    pub title: String,
    pub use_header: bool,
    pub use_note: bool,
    pub note: String,
    /// HDOC-023's flags, by what they show: pins no wire is on, and wires whose pin the part
    /// does not have.
    pub pins_without_wires: bool,
    pub wires_without_pins: bool,
    /// The kind's switched-on [`Kind::options`].
    pub options: Vec<String>,
    pub look: Look,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            place: false,
            columns: Vec::new(),
            filter: None,
            types_first: Vec::new(),
            use_title: true,
            title: String::new(),
            use_header: true,
            use_note: false,
            note: String::new(),
            pins_without_wires: false,
            wires_without_pins: false,
            options: Vec::new(),
            look: Look {
                auto_fit: true,
                ..Look::default()
            },
        }
    }
}

impl Settings {
    /// The columns a table of `kind` shows with these settings.
    pub fn shown(&self, kind: Kind) -> Vec<Shown> {
        if self.columns.is_empty() {
            return kind
                .default_columns()
                .iter()
                .map(|k| Shown::new(k))
                .collect();
        }
        self.columns.clone()
    }

    /// Column `key` shown, last, or hidden; the last shown one stays.
    pub fn show(&mut self, kind: Kind, key: &str, on: bool) {
        let mut v = self.shown(kind);
        let have = v.iter().position(|c| c.key == key);
        match (have, on) {
            (None, true) => v.push(Shown::new(key)),
            (Some(k), false) if v.len() > 1 => {
                v.remove(k);
            }
            _ => return,
        }
        // The widths were for the columns before.
        self.look.widths.clear();
        self.columns = v;
    }
}

/// What `after` changed of `before`, on `on`: several tables edited together keep what the
/// edit did not touch.
pub fn take_changes(on: &mut Settings, before: &Settings, after: &Settings) {
    use serde_json::Value as J;
    fn take(on: &mut J, before: &J, after: &J) {
        if before == after {
            return;
        }
        match (on, before, after) {
            (J::Object(o), J::Object(b), J::Object(a)) => {
                for (k, v) in a {
                    match (o.get_mut(k), b.get(k)) {
                        (Some(x), Some(y)) => take(x, y, v),
                        _ => {
                            o.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
            (on, ..) => *on = after.clone(),
        }
    }
    let json = |s: &Settings| serde_json::to_value(s).expect("table settings serialize");
    let mut v = json(on);
    take(&mut v, &json(before), &json(after));
    *on = serde_json::from_value(v).expect("table settings read back");
}

/// A notes table's file (HDOC-027).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    pub file: String,
    /// The file as last read.
    pub text: String,
    pub separator: char,
    /// The notes in the order shown, by name, and whether each is; those of the file it does
    /// not name follow in the file's order.
    #[serde(default)]
    pub order: Vec<(String, bool)>,
}

impl Notes {
    /// The notes in order: name, text, whether shown.
    pub fn list(&self) -> Vec<(String, String, bool)> {
        let mut rest = notes(&self.text, self.separator);
        let mut out = Vec::new();
        for (name, on) in &self.order {
            if let Some(k) = rest.iter().position(|(n, _)| n == name) {
                let (n, t) = rest.remove(k);
                out.push((n, t, *on));
            }
        }
        out.extend(rest.into_iter().map(|(n, t)| (n, t, true)));
        out
    }
}

/// What a board table shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spec {
    pub kind: Kind,
    /// Its name in the tree; empty: the kind's.
    pub name: String,
    /// The control point of a content table, the placement of a connectable object,
    /// special component or part accessory table.
    pub subject: Option<ObjectId>,
    pub notes: Option<Notes>,
    /// A header's unlocked fields and their own values (HDOC-033).
    pub header: Vec<(String, String)>,
    /// HDOC-023's scale factor on the table's texts and cells, 1 as it is.
    pub scale: Option<f64>,
    /// Its own settings; none: the display configuration's.
    pub own: Option<Settings>,
}

impl Spec {
    pub fn new(kind: Kind) -> Spec {
        Spec {
            kind,
            ..Spec::default()
        }
    }

    /// The spec a table group carries.
    pub fn of(g: &Object) -> Option<Spec> {
        Kind::of(g.text(KIND_KEY))?;
        serde_json::from_str(g.text(SPEC_KEY)).ok()
    }

    fn store(&self, g: ObjectId) -> [Change; 2] {
        let json = serde_json::to_string(self).expect("a table's spec serializes");
        [
            Change::set(g, KIND_KEY, Value::Text(self.kind.key().into())),
            Change::set(g, SPEC_KEY, Value::Text(json)),
        ]
    }

    /// The settings it is drawn by on `board`.
    pub fn settings(&self, doc: &Document, board: &Object) -> Settings {
        self.own.clone().unwrap_or_else(|| {
            crate::harness_display::active(doc, board)
                .tables
                .get(self.kind.key())
                .cloned()
                .unwrap_or_default()
        })
    }

    /// Its name in the tree.
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            self.kind.label()
        } else {
            &self.name
        }
    }
}

/// The aggregated bill of materials of `board`'s harnesses.
pub fn bom(doc: &Document, board: &Object) -> Vec<Entry> {
    entries_of(doc, board, ReportType::BomAggregated, &[])
}

fn entries_of(doc: &Document, board: &Object, kind: ReportType, on: &[String]) -> Vec<Entry> {
    types::entries(
        doc,
        &Query {
            kind,
            sources: nb::sources(board),
            config: crate::harness_options::selected(doc, board).map(|c| c.id),
            settings: on.to_vec(),
        },
    )
}

/// The item numbers of a drawing's parts (HDOC-015, HDOC-025): the No. column and the
/// balloons.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Numbers(Vec<((String, String), String)>);

impl Numbers {
    /// The numbers of the bill's rows on `board`: by the display configuration's numbering
    /// of the part's type when it has one (its own counter per type, a range over the
    /// quantity when a delimiter is set, with prefix and suffix), else the project BOM ID,
    /// else the row.
    pub fn of(doc: &Document, board: &Object) -> Numbers {
        let set = crate::harness_display::active(doc, board);
        let mut counters: std::collections::BTreeMap<String, usize> = Default::default();
        let mut out = Vec::new();
        for (row, e) in bom(doc, board).iter().enumerate() {
            let t = crate::part_reference::stored(doc, &e.part.0, &e.part.1)
                .and_then(hl::item_type)
                .map(|t| t.key().to_string());
            let text = match t.as_ref().and_then(|t| Some((t, set.numbering.get(t)?))) {
                Some((t, n)) => {
                    let next = counters.entry(t.clone()).or_insert(1);
                    let first = *next;
                    let span = if n.delimiter.is_empty() {
                        1
                    } else {
                        (e.quantity.round() as usize).max(1)
                    };
                    *next += span;
                    let body = if span > 1 {
                        format!("{first}{}{}", n.delimiter, first + span - 1)
                    } else {
                        first.to_string()
                    };
                    format!("{}{body}{}", n.prefix, n.suffix)
                }
                None => crate::harness_bom::id_of(doc, &e.part.0, &e.part.1)
                    .unwrap_or_else(|| (row + 1).to_string()),
            };
            // A row of several variants numbers each of them.
            for o in &e.objects {
                let part = doc.get(*o).map(cells::part_of).unwrap_or_default();
                if part.0 == e.part.0 {
                    out.push((part, text.clone()));
                }
            }
            out.push((e.part.clone(), text));
        }
        Numbers(out)
    }

    /// The number of part `number` (`variant`); none when it is not in the bill.
    pub fn get(&self, part: &(String, String)) -> Option<&str> {
        self.0
            .iter()
            .find(|(p, _)| p == part)
            .map(|(_, t)| t.as_str())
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
    let mut spec = doc.get(g).and_then(Spec::of).ok_or("The header is gone")?;
    if spec.kind != Kind::Header {
        return Err("Not a drawing header".into());
    }
    spec.header.retain(|(f, _)| f != field);
    if let Some(v) = value {
        spec.header.push((field.to_string(), v.to_string()));
    }
    Ok(redraw(doc, board, g, &spec))
}

fn stored<'d>(doc: &'d Document, o: &Object) -> Option<&'d Object> {
    let (n, v) = cells::part_of(o);
    crate::part_reference::stored(doc, &n, &v)
}

fn pins_of<'d>(doc: &'d Document, p: &Object) -> Vec<&'d Object> {
    stored(doc, p)
        .map(|part| pn::top_pins(doc, part.id))
        .unwrap_or_default()
}

fn name(o: &Object) -> &str {
    o.text(hd::NAME_KEY)
}

/// The pins of placement `p` with the wires on them, a row per wire (HDOC-028): its far end
/// under To object and To pin. With `lonely_pins` the pins without wires too, with
/// `lonely_wires` the wires whose pin the part does not have.
fn pin_rows(doc: &Document, p: &Object, lonely_pins: bool, lonely_wires: bool) -> Vec<Entry> {
    let Some(document) = p.parent else {
        return Vec::new();
    };
    let wire = |w: ObjectId, side: EndSide| -> Option<Entry> {
        let o = doc.get(w)?;
        let e = Entry::of(doc, RowKind::Main, o);
        let far = match side {
            EndSide::A => "to",
            EndSide::B => "from",
        };
        let near = match side {
            EndSide::A => "from",
            EndSide::B => "to",
        };
        let v = |key: &str| cells::cell(doc, &e, key);
        let own = vec![
            ("wire", name(o).to_string()),
            ("to_object", v(&format!("{far}_object"))),
            ("to_pin", v(&format!("{far}_pin"))),
            ("stripping_length", v(&format!("stripping_length_{near}"))),
        ];
        Some(Entry { own, ..e })
    };
    let pins = pins_of(doc, p);
    let mut out = Vec::new();
    if let Some(part) = stored(doc, p) {
        for pin in &pins {
            let mut own = cells::pin_cells(doc, p, part, pin);
            own.retain(|(k, _)| *k != "wire");
            own.push(("name", name(p).to_string()));
            let wires = at::wires_on(doc, document, p.id, pin.id);
            for mut e in wires.iter().filter_map(|(w, s)| wire(*w, *s)) {
                e.own.extend(own.clone());
                out.push(e);
            }
            if wires.is_empty() && lonely_pins {
                let mut e = Entry::new(RowKind::Main, Some(pin.id));
                e.host = Some(p.id);
                e.own = own;
                out.push(e);
            }
        }
    }
    if lonely_wires {
        for w in doc.children(document).filter(|o| o.class == hd::PATH_CLASS) {
            for side in [EndSide::A, EndSide::B] {
                if let End::Pin { placement, pin } = hpa::end(w, side)
                    && placement == p.id
                    && !pins.iter().any(|x| x.id == pin)
                    && let Some(e) = wire(w.id, side)
                {
                    out.push(e.with("name", name(p)));
                }
            }
        }
    }
    out
}

/// What leaves control point `cp` (HDOC-027): the paths through its place, and the
/// protections on the segments beside it.
fn content_rows(doc: &Document, objects: &[&Object], cp: &Object) -> Vec<Entry> {
    let at = hpa::CP_POSITION_KEYS.map(|k| cp.get(k).and_then(Value::as_dec).unwrap_or(0.0));
    let here = |q: &seized_geom::harness_path::ControlPoint| {
        (q.at.x - at[0]).abs() < 1e-6
            && (q.at.y - at[1]).abs() < 1e-6
            && (q.at.z - at[2]).abs() < 1e-6
    };
    let mut out = Vec::new();
    for o in objects {
        let kind = if o.class == hd::PATH_CLASS {
            let through = hpa::points(doc, o).iter().any(here)
                || crate::harness_routing::routed(o)
                    .iter()
                    .any(|r| Some(r.organizer) == cp.parent);
            through.then_some(match o.text(hd::PATH_KIND_KEY) {
                "wire" => "Wire",
                "cable" => "Cable",
                "twist" => "Twist",
                _ => "Bundle",
            })
        } else if o.class == pr::CLASS {
            let covered = pr::covers(o);
            let beside = covered.iter().any(|s| {
                let Some(path) = doc.get(s.organizer) else {
                    return false;
                };
                let p = hpa::points(doc, path);
                p.get(s.index..=s.index + 1)
                    .is_some_and(|ends| ends.iter().any(here))
            });
            beside.then_some("Surface protection")
        } else {
            None
        };
        if let Some(k) = kind {
            out.push(Entry::of(doc, RowKind::Main, o).with("kind", k));
        }
    }
    out
}

/// The accessory list (HDOC-026): each accessory under the part it serves; the own ones of
/// an assembly or device its parts replace under Others, last, and its parts' accessories
/// under it either way.
fn accessory_rows(doc: &Document, board: &Object, on: &[String]) -> Vec<Entry> {
    let mut out: Vec<Entry> = entries_of(doc, board, ReportType::Accessory, on)
        .into_iter()
        .map(|e| {
            let host = e
                .object
                .and_then(|o| doc.get(o))
                .and_then(|o| ObjectId::parse(o.text(crate::harness_accessories::HOST_KEY)))
                .and_then(|h| doc.get(h));
            let replaced = host
                .and_then(|h| stored(doc, h))
                .is_some_and(types::breaks_up);
            let category = if replaced {
                OTHERS
            } else {
                host.map_or("", name)
            };
            e.with("category", category)
        })
        .collect();
    for p in nb::objects(doc, board) {
        out.extend(
            part_accessories_inside(doc, p)
                .into_iter()
                .map(|e| e.with("category", name(p)).with("host", name(p))),
        );
    }
    out.sort_by_key(|e| {
        let c = cells::cell(doc, e, "category");
        (c == OTHERS, natural(&c))
    });
    out
}

/// Whether part `p` is made of other parts.
pub fn is_assembly(p: &Object) -> bool {
    matches!(
        hl::item_type(p),
        Some(ItemType::Assembly | ItemType::Device)
    )
}

/// The accessories the parts of assembly or device `p` have inside it: the non-graphical
/// items of its content.
pub fn part_accessories_inside(doc: &Document, p: &Object) -> Vec<Entry> {
    stored(doc, p)
        .filter(|part| is_assembly(part))
        .map(|part| types::contents(doc, part, p, RowKind::Main))
        .unwrap_or_default()
        .into_iter()
        .filter(|(i, _)| !i.graphical)
        .map(|(_, e)| {
            let n = cells::cell(doc, &e, "quantity_length");
            e.with("amount", n)
        })
        .collect()
}

/// The accessories the part accessory table of placement `p` lists (HDOC-026): for an
/// assembly or device by its two flags, its own (prefer its symbol) and its parts' (break
/// up); for any other part its own.
pub fn part_accessories(doc: &Document, p: &Object) -> Vec<Entry> {
    let part = stored(doc, p);
    let (own, inside) = match part.filter(|part| is_assembly(part)) {
        Some(part) => (prefers_symbol(part), types::breaks_up(part)),
        None => (true, false),
    };
    let mut out = Vec::new();
    if own && let Some(d) = p.parent {
        out.extend(
            crate::harness_accessories::of_host(doc, d, p.id)
                .into_iter()
                .map(|a| types::accessory(doc, RowKind::Main, a)),
        );
    }
    if inside {
        out.extend(part_accessories_inside(doc, p));
    }
    out
}

/// Whether assembly or device part `p` is drawn as one symbol, its own (HWS-011).
pub fn prefers_symbol(p: &Object) -> bool {
    p.get(crate::harness_path_parts::PREFER_SYMBOL_KEY)
        .and_then(Value::as_bool)
        == Some(true)
}

/// How protection `o` is drawn, as the legend's sample.
fn sample_of(doc: &Document, set: &crate::harness_display::DisplaySet, o: &Object) -> String {
    let own = || {
        let part = stored(doc, o)?;
        let c = part.text(crate::harness_special::COLOR_KEY);
        crate::connection_data::rgba(c).map(|c| {
            i64::from(crate::color::nearest_index(
                [c[0], c[1], c[2]].map(|x| (x * 255.0).round() as u8),
            ))
        })
    };
    let color = Some(set.flag("protection.apply_color"))
        .filter(|on| *on)
        .and_then(|_| own())
        .unwrap_or_else(|| set.color("protection.color"));
    let line = set.text("protection.line_type");
    use crate::format::{Choice, LineType};
    ht::sample(LineStyle {
        color,
        line_type: LineType::ALL
            .iter()
            .find(|x| x.name() == line)
            .map_or(0, |x| x.code()),
        thickness: set.number("protection.thickness"),
    })
}

/// The entries of `spec` on `board` (a header's and notes' as entries of their own cells).
fn entries(doc: &Document, board: &Object, spec: &Spec, s: &Settings) -> Vec<Entry> {
    let objects = || nb::objects(doc, board);
    let subject = spec.subject.and_then(|c| doc.get(c));
    let grouped = ["group_by_part".to_string()];
    let kind = spec.kind;
    let of = |on: &[String]| {
        kind.report()
            .map(|r| entries_of(doc, board, r, on))
            .unwrap_or_default()
    };
    match kind {
        Kind::Bom | Kind::BomSingleLine | Kind::WireList => of(&s.options),
        Kind::Assemblies => of(&["show_sub_parts".into(), "show_accessories".into()]),
        // HDOC-027: one row per part number, whatever else differs.
        Kind::Harnesses | Kind::CableUnits => of(&grouped),
        Kind::Accessories => accessory_rows(doc, board, &[]),
        Kind::PartAccessories => subject
            .map(|p| part_accessories(doc, p))
            .unwrap_or_default(),
        Kind::Content => subject
            .map(|c| content_rows(doc, &objects(), c))
            .unwrap_or_default(),
        Kind::Connector | Kind::Special => subject
            .map(|p| pin_rows(doc, p, s.pins_without_wires, s.wires_without_pins))
            .unwrap_or_default(),
        Kind::Protections => of(&[])
            .into_iter()
            .flat_map(|e| {
                let inside = e
                    .object
                    .and_then(|o| doc.get(o))
                    .map(|o| cells::passes_through(doc, o))
                    .unwrap_or_default();
                let below = inside.into_iter().filter_map(|id| {
                    let o = doc.get(id)?;
                    let t = hd::item_type(o).map_or("", ItemType::label);
                    Some(Entry::of(doc, RowKind::Sub, o).with("kind", t))
                });
                std::iter::once(e.with("kind", "Surface protection"))
                    .chain(below)
                    .collect::<Vec<_>>()
            })
            .collect(),
        Kind::ProtectionLegend => {
            let set = crate::harness_display::active(doc, board);
            let mut out: Vec<Entry> = Vec::new();
            for e in of(&[]) {
                if !out.iter().any(|x| x.part == e.part)
                    && let Some(o) = e.object.and_then(|o| doc.get(o))
                {
                    let sample = sample_of(doc, &set, o);
                    out.push(e.with("sample", sample));
                }
            }
            out
        }
        Kind::Header => header_fields(board)
            .into_iter()
            .map(|(field, value)| {
                let own = spec.header.iter().find(|(f, _)| *f == field);
                Entry::new(RowKind::Main, None)
                    .with("field", field)
                    .with("value", own.map_or(value, |(_, v)| v.clone()))
            })
            .collect(),
        Kind::Notes => spec
            .notes
            .iter()
            .flat_map(Notes::list)
            .filter(|(.., on)| *on)
            .enumerate()
            .map(|(k, (name, note, _))| {
                Entry::new(RowKind::Main, None)
                    .with("no", (k + 1).to_string())
                    .with("name", name)
                    .with("note", note)
            })
            .collect(),
    }
}

/// What the cells of a drawing's own columns need, worked out once per table.
struct Extra<'d> {
    doc: &'d Document,
    numbers: Option<Numbers>,
    layout: Option<(
        crate::harness_board_raster::Raster,
        crate::harness_drawing_layout::Layout,
    )>,
}

impl Extra<'_> {
    fn cell(&self, e: &Entry, key: &str) -> String {
        if let Some((_, v)) = e.own.iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
        match key {
            "no" => self
                .numbers
                .as_ref()
                .and_then(|n| n.get(&e.part))
                .unwrap_or_default()
                .to_string(),
            // HDOC-028: where each end lies on the drawing, in the raster's cells.
            "position" => self
                .layout
                .as_ref()
                .zip(e.object)
                .map(|((r, l), wire)| {
                    let at = |side: EndSide| {
                        l.pins
                            .iter()
                            .find(|p| p.wire == wire && p.side == side)
                            .map(|p| l.point(p.node))
                    };
                    crate::harness_board_raster::span(r, at(EndSide::A), at(EndSide::B))
                })
                .unwrap_or_default(),
            _ => {
                let v = cells::cell(self.doc, e, key);
                // On a drawing a length says its unit.
                if key != "quantity_length" && key.contains("length") && v.parse::<f64>().is_ok() {
                    format!("{v} mm")
                } else {
                    v
                }
            }
        }
    }
}

/// The table's columns and a row per item passing the filter, which sees only the shown
/// columns (HDOC-019).
fn listed(doc: &Document, board: &Object, spec: &Spec) -> (Vec<Column>, Vec<(Entry, Vec<String>)>) {
    let s = spec.settings(doc, board);
    let shown: Vec<(Shown, Column)> = s
        .shown(spec.kind)
        .into_iter()
        .filter_map(|c| {
            let column = spec.kind.column(&c.key)?;
            Some((c, column))
        })
        .collect();
    let has = |key: &str| shown.iter().any(|(c, _)| c.key == key);
    let extra = Extra {
        doc,
        numbers: has("no").then(|| Numbers::of(doc, board)),
        layout: crate::harness_board_raster::of_board(doc, board.id)
            .filter(|_| has("position"))
            .map(|r| {
                (
                    crate::harness_board_raster::Raster::of(r),
                    nb::layout(doc, board),
                )
            }),
    };
    let captions: Vec<String> = shown.iter().map(|(_, c)| c.caption.to_string()).collect();
    let rows = entries(doc, board, spec, &s)
        .into_iter()
        .map(|e| {
            let row = shown.iter().map(|(_, c)| extra.cell(&e, &c.key)).collect();
            (e, row)
        })
        .collect();
    let place = |e: &Entry| {
        let part = crate::part_reference::stored(doc, &e.part.0, &e.part.1);
        let t = part
            .and_then(hl::item_type)
            .or_else(|| hd::item_type(doc.get(e.object?)?));
        t.and_then(|t| s.types_first.iter().position(|k| k == t.key()))
            .unwrap_or(usize::MAX)
    };
    let (order, columns): (Vec<Shown>, Vec<Column>) = shown.into_iter().unzip();
    let rows = crate::harness_reports::arrange(
        rows,
        |e| e.kind,
        &order,
        &captions,
        s.filter.as_ref(),
        &place,
    );
    (columns, rows)
}

/// The table's cells: the captions a filter names the columns by, then the rows.
pub fn cells(doc: &Document, board: &Object, spec: &Spec) -> Vec<Vec<String>> {
    let (columns, rows) = listed(doc, board, spec);
    std::iter::once(columns.iter().map(|c| c.caption.to_string()).collect())
        .chain(rows.into_iter().map(|(_, r)| r))
        .collect()
}

/// The table `spec` is drawn as on `board`.
fn table(doc: &Document, board: &Object, spec: &Spec) -> Table {
    let s = spec.settings(doc, board);
    let tr = crate::harness_translation::kept(board);
    let (columns, rows) = listed(doc, board, spec);
    let mut cells = Vec::with_capacity(rows.len() + 1);
    if s.use_header {
        let parts = || rows.iter().map(|(e, _)| &e.part);
        cells.push(
            columns
                .iter()
                .map(|c| crate::harness_reports::heading(doc, board, c, parts(), tr.as_ref()))
                .collect(),
        );
    }
    cells.extend(rows.into_iter().map(|(_, r)| r));
    let title = if s.title.is_empty() {
        spec.kind.label()
    } else {
        &s.title
    };
    let title = crate::harness_translation::shown(board, tr.as_ref(), title);
    let mut look = s.look;
    if let Some(k) = spec.scale {
        for t in [
            &mut look.content,
            &mut look.header,
            &mut look.title,
            &mut look.note,
        ] {
            t.size *= k;
        }
    }
    Table {
        title: s.use_title.then_some(title),
        note: s.use_note.then_some(s.note),
        header: s.use_header,
        cells,
        look,
        ..Table::default()
    }
}

/// The size table `t` is drawn in: what its texts need, else its box `had` with the rows as
/// high as they were, else the usual cells.
fn size_of(t: &Table, had: Option<((f64, f64), usize)>, scale: f64) -> (f64, f64) {
    let rows = t.cells.len().max(1) as f64;
    if t.look.auto_fit {
        return t.fitted_size();
    }
    match had {
        Some(((w, h), n)) => (w, h / n.max(1) as f64 * rows),
        None => (
            COLUMN_WIDTH * t.columns().max(1) as f64 * scale,
            ROW_HEIGHT * rows * scale,
        ),
    }
}

/// The width and height a new table of `spec` takes on `board`.
pub fn size(doc: &Document, board: &Object, spec: &Spec) -> (f64, f64) {
    size_of(&table(doc, board, spec), None, spec.scale.unwrap_or(1.0))
}

/// Place a board table (HDOC-026, HDOC-027, HDOC-028) of `spec` with its top left corner at
/// `at`.
pub fn place(
    doc: &Document,
    board: &Object,
    spec: &Spec,
    at: Point,
) -> Result<Vec<Change>, String> {
    if let (Some(ask), None) = (spec.kind.subject(), spec.subject) {
        return Err(ask.into());
    }
    if spec.kind == Kind::Notes && spec.notes.is_none() {
        return Err("Choose the notes file".into());
    }
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let (w, h) = size(doc, board, spec);
    let t = table(doc, board, spec);
    let (g, mut out) = ht::add(page, &t, at, pt(at.x + w, at.y - h));
    out.extend(spec.store(g));
    Ok(out)
}

/// The board tables on `page`.
pub fn tables(doc: &Document, page: ObjectId) -> Vec<&Object> {
    doc.children(page)
        .filter(|g| Kind::of(g.text(KIND_KEY)).is_some())
        .collect()
}

/// The changes drawing board table `g` again from `board`'s harnesses with `spec`, at the
/// same top left corner (HDOC-050: Update refreshes tables fully).
pub fn redraw(doc: &Document, board: &Object, g: ObjectId, spec: &Spec) -> Vec<Change> {
    let (Some(r), Some(before)) = (ht::bounds(doc, g), ht::of(doc, g)) else {
        return Vec::new();
    };
    let t = table(doc, board, spec);
    let had = ((r.width(), r.height()), before.cells.len());
    let (w, h) = size_of(&t, Some(had), 1.0);
    let at = pt(r.min.x, r.max.y);
    let mut out = ht::redraw(doc, g, &t, at, pt(at.x + w, at.y - h));
    out.extend(spec.store(g));
    out
}

/// Board table `g` moved or scaled by `t` (HDOC-023, HDOC-042): scaled, its texts and cells
/// grow with it and stay so when it is filled again. A table is always read level.
pub fn transform(
    doc: &Document,
    board: &Object,
    g: ObjectId,
    t: &seized_geom::Transform,
) -> Result<Vec<Change>, String> {
    let (Some(r), Some(mut spec)) = (ht::bounds(doc, g), doc.get(g).and_then(Spec::of)) else {
        return Err("The table is gone".into());
    };
    if t.turns() {
        return Err("Tables stay level".into());
    }
    let k = t.scale_factor();
    if (k - 1.0).abs() < 1e-12 {
        let by = t.parts().1;
        return Ok(crate::groups::members(doc, g)
            .into_iter()
            .filter_map(|m| {
                let s = crate::graphics::shape_of(doc.get(m)?)?;
                let s = s.transform(&seized_geom::Transform::translate(by));
                Some(crate::graphics::set_shape(m, s))
            })
            .collect());
    }
    spec.scale = Some(spec.scale.unwrap_or(1.0) * k);
    let at = t.apply(pt(r.min.x, r.max.y));
    let new = table(doc, board, &spec);
    let (w, h) = if new.look.auto_fit {
        new.fitted_size()
    } else {
        (r.width() * k, r.height() * k)
    };
    let mut out = ht::redraw(doc, g, &new, at, pt(at.x + w, at.y - h));
    out.extend(spec.store(g));
    Ok(out)
}

/// Update (HDOC-050): every board table of `board`'s page filled again, one whose subject
/// left the drawing removed, and a table placed beside each connectable object and special
/// component where the display configuration places them (HDOC-015).
pub fn refresh(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    symbols: &[(ObjectId, Point)],
) -> Vec<Change> {
    let mut out = Vec::new();
    let mut about = Vec::new();
    for g in tables(doc, page) {
        let Some(spec) = Spec::of(g) else { continue };
        if spec.subject.is_some_and(|s| doc.get(s).is_none()) {
            out.extend(
                crate::groups::members(doc, g.id)
                    .into_iter()
                    .chain([g.id])
                    .map(Change::Remove),
            );
            continue;
        }
        about.push((spec.kind, spec.subject));
        out.extend(redraw(doc, board, g.id, &spec));
    }
    for kind in [Kind::Connector, Kind::Special] {
        if !Spec::new(kind).settings(doc, board).place {
            continue;
        }
        for (o, at) in symbols {
            let fits = doc.get(*o).is_some_and(|p| kind.takes(doc, p));
            if fits && !about.contains(&(kind, Some(*o))) {
                let spec = Spec {
                    subject: Some(*o),
                    ..Spec::new(kind)
                };
                out.extend(
                    place(doc, board, &spec, pt(at.x + 15.0, at.y - 15.0)).unwrap_or_default(),
                );
            }
        }
    }
    out
}

/// Edit (HDOC-023): the settings of each of `groups` changed by `change`, which is told the
/// table's kind; several tables of one type edit together. They become the tables' own.
pub fn edit(
    doc: &Document,
    board: &Object,
    groups: &[ObjectId],
    change: &dyn Fn(Kind, &mut Settings),
) -> Vec<Change> {
    let mut out = Vec::new();
    for g in groups {
        let Some(mut spec) = doc.get(*g).and_then(Spec::of) else {
            continue;
        };
        let mut s = spec.settings(doc, board);
        change(spec.kind, &mut s);
        spec.own = Some(s);
        out.extend(redraw(doc, board, *g, &spec));
    }
    out
}

/// Columns (HDOC-023): column `column` hidden or shown in each of `groups` that has it.
pub fn set_column(
    doc: &Document,
    board: &Object,
    groups: &[ObjectId],
    column: &str,
    shown: bool,
) -> Vec<Change> {
    let of: Vec<ObjectId> = groups
        .iter()
        .copied()
        .filter(|g| {
            doc.get(*g)
                .and_then(Spec::of)
                .is_some_and(|s| s.kind.column(column).is_some())
        })
        .collect();
    edit(doc, board, &of, &|kind, s| s.show(kind, column, shown))
}

/// Fit (HDOC-023): the cells of each of `groups` as large as their texts need, once.
pub fn fit(doc: &Document, board: &Object, groups: &[ObjectId]) -> Vec<Change> {
    let mut out = Vec::new();
    for g in groups {
        let (Some(r), Some(mut spec)) = (ht::bounds(doc, *g), doc.get(*g).and_then(Spec::of))
        else {
            continue;
        };
        let mut s = spec.settings(doc, board);
        s.look.auto_fit = false;
        let fitted = table(doc, board, &spec);
        s.look.widths = fitted.fitted().0;
        spec.own = Some(s);
        let (w, h) = fitted.fitted_size();
        let at = pt(r.min.x, r.max.y);
        let t = table(doc, board, &spec);
        out.extend(ht::redraw(doc, *g, &t, at, pt(at.x + w, at.y - h)));
        out.extend(spec.store(*g));
    }
    out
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
            let mut spec = Spec::of(g)?;
            let n = spec.notes.as_mut()?;
            let text = read(&n.file).filter(|t| *t != n.text)?;
            n.text = text;
            Some(spec.store(g.id))
        })
        .flatten()
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_groups as hg;
    use crate::harness_nailboard::tests::document;
    use crate::harness_paths::{Draft, PathKind};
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
    fn a_translated_drawing_shows_its_tables_in_the_language_without_the_file() {
        // HDOC-049: table headers and titles; a filter goes on naming columns by captions.
        use crate::harness_translation as trn;
        let (mut doc, n, page, _) = board();
        let mut spec = Spec::new(Kind::Bom);
        spec.own = Some(Settings {
            use_title: true,
            title: "Parts".into(),
            ..spec.settings(&doc, doc.get(n).unwrap())
        });
        let cs = place(&doc, doc.get(n).unwrap(), &spec, pt(0.0, 200.0)).unwrap();
        apply_raw(&mut doc, cs);
        let g = tables(&doc, page)[0].id;
        apply_raw(&mut doc, trn::set(n, Some("de")));
        let file =
            trn::Translations::parse("en,de\nPart number,Artikelnummer\nParts,Teile\n").unwrap();
        let c = trn::keep(doc.get(n).unwrap(), &file).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(trn::keep(doc.get(n).unwrap(), &file), None);
        update(&mut doc, n);
        assert_eq!(header(&doc, g)[1], "Artikelnummer");
        assert_eq!(ht::of(&doc, g).unwrap().title.as_deref(), Some("Teile"));
        let spec = Spec::of(doc.get(g).unwrap()).unwrap();
        assert_eq!(cells(&doc, doc.get(n).unwrap(), &spec)[0][1], "Part number");
        apply_raw(&mut doc, trn::set(n, None));
        update(&mut doc, n);
        assert_eq!(header(&doc, g)[1], "Part number");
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
        assert_eq!(
            t.cells[0],
            ["No.", "Part number", "Variant", "Quantity/length"]
        );
        // C twice; D kept out of the bill.
        assert_eq!(t.cells.len(), 2);
        assert_eq!(t.cells[1], ["1", "C", "", "2"]);
        let cs = set_column(&doc, doc.get(n).unwrap(), &groups, "variant", false);
        apply_raw(&mut doc, cs);
        let after: Vec<ObjectId> = tables(&doc, page).iter().map(|g| g.id).collect();
        assert_eq!(after.len(), 2);
        for g in &after {
            assert_eq!(header(&doc, *g), ["No.", "Part number", "Quantity/length"]);
        }
        // Update fills them again and keeps the hidden column hidden.
        update(&mut doc, n);
        for g in tables(&doc, page) {
            assert_eq!(
                header(&doc, g.id),
                ["No.", "Part number", "Quantity/length"]
            );
        }
    }

    #[test]
    fn an_edit_of_several_tables_keeps_what_it_did_not_touch() {
        let before = Settings::default();
        let mut after = before.clone();
        after.look.header.size = 5.0;
        after.show(Kind::Bom, "variant", false);
        let mut other = Settings {
            title: "Parts".into(),
            ..Settings::default()
        };
        other.look.header.color = 3;
        take_changes(&mut other, &before, &after);
        assert_eq!(other.title, "Parts");
        assert_eq!((other.look.header.size, other.look.header.color), (5.0, 3));
        assert_eq!(other.columns, after.columns);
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
            notes: Some(Notes {
                file: "notes.txt".into(),
                text: "Tape;Wrap every 50 mm\nLabel;Print white".into(),
                separator: ';',
                order: Vec::new(),
            }),
            ..Spec::new(Kind::Notes)
        };
        let cs = place(&doc, doc.get(n).unwrap(), &spec, pt(0.0, 100.0)).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(body(&doc, page, Kind::Notes).len(), 3);
        let edited = "Tape;Wrap every 50 mm\nLabel;Print white\nClip;Every 200 mm".to_string();
        let cs = reread_notes(&doc, page, &|f| (f == "notes.txt").then(|| edited.clone()));
        assert!(!cs.is_empty());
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
            at: (lo - 5.0, -1000.0),
            size: ((hi - lo) / 2.0 + 5.0, 2000.0),
            columns: 2,
            rows: 2,
            ..Raster::default()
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
        let cs = edit(&doc, doc.get(n).unwrap(), &[g], &|_, s| {
            s.filter = f.clone()
        });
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

    fn put(doc: &mut Document, n: ObjectId, spec: Spec) -> ObjectId {
        let cs = place(doc, doc.get(n).unwrap(), &spec, pt(0.0, 100.0)).unwrap();
        apply_raw(doc, cs);
        let page = ObjectId::parse(doc.get(n).unwrap().text(nb::PAGE_KEY)).unwrap();
        tables(doc, page)
            .into_iter()
            .find(|g| Spec::of(g).as_ref() == Some(&spec))
            .unwrap()
            .id
    }

    fn accessory(doc: &mut Document, host: ObjectId, h: ObjectId, part: &str) {
        let mut a = Object::new(crate::harness_accessories::CLASS);
        a.parent = doc.get(host).unwrap().parent;
        for (k, v) in [
            (crate::harness_accessories::HOST_KEY, host.0.to_string()),
            (crate::harness_accessories::PART_KEY, part.to_string()),
            (hg::MEMBER_KEY, h.0.to_string()),
        ] {
            a.props.insert_raw(k, 0, Value::Text(v));
        }
        doc.insert(a);
    }

    /// Part C an assembly with cap CAP inside it.
    fn assembly(doc: &mut Document) -> ObjectId {
        let c = doc
            .of_class(crate::parts::CLASS)
            .find(|p| p.text(crate::parts::NUMBER_KEY) == "C")
            .unwrap()
            .id;
        let t = Value::Text(ItemType::Assembly.key().into());
        apply_raw(doc, vec![Change::set(c, hl::TYPE_KEY, t)]);
        let mut i = Object::new(crate::harness_window3d::CLASS);
        i.parent = Some(c);
        let ins = crate::harness_part_logic::Insert {
            number: "CAP".into(),
            variant: String::new(),
            graphical: false,
            length: None,
        };
        i.props.insert_raw(
            crate::harness_part_logic::INSERT_KEY,
            0,
            Value::Text(serde_json::to_string(&ins).unwrap()),
        );
        doc.insert(i);
        c
    }

    fn flags(doc: &mut Document, part: ObjectId, prefer: bool, up: bool) {
        use crate::harness_path_parts as pp;
        apply_raw(
            doc,
            vec![
                Change::set(part, pp::PREFER_SYMBOL_KEY, Value::Bool(prefer)),
                Change::set(part, pp::BREAK_UP_KEY, Value::Bool(up)),
            ],
        );
    }

    #[test]
    fn break_up_moves_an_assembly_s_accessories_to_others() {
        // HDOC-026 AC: toggle break-up and the accessory list changes category.
        let (mut doc, n, _, [x1, ..]) = board();
        let h = nb::sources(doc.get(n).unwrap())[0].harness;
        let c = assembly(&mut doc);
        accessory(&mut doc, x1, h, "SEAL");
        let rows = |doc: &Document| -> Vec<(String, String)> {
            cells(doc, doc.get(n).unwrap(), &Spec::new(Kind::Accessories))[1..]
                .iter()
                .map(|r| (r[0].clone(), r[1].clone()))
                .collect()
        };
        let is = |c: &str, p: &str| (c.to_string(), p.to_string());
        flags(&mut doc, c, false, false);
        assert_eq!(
            rows(&doc),
            [is("X1", "SEAL"), is("X1", "CAP"), is("X2", "CAP")]
        );
        flags(&mut doc, c, false, true);
        assert_eq!(
            rows(&doc),
            [is("X1", "CAP"), is("X2", "CAP"), is(OTHERS, "SEAL")]
        );
    }

    #[test]
    fn a_part_accessory_table_follows_the_two_flags() {
        // HDOC-026: both on: its own and its parts'; break up: its parts'; prefer symbol:
        // its own; both off: none.
        let (mut doc, n, _, [x1, _, x3]) = board();
        let h = nb::sources(doc.get(n).unwrap())[0].harness;
        let c = assembly(&mut doc);
        accessory(&mut doc, x1, h, "SEAL");
        accessory(&mut doc, x3, h, "CLIP");
        let rows = |doc: &Document, of: ObjectId| -> Vec<String> {
            let spec = Spec {
                subject: Some(of),
                ..Spec::new(Kind::PartAccessories)
            };
            let c = cells(doc, doc.get(n).unwrap(), &spec);
            c[1..].iter().map(|r| r[1].clone()).collect()
        };
        for (prefer, up, want) in [
            (true, true, vec!["SEAL", "CAP"]),
            (false, true, vec!["CAP"]),
            (true, false, vec!["SEAL"]),
            (false, false, vec![]),
        ] {
            flags(&mut doc, c, prefer, up);
            assert_eq!(rows(&doc, x1), want, "{prefer} {up}");
        }
        assert_eq!(rows(&doc, x3), ["CLIP"], "a plain connector lists its own");
    }

    #[test]
    fn unconnected_pins_and_wires_show_by_their_flags() {
        // HDOC-023: connectable object tables.
        let (mut doc, n, _, [x1, ..]) = board();
        let part = stored(&doc, doc.get(x1).unwrap()).unwrap().id;
        let mut pin = Object::new(pn::PIN_CLASS);
        pin.parent = Some(part);
        pin.props
            .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text("2".into()));
        doc.insert(pin);
        let spec = Spec {
            subject: Some(x1),
            ..Spec::new(Kind::Connector)
        };
        let g = put(&mut doc, n, spec.clone());
        assert_eq!(ht::of(&doc, g).unwrap().cells.len(), 3);
        let cs = edit(&doc, doc.get(n).unwrap(), &[g], &|_, s| {
            s.pins_without_wires = true
        });
        apply_raw(&mut doc, cs);
        let rows = ht::of(&doc, g).unwrap().cells;
        assert_eq!(rows.last().unwrap()[..2], ["2".to_string(), String::new()]);
        // The wires' pin leaves the part.
        let first = pn::top_pins(&doc, part)[0].id;
        apply_raw(&mut doc, vec![Change::Remove(first)]);
        assert_eq!(cells(&doc, doc.get(n).unwrap(), &spec).len(), 1);
        let own = Spec {
            own: Some(Settings {
                wires_without_pins: true,
                ..Settings::default()
            }),
            ..spec
        };
        assert_eq!(cells(&doc, doc.get(n).unwrap(), &own).len(), 3);
    }

    #[test]
    fn a_table_follows_the_display_configuration_until_it_has_its_own_settings() {
        // HDOC-015: the defaults of a kind, types first before the columns' sorting.
        let (mut doc, n, page, _) = board();
        // Its wires are of a part, so they are in the bill of materials too.
        let mut part = Object::new(crate::parts::CLASS);
        part.parent = doc
            .of_class(crate::parts::DATABASE_CLASS)
            .next()
            .map(|o| o.id);
        for (k, v) in [
            (crate::parts::NUMBER_KEY, "W"),
            (crate::harness_library::TYPE_KEY, ItemType::Wire.key()),
        ] {
            part.props.insert_raw(k, 0, Value::Text(v.into()));
        }
        doc.insert(part);
        let wires: Vec<ObjectId> = doc
            .of_class(hd::PATH_CLASS)
            .filter(|o| o.text(hd::PATH_KIND_KEY) == "wire")
            .map(|o| o.id)
            .collect();
        for w in wires {
            apply_raw(
                &mut doc,
                vec![Change::set(w, hpa::PART_KEY, Value::Text("W".into()))],
            );
        }
        let g = put(&mut doc, n, Spec::new(Kind::BomSingleLine));
        let mut set = crate::harness_display::DisplaySet::new("S");
        let mut s = Settings {
            title: "Parts".into(),
            types_first: vec![ItemType::Wire.key().into()],
            ..Settings::default()
        };
        s.columns = vec![Shown {
            key: "name".into(),
            sort: Some(Sort::Descending),
        }];
        set.tables.insert(Kind::BomSingleLine.key().into(), s);
        let cs = crate::harness_display::put(&doc, set).unwrap();
        apply_raw(&mut doc, cs);
        let c = crate::harness_display::apply(&doc, n, "S").unwrap();
        apply_raw(&mut doc, vec![c]);
        update(&mut doc, n);
        let t = ht::of(&doc, g).unwrap();
        assert_eq!(t.title.as_deref(), Some("Parts"));
        let names: Vec<&str> = t.cells[1..].iter().map(|r| r[0].as_str()).collect();
        let wires = names.iter().take_while(|n| !n.starts_with('X')).count();
        assert_eq!(wires, 2, "{names:?}");
        assert_eq!(names[wires..], ["X2", "X1"]);
        // Its own from the first edit on; the display configuration's again when told.
        let cs = set_column(&doc, doc.get(n).unwrap(), &[g], "part_number", true);
        apply_raw(&mut doc, cs);
        assert!(Spec::of(doc.get(g).unwrap()).unwrap().own.is_some());
        let spec = Spec::new(Kind::BomSingleLine);
        let cs = redraw(&doc, doc.get(n).unwrap(), g, &spec);
        apply_raw(&mut doc, cs);
        assert_eq!(ht::of(&doc, g).unwrap().cells[0], ["Name"]);
        assert_eq!(tables(&doc, page).len(), 1);
    }

    #[test]
    fn connector_tables_are_placed_by_update_where_the_configuration_says() {
        // HDOC-015: place, for connectable object tables.
        let (mut doc, n, page, _) = board();
        let mut set = crate::harness_display::DisplaySet::new("S");
        let s = Settings {
            place: true,
            ..Settings::default()
        };
        set.tables.insert(Kind::Connector.key().into(), s);
        let cs = crate::harness_display::put(&doc, set).unwrap();
        apply_raw(&mut doc, cs);
        let c = crate::harness_display::apply(&doc, n, "S").unwrap();
        apply_raw(&mut doc, vec![c]);
        for _ in 0..2 {
            update(&mut doc, n);
            assert_eq!(tables(&doc, page).len(), 3, "one for each connector");
        }
    }

    #[test]
    fn notes_keep_their_order_and_ticks_when_the_file_grows() {
        // HDOC-027: order and toggle each note.
        let n = Notes {
            file: String::new(),
            text: "A;1\nB;2\nC;3".into(),
            separator: ';',
            order: vec![
                ("B".into(), true),
                ("A".into(), false),
                ("Gone".into(), true),
            ],
        };
        let list: Vec<(String, bool)> = n.list().into_iter().map(|(n, _, on)| (n, on)).collect();
        assert_eq!(
            list,
            [("B".into(), true), ("A".into(), false), ("C".into(), true)]
        );
    }
}
