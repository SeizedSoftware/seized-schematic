//! Connection numbering (T4.13, ADR-0051; spec NUM-001…019): placing connection definition
//! points on the sections of connections, and writing designations onto them, both after
//! a named scheme of filter, placement, format groups and display.
//!
//! Connections are the update's (ADR-0037, ADR-0043): numbering reads placed connections,
//! their courses and definition points, and writes definition points only; the next
//! connection update carries the designations onto the connections.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use seized_geom::Point;
use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End, Segment};
use crate::connection_data::{self as cd, ValidData};
use crate::device_structure::DeviceCategory;
use crate::format::Choice;
use crate::numbering::{Padding, Scheme as Named, Schemes};
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::{Potential, Signal};
use crate::value::Value;

/// The project's connection numbering schemes (TOML: name → description and scheme).
pub const SCHEMES_SETTING: &str = "project.numbering.connections.schemes";
/// The scheme the commands use unless one is chosen.
pub const CURRENT_SETTING: &str = "project.numbering.connections.current";
/// The scheme every project has.
pub const DEFAULT_SCHEME: &str = "Default";
/// The delivered scheme of ISO 1219-2 line IDs.
pub const LINE_ID_SCHEME: &str = "Line IDs (ISO 1219-2)";
/// What a definition point shows before its connection has a designation (NUM-004).
pub const UNDEFINED: &str = "????";
/// The flag "manually set" of a definition point (NUM-004, NUM-016).
pub const MANUAL_KEY: &str = "manually_set";
/// The free grouping property of connections (NUM-002).
pub const GROUPING_KEY: &str = "grouping";
/// Format groups per scheme (NUM-008).
pub const MAX_GROUPS: usize = 20;

// ---------------------------------------------------------------------------------------
// The scheme
// ---------------------------------------------------------------------------------------

/// A connection numbering scheme (NUM-005): its four tabs and the net extension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    #[serde(default)]
    pub filter: Filter,
    #[serde(default)]
    pub placement: Placement,
    #[serde(default)]
    pub groups: Vec<FormatGroup>,
    /// Function definitions (wildcards allowed) whose points do not end a net (NUM-014).
    #[serde(default)]
    pub net_extension: Vec<String>,
    #[serde(default)]
    pub display: Display,
}

impl Default for Scheme {
    /// One group for every connection: a counter per connection, placed once per
    /// connection.
    fn default() -> Self {
        Scheme {
            filter: Filter::default(),
            placement: Placement::default(),
            groups: vec![FormatGroup::default()],
            net_extension: Vec::new(),
            display: Display::default(),
        }
    }
}

impl Scheme {
    /// FLU-028: the line IDs of ISO 1219-2 for the connections of the fluid trades. The size
    /// is each connection's own, the number its net's: a line keeps it through its branches.
    fn line_ids() -> Scheme {
        Scheme {
            filter: Filter {
                trades: vec![crate::trade::Trade::FluidPower],
                ..Filter::default()
            },
            groups: vec![FormatGroup {
                extent: Extent::Net,
                elements: vec![
                    Element::Counter(Counter::default()),
                    Element::Separator { text: "-".into() },
                    Element::LineSize { individual: true },
                ],
                ..FormatGroup::default()
            }],
            ..Scheme::default()
        }
    }
}

/// The schemes of the project, with the delivered ones unless it redefines them.
pub fn schemes(s: &crate::settings::Settings) -> Schemes<Scheme> {
    let mut v: Schemes<Scheme> = crate::numbering::read_schemes(&s.text(SCHEMES_SETTING));
    v.entry(DEFAULT_SCHEME.to_string()).or_insert(Named {
        description: "A counter per connection".into(),
        value: Scheme::default(),
    });
    v.entry(LINE_ID_SCHEME.to_string()).or_insert(Named {
        description: "Fluid lines: line number and size, such as 1-Ø30x5".into(),
        value: Scheme::line_ids(),
    });
    v
}

/// The scheme named `name`, else the project's current one, else the default.
pub fn scheme(s: &crate::settings::Settings, name: Option<&str>) -> (String, Scheme) {
    let all = schemes(s);
    let current = s.text(CURRENT_SETTING);
    let name = name
        .filter(|n| all.contains_key(*n))
        .map(str::to_string)
        .or_else(|| all.contains_key(&current).then_some(current))
        .unwrap_or_else(|| DEFAULT_SCHEME.to_string());
    let value = all[&name].value.clone();
    (name, value)
}

/// The Filter tab (NUM-006): which connections numbering, placing and deleting touch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    /// Potential types left out (PE, SH, …).
    #[serde(default)]
    pub excluded_potentials: Vec<Potential>,
    /// Connection function definitions left out (wildcards allowed).
    #[serde(default)]
    pub excluded_definitions: Vec<String>,
    /// The trades whose connections are taken (FLU-028); empty: every one.
    #[serde(default)]
    pub trades: Vec<crate::trade::Trade>,
}

/// Whether connection `c` belongs to one of `trades`, or `trades` names none.
fn of_trades(trades: &[crate::trade::Trade], c: &Object) -> bool {
    let trade = crate::fluid_line::trade_of(c);
    trades.is_empty() || trades.iter().any(|t| t.includes(trade))
}

impl Filter {
    pub fn passes(&self, c: &Object) -> bool {
        let potential = crate::potential::potential_type(c);
        if self.excluded_potentials.contains(&potential) {
            return false;
        }
        if !of_trades(&self.trades, c) {
            return false;
        }
        let def = c.text(connection::DEFINITION_KEY);
        !self
            .excluded_definitions
            .iter()
            .any(|p| crate::filter::wildcard(p, def))
    }
}

/// How often definition points are placed (NUM-007).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceMode {
    /// On every section of its own, centred.
    EverySection,
    /// On the graphically first section of each connection.
    #[default]
    OncePerConnection,
    /// On the graphically first section of each connection on every page.
    OncePerPage,
    /// On the first and last section, near the source and the target.
    StartAndEnd,
}

impl PlaceMode {
    pub const ALL: [PlaceMode; 4] = [
        PlaceMode::EverySection,
        PlaceMode::OncePerConnection,
        PlaceMode::OncePerPage,
        PlaceMode::StartAndEnd,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlaceMode::EverySection => "On every individual section",
            PlaceMode::OncePerConnection => "Once per connection",
            PlaceMode::OncePerPage => "Once per page",
            PlaceMode::StartAndEnd => "At start and end",
        }
    }
}

/// The Placement tab (NUM-007).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    #[serde(default)]
    pub mode: PlaceMode,
    /// Definition points on parallel, evenly spaced sections line up.
    #[serde(default)]
    pub align: bool,
    /// The variant placed; none matches the line (A vertical, B horizontal).
    #[serde(default)]
    pub variant: Option<String>,
}

/// The Display tab (NUM-009): where the designation sits on an automatic definition point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Display {
    /// The arrangement of definition points placed by hand (the variant's own).
    pub use_default: bool,
    /// Horizontal distance from vertical sections (mm).
    pub horizontal: f64,
    /// Vertical distance from horizontal sections (mm).
    pub vertical: f64,
    /// Text alignment (`text::Alignment` code).
    pub align: i64,
    /// Text height (mm); none keeps the layer's.
    #[serde(default)]
    pub size: Option<f64>,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            use_default: true,
            horizontal: 1.5,
            vertical: 1.5,
            align: 0,
            size: None,
        }
    }
}

/// What a format group numbers (NUM-002, NUM-010): connections by what they are attached
/// to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// Every connection.
    General,
    /// Attached to a PLC function.
    Plc,
    /// Attached to a PLC input or output point.
    PlcIo,
    /// Attached to a terminal.
    Terminal,
    /// Attached to a busbar connection point (CON-012).
    Busbar,
    /// Attached to the device with this full DT.
    Device(String),
    /// Whose grouping property has this value.
    Grouping(String),
    /// Whose function definition matches (wildcards allowed, NUM-008).
    Definition(String),
}

impl Group {
    pub fn label(&self) -> String {
        match self {
            Group::General => "General connections".into(),
            Group::Plc => "Connections attached to PLC".into(),
            Group::PlcIo => "Connections attached to PLC inputs and outputs".into(),
            Group::Terminal => "Connections attached to terminals".into(),
            Group::Busbar => "Connections attached to busbars".into(),
            Group::Device(dt) => format!("Device {dt}"),
            Group::Grouping(g) => format!("Grouping {g}"),
            Group::Definition(d) => format!("Function definition {d}"),
        }
    }
}

/// What one designation covers (NUM-002, NUM-003).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    /// Each connection on its own.
    #[default]
    Connection,
    /// The connections joined at connection points (and through the net extension).
    Net,
    /// The connections of one signal.
    Signal,
    /// The connections of one potential.
    Potential,
    /// From a PLC input or output point up to each sensor or actuator.
    SensorActuator,
}

impl Extent {
    pub const ALL: [Extent; 5] = [
        Extent::Connection,
        Extent::Net,
        Extent::Signal,
        Extent::Potential,
        Extent::SensorActuator,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Extent::Connection => "Individual connection",
            Extent::Net => "Net",
            Extent::Signal => "Signal",
            Extent::Potential => "Potential",
            Extent::SensorActuator => "Up to each sensor/actuator (net)",
        }
    }
}

/// Which end a page, column or row element reads (NUM-011).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Source,
    Target,
}

/// Whose property a property element reads (NUM-010: W, B, E).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    #[default]
    Connection,
    SourceFunction,
    TargetFunction,
    /// The piping the connection lies in: its definition point (PRE-048).
    Piping,
}

/// The order counters follow (NUM-012).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// As the page's plot frame reports: by columns where paths run vertically (IEC), else
    /// by rows (NFPA).
    #[default]
    PlotFrame,
    /// Left to right, row by row.
    Rows,
    /// Top to bottom, column by column.
    Columns,
}

impl Direction {
    /// Rows or columns on page `page`.
    fn on(self, doc: &Document, page: Option<ObjectId>) -> Direction {
        match self {
            Direction::PlotFrame => match page.and_then(|p| doc.get(p)) {
                Some(p) if !crate::plot_frame::of(doc, p).vertical => Direction::Rows,
                _ => Direction::Columns,
            },
            d => d,
        }
    }
}

/// What a counter restarts on (NUM-013).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reset {
    /// Structure blocks (their keys) whose change restarts the counter.
    #[serde(default)]
    pub blocks: Vec<String>,
    /// The page: its name without the subpage, with its structure identifiers.
    #[serde(default)]
    pub page: bool,
    /// The subpage too: `5.a` and `5.b` are different ranges.
    #[serde(default)]
    pub subpage: bool,
    /// Sub-identifiers: a structure block (its key) counted to this many levels (`=AA1.BB2`
    /// to level 1 is `AA1`), separated as the project separates them.
    #[serde(default)]
    pub sub_identifiers: Vec<(String, u8)>,
    /// The schematic path (column or row of the plot frame).
    #[serde(default)]
    pub path: bool,
    /// Read on the target functions, else the source functions.
    #[serde(default)]
    pub from_target: bool,
}

/// A connection format's counter or subcounter (NUM-012).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counter {
    #[serde(default)]
    pub padding: Padding,
    /// Letters to count with; empty counts in decimal.
    #[serde(default)]
    pub alphabet: String,
    /// Numbers reserved per page: the next page starts at the next multiple (0: none).
    #[serde(default)]
    pub reserved: u64,
    #[serde(default)]
    pub direction: Direction,
    /// Connections between two devices in schematic order (extent individual connection).
    #[serde(default)]
    pub by_devices: bool,
    /// Restarts at the start value when this range changes.
    #[serde(default)]
    pub reset: Option<Reset>,
    #[serde(default)]
    pub subcounter: bool,
    /// A subcounter counts nets rather than connections within its extent.
    #[serde(default)]
    pub per_net: bool,
    /// The first value is left out (NUM-012).
    #[serde(default)]
    pub suppress_first: bool,
    /// … and with it the separator before it.
    #[serde(default)]
    pub suppress_separator: bool,
}

impl Counter {
    fn text(&self, n: u64) -> String {
        crate::numbering::Counter {
            padding: self.padding,
            start: 0,
            alphabet: self.alphabet.clone(),
            ..Default::default()
        }
        .text(n)
    }
}

/// A connection format element (NUM-010, NUM-011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Element {
    Property {
        owner: Owner,
        key: String,
        #[serde(default)]
        padding: Padding,
        /// An empty value leaves out the separator after it too.
        #[serde(default)]
        suppress_empty: bool,
        /// Each connection's own value, else the extent's first connection's.
        #[serde(default)]
        individual: bool,
    },
    Page {
        origin: Origin,
        #[serde(default)]
        individual: bool,
    },
    Column {
        origin: Origin,
        #[serde(default)]
        padding: Padding,
        #[serde(default)]
        individual: bool,
    },
    Row {
        origin: Origin,
        #[serde(default)]
        padding: Padding,
        #[serde(default)]
        individual: bool,
    },
    Counter(Counter),
    /// The size of a fluid line as ISO 1219-2 writes it, `Ø30x5` (FLU-028); without one the
    /// separator before it is left out too.
    LineSize {
        #[serde(default)]
        individual: bool,
    },
    Separator {
        text: String,
    },
}

impl Element {
    /// The preview letter of the element (NUM-010).
    pub fn letter(&self) -> String {
        match self {
            Element::Property { owner, key, .. } => {
                let o = match owner {
                    Owner::Connection => "W",
                    Owner::SourceFunction => "B",
                    Owner::TargetFunction => "E",
                    Owner::Piping => "Pi",
                };
                format!("{o}:{key}")
            }
            Element::Page { origin, .. } => match origin {
                Origin::Source => "Pb".into(),
                Origin::Target => "Pe".into(),
            },
            Element::Column { .. } => "P".into(),
            Element::Row { .. } => "R".into(),
            Element::Counter(c) if c.subcounter => "Cs".into(),
            Element::Counter(_) => "C".into(),
            Element::LineSize { .. } => "Ø".into(),
            Element::Separator { text } => text.clone(),
        }
    }
}

/// A format group (NUM-008, NUM-010): what it numbers, the extent of one designation, and
/// its format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatGroup {
    pub group: Group,
    #[serde(default)]
    pub extent: Extent,
    pub elements: Vec<Element>,
    /// Terminals joined to the group's connections take the connection designation as their
    /// designation (NUM-010): the first connection designated in the run that joins one.
    #[serde(default)]
    pub overwrite_terminals: bool,
    /// Interruption points the group's connections pass take the connection designation as
    /// their name (NUM-010), the same way.
    #[serde(default)]
    pub overwrite_interruption_points: bool,
    /// Bundle connection points whose thin point the group's connections reach take the
    /// connection designation as their designation (NUM-010, ADR-0107), the same way.
    #[serde(default)]
    pub overwrite_bundle_points: bool,
}

impl Default for FormatGroup {
    fn default() -> Self {
        FormatGroup {
            group: Group::General,
            extent: Extent::Connection,
            elements: vec![Element::Counter(Counter::default())],
            overwrite_terminals: false,
            overwrite_interruption_points: false,
            overwrite_bundle_points: false,
        }
    }
}

impl FormatGroup {
    /// The preview of its format (NUM-010).
    pub fn preview(&self) -> String {
        self.elements.iter().map(Element::letter).collect()
    }

    fn counter(&self) -> Option<&Counter> {
        self.elements.iter().find_map(|e| match e {
            Element::Counter(c) if !c.subcounter => Some(c),
            _ => None,
        })
    }

    fn subcounter(&self) -> Option<&Counter> {
        self.elements.iter().find_map(|e| match e {
            Element::Counter(c) if c.subcounter => Some(c),
            _ => None,
        })
    }
}

// ---------------------------------------------------------------------------------------
// The connections numbering works on
// ---------------------------------------------------------------------------------------

/// A placed connection with what numbering needs of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: ObjectId,
    pub source: End,
    pub target: End,
    /// Its sections per page, in page order, each in course order.
    pub sections: Vec<(ObjectId, Segment)>,
    /// Its definition points, graphically first first.
    pub points: Vec<ObjectId>,
    /// Where it lies first: page index and place, for the graphical order.
    first: (usize, Point),
}

/// The section of `a`–`b` regardless of direction, quantized (µm).
fn section_key(page: ObjectId, (a, b): Segment) -> (ObjectId, [i64; 4]) {
    let q = |v: f64| (v * 1000.0).round() as i64;
    let (p, r) = if (q(a.x), q(a.y)) <= (q(b.x), q(b.y)) {
        (a, b)
    } else {
        (b, a)
    };
    (page, [q(p.x), q(p.y), q(r.x), q(r.y)])
}

/// Every placed connection of the project with its sections and definition points, in
/// graphical order, and how many connections run along each section.
pub struct Connections {
    pub items: Vec<Item>,
    shared: HashMap<(ObjectId, [i64; 4]), usize>,
    pub pages: Vec<ObjectId>,
}

impl Connections {
    pub fn of(doc: &Document, st: &crate::page::PageStructure) -> Connections {
        let pages: Vec<ObjectId> = crate::page::pages(doc, st)
            .iter()
            .map(crate::page::PageRef::id)
            .collect();
        let mut by_id: BTreeMap<ObjectId, Item> = BTreeMap::new();
        let mut shared: HashMap<(ObjectId, [i64; 4]), usize> = HashMap::new();
        for (k, page) in pages.iter().enumerate() {
            for (o, segments) in connection::page_courses(doc, *page) {
                let Some(c) = ConnectionRef::of(o) else {
                    continue;
                };
                let (Some(source), Some(target)) = (c.source(), c.target()) else {
                    continue;
                };
                let item = by_id.entry(o.id).or_insert_with(|| Item {
                    id: o.id,
                    source,
                    target,
                    sections: Vec::new(),
                    points: connection::stored_definition_points(o),
                    first: (k, Point::new(f64::MAX, f64::MIN)),
                });
                for s in segments {
                    if s.0.distance(s.1) < 1e-6 {
                        continue;
                    }
                    *shared.entry(section_key(*page, s)).or_default() += 1;
                    if item
                        .sections
                        .iter()
                        .any(|(p, x)| *p == *page && section_key(*p, *x) == section_key(*page, s))
                    {
                        continue;
                    }
                    item.sections.push((*page, s));
                }
            }
        }
        let mut items: Vec<Item> = by_id
            .into_values()
            .filter(|i| !i.sections.is_empty())
            .collect();
        for i in &mut items {
            let page_index = |p: ObjectId| pages.iter().position(|x| *x == p).unwrap_or(0);
            let (p, at) = i
                .sections
                .iter()
                .flat_map(|(p, (a, b))| [(page_index(*p), *a), (page_index(*p), *b)])
                .min_by_key(|(p, at)| order_key(*p, *at, Direction::Rows))
                .expect("sections");
            i.first = (p, at);
        }
        items.sort_by_key(|i| (order_key(i.first.0, i.first.1, Direction::Rows), i.id));
        Connections {
            items,
            shared,
            pages,
        }
    }

    fn is_shared(&self, page: ObjectId, s: Segment) -> bool {
        self.shared.get(&section_key(page, s)).copied().unwrap_or(0) > 1
    }
}

/// The graphical order (NUM-008, NUM-012): page, then rows (higher first, then left) or
/// columns (left first, then higher).
fn order_key(page: usize, at: Point, d: Direction) -> (usize, i64, i64) {
    let (x, y) = (
        (at.x * 1000.0).round() as i64,
        (-at.y * 1000.0).round() as i64,
    );
    match d {
        Direction::Columns => (page, x, y),
        Direction::Rows | Direction::PlotFrame => (page, y, x),
    }
}

/// The connections numbering takes from a selection (NUM-015, NUM-016): of `pages`, or
/// these connections, or (both empty) the whole project; those passing the scheme's filter.
pub fn selection<'a>(
    doc: &Document,
    all: &'a Connections,
    pages: &[ObjectId],
    connections: &[ObjectId],
    filter: &Filter,
) -> Vec<&'a Item> {
    all.items
        .iter()
        .filter(|i| {
            if !connections.is_empty() {
                connections.contains(&i.id)
            } else if !pages.is_empty() {
                i.sections.iter().any(|(p, _)| pages.contains(p))
            } else {
                true
            }
        })
        .filter(|i| {
            doc.get(i.id)
                .is_some_and(|o| ConnectionRef(o).on_pages() && filter.passes(o))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Placing definition points (NUM-004, NUM-007, NUM-015)
// ---------------------------------------------------------------------------------------

/// Whether definition point `o` can carry a designation.
fn takes_designation(o: &Object) -> bool {
    cd::valid_data(o) != ValidData::NoDesignation
}

fn at_of(doc: &Document, id: ObjectId) -> Option<(ObjectId, Point)> {
    let o = doc.get(id)?;
    Some((o.parent?, crate::definition_point::insertion_point(o)?))
}

fn on_section(at: Point, (a, b): Segment) -> bool {
    crate::connection_symbol::nearest_on_segment(a, b, at).distance(at) < 1e-3
}

fn mid((a, b): Segment) -> Point {
    Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// Where a definition point near an end of section `s` goes: 4 mm from `end` along it, or
/// its middle on a short one.
fn near(end: Point, other: Point) -> Point {
    let len = end.distance(other);
    if len <= 8.0 {
        return mid((end, other));
    }
    let t = 4.0 / len;
    Point::new(end.x + (other.x - end.x) * t, end.y + (other.y - end.y) * t)
}

/// What placing does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placed {
    pub changes: Vec<Change>,
    /// The new definition points.
    pub ids: Vec<ObjectId>,
    /// Messages (a converted definition point, NUM-004).
    pub messages: Vec<String>,
}

/// Places definition points on `items` as the scheme's Placement tab says (NUM-004,
/// NUM-007). A section shared by several connections gets none. A section already holding
/// a definition point that takes a designation gets no other; once per connection (or
/// page) is satisfied by one anywhere on the connection (or page). A definition point that
/// takes no designation exactly at the spot is converted to take all data. New points take
/// only the designation, showing the connection's or "????".
pub fn place(doc: &Document, all: &Connections, items: &[&Item], scheme: &Scheme) -> Placed {
    let mut out = Placed::default();
    let mut wanted: Vec<(ObjectId, Point, Segment, ObjectId)> = Vec::new();
    for item in items {
        let points: Vec<(ObjectId, ObjectId, Point)> = item
            .points
            .iter()
            .filter_map(|id| at_of(doc, *id).map(|(p, at)| (*id, p, at)))
            .collect();
        let capable = |page: Option<ObjectId>, s: Option<Segment>| {
            points.iter().any(|(id, p, at)| {
                doc.get(*id).is_some_and(takes_designation)
                    && page.is_none_or(|x| x == *p)
                    && s.is_none_or(|s| on_section(*at, s))
            })
        };
        let own: Vec<(ObjectId, Segment)> = item
            .sections
            .iter()
            .copied()
            .filter(|(p, s)| !all.is_shared(*p, *s))
            .collect();
        let first_on = |page: Option<ObjectId>| {
            own.iter()
                .filter(|(p, _)| page.is_none_or(|x| x == *p))
                .min_by_key(|(p, (a, b))| {
                    let k = all.pages.iter().position(|x| x == p).unwrap_or(0);
                    order_key(
                        k,
                        if order_key(k, *a, Direction::Rows) <= order_key(k, *b, Direction::Rows) {
                            *a
                        } else {
                            *b
                        },
                        Direction::Rows,
                    )
                })
                .copied()
        };
        let mut spots: Vec<(ObjectId, Point, Segment)> = Vec::new();
        match scheme.placement.mode {
            PlaceMode::EverySection => {
                for (p, s) in &own {
                    if !capable(Some(*p), Some(*s)) {
                        spots.push((*p, mid(*s), *s));
                    }
                }
            }
            PlaceMode::OncePerConnection => {
                if !capable(None, None)
                    && let Some((p, s)) = first_on(None)
                {
                    spots.push((p, mid(s), s));
                }
            }
            PlaceMode::OncePerPage => {
                let pages: BTreeSet<ObjectId> = own.iter().map(|(p, _)| *p).collect();
                for page in pages {
                    if !capable(Some(page), None)
                        && let Some((p, s)) = first_on(Some(page))
                    {
                        spots.push((p, mid(s), s));
                    }
                }
            }
            PlaceMode::StartAndEnd => {
                // The course runs from the source: its first section starts there, its
                // last ends at the target.
                if let Some((p, s)) = item.sections.first().copied()
                    && !all.is_shared(p, s)
                    && !capable(Some(p), Some(s))
                {
                    spots.push((p, near(s.0, s.1), s));
                }
                if item.sections.len() > 1
                    && let Some((p, s)) = item.sections.last().copied()
                    && !all.is_shared(p, s)
                    && !capable(Some(p), Some(s))
                {
                    spots.push((p, near(s.1, s.0), s));
                }
            }
        }
        for (page, at, s) in spots {
            // NUM-004: a definition point taking no designation exactly there is converted.
            if let Some((id, _, _)) = points
                .iter()
                .find(|(_, p, x)| *p == page && x.distance(at) < 1e-3)
            {
                out.changes.push(Change::set(
                    *id,
                    cd::VALID_DATA_KEY,
                    Value::Int(ValidData::All.code()),
                ));
                out.messages
                    .push("A definition point taking no designation now takes all data".into());
                continue;
            }
            wanted.push((page, at, s, item.id));
        }
    }
    if wanted.is_empty() {
        return out;
    }
    if scheme.placement.align {
        align(&mut wanted);
    }
    match crate::connection_symbol::ensure_symbol(doc, crate::connection_symbol::DEFINITION_POINT) {
        Ok(c) => out.changes.extend(c),
        Err(e) => {
            out.messages.push(e);
            return out;
        }
    }
    let variant = scheme
        .placement
        .variant
        .as_deref()
        .and_then(crate::symbol::VariantName::parse);
    for (page, at, s, connection) in wanted {
        let shown = doc
            .get(connection)
            .map(|c| c.text(cd::DESIGNATION_KEY).to_string())
            .filter(|d| !d.is_empty() && !cd::is_undefined_designation(d))
            .unwrap_or_else(|| UNDEFINED.to_string());
        let o = crate::definition_point::new_object(
            page,
            at,
            variant.unwrap_or_else(|| crate::definition_point::variant_for(s.0, s.1)),
            &[
                (
                    cd::VALID_DATA_KEY,
                    Value::Int(ValidData::OnlyDesignation.code()),
                ),
                (cd::DESIGNATION_KEY, Value::Text(shown)),
            ],
        );
        out.ids.push(o.id);
        let mut o = o;
        if !scheme.display.use_default
            && let Some(a) = display_arrangement(doc, &o, &scheme.display)
        {
            o.props
                .insert_raw(crate::arrangement::KEY, 0, Value::Text(a.to_text()));
        }
        out.changes.push(Change::Insert(o));
    }
    out
}

/// Lines up spots on parallel, evenly spaced sections (NUM-007): vertical sections side by
/// side at a constant spacing whose spans overlap form a group whose spots take the first
/// one's height if it lies in the common span, else the next one's, else the common span's
/// middle; horizontal ones likewise sideways.
fn align(spots: &mut [(ObjectId, Point, Segment, ObjectId)]) {
    for vertical in [true, false] {
        // (index, cross coordinate, span along)
        let mut runs: Vec<(usize, f64, f64, f64)> = spots
            .iter()
            .enumerate()
            .filter(|(_, (_, _, (a, b), _))| {
                if vertical {
                    (a.x - b.x).abs() < 1e-6
                } else {
                    (a.y - b.y).abs() < 1e-6
                }
            })
            .map(|(k, (_, _, (a, b), _))| {
                let (c, lo, hi) = if vertical {
                    (a.x, a.y.min(b.y), a.y.max(b.y))
                } else {
                    (a.y, a.x.min(b.x), a.x.max(b.x))
                };
                (k, c, lo, hi)
            })
            .collect();
        runs.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut start = 0;
        while start < runs.len() {
            let mut end = start + 1;
            let (mut lo, mut hi) = (runs[start].2, runs[start].3);
            let mut spacing = None;
            while end < runs.len() {
                let gap = runs[end].1 - runs[end - 1].1;
                let same_page = spots[runs[end].0].0 == spots[runs[start].0].0;
                let even = spacing.is_none_or(|s: f64| (s - gap).abs() < 1e-3);
                let (l, h) = (lo.max(runs[end].2), hi.min(runs[end].3));
                if !same_page || !even || gap < 1e-6 || l > h {
                    break;
                }
                spacing = Some(gap);
                (lo, hi) = (l, h);
                end += 1;
            }
            if end - start > 1 {
                let along = |k: usize| {
                    let at = spots[runs[k].0].1;
                    if vertical { at.y } else { at.x }
                };
                let value = (start..end)
                    .map(along)
                    .find(|v| *v >= lo - 1e-6 && *v <= hi + 1e-6)
                    .unwrap_or((lo + hi) / 2.0);
                for r in &runs[start..end] {
                    let at = &mut spots[r.0].1;
                    if vertical {
                        at.y = value;
                    } else {
                        at.x = value;
                    }
                }
            }
            start = end;
        }
    }
}

/// The arrangement of definition point `o`'s symbol variant `name`.
fn default_arrangement(
    doc: &Document,
    o: &Object,
    name: crate::symbol::VariantName,
) -> Option<crate::arrangement::Arrangement> {
    let (symbol, _) = crate::component::placed_variant(doc, o)?;
    Some(crate::arrangement::Arrangement::default_for(
        name,
        symbol.placeholders(name),
    ))
}

/// The arrangement the Display tab gives definition point `o` (NUM-009): its variant's
/// placeholders with the designation moved off the line by the distance and given the
/// alignment and size.
pub fn display_arrangement(
    doc: &Document,
    o: &Object,
    d: &Display,
) -> Option<crate::arrangement::Arrangement> {
    let name = crate::component::SymbolRef::of(o)?.variant;
    let mut a = default_arrangement(doc, o, name)?;
    for p in a
        .properties
        .iter_mut()
        .filter(|p| p.property == cd::DESIGNATION_KEY)
    {
        p.at = if name == crate::symbol::VariantName::B {
            Point::new(0.0, d.vertical)
        } else {
            Point::new(d.horizontal, 0.0)
        };
        p.align = d.align;
        p.size = d.size;
    }
    Some(a)
}

// ---------------------------------------------------------------------------------------
// Designating (NUM-002, NUM-003, NUM-008, NUM-010…014, NUM-016)
// ---------------------------------------------------------------------------------------

/// Which existing designations designating overwrites (NUM-016).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Overwrite {
    #[default]
    All,
    /// All but those of connections whose definition points are flagged "manually set".
    ExceptManual,
    /// None: only empty ones and those holding "?".
    None,
}

/// Where designations must not repeat (NUM-016).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Unique {
    /// Duplicates allowed.
    No,
    InSelection,
    #[default]
    InProject,
    /// Within a counter's reset range.
    PerResetRange,
}

/// The visibility of the designations written (NUM-016).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Keep,
    All,
    /// The first connection of each extent on each page shows it, the others hide it.
    OncePerPageAndExtent,
}

/// Start value and increment of a format group's counter and subcounter (NUM-016).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Steps {
    pub start: u64,
    pub increment: u64,
    pub sub_start: u64,
    pub sub_increment: u64,
}

impl Default for Steps {
    fn default() -> Self {
        Steps {
            start: 1,
            increment: 1,
            sub_start: 1,
            sub_increment: 1,
        }
    }
}

/// How designating runs (NUM-016).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    /// Per format group; missing ones take the defaults.
    pub steps: Vec<Steps>,
    pub overwrite: Overwrite,
    pub unique: Unique,
    pub visibility: Visibility,
    pub mark_manual: bool,
    /// NUM-006, FLU-028: the trades whose connections are numbered; empty: every one.
    pub trades: Vec<crate::trade::Trade>,
}

/// One connection's designation in the preview (NUM-017).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub connection: ObjectId,
    /// The format group numbering it.
    pub group: usize,
    /// Its extent, as an index into the run's extents.
    pub extent: usize,
    pub current: String,
    /// Editable in the preview.
    pub new: String,
    /// Whether its designation shows (with [`Visibility::OncePerPageAndExtent`]).
    pub visible: Option<bool>,
}

/// The flag "manually set" of a connection: any of its definition points has it.
fn is_manual(doc: &Document, item: &Item) -> bool {
    item.points
        .iter()
        .filter_map(|id| doc.get(*id))
        .any(|o| matches!(o.get(MANUAL_KEY), Some(Value::Bool(true))))
}

/// Whether a designation counts as missing: empty or holding "?" (NUM-016).
fn is_open(d: &str) -> bool {
    d.trim().is_empty() || d.contains('?')
}

/// Whether end `e`'s function and point make a PLC input or output (NUM-003, NUM-010).
fn plc_io(doc: &Document, e: End) -> Option<Signal> {
    let o = doc.get(e.function)?;
    if DeviceCategory::of_function(o) != DeviceCategory::Plc {
        return None;
    }
    let logic = crate::function::Function(o).logic();
    let s = logic.get(e.point.checked_sub(1)?)?.signal;
    matches!(
        s,
        Signal::DigitalInput | Signal::AnalogInput | Signal::DigitalOutput | Signal::AnalogOutput
    )
    .then_some(s)
}

/// Whether the sensor/actuator search ends at a reached point (NUM-003): its signal type
/// reads as a sensor or as an actuator. Any other, a pressure connection or a suction port
/// too, lets the search go on through the points it transfers its potential to.
fn ends_search(doc: &Document, e: End) -> bool {
    let Some(o) = doc.get(e.function) else {
        return true;
    };
    let logic = crate::function::Function(o).logic();
    let Some(l) = e.point.checked_sub(1).and_then(|k| logic.get(k)) else {
        return true;
    };
    match l.signal {
        // Read as a sensor.
        Signal::Sensor
        | Signal::PowerSupply
        | Signal::Source
        | Signal::DigitalOutput
        | Signal::AnalogOutput
        | Signal::BusOutput
        | Signal::BusSource
        // Read as an actuator.
        | Signal::Actuator
        | Signal::DevicePowerSupply
        | Signal::DigitalInput
        | Signal::AnalogInput
        | Signal::BusInput => true,
        Signal::Undefined | Signal::PressureConnection | Signal::SuctionPort => false,
    }
}

/// Whether `item` belongs to `group` (NUM-002, NUM-010).
fn in_group(doc: &Document, item: &Item, group: &Group, c: &crate::device_tag::Completion) -> bool {
    let ends = [item.source, item.target];
    let category = |cat: DeviceCategory| {
        ends.iter()
            .filter_map(|e| doc.get(e.function))
            .any(|o| DeviceCategory::of_function(o) == cat)
    };
    let Some(o) = doc.get(item.id) else {
        return false;
    };
    match group {
        Group::General => true,
        Group::Plc => category(DeviceCategory::Plc),
        Group::PlcIo => ends.iter().any(|e| plc_io(doc, *e).is_some()),
        Group::Terminal => category(DeviceCategory::TerminalStrips),
        Group::Busbar => category(DeviceCategory::Busbars),
        Group::Device(dt) => ends
            .iter()
            .filter_map(|e| doc.get(e.function))
            .any(|f| crate::device_tag::full(&crate::device_tag::blocks_of(f), &c.syntax) == *dt),
        Group::Grouping(g) => o.text(GROUPING_KEY) == g,
        Group::Definition(p) => crate::filter::wildcard(p, o.text(connection::DEFINITION_KEY)),
    }
}

/// A union-find over keys.
#[derive(Default)]
struct Union {
    parent: HashMap<usize, usize>,
}

impl Union {
    fn find(&mut self, x: usize) -> usize {
        let p = *self.parent.entry(x).or_insert(x);
        if p == x {
            return x;
        }
        let r = self.find(p);
        self.parent.insert(x, r);
        r
    }

    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent.insert(ra.max(rb), ra.min(rb));
        }
    }
}

/// The nets of `items` (NUM-002, NUM-014): connections meeting at a connection point form
/// one; so do those at any points of a function whose definition the net extension lists.
/// Returns each item's net number.
fn nets(doc: &Document, items: &[Item], extension: &[String]) -> Vec<usize> {
    let mut u = Union::default();
    let mut at: HashMap<End, usize> = HashMap::new();
    let mut through: HashMap<ObjectId, usize> = HashMap::new();
    let extends = |f: ObjectId| {
        !extension.is_empty()
            && doc.get(f).is_some_and(|o| {
                let def = o.text(crate::function::DEFINITION_KEY);
                extension.iter().any(|p| crate::filter::wildcard(p, def))
            })
    };
    for (k, i) in items.iter().enumerate() {
        for e in [i.source, i.target] {
            if let Some(j) = at.insert(e, k) {
                u.join(j, k);
            }
            if extends(e.function)
                && let Some(j) = through.insert(e.function, k)
            {
                u.join(j, k);
            }
        }
    }
    (0..items.len()).map(|k| u.find(k)).collect()
}

/// The sensor/actuator extents (NUM-003): from each PLC input or output point, through
/// connections and on through the points a reached function passes its potential to, up to
/// points read as a sensor or an actuator. Items reached get the start's number; others none.
fn sensor_actuator(doc: &Document, items: &[Item]) -> Vec<Option<usize>> {
    let mut by_end: HashMap<End, Vec<usize>> = HashMap::new();
    for (k, i) in items.iter().enumerate() {
        by_end.entry(i.source).or_default().push(k);
        by_end.entry(i.target).or_default().push(k);
    }
    let mut out = vec![None; items.len()];
    for (k, i) in items.iter().enumerate() {
        for start in [i.source, i.target] {
            if plc_io(doc, start).is_none() || out[k].is_some() {
                continue;
            }
            let mut todo = vec![start];
            let mut seen: BTreeSet<End> = BTreeSet::new();
            while let Some(e) = todo.pop() {
                if !seen.insert(e) {
                    continue;
                }
                for &j in by_end.get(&e).into_iter().flatten() {
                    if out[j].is_some() {
                        continue;
                    }
                    out[j] = Some(k);
                    let other = if items[j].source == e {
                        items[j].target
                    } else {
                        items[j].source
                    };
                    if ends_search(doc, other) {
                        continue;
                    }
                    // Through the function: the points it passes its potential to.
                    if let Some(f) = doc.get(other.function) {
                        for (a, b) in crate::potential::internal_links(f) {
                            let next = if a == other.point {
                                b
                            } else if b == other.point {
                                a
                            } else {
                                continue;
                            };
                            todo.push(End {
                                function: other.function,
                                point: next,
                            });
                        }
                    }
                }
            }
        }
    }
    out
}

/// The text of a function's structure, page, column or row for an element.
struct Ends<'a> {
    doc: &'a Document,
    item: &'a Item,
}

impl Ends<'_> {
    fn function(&self, o: Origin) -> Option<&Object> {
        let e = match o {
            Origin::Source => self.item.source,
            Origin::Target => self.item.target,
        };
        self.doc.get(e.function)
    }

    fn page(&self, o: Origin) -> Option<&Object> {
        self.function(o)
            .and_then(|f| f.parent)
            .and_then(|p| self.doc.get(p))
            .filter(|p| p.class == crate::props::class::PAGE)
    }

    fn place(&self, o: Origin) -> Option<(&Object, Point)> {
        Some((
            self.page(o)?,
            crate::component::insertion_point(self.function(o)?)?,
        ))
    }
}

/// The value of element `e` for `item`: everything but counters.
fn element_value(doc: &Document, item: &Item, e: &Element) -> String {
    let ends = Ends { doc, item };
    match e {
        Element::Property {
            owner,
            key,
            padding,
            ..
        } => {
            let o = match owner {
                Owner::Connection => doc.get(item.id),
                Owner::SourceFunction => ends.function(Origin::Source),
                Owner::TargetFunction => ends.function(Origin::Target),
                Owner::Piping => doc
                    .get(item.id)
                    .and_then(|c| ObjectId::parse(c.text(crate::piping::PDP_KEY)))
                    .and_then(|p| doc.get(p)),
            };
            let v = o
                .and_then(|o| o.get(key))
                .map(|v| {
                    v.display(&crate::value::DisplayFormat::new(
                        crate::value::Lang::new("en"),
                        crate::value::Lang::new("en"),
                    ))
                })
                .unwrap_or_default();
            padding.apply(&v)
        }
        Element::Page { origin, .. } => ends
            .page(*origin)
            .map(|p| crate::page::PageRef(p).name().to_string())
            .unwrap_or_default(),
        Element::Column {
            origin, padding, ..
        } => ends
            .place(*origin)
            .map(|(p, at)| padding.apply(&crate::plot_frame::column_at(doc, p, at.x)))
            .unwrap_or_default(),
        Element::Row {
            origin, padding, ..
        } => ends
            .place(*origin)
            .map(|(p, at)| padding.apply(&crate::plot_frame::row_at(doc, p, at.y)))
            .unwrap_or_default(),
        Element::Counter(_) => String::new(),
        Element::LineSize { .. } => doc
            .get(item.id)
            .and_then(crate::line_id::LineSize::of)
            .map(|size| size.to_string())
            .unwrap_or_default(),
        Element::Separator { text } => text.clone(),
    }
}

fn individual(e: &Element) -> bool {
    match e {
        Element::Property { individual, .. }
        | Element::Page { individual, .. }
        | Element::Column { individual, .. }
        | Element::Row { individual, .. }
        | Element::LineSize { individual } => *individual,
        _ => false,
    }
}

/// The reset key of `item` for `reset` (NUM-013).
fn reset_key(
    doc: &Document,
    item: &Item,
    reset: &Reset,
    syntax: &crate::identifier::Syntax,
) -> String {
    let ends = Ends { doc, item };
    let origin = if reset.from_target {
        Origin::Target
    } else {
        Origin::Source
    };
    let mut parts: Vec<String> = Vec::new();
    if let Some(f) = ends.function(origin) {
        for b in &reset.blocks {
            parts.push(f.text(b).to_string());
        }
        for (key, levels) in &reset.sub_identifiers {
            let sep = crate::identifier::Block::from_key(key).map_or(".", |b| syntax.separator(b));
            let value = f.text(key);
            let kept: Vec<&str> = value.split(sep).take(usize::from(*levels)).collect();
            parts.push(kept.join(sep));
        }
    }
    if reset.page || reset.subpage {
        parts.push(
            ends.page(origin)
                .map(|p| {
                    if reset.subpage {
                        return p.id.to_string();
                    }
                    // Without the subpage: its structure and the main part of its name.
                    let name = crate::page::PageRef(p).name().to_string();
                    let main = crate::page::PageName::parse(&name).map_or(name, |n| n.main);
                    let structure: String = crate::identifier::PAGE_BLOCKS
                        .iter()
                        .map(|b| p.text(b.key()))
                        .collect::<Vec<_>>()
                        .join("\u{1e}");
                    format!("{structure}\u{1e}{main}")
                })
                .unwrap_or_default(),
        );
    }
    if reset.path
        && let Some((p, at)) = ends.place(origin)
    {
        parts.push(crate::plot_frame::column_at(doc, p, at.x));
    }
    parts.join("\u{1f}")
}

/// Composes a designation (NUM-010…012): the extent's first connection gives the values of
/// elements that are not individual. A suppressed first value leaves out its counter, and
/// with it the separator before it when asked.
/// The counter and subcounter values of one designation, and whether each is its range's
/// first (for suppressing it).
#[derive(Debug, Clone, Copy)]
struct Counts {
    counter: Option<u64>,
    sub: Option<u64>,
    first_counter: bool,
    first_sub: bool,
}

fn compose(doc: &Document, item: &Item, first: &Item, elements: &[Element], n: Counts) -> String {
    let Counts {
        counter,
        sub,
        first_counter,
        first_sub,
    } = n;
    let mut parts: Vec<String> = Vec::new();
    let mut skip_next_separator = false;
    let mut previous = None;
    for e in elements {
        let previous = previous.replace(e);
        let text = match e {
            Element::Counter(c) => {
                let (n, is_first) = if c.subcounter {
                    (sub, first_sub)
                } else {
                    (counter, first_counter)
                };
                if c.suppress_first && is_first {
                    if c.suppress_separator
                        && let Some(last) = parts.last()
                        && elements
                            .iter()
                            .any(|x| matches!(x, Element::Separator { text } if text == last))
                    {
                        parts.pop();
                    }
                    String::new()
                } else {
                    n.map(|n| c.text(n)).unwrap_or_default()
                }
            }
            Element::Separator { .. } if skip_next_separator => {
                skip_next_separator = false;
                continue;
            }
            Element::Property { suppress_empty, .. } => {
                let source = if individual(e) { item } else { first };
                let v = element_value(doc, source, e);
                if v.is_empty() && *suppress_empty {
                    skip_next_separator = true;
                }
                v
            }
            Element::LineSize { .. } => {
                let source = if individual(e) { item } else { first };
                let size = element_value(doc, source, e);
                if size.is_empty() && matches!(previous, Some(Element::Separator { .. })) {
                    parts.pop();
                }
                size
            }
            _ => {
                let source = if individual(e) { item } else { first };
                element_value(doc, source, e)
            }
        };
        parts.push(text);
    }
    parts.concat()
}

/// The preview of designating `selected` with `scheme` (NUM-008, NUM-016): format groups top
/// to bottom, each taking the connections not numbered yet that belong to it; within a group
/// the extents in graphical order, the counter advancing per extent (by its increment, to the
/// next reserved block on a new page, back to its start when its reset range changes) and the
/// subcounter per connection or net within an extent. Uniqueness skips designations taken.
pub fn designate(
    doc: &Document,
    all: &Connections,
    selected: &[&Item],
    scheme: &Scheme,
    options: &Options,
    c: &crate::device_tag::Completion,
) -> Vec<Proposal> {
    let items = &all.items;
    let index: HashMap<ObjectId, usize> =
        items.iter().enumerate().map(|(k, i)| (i.id, k)).collect();
    // FLU-028: only the connections of the trades asked for.
    let of_trade = |id: ObjectId| doc.get(id).is_some_and(|o| of_trades(&options.trades, o));
    let chosen: BTreeSet<usize> = selected
        .iter()
        .filter(|i| of_trade(i.id))
        .filter_map(|i| index.get(&i.id).copied())
        .collect();
    let current = |k: usize| {
        doc.get(items[k].id)
            .map(|o| o.text(cd::DESIGNATION_KEY).to_string())
            .unwrap_or_default()
    };
    // Which connections keep their designation (NUM-016 overwrite modes).
    let keeps = |k: usize| match options.overwrite {
        Overwrite::All => false,
        Overwrite::ExceptManual => is_manual(doc, &items[k]),
        Overwrite::None => !is_open(&current(k)),
    };
    let net = nets(doc, items, &scheme.net_extension);
    let sensor = sensor_actuator(doc, items);
    // Taken designations: by the connections outside the run (as uniqueness asks) and those
    // the run keeps.
    let mut taken: BTreeSet<String> = match options.unique {
        Unique::No => BTreeSet::new(),
        Unique::InSelection => chosen
            .iter()
            .filter(|k| keeps(**k))
            .map(|k| current(*k))
            .collect(),
        Unique::InProject | Unique::PerResetRange => (0..items.len())
            .filter(|k| !chosen.contains(k) || keeps(*k))
            .map(current)
            .filter(|d| !is_open(d))
            .collect(),
    };
    let mut done: BTreeSet<usize> = BTreeSet::new();
    let mut out: Vec<Proposal> = Vec::new();
    let mut extent_no = 0;
    for (g, group) in scheme.groups.iter().enumerate().take(MAX_GROUPS) {
        let steps = options.steps.get(g).copied().unwrap_or_default();
        let counter = group.counter();
        let sub = group.subcounter();
        let direction = counter.or(sub).map_or(Direction::Rows, |c| c.direction);
        // The group's connections among those not numbered yet.
        let mine: Vec<usize> = (0..items.len())
            .filter(|k| chosen.contains(k) && !done.contains(k))
            .filter(|k| in_group(doc, &items[*k], &group.group, c))
            .collect();
        if mine.is_empty() {
            continue;
        }
        // Extents: the key each connection shares with the others of its extent.
        let extent_of = |k: usize| -> String {
            let o = doc.get(items[k].id);
            let text = |key: &str| o.map(|o| o.text(key).to_string()).unwrap_or_default();
            match group.extent {
                Extent::Connection => format!("c{k}"),
                Extent::Net => format!("n{}", net[k]),
                Extent::Signal => match text(crate::potential::SIGNAL_KEY) {
                    s if s.is_empty() => format!("n{}", net[k]),
                    s => format!("s{s}"),
                },
                Extent::Potential => match text(crate::potential::NAME_KEY) {
                    s if s.is_empty() => format!("n{}", net[k]),
                    s => format!("p{s}"),
                },
                Extent::SensorActuator => match sensor[k] {
                    Some(s) => format!("a{s}"),
                    None => format!("n{}", net[k]),
                },
            }
        };
        let position = |k: usize| {
            let i = &items[k];
            if counter.is_some_and(|c| c.by_devices) {
                // NUM-012: between two devices in schematic order.
                let place = |e: End| {
                    doc.get(e.function)
                        .and_then(|f| {
                            let p = f.parent?;
                            let at = crate::component::insertion_point(f)?;
                            Some(order_key(
                                all.pages.iter().position(|x| *x == p).unwrap_or(0),
                                at,
                                direction.on(doc, Some(p)),
                            ))
                        })
                        .unwrap_or((usize::MAX, 0, 0))
                };
                (
                    place(i.source).min(place(i.target)),
                    place(i.source).max(place(i.target)),
                )
            } else {
                let page = all.pages.get(i.first.0).copied();
                let k = order_key(i.first.0, i.first.1, direction.on(doc, page));
                (k, k)
            }
        };
        let mut ordered = mine.clone();
        ordered.sort_by_key(|k| (position(*k), *k));
        // The extents in the order of their first connection; within, graphical order.
        let mut extents: Vec<(String, Vec<usize>)> = Vec::new();
        for k in ordered {
            let key = extent_of(k);
            match extents.iter_mut().find(|(x, _)| *x == key) {
                Some((_, v)) => v.push(k),
                None => extents.push((key, vec![k])),
            }
        }
        let mut n = steps.start;
        let mut first_counter = true;
        let mut last_page: Option<usize> = None;
        let mut last_reset: Option<String> = None;
        let mut started = false;
        for (_, members) in extents {
            let lead = members[0];
            // NUM-016: kept designations in the extent are adopted by its other members.
            let kept: Option<String> = members
                .iter()
                .filter(|k| keeps(**k))
                .map(|k| current(*k))
                .find(|d| !is_open(d));
            if let Some(name) = kept.filter(|_| sub.is_none()) {
                for k in &members {
                    done.insert(*k);
                    out.push(Proposal {
                        connection: items[*k].id,
                        group: g,
                        extent: extent_no,
                        current: current(*k),
                        new: if keeps(*k) { current(*k) } else { name.clone() },
                        visible: None,
                    });
                }
                extent_no += 1;
                continue;
            }
            // The counter of this extent: reserved blocks, reset ranges, the increment.
            if let Some(cnt) = counter {
                let page = items[lead].first.0;
                let reset = cnt
                    .reset
                    .as_ref()
                    .map(|r| reset_key(doc, &items[lead], r, &c.syntax));
                if started {
                    let restarted = reset.is_some() && reset != last_reset;
                    if restarted {
                        n = steps.start;
                        first_counter = true;
                    } else {
                        n += steps.increment;
                        first_counter = false;
                        if cnt.reserved > 0 && last_page.is_some_and(|p| p != page) {
                            let block = cnt.reserved;
                            let last = n - steps.increment;
                            n = n.max((last / block + 1) * block);
                        }
                    }
                }
                started = true;
                last_page = Some(page);
                last_reset = reset;
            }
            // The subcounter's units within the extent: connections or nets.
            let mut units: Vec<(usize, Vec<usize>)> = Vec::new();
            for k in &members {
                let unit = if sub.is_some_and(|s| s.per_net) {
                    net[*k]
                } else {
                    *k
                };
                match units.iter_mut().find(|(u, _)| *u == unit) {
                    Some((_, v)) => v.push(*k),
                    None => units.push((unit, vec![*k])),
                }
            }
            if sub.is_none() {
                units = vec![(0, members.clone())];
            }
            let scope = |k: usize| match (options.unique, counter.and_then(|c| c.reset.as_ref())) {
                (Unique::PerResetRange, Some(r)) => reset_key(doc, &items[k], r, &c.syntax),
                _ => String::new(),
            };
            let mut m = steps.sub_start;
            for (u, (_, unit)) in units.iter().enumerate() {
                let first_sub = u == 0;
                let mut name;
                loop {
                    name = compose(
                        doc,
                        &items[unit[0]],
                        &items[lead],
                        &group.elements,
                        Counts {
                            counter: counter.map(|_| n),
                            sub: sub.map(|_| m),
                            first_counter,
                            first_sub: first_sub && m == steps.sub_start,
                        },
                    );
                    let key = format!("{}\u{1f}{name}", scope(unit[0]));
                    let clash = options.unique != Unique::No && taken.contains(&key);
                    if !clash {
                        break;
                    }
                    // NUM-016: the subcounter advances unless it is at its minimum.
                    if sub.is_some() && (m > steps.sub_start || counter.is_none()) {
                        m += steps.sub_increment.max(1);
                    } else if counter.is_some() {
                        n += steps.increment.max(1);
                        first_counter = false;
                    } else {
                        break;
                    }
                }
                if options.unique != Unique::No {
                    taken.insert(format!("{}\u{1f}{name}", scope(unit[0])));
                }
                for k in unit {
                    done.insert(*k);
                    out.push(Proposal {
                        connection: items[*k].id,
                        group: g,
                        extent: extent_no,
                        current: current(*k),
                        new: name.clone(),
                        visible: None,
                    });
                }
                m += steps.sub_increment;
            }
            extent_no += 1;
        }
    }
    // Uniqueness keys carry the scope; plain names are what the taken set started with.
    let _ = &taken;
    if options.visibility == Visibility::OncePerPageAndExtent {
        let mut seen: BTreeSet<(usize, ObjectId)> = BTreeSet::new();
        for p in &mut out {
            let Some(item) = index.get(&p.connection).map(|k| &items[*k]) else {
                continue;
            };
            let page = item.sections.first().map(|(p, _)| *p).unwrap_or(item.id);
            p.visible = Some(seen.insert((p.extent, page)));
        }
    } else if options.visibility == Visibility::All {
        for p in &mut out {
            p.visible = Some(true);
        }
    }
    out
}

/// The changes writing `proposals` onto the connections' definition points (NUM-016):
/// every definition point of a connection that takes a designation gets the new one (and
/// the flag "manually set" when asked, and the visibility asked); a connection without
/// such a point gets one placed as the scheme says. Run [`place`] first for the rest.
pub fn apply(
    doc: &Document,
    all: &Connections,
    proposals: &[Proposal],
    scheme: &Scheme,
    options: &Options,
) -> Placed {
    let mut out = Placed::default();
    let by_id: HashMap<ObjectId, &Item> = all.items.iter().map(|i| (i.id, i)).collect();
    let mut missing: Vec<&Item> = Vec::new();
    for p in proposals {
        let Some(item) = by_id.get(&p.connection) else {
            continue;
        };
        let points: Vec<&Object> = item
            .points
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| takes_designation(o))
            .collect();
        if points.is_empty() {
            missing.push(item);
            continue;
        }
        for o in points {
            if o.text(cd::DESIGNATION_KEY) != p.new {
                out.changes.push(Change::set(
                    o.id,
                    cd::DESIGNATION_KEY,
                    Value::Text(p.new.clone()),
                ));
            }
            if options.mark_manual {
                out.changes
                    .push(Change::set(o.id, MANUAL_KEY, Value::Bool(true)));
            }
            if let Some(v) = p.visible
                && let Some(c) = visibility(doc, o, v)
            {
                out.changes.push(c);
            }
        }
    }
    if !missing.is_empty() {
        let placed = place(doc, all, &missing, scheme);
        out.messages.extend(placed.messages);
        for c in placed.changes {
            match c {
                Change::Insert(mut o) if o.class == crate::definition_point::CLASS => {
                    let mine = missing.iter().find_map(|i| {
                        let at = crate::definition_point::insertion_point(&o)?;
                        i.sections
                            .iter()
                            .any(|(page, s)| Some(*page) == o.parent && on_section(at, *s))
                            .then_some(i.id)
                    });
                    if let Some(p) =
                        mine.and_then(|id| proposals.iter().find(|p| p.connection == id))
                    {
                        o.props
                            .insert_raw(cd::DESIGNATION_KEY, 0, Value::Text(p.new.clone()));
                        if options.mark_manual {
                            o.props.insert_raw(MANUAL_KEY, 0, Value::Bool(true));
                        }
                    }
                    out.ids.push(o.id);
                    out.changes.push(Change::Insert(o));
                }
                other => out.changes.push(other),
            }
        }
    }
    // NUM-010: terminals, interruption points and bundle connection points take the
    // designation of the first connection joining them, where the connection's format group
    // says so.
    let mut named: Vec<ObjectId> = Vec::new();
    for p in proposals {
        let group = scheme.groups.get(p.group);
        let interruptions = group.is_some_and(|g| g.overwrite_interruption_points);
        let bundles = group.is_some_and(|g| g.overwrite_bundle_points);
        if let Some(item) = by_id
            .get(&p.connection)
            .filter(|_| (interruptions || bundles) && !p.new.is_empty())
        {
            let mut pages: Vec<ObjectId> = item.sections.iter().map(|(page, _)| *page).collect();
            pages.dedup();
            for page in pages {
                for h in crate::connection::page_halves(doc, page, &Default::default()) {
                    if (h.end != item.source && h.end != item.target) || named.contains(&h.open_end)
                    {
                        continue;
                    }
                    let Some(o) = doc.get(h.open_end) else {
                        continue;
                    };
                    let key = if interruptions && crate::interruption::is(o) {
                        crate::identifier::Block::Device.key()
                    } else if bundles
                        && crate::bundle::is(o)
                        && crate::bundle::is_thin(crate::bundle::number(o), h.open_point)
                    {
                        crate::bundle::DESIGNATION_KEY
                    } else {
                        continue;
                    };
                    named.push(o.id);
                    if o.text(key) != p.new {
                        out.changes
                            .push(Change::set(o.id, key, Value::Text(p.new.clone())));
                    }
                }
            }
        }
        let overwrite = scheme
            .groups
            .get(p.group)
            .is_some_and(|g| g.overwrite_terminals);
        let Some(item) = by_id
            .get(&p.connection)
            .filter(|_| overwrite && !p.new.is_empty())
        else {
            continue;
        };
        for e in [item.source, item.target] {
            let Some(f) = doc
                .get(e.function)
                .filter(|f| crate::terminal::is_terminal(f))
            else {
                continue;
            };
            if named.contains(&f.id) {
                continue;
            }
            named.push(f.id);
            if crate::terminal::designation(f) != p.new {
                out.changes.push(Change::set(
                    f.id,
                    crate::terminal::DESIGNATION_KEY,
                    Value::Text(p.new.clone()),
                ));
            }
        }
    }
    out
}

/// The change showing or hiding definition point `o`'s designation through its own
/// arrangement; none when it already is so.
fn visibility(doc: &Document, o: &Object, visible: bool) -> Option<Change> {
    let name = crate::component::SymbolRef::of(o)?.variant;
    let mut a = crate::arrangement::own(o, name).or_else(|| default_arrangement(doc, o, name))?;
    let mut changed = false;
    for p in a
        .properties
        .iter_mut()
        .filter(|p| p.property == cd::DESIGNATION_KEY)
    {
        changed |= p.visible != visible;
        p.visible = visible;
    }
    changed.then(|| Change::set(o.id, crate::arrangement::KEY, Value::Text(a.to_text())))
}

// ---------------------------------------------------------------------------------------
// Align and format, delete (NUM-018, NUM-019)
// ---------------------------------------------------------------------------------------

/// Which definition points align and format touches (NUM-018).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Which {
    #[default]
    All,
    OnlyDesignation,
    TakingDesignation,
}

/// Puts the definition points of `items` back where the scheme's placement puts them (the
/// middle of their section, or near the end for start and end placement) in the variant
/// matching their line, formatted as the Display tab says (NUM-018). Connections flagged
/// "manually set" are left alone with `keep_manual`.
pub fn align_and_format(
    doc: &Document,
    items: &[&Item],
    scheme: &Scheme,
    which: Which,
    keep_manual: bool,
) -> Vec<Change> {
    let mut out = Vec::new();
    for item in items {
        if keep_manual && is_manual(doc, item) {
            continue;
        }
        let n = item.sections.len();
        for id in &item.points {
            let Some(o) = doc.get(*id) else { continue };
            let mode = cd::valid_data(o);
            let touched = match which {
                Which::All => true,
                Which::OnlyDesignation => mode == ValidData::OnlyDesignation,
                Which::TakingDesignation => mode != ValidData::NoDesignation,
            };
            let Some((page, at)) = at_of(doc, *id) else {
                continue;
            };
            let Some((k, s)) = item
                .sections
                .iter()
                .enumerate()
                .find(|(_, (p, s))| *p == page && on_section(at, *s))
                .map(|(k, (_, s))| (k, *s))
            else {
                continue;
            };
            if !touched {
                continue;
            }
            let spot = match scheme.placement.mode {
                PlaceMode::StartAndEnd if k == 0 && at.distance(s.0) < at.distance(s.1) => {
                    near(s.0, s.1)
                }
                PlaceMode::StartAndEnd if k + 1 == n && at.distance(s.1) < at.distance(s.0) => {
                    near(s.1, s.0)
                }
                _ => mid(s),
            };
            if spot.distance(at) > 1e-6 {
                out.push(Change::set(
                    *id,
                    crate::graphics::GEOMETRY_KEY,
                    Value::Shape(seized_geom::Shape::Point { at: spot }),
                ));
            }
            let variant = crate::definition_point::variant_for(s.0, s.1);
            if o.text(crate::component::VARIANT_KEY) != variant.label() {
                out.push(Change::set(
                    *id,
                    crate::component::VARIANT_KEY,
                    Value::Text(variant.label().into()),
                ));
            }
            if scheme.display.use_default {
                if o.get(crate::arrangement::KEY).is_some() {
                    out.push(unset(*id, crate::arrangement::KEY));
                }
            } else {
                let mut moved = o.clone();
                moved.props.insert_raw(
                    crate::component::VARIANT_KEY,
                    0,
                    Value::Text(variant.label().into()),
                );
                moved.props.insert_raw(
                    crate::graphics::GEOMETRY_KEY,
                    0,
                    Value::Shape(seized_geom::Shape::Point { at: spot }),
                );
                if let Some(a) = display_arrangement(doc, &moved, &scheme.display) {
                    out.push(Change::set(
                        *id,
                        crate::arrangement::KEY,
                        Value::Text(a.to_text()),
                    ));
                }
            }
        }
    }
    out
}

/// The change removing property `key` of `id`.
fn unset(id: ObjectId, key: &str) -> Change {
    Change::SetProp {
        id,
        key: key.to_string(),
        slot: 0,
        value: None,
    }
}

/// What deleting removes (NUM-019).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Delete {
    /// The designations; the definition points stay.
    #[default]
    Designations,
    /// Definition points taking only the designation whose designation is empty or "????".
    EmptyPoints,
    /// The designations, and the definition points taking only the designation.
    Both,
}

/// The changes deleting designations or definition points of `items` (NUM-019); those of
/// connections flagged "manually set" stay with `keep_manual`.
pub fn delete(doc: &Document, items: &[&Item], mode: Delete, keep_manual: bool) -> Vec<Change> {
    let mut out = Vec::new();
    for item in items {
        if keep_manual && is_manual(doc, item) {
            continue;
        }
        for o in item.points.iter().filter_map(|id| doc.get(*id)) {
            let only = cd::valid_data(o) == ValidData::OnlyDesignation;
            let d = o.text(cd::DESIGNATION_KEY);
            let empty = d.is_empty() || cd::is_undefined_designation(d);
            match mode {
                Delete::EmptyPoints if only && empty => out.push(Change::Remove(o.id)),
                Delete::Both if only => out.push(Change::Remove(o.id)),
                Delete::Designations | Delete::Both if !d.is_empty() && takes_designation(o) => {
                    out.push(unset(o.id, cd::DESIGNATION_KEY));
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::Session;
    use crate::page::PageStructure;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use seized_geom::pt;

    /// A project with `n` empty pages named 1, 2, … and the starter symbols.
    fn setup(n: usize) -> (Session, Vec<ObjectId>) {
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut pages = Vec::new();
        for k in 1..=n {
            let mut page = Object::new(crate::props::class::PAGE);
            page.parent = Some(root_id);
            page.props
                .insert_raw("page_name", 0, Value::Text(k.to_string()));
            pages.push(page.id);
            changes.push(Change::Insert(page));
        }
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, pages)
    }

    fn coil(s: &mut Session, page: ObjectId, x: f64, y: f64) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 1).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(x, y),
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        id
    }

    /// A column of `n` coils 40 mm apart at `x`: `n - 1` connections.
    fn column(s: &mut Session, page: ObjectId, x: f64, top: f64, n: usize) -> Vec<ObjectId> {
        (0..n)
            .map(|k| coil(s, page, x, top - 40.0 * k as f64))
            .collect()
    }

    fn all(s: &Session) -> Connections {
        Connections::of(&s.doc, &PageStructure::default())
    }

    /// The designations of the connections, in graphical order.
    fn designations(s: &Session) -> Vec<String> {
        all(s)
            .items
            .iter()
            .map(|i| {
                s.doc
                    .get(i.id)
                    .unwrap()
                    .text(cd::DESIGNATION_KEY)
                    .to_string()
            })
            .collect()
    }

    fn point_count(s: &Session) -> usize {
        s.doc.of_class(crate::definition_point::CLASS).count()
    }

    fn run_place(s: &mut Session, scheme: &Scheme) -> Placed {
        let c = all(s);
        let items = selection(&s.doc, &c, &[], &[], &scheme.filter);
        let placed = place(&s.doc, &c, &items, scheme);
        s.commit("place", placed.changes.clone()).unwrap();
        placed
    }

    pub(crate) fn proposals(s: &Session, scheme: &Scheme, options: &Options) -> Vec<Proposal> {
        let c = all(s);
        let items = selection(&s.doc, &c, &[], &[], &scheme.filter);
        designate(&s.doc, &c, &items, scheme, options, &Default::default())
    }

    fn run_designate(s: &mut Session, scheme: &Scheme, options: &Options) -> Vec<String> {
        let p = proposals(s, scheme, options);
        let c = all(s);
        let applied = apply(&s.doc, &c, &p, scheme, options);
        s.commit("designate", applied.changes).unwrap();
        p.into_iter().map(|p| p.new).collect()
    }

    fn counter() -> Element {
        Element::Counter(Counter::default())
    }

    fn sub() -> Element {
        Element::Counter(Counter {
            subcounter: true,
            ..Counter::default()
        })
    }

    fn dot() -> Element {
        Element::Separator { text: ".".into() }
    }

    fn scheme(extent: Extent, elements: Vec<Element>) -> Scheme {
        Scheme {
            groups: vec![FormatGroup {
                group: Group::General,
                extent,
                elements,
                overwrite_terminals: false,
                overwrite_interruption_points: false,
                overwrite_bundle_points: false,
            }],
            ..Scheme::default()
        }
    }

    #[test]
    fn place_designate_and_delete() {
        // NUM-001 acceptance: placed points show "????", designating replaces it, deleting
        // removes the names; NUM-015: every connection gets a point.
        let (mut s, p) = setup(1);
        for x in [20.0, 60.0, 100.0] {
            column(&mut s, p[0], x, 120.0, 2);
        }
        let sc = Scheme::default();
        let placed = run_place(&mut s, &sc);
        assert_eq!(placed.ids.len(), 3);
        for id in &placed.ids {
            assert_eq!(s.doc.get(*id).unwrap().text(cd::DESIGNATION_KEY), UNDEFINED);
        }
        assert_eq!(run_place(&mut s, &sc).ids.len(), 0, "placed once");
        assert_eq!(
            run_designate(&mut s, &sc, &Options::default()),
            ["1", "2", "3"]
        );
        assert_eq!(designations(&s), ["1", "2", "3"], "on the connections");
        let c = all(&s);
        let items = selection(&s.doc, &c, &[], &[], &sc.filter);
        let ch = delete(&s.doc, &items, Delete::Both, false);
        s.commit("delete", ch).unwrap();
        assert_eq!(point_count(&s), 0);
        assert_eq!(designations(&s), ["", "", ""]);
    }

    #[test]
    fn start_values_increments_and_uniqueness() {
        // NUM-016 acceptance: start 10, increment 10 gives 10 and 20; uniqueness skips a
        // taken 001.1 to 002.1.
        let (mut s, p) = setup(1);
        for x in [20.0, 60.0, 100.0] {
            column(&mut s, p[0], x, 120.0, 2);
        }
        let sc = Scheme::default();
        let options = Options {
            steps: vec![Steps {
                start: 10,
                increment: 10,
                ..Steps::default()
            }],
            ..Options::default()
        };
        assert_eq!(run_designate(&mut s, &sc, &options), ["10", "20", "30"]);
        // The first connection keeps 001.1 by hand; the others are numbered.
        let c = all(&s);
        let first = c.items[0].clone();
        let point = first.points[0];
        s.commit(
            "manual",
            vec![
                Change::set(point, cd::DESIGNATION_KEY, Value::Text("001.1".into())),
                Change::set(point, MANUAL_KEY, Value::Bool(true)),
            ],
        )
        .unwrap();
        let three = Element::Counter(Counter {
            padding: Padding {
                digits: 3,
                filler: '0',
            },
            ..Counter::default()
        });
        let sc = scheme(Extent::Connection, vec![three, dot(), sub()]);
        let options = Options {
            overwrite: Overwrite::ExceptManual,
            ..Options::default()
        };
        assert_eq!(
            run_designate(&mut s, &sc, &options),
            ["001.1", "002.1", "003.1"]
        );
    }

    #[test]
    fn potentials_share_a_counter_with_subcounters_per_connection() {
        // NUM-002 acceptance: extent potential, counter and subcounter per connection: x.1,
        // x.2, x.3.
        let (mut s, p) = setup(1);
        for x in [20.0, 60.0, 100.0] {
            column(&mut s, p[0], x, 120.0, 2);
        }
        for i in all(&s).items {
            let (page, seg) = i.sections[0];
            let (_, c) = crate::potential::place_on_line(
                &s.doc,
                page,
                mid(seg),
                1.0,
                None,
                &[(crate::potential::NAME_KEY, Value::Text("L1".into()))],
            )
            .unwrap()
            .unwrap();
            s.commit("pdp", c).unwrap();
        }
        let ch = crate::potential::update(&s.doc, &s.connections);
        s.commit_system("potentials", ch).unwrap();
        let sc = scheme(Extent::Potential, vec![counter(), dot(), sub()]);
        assert_eq!(
            run_designate(&mut s, &sc, &Options::default()),
            ["1.1", "1.2", "1.3"]
        );
        // NUM-012: a suppressed first subcounter with its separator: 1, 1.2, 1.3.
        let quiet = Element::Counter(Counter {
            subcounter: true,
            suppress_first: true,
            suppress_separator: true,
            ..Counter::default()
        });
        let sc = scheme(Extent::Potential, vec![counter(), dot(), quiet]);
        assert_eq!(
            proposals(&s, &sc, &Options::default())
                .iter()
                .map(|p| p.new.as_str())
                .collect::<Vec<_>>(),
            ["1", "1.2", "1.3"]
        );
        // NUM-006 acceptance: PE connections get no point and no designation.
        let pe = all(&s).items[1].id;
        let pdp = crate::potential::on_page(&s.doc, p[0])
            .find(|o| {
                all(&s).items[1]
                    .sections
                    .iter()
                    .any(|(_, seg)| on_section(crate::component::insertion_point(o).unwrap(), *seg))
            })
            .unwrap()
            .id;
        s.commit(
            "pe",
            vec![
                Change::set(pdp, crate::potential::NAME_KEY, Value::Text("PE".into())),
                Change::set(
                    pdp,
                    crate::potential::TYPE_KEY,
                    Value::Int(Potential::PE.code()),
                ),
            ],
        )
        .unwrap();
        let ch = crate::potential::update(&s.doc, &s.connections);
        s.commit_system("potentials", ch).unwrap();
        let mut sc = Scheme::default();
        sc.filter.excluded_potentials = vec![Potential::PE];
        let c = all(&s);
        let items = selection(&s.doc, &c, &[], &[], &sc.filter);
        assert!(!items.iter().any(|i| i.id == pe));
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn reserved_blocks_and_resets_per_page() {
        // NUM-012 acceptance: reserved 100, last on page 1 is 230: page 2 starts at 300;
        // NUM-013 acceptance: reset per page starts every page at the start value.
        let (mut s, p) = setup(2);
        for x in [20.0, 60.0, 100.0] {
            column(&mut s, p[0], x, 120.0, 2);
        }
        column(&mut s, p[1], 20.0, 120.0, 2);
        let reserved = scheme(
            Extent::Connection,
            vec![Element::Counter(Counter {
                reserved: 100,
                ..Counter::default()
            })],
        );
        let options = Options {
            steps: vec![Steps {
                start: 228,
                ..Steps::default()
            }],
            ..Options::default()
        };
        let got: Vec<String> = proposals(&s, &reserved, &options)
            .into_iter()
            .map(|p| p.new)
            .collect();
        assert_eq!(got, ["228", "229", "230", "300"]);
        let reset = scheme(
            Extent::Connection,
            vec![Element::Counter(Counter {
                reset: Some(Reset {
                    page: true,
                    ..Reset::default()
                }),
                ..Counter::default()
            })],
        );
        let options = Options {
            unique: Unique::PerResetRange,
            ..Options::default()
        };
        let got: Vec<String> = proposals(&s, &reset, &options)
            .into_iter()
            .map(|p| p.new)
            .collect();
        assert_eq!(got, ["1", "2", "3", "1"]);
        // NUM-013: pages 5.a and 5.b are one page; with "subpage" they restart apart.
        for (page, name) in [(p[0], "5.a"), (p[1], "5.b")] {
            s.commit_system(
                "name",
                vec![Change::set(page, "page_name", Value::Text(name.into()))],
            )
            .unwrap();
        }
        let got: Vec<String> = proposals(&s, &reset, &options)
            .into_iter()
            .map(|p| p.new)
            .collect();
        assert_eq!(got, ["1", "2", "3", "4"], "one page without subpages");
        let subpage = scheme(
            Extent::Connection,
            vec![Element::Counter(Counter {
                reset: Some(Reset {
                    subpage: true,
                    ..Reset::default()
                }),
                ..Counter::default()
            })],
        );
        let got: Vec<String> = proposals(&s, &subpage, &options)
            .into_iter()
            .map(|p| p.new)
            .collect();
        assert_eq!(got, ["1", "2", "3", "1"]);
    }

    #[test]
    fn nets_and_their_extension() {
        // NUM-014 acceptance: listed in the net extension, a function no longer ends a net:
        // the wires on either side share a designation.
        let (mut s, p) = setup(1);
        let coils = column(&mut s, p[0], 20.0, 140.0, 3);
        let net = scheme(Extent::Net, vec![counter()]);
        assert_eq!(
            proposals(&s, &net, &Options::default())
                .iter()
                .map(|p| p.new.as_str())
                .collect::<Vec<_>>(),
            ["1", "2"]
        );
        let def = crate::function::Function(s.doc.get(coils[1]).unwrap())
            .definition()
            .unwrap()
            .key
            .clone();
        let mut extended = net.clone();
        extended.net_extension = vec![def];
        let got: Vec<String> = proposals(&s, &extended, &Options::default())
            .into_iter()
            .map(|p| p.new)
            .collect();
        assert_eq!(got, ["1", "1"]);
    }

    #[test]
    fn format_groups_take_their_connections_in_order() {
        // NUM-008 acceptance: an earlier group takes its connections; general first takes
        // them all. Device and property elements (NUM-010, NUM-011).
        let (mut s, p) = setup(1);
        let a = column(&mut s, p[0], 20.0, 120.0, 2);
        column(&mut s, p[0], 60.0, 120.0, 2);
        s.commit(
            "dt",
            vec![Change::set(
                a[0],
                crate::identifier::Block::Device.key(),
                Value::Text("K9".into()),
            )],
        )
        .unwrap();
        let device = FormatGroup {
            group: Group::Device("-K9".into()),
            extent: Extent::Connection,
            overwrite_terminals: false,
            overwrite_interruption_points: false,
            overwrite_bundle_points: false,
            elements: vec![
                Element::Property {
                    owner: Owner::SourceFunction,
                    key: crate::identifier::Block::Device.key().into(),
                    padding: Padding::default(),
                    suppress_empty: false,
                    individual: false,
                },
                Element::Separator { text: ":".into() },
                counter(),
            ],
        };
        let mut sc = Scheme {
            groups: vec![device.clone(), FormatGroup::default()],
            ..Scheme::default()
        };
        let got = proposals(&s, &sc, &Options::default());
        let k9 = got.iter().find(|p| p.group == 0).expect("the device group");
        assert!(k9.new.ends_with(":1") && k9.new.starts_with('K'), "{got:?}");
        assert_eq!(got.iter().find(|p| p.group == 1).unwrap().new, "1");
        sc.groups.reverse();
        let got: Vec<String> = proposals(&s, &sc, &Options::default())
            .into_iter()
            .map(|p| p.new)
            .collect();
        assert_eq!(got, ["1", "2"]);
    }

    #[test]
    fn existing_points_count_and_parallel_points_align() {
        // NUM-004 acceptance: a section holding a point that takes a designation gets no
        // other; NUM-007 acceptance: parallel, evenly spaced sections align their points,
        // unevenly spaced ones do not.
        let (mut s, p) = setup(1);
        column(&mut s, p[0], 20.0, 120.0, 2);
        coil(&mut s, p[0], 40.0, 130.0);
        coil(&mut s, p[0], 40.0, 70.0);
        coil(&mut s, p[0], 60.0, 110.0);
        coil(&mut s, p[0], 60.0, 50.0);
        let c = all(&s);
        assert_eq!(c.items.len(), 3);
        let mut sc = Scheme::default();
        sc.placement.mode = PlaceMode::EverySection;
        sc.placement.align = true;
        let items = selection(&s.doc, &c, &[], &[], &sc.filter);
        let placed = place(&s.doc, &c, &items, &sc);
        let ys: Vec<f64> = placed
            .changes
            .iter()
            .filter_map(|ch| match ch {
                Change::Insert(o) if o.class == crate::definition_point::CLASS => {
                    crate::definition_point::insertion_point(o).map(|p| p.y)
                }
                _ => None,
            })
            .collect();
        assert_eq!(ys.len(), 3);
        assert!(ys.iter().all(|y| (y - ys[0]).abs() < 1e-6), "{ys:?}");
        sc.placement.align = false;
        let unaligned = place(&s.doc, &c, &items, &sc);
        let ys2: Vec<f64> = unaligned
            .changes
            .iter()
            .filter_map(|ch| match ch {
                Change::Insert(o) if o.class == crate::definition_point::CLASS => {
                    crate::definition_point::insertion_point(o).map(|p| p.y)
                }
                _ => None,
            })
            .collect();
        assert!(ys2.iter().any(|y| (y - ys2[0]).abs() > 1e-6), "{ys2:?}");
        s.commit("place", placed.changes).unwrap();
        assert_eq!(run_place(&mut s, &sc).ids.len(), 0, "every section has one");
    }

    #[test]
    fn sensor_actuator_extents_end_at_the_sensor() {
        // NUM-003 acceptance: a PLC input wired through a passing function to a sensor:
        // the connections before and after it share one designation; the search stops at
        // the sensor.
        use crate::point_logic::Field;
        let (mut s, p) = setup(1);
        let coils = column(&mut s, p[0], 20.0, 160.0, 4);
        let lib = crate::function_definitions::library();
        let plc = lib
            .definitions
            .iter()
            .find(|d| {
                DeviceCategory::of(d) == DeviceCategory::Plc
                    && !d.deprecated
                    && d.point_count() == Some(2)
                    && d.logic(2).iter().all(|l| {
                        matches!(
                            l.kind,
                            crate::point_logic::PointKind::Conductor
                                | crate::point_logic::PointKind::Undefined
                        )
                    })
            })
            .unwrap()
            .key
            .clone();
        let signal = |id: ObjectId, point: u16, sig: Signal| Change::SetProp {
            id,
            key: crate::function::override_key(Field::Signal).into(),
            slot: point,
            value: Some(Value::Int(sig.code())),
        };
        let des = |id: ObjectId, point: u16, d: &str| Change::SetProp {
            id,
            key: crate::symbol::POINT_DESIGNATION.into(),
            slot: point,
            value: Some(Value::Text(d.into())),
        };
        s.commit(
            "logic",
            vec![
                Change::set(coils[0], crate::function::DEFINITION_KEY, Value::Text(plc)),
                signal(coils[0], 1, Signal::DigitalInput),
                signal(coils[0], 2, Signal::DigitalInput),
                des(coils[1], 1, "A1"),
                des(coils[1], 2, "A2"),
                Change::SetProp {
                    id: coils[1],
                    key: crate::function::override_key(Field::TransferTo).into(),
                    slot: 1,
                    value: Some(Value::Text("\"A2\"".into())),
                },
                signal(coils[2], 1, Signal::Sensor),
                signal(coils[2], 2, Signal::Sensor),
            ],
        )
        .unwrap();
        let sc = scheme(Extent::SensorActuator, vec![counter()]);
        let got: Vec<String> = proposals(&s, &sc, &Options::default())
            .into_iter()
            .map(|p| p.new)
            .collect();
        assert_eq!(got, ["1", "1", "2"]);
        // A pressure connection reads as neither: the search still passes; a device power
        // supply reads as an actuator and ends it.
        for (sig, expected) in [
            (Signal::PressureConnection, ["1", "1", "2"]),
            (Signal::SuctionPort, ["1", "1", "2"]),
            (Signal::DevicePowerSupply, ["1", "2", "3"]),
            (Signal::Undefined, ["1", "1", "2"]),
        ] {
            s.commit("signal", vec![signal(coils[1], 1, sig)]).unwrap();
            let got: Vec<String> = proposals(&s, &sc, &Options::default())
                .into_iter()
                .map(|p| p.new)
                .collect();
            assert_eq!(got, expected, "{sig:?}");
        }
        // NUM-010: the PLC I/O group takes them.
        let c = all(&s);
        assert!(in_group(
            &s.doc,
            &c.items[0],
            &Group::PlcIo,
            &Default::default()
        ));
        assert!(!in_group(
            &s.doc,
            &c.items[2],
            &Group::PlcIo,
            &Default::default()
        ));
    }

    #[test]
    fn align_format_and_schemes() {
        // NUM-018 acceptance: a moved point returns to its place; NUM-005: schemes persist.
        let (mut s, p) = setup(1);
        column(&mut s, p[0], 20.0, 120.0, 2);
        let sc = Scheme::default();
        let placed = run_place(&mut s, &sc);
        let id = placed.ids[0];
        let home = crate::definition_point::insertion_point(s.doc.get(id).unwrap()).unwrap();
        s.commit(
            "move",
            vec![Change::set(
                id,
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(seized_geom::Shape::Point {
                    at: Point::new(home.x, home.y - 5.0),
                }),
            )],
        )
        .unwrap();
        let c = all(&s);
        let items = selection(&s.doc, &c, &[], &[], &sc.filter);
        let ch = align_and_format(&s.doc, &items, &sc, Which::All, false);
        s.commit("align", ch).unwrap();
        let back = crate::definition_point::insertion_point(s.doc.get(id).unwrap()).unwrap();
        assert!(back.distance(home) < 1e-6);
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let mut all_schemes = schemes(&settings);
        all_schemes.insert(
            "Potentials".into(),
            Named {
                description: String::new(),
                value: scheme(Extent::Potential, vec![counter(), dot(), sub()]),
            },
        );
        settings
            .set(
                SCHEMES_SETTING,
                Value::Text(crate::numbering::write_schemes(&all_schemes)),
            )
            .unwrap();
        let (name, back) = scheme_named(&settings, "Potentials");
        assert_eq!(name, "Potentials");
        assert_eq!(back.groups[0].extent, Extent::Potential);
    }

    fn scheme_named(s: &crate::settings::Settings, n: &str) -> (String, Scheme) {
        super::scheme(s, Some(n))
    }

    #[test]
    fn terminals_take_the_connection_designation() {
        // NUM-010: a format group overwriting terminal designations names the terminal its
        // connection joins.
        let (mut s, p) = setup(1);
        coil(&mut s, p[0], 20.0, 100.0);
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, 23).unwrap();
        let (x, c) = crate::component::place(
            &s.doc,
            p[0],
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            pt(20.0, 60.0),
            &Default::default(),
        )
        .unwrap();
        s.commit("terminal", c).unwrap();
        let mut sc = scheme(Extent::Connection, vec![counter()]);
        sc.groups[0].overwrite_terminals = true;
        let options = Options {
            steps: vec![Steps {
                start: 7,
                ..Steps::default()
            }],
            ..Options::default()
        };
        assert_eq!(run_designate(&mut s, &sc, &options), ["7"]);
        assert_eq!(crate::terminal::designation(s.doc.get(x).unwrap()), "7");
    }

    #[test]
    fn interruption_points_take_the_connection_designation() {
        // NUM-010: a format group overwriting interruption point designations names the
        // pair its connection passes.
        let (mut s, p) = setup(2);
        coil(&mut s, p[0], 20.0, 100.0);
        coil(&mut s, p[1], 80.0, 150.0);
        let mut ips = Vec::new();
        for (page, at, variant) in [
            (p[0], pt(20.0, 62.0), VariantName::A),
            (p[1], pt(80.0, 180.0), VariantName::C),
        ] {
            let (id, c) = crate::interruption::place(
                &s.doc,
                page,
                at,
                &crate::interruption::Placement::new(
                    variant,
                    vec![(crate::identifier::Block::Device, "L1".into())],
                ),
            )
            .unwrap();
            s.commit("ip", c).unwrap();
            ips.push(id);
        }
        assert_eq!(
            crate::connection::connections(&s.doc).count(),
            1,
            "one connection"
        );
        let mut sc = scheme(Extent::Connection, vec![counter()]);
        sc.groups[0].overwrite_interruption_points = true;
        let options = Options {
            steps: vec![Steps {
                start: 7,
                ..Steps::default()
            }],
            ..Options::default()
        };
        assert_eq!(run_designate(&mut s, &sc, &options), ["7"]);
        for id in ips {
            assert_eq!(
                s.doc
                    .get(id)
                    .unwrap()
                    .text(crate::identifier::Block::Device.key()),
                "7"
            );
        }
    }

    #[test]
    fn bundle_points_take_the_connection_designation() {
        // NUM-010, ADR-0107: a format group overwriting bundle connection point designations
        // writes the connection designation into the thin points its connection reaches.
        let (mut s, p) = setup(1);
        coil(&mut s, p[0], 20.0, 100.0);
        coil(&mut s, p[0], 80.0, 100.0);
        let mut points = Vec::new();
        // Under each coil, an angle turning into the bundle between them: thin up, thick
        // right at the left; thin up, thick left (mirrored) at the right.
        for (x, variant) in [(20.0, VariantName::A), (80.0, VariantName::E)] {
            let (id, c) = crate::bundle::place(
                &s.doc,
                p[0],
                pt(x, 62.0),
                &crate::bundle::Placement {
                    number: crate::bundle::ANGLE,
                    variant,
                    designation: "1".into(),
                },
            )
            .unwrap();
            s.commit("b", c).unwrap();
            points.push(id);
        }
        assert_eq!(crate::bundle::thick_lines(&s.doc, p[0]).len(), 1);
        assert_eq!(
            crate::connection::connections(&s.doc).count(),
            1,
            "one connection through the bundle"
        );
        let mut sc = scheme(Extent::Connection, vec![counter()]);
        sc.groups[0].overwrite_bundle_points = true;
        let options = Options {
            steps: vec![Steps {
                start: 7,
                ..Steps::default()
            }],
            ..Options::default()
        };
        assert_eq!(run_designate(&mut s, &sc, &options), ["7"]);
        for id in points {
            assert_eq!(
                s.doc.get(id).unwrap().text(crate::bundle::DESIGNATION_KEY),
                "7"
            );
        }
    }

    /// Gives the functions `ids` trade `t` and updates the connections.
    fn trade(s: &mut Session, ids: &[ObjectId], t: crate::trade::Trade) {
        s.commit("trade", crate::trade::set(ids, t)).unwrap();
    }

    #[test]
    fn numbering_hydraulic_connections_designates_only_those() {
        // FLU-028 acceptance: number hydraulic connections only; just those receive
        // designations.
        use crate::trade::Trade;
        let (mut s, p) = setup(1);
        let hydraulic = column(&mut s, p[0], 20.0, 200.0, 2);
        let pneumatic = column(&mut s, p[0], 80.0, 200.0, 2);
        trade(&mut s, &hydraulic, Trade::Hydraulics);
        trade(&mut s, &pneumatic, Trade::Pneumatics);
        let kinds: Vec<Trade> = crate::connection::connections(&s.doc)
            .map(|k| crate::fluid_line::trade_of(k.0))
            .collect();
        assert!(kinds.contains(&Trade::Hydraulics) && kinds.contains(&Trade::Pneumatics));
        let options = Options {
            trades: vec![Trade::Hydraulics],
            ..Options::default()
        };
        let sc = scheme(Extent::Connection, vec![counter()]);
        let got = run_designate(&mut s, &sc, &options);
        assert_eq!(got.len(), 1, "{got:?}");
        let designated: Vec<Trade> = crate::connection::connections(&s.doc)
            .filter(|k| !k.0.text(cd::DESIGNATION_KEY).is_empty())
            .map(|k| crate::fluid_line::trade_of(k.0))
            .collect();
        assert_eq!(designated, [Trade::Hydraulics]);
    }

    #[test]
    fn fluid_lines_get_line_ids_of_their_size() {
        // FLU-028: the ISO 1219-2 scheme numbers fluid lines only, with each line's size.
        use crate::trade::Trade;
        let (mut s, p) = setup(1);
        let hydraulic = column(&mut s, p[0], 20.0, 200.0, 2);
        let bare = column(&mut s, p[0], 50.0, 200.0, 2);
        column(&mut s, p[0], 80.0, 200.0, 2);
        trade(&mut s, &hydraulic, Trade::Hydraulics);
        trade(&mut s, &bare, Trade::Pneumatics);
        s.connections.trade_defaults = vec![(
            Trade::Hydraulics,
            crate::connection_data::Defaults {
                values: vec![(cd::CROSS_SECTION_KEY, Value::Text("30 x 5".into()))],
            },
        )];
        trade(&mut s, &hydraulic, Trade::Hydraulics);
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let (_, sc) = super::scheme(&settings, Some(LINE_ID_SCHEME));
        let mut got = run_designate(&mut s, &sc, &Options::default());
        got.sort();
        assert_eq!(got, ["1-Ø30x5", "2"]);
    }

    #[test]
    fn unmarked_pneumatic_connections_are_tubes_and_reservoir_lines_light_blue() {
        // FLU-029 acceptance: the pneumatic default "tube"; FLU-031 acceptance: both ends
        // reservoir: the reservoir line layer.
        use crate::point_logic::{PointKind, Port};
        use crate::trade::Trade;
        let (mut s, p) = setup(1);
        s.connections.trade_defaults = vec![
            (Trade::Pneumatics, crate::fluid_line::line_default("tube")),
            (Trade::Hydraulics, crate::fluid_line::line_default("pipe")),
        ];
        let ids = column(&mut s, p[0], 20.0, 200.0, 2);
        trade(&mut s, &ids, Trade::Pneumatics);
        let k: Vec<String> = crate::connection::connections(&s.doc)
            .map(|k| k.0.text(crate::connection::DEFINITION_KEY).to_string())
            .collect();
        assert_eq!(k.len(), 1);
        assert!(k[0].ends_with("/tube"), "{k:?}");
        // Fluid points with reservoir ports on both ends.
        for id in &ids {
            let f = crate::function::Function(s.doc.get(*id).unwrap());
            let mut logic = f.logic();
            for l in &mut logic {
                l.kind = PointKind::Fluid;
                l.port = Port::Reservoir;
            }
            let ch = crate::function::logic_changes(f, &logic);
            s.commit("l", ch).unwrap();
        }
        let layers = crate::fluid_line::line_layers(&s.doc, p[0]);
        assert!(!layers.is_empty());
        assert!(layers.iter().all(|(_, l)| *l == 223), "{layers:?}");
    }
}
