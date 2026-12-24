//! Forms (T5.15, ADR-0066; spec MD-025…028, MD-030, MD-049…051, FDEF-047): the layout a report
//! fills with the data of the reported objects, as a typed value stored in a TOML file per
//! form. Placeholder texts are block formats evaluated on their data element's object; the
//! fill engine ([`crate::form_fill`]) lays them out.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use seized_geom::Point;
use serde::{Deserialize, Serialize};

use crate::block_format::BlockFormat;
use crate::format::Choice;

/// The file extension of form files.
pub const EXTENSION: &str = "sschform";

crate::format::choice_enum!(
    /// Static forms repeat their graphics; dynamic ones have areas and may adapt (MD-028).
    Handling {
        Static = 0 => "Static",
        Dynamic = 1 => "Dynamic",
    }
);

crate::format::choice_enum!(
    /// How the cells fill (MD-030): all cells of a row, then the next row; or by column.
    Orientation {
        ByRow = 0 => "By row",
        ByColumn = 1 => "By column",
    }
);

crate::format::choice_enum!(
    /// The dynamic areas (MD-028), in reporting order.
    AreaKind {
        Header = 0 => "Header",
        DataHeader = 1 => "Data header area",
        Data = 2 => "Data area",
        DataFooter = 3 => "Data footer area",
        Footer = 4 => "Footer",
        /// MD-042: output between data rows when its condition is met.
        Conditional = 5 => "Conditional area",
    }
);

crate::format::choice_enum!(
    /// When a conditional area is output (MD-042).
    Trigger {
        /// One of its properties changes from the previous object to this one.
        PropertyChanged = 0 => "If property is changed",
        /// At each object change.
        ObjectChange = 1 => "When switching objects",
        FirstColumnStart = 2 => "At first start of column",
        EveryColumnStart = 3 => "At every start of column",
        EveryColumnEnd = 4 => "At every end of column",
        LastColumnEnd = 5 => "At last end of column",
        /// After every n-th line.
        EveryNthLine = 6 => "After every n-th line",
        /// MD-029: a conditional form's data area, output instead of the main form's for
        /// the objects its filter matches (made at generation, not drawn).
        SubForm = 7 => "Conditional form",
    }
);

impl Trigger {
    /// The conditions a conditional area offers (MD-042); sub-forms come from the
    /// conditional forms dialog.
    pub const DRAWN: [Trigger; 7] = [
        Trigger::PropertyChanged,
        Trigger::ObjectChange,
        Trigger::FirstColumnStart,
        Trigger::EveryColumnStart,
        Trigger::EveryColumnEnd,
        Trigger::LastColumnEnd,
        Trigger::EveryNthLine,
    ];
}

/// A conditional form of a dynamic main form (MD-029): its data area reported for the
/// objects its filter matches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubForm {
    pub form: String,
    #[serde(default)]
    pub filter: crate::filter::Filter,
}

/// One conductor of a standard cable drawn in a cable diagram form (MD-052): the
/// connection points it joins and its colour or number.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Conductor {
    pub source: String,
    pub target: String,
    pub connection: String,
}

/// The form types with the connections property (MD-052).
pub const CONDUCTOR_FORM_TYPES: [&str; 2] = ["cable_assignment_diagram", "cable_diagram"];

/// A conditional area's condition (MD-042).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Condition {
    #[serde(default)]
    pub trigger: i64,
    /// The properties whose change triggers it (the change-of-property dialog).
    #[serde(default)]
    pub properties: Vec<String>,
    /// The line interval of "after every n-th line".
    #[serde(default)]
    pub every: u32,
    /// The area takes the height of a data row.
    #[serde(default)]
    pub adjust_height: bool,
    /// A sub-form's filter (MD-029, [`Trigger::SubForm`]).
    #[serde(default)]
    pub filter: Option<crate::filter::Filter>,
}

impl Condition {
    pub fn trigger(&self) -> Trigger {
        Trigger::from_code(self.trigger)
    }
}

crate::format::choice_enum!(
    /// How a dynamic area's placeholders with alignment boxes share its width (MD-050).
    Distribution {
        Retain = 0 => "Retain position",
        Fit = 1 => "Fit placeholder texts",
        Even = 2 => "Space placeholder texts evenly",
    }
);

crate::format::choice_enum!(
    /// How a placeholder adds up its values (MD-049).
    Summation {
        None = 0 => "Do not add up",
        Subtotal = 1 => "Subtotal",
        SubtotalCarry = 2 => "Subtotal + carry over",
        Carry = 3 => "Carry over",
        Total = 4 => "Total",
    }
);

crate::format::choice_enum!(
    /// How a placeholder's value shows (GED-043, GED-045, GED-047).
    Display {
        Text = 0 => "Text",
        Image = 1 => "Image",
        Qr = 2 => "QR code",
        Hyperlink = 3 => "Hyperlink",
        /// MD-045: where a jumper's leg sits; the report draws the jumper.
        JumperInternal = 4 => "Jumper graphic (internal)",
        JumperExternal = 5 => "Jumper graphic (external)",
        /// MD-045: where a connection fork's prong sits; the report draws the fork over the
        /// adjacent rows with the same object.
        ConnectionFork = 6 => "Connection fork",
        /// MD-045: where a cable line crosses; the report draws one line over the adjacent
        /// rows with the same object.
        CableLine = 7 => "Cable line",
    }
);

impl Display {
    /// Whether the placeholder marks where the report draws a graphic of its own (MD-045)
    /// instead of showing text.
    pub fn is_generated_graphic(self) -> bool {
        matches!(
            self,
            Display::JumperInternal
                | Display::JumperExternal
                | Display::ConnectionFork
                | Display::CableLine
        )
    }
}

impl Summation {
    /// Whether placeholders of area `area` (none: outside the areas or a static form) may
    /// add up this way (MD-049).
    pub fn allowed_in(self, area: Option<AreaKind>) -> bool {
        use Summation as S;
        match (self, area) {
            (S::None, _) => true,
            (S::Carry | S::Total, Some(AreaKind::Header)) => true,
            (S::Carry, Some(AreaKind::DataHeader)) => true,
            (_, Some(AreaKind::Data)) => false,
            (_, Some(AreaKind::DataFooter) | Some(AreaKind::Footer) | None) => true,
            _ => false,
        }
    }
}

/// A dynamic area (MD-028): only its top and height count, not its drawn width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub kind: i64,
    /// Its top, in form coordinates (mm, y up).
    pub top: f64,
    pub height: f64,
    /// Repeated at the top of each new column (header, data header).
    #[serde(default)]
    pub reuse_for_new_column: bool,
    /// A data header is output with the next data row instead of a row of its own.
    #[serde(default)]
    pub no_line_feed: bool,
    /// Data headers for the first this many sorting properties.
    #[serde(default)]
    pub sort_headers: u32,
    /// Each reported function starts a new column (data area).
    #[serde(default)]
    pub new_column_per_device: bool,
    /// Its drawn width and left edge, for distributing its placeholders (MD-050).
    #[serde(default)]
    pub left: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub distribution: i64,
    /// A conditional area's condition (MD-042).
    #[serde(default)]
    pub condition: Condition,
}

impl Area {
    pub fn kind(&self) -> AreaKind {
        AreaKind::from_code(self.kind)
    }

    pub fn distribution(&self) -> Distribution {
        Distribution::from_code(self.distribution)
    }

    /// Whether `y` lies within it.
    pub fn holds(&self, y: f64) -> bool {
        y <= self.top + 1e-9 && y >= self.top - self.height - 1e-9
    }
}

/// The box a placeholder's text is fitted into (GED-048, MD-026, MD-050).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignmentBox {
    pub width: f64,
    pub height: f64,
    /// Line breaks of the value are removed.
    #[serde(default)]
    pub remove_breaks: bool,
    /// The box is drawn.
    #[serde(default)]
    pub draw: bool,
    /// The text wraps to the box's width at blanks and after hyphens (MD-045) instead of
    /// being made smaller to fit.
    #[serde(default)]
    pub wrap: bool,
}

/// A placeholder text (MD-026, MD-049): a data element's object formatted, with its output
/// options.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaceholderText {
    pub at: Point,
    /// The data element of the form type (FDEF-047), and its slot for indexed elements.
    pub element: String,
    #[serde(default)]
    pub index: u16,
    pub format: BlockFormat,
    #[serde(default = "text_size")]
    pub size: f64,
    #[serde(default)]
    pub align: i64,
    #[serde(default)]
    pub angle: f64,
    #[serde(default)]
    pub summation: i64,
    /// Values of objects combined in a line are added up (MD-049).
    #[serde(default)]
    pub add_up_in_row: bool,
    /// Identical consecutive texts are replaced (MD-049).
    #[serde(default)]
    pub replace_identical: bool,
    /// Cable charts in terminal and plug diagrams show every connection (MD-049).
    #[serde(default)]
    pub all_connections: bool,
    #[serde(default)]
    pub alignment_box: Option<AlignmentBox>,
    #[serde(default)]
    pub display: i64,
    /// The placeholder shows a symbol graphic chosen by the form's assignments instead of
    /// text (MD-041).
    #[serde(default)]
    pub graphic: Option<GraphicSource>,
    /// The form positions a "via form position" cable chart placeholder shows, A in bit 0
    /// to D in bit 3 (MD-032: "A", "A and C", …); none: all four.
    #[serde(default)]
    pub form_positions: u8,
}

/// The form types with steps (MD-033).
pub const CONNECTION_DIAGRAM_TYPES: [&str; 4] = [
    "terminal_connection_diagram",
    "pin_connection_diagram",
    "device_connection_diagram",
    "cable_connection_diagram",
];

/// The properties of a connection diagram form (MD-033), per side where the spec has two:
/// index 0 external, 1 internal.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionDiagram {
    /// The steps shown; 0: up to the three the form's placeholders have. Steps beyond the
    /// third repeat the first step's placeholders, `interval` apart.
    pub steps: [u16; 2],
    /// The distance from one step to the next, mm (negative: the other way).
    pub interval: [f64; 2],
    /// Steps beyond the third go down the form, one row each, instead of across.
    pub table: [bool; 2],
    /// Every target of a side at the first step, not only the first.
    pub all_targets: bool,
    /// A target's connection point shows only the point reached, not all its points.
    pub connected_only_targets: bool,
    /// Tracking goes on through any device by its points' "target tracking (PLC) to";
    /// implies `connected_only_targets`.
    pub track_all_devices: bool,
    /// Device-connection diagrams: only the reported device's connected functions.
    pub connected_only_device: bool,
}

impl ConnectionDiagram {
    /// Whether a target's connection point shows only the point reached.
    pub fn connected_only(&self) -> bool {
        self.connected_only_targets || self.track_all_devices
    }
}

impl Form {
    /// The form with the placeholders of steps beyond the third (MD-033): the first step's
    /// `_level_1_3` placeholders of a side repeated for steps 4 to its step count, each
    /// `interval` further across (or down, in table form).
    pub fn with_steps(&self) -> std::borrow::Cow<'_, Form> {
        let cd = &self.connection_diagram;
        if !CONNECTION_DIAGRAM_TYPES.contains(&self.form_type.as_str())
            || cd.steps.iter().all(|n| *n <= 3)
        {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut out = self.clone();
        for (side, name) in ["external", "internal"].into_iter().enumerate() {
            let side_part = format!("_{name}");
            let firsts: Vec<PlaceholderText> = self
                .placeholders
                .iter()
                .filter(|p| {
                    p.index <= 1
                        && p.element.ends_with("_level_1_3")
                        && p.element.contains(&side_part)
                })
                .cloned()
                .collect();
            for step in 4..=cd.steps[side] {
                let shift = cd.interval[side] * f64::from(step - 1);
                for p in &firsts {
                    let mut q = p.clone();
                    q.index = step;
                    if cd.table[side] {
                        q.at.y -= shift;
                    } else {
                        q.at.x += shift;
                    }
                    out.placeholders.push(q);
                }
            }
        }
        std::borrow::Cow::Owned(out)
    }
}

/// The cable chart elements that show the connections of chosen form positions (MD-032).
pub const FORM_POSITION_CHART_ELEMENTS: [&str; 2] = [
    "cable_chart_header_via_form_position",
    "cable_chart_data_area_via_form_position",
];

/// A symbol variant of a library the project holds (MD-041).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphicRef {
    pub library: String,
    pub symbol: u32,
    pub variant: crate::symbol::VariantName,
}

impl GraphicRef {
    /// The text a filled placeholder carries for it through the fill engine.
    pub fn key(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}",
            self.library,
            self.symbol,
            self.variant.label()
        )
    }

    pub fn from_key(key: &str) -> Option<GraphicRef> {
        let mut it = key.split('\u{1f}');
        let library = it.next()?.to_string();
        let symbol = it.next()?.parse().ok()?;
        let label = it.next()?;
        let variant = crate::symbol::VariantName::ALL
            .into_iter()
            .find(|v| v.label() == label)?;
        it.next().is_none().then_some(GraphicRef {
            library,
            symbol,
            variant,
        })
    }
}

/// Which of the form's assignments a graphic placeholder uses (MD-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", content = "n", rename_all = "snake_case")]
pub enum GraphicSource {
    /// "Assignment: index to graphic [n]": always that index's graphic.
    Index(u16),
    /// "Assignment: function definition to graphic": the reported function's definition.
    Definition,
    /// "Assignment: property/value to graphic [n]": the first row of slot n whose value
    /// the property has.
    Property(u8),
    /// "Symbol graphic" (MD-045): the graphic of the reported component's own symbol.
    Symbol,
    /// The schematic macro of the reported part (PRE-035: the drawing of a hook-up).
    PartMacro,
}

/// A row of "index to graphic" (MD-041: indexes 1 to 100).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexGraphic {
    pub index: u16,
    #[serde(default)]
    pub description: String,
    pub graphic: GraphicRef,
}

/// A row of "property/value to graphic" (MD-041: slots 1 to 10). The value may hold `*`
/// and `?` wildcards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropertyGraphic {
    pub slot: u8,
    pub property: String,
    pub value: String,
    #[serde(default)]
    pub description: String,
    pub graphic: GraphicRef,
}

/// A row of "function definition to graphic" (MD-041).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DefinitionGraphic {
    pub definition: String,
    #[serde(default)]
    pub description: String,
    pub graphic: GraphicRef,
}

fn text_size() -> f64 {
    2.5
}

impl PlaceholderText {
    pub fn summation(&self) -> Summation {
        Summation::from_code(self.summation)
    }

    pub fn display(&self) -> Display {
        Display::from_code(self.display)
    }

    /// Whether the placeholder chooses form positions (MD-032).
    pub fn by_form_position(&self) -> bool {
        FORM_POSITION_CHART_ELEMENTS.contains(&self.element.as_str())
    }

    /// The form positions it shows, A in bit 0 to D in bit 3: all four when none is chosen.
    pub fn form_position_mask(&self) -> u8 {
        match self.form_positions & 0b1111 {
            0 => 0b1111,
            m => m,
        }
    }

    /// The record element the placeholder reads: its element, and for a cable chart by
    /// form position, the chart of its positions (`…/5` for A and C).
    pub fn record_element(&self) -> std::borrow::Cow<'_, str> {
        if self.by_form_position() {
            format!("{}/{}", self.element, self.form_position_mask()).into()
        } else {
            self.element.as_str().into()
        }
    }
}

/// A special text (MD-026): a project or page property, filled when the page is made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecialText {
    pub at: Point,
    /// The page's property when set, else the project's.
    #[serde(default)]
    pub page: bool,
    pub key: String,
    #[serde(default = "text_size")]
    pub size: f64,
    #[serde(default)]
    pub align: i64,
}

/// An insertion point of a next form (MD-027).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NextForm {
    pub at: Point,
    pub report_type: String,
    pub form: String,
    #[serde(default)]
    pub filter: Option<crate::filter::Filter>,
    #[serde(default)]
    pub sort: Vec<String>,
    /// The next report starts on a new page after the main one; else it is inserted at the
    /// marker (MD-040).
    #[serde(default)]
    pub new_page: bool,
}

/// The report types a next form of a `main` form may have (MD-027): the parts lists for
/// nearly every type; the same type again for cable, terminal, PLC and plug diagrams; the
/// terminal strip overview after a terminal line-up diagram, which itself may follow a
/// terminal diagram; only the parts list after an assembly/module overview; only the same
/// type after the pre-planning object and structure segment plans.
pub fn next_form_types(main: &str) -> Vec<&'static str> {
    const PARTS: [&str; 2] = ["summarized_parts_list", "parts_list"];
    let same = |key: &str| form_type(key).map(|t| t.key.as_str());
    match main {
        "assembly_module_overview" => vec!["parts_list"],
        "pre_planning_planning_object_plan" | "pre_planning_structure_segment_plan" => {
            same(main).into_iter().collect()
        }
        _ => {
            let mut out: Vec<&'static str> = PARTS.to_vec();
            if matches!(
                main,
                "cable_diagram" | "terminal_diagram" | "plc_diagram" | "plug_diagram"
            ) {
                out.extend(same(main));
            }
            match main {
                "terminal_line_up_diagram" => out.push("terminal_strip_overview"),
                "terminal_diagram" => out.push("terminal_line_up_diagram"),
                _ => {}
            }
            out
        }
    }
}

/// A form (ADR-0066).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub name: String,
    /// The report type it serves (FDEF-047 form type key).
    pub form_type: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub handling: i64,
    #[serde(default)]
    pub orientation: i64,
    #[serde(default = "one")]
    pub columns: u32,
    #[serde(default = "one")]
    pub rows: u32,
    /// Signed (MD-030): negative fills right to left.
    pub column_width: f64,
    /// Signed (MD-030): positive fills top to bottom, negative bottom to top.
    pub row_height: f64,
    /// Dynamic forms: rows grow with their texts (MD-028).
    #[serde(default)]
    pub adapt_row_height: bool,
    /// Where reporting starts in a static form (the first data row's top).
    #[serde(default)]
    pub origin: Point,
    #[serde(default)]
    pub areas: Vec<Area>,
    /// The static graphics drawn on every page.
    #[serde(default)]
    pub graphics: crate::symbol::Variant,
    #[serde(default)]
    pub placeholders: Vec<PlaceholderText>,
    #[serde(default)]
    pub special_texts: Vec<SpecialText>,
    #[serde(default)]
    pub next_forms: Vec<NextForm>,
    /// "Combine in a line by" (MD-051).
    #[serde(default)]
    pub combine_by: Vec<String>,
    #[serde(default = "multiple_separator")]
    pub multiple_separator: String,
    #[serde(default = "range_separator")]
    pub range_separator: String,
    /// A frame around every generated row (MD-028).
    #[serde(default)]
    pub row_frames: bool,
    /// "Replace variable values with text" (RPT-021, summarized parts lists): a property
    /// bound to a placeholder object with several value sets shows the project's
    /// replacement text instead of the value of the set last assigned.
    #[serde(default)]
    pub replace_variable_values: bool,
    /// "Connection point-specific output" (TRM-016): terminal diagrams and terminal-
    /// connection diagrams write a row per internal/external point pair.
    #[serde(default)]
    pub point_specific: bool,
    /// "Output deleted pages" (PDAT-056): the revision overview lists the pages deleted in
    /// the revision project after the completed ones.
    #[serde(default)]
    pub deleted_pages: bool,
    /// The properties of connection diagram forms (MD-033).
    #[serde(default)]
    pub connection_diagram: ConnectionDiagram,
    /// The graphic assignments (MD-041).
    #[serde(default)]
    pub index_graphics: Vec<IndexGraphic>,
    #[serde(default)]
    pub property_graphics: Vec<PropertyGraphic>,
    #[serde(default)]
    pub definition_graphics: Vec<DefinitionGraphic>,
    /// "Format for automatic page description" (MD-038): what a generated page's
    /// description is made of, per header object on it.
    #[serde(default)]
    pub page_description: Vec<DescriptionElement>,
    /// "Separator between header objects": joins the descriptions of the header objects on
    /// one page; always last (MD-038).
    #[serde(default)]
    pub header_separator: String,
    /// The form's replacement text tables, by index 1…10 (EDT-049): a placeholder's format
    /// naming table n takes the form's before the project's.
    #[serde(default)]
    pub tables: BTreeMap<u16, crate::block_format::Table>,
    /// The definitions of the user-defined properties the form uses, as exchange XML
    /// (EDT-058): taken over into a project that lacks them, as its setting says.
    #[serde(default)]
    pub properties: String,
    /// Conditional forms (MD-029), in dialog order; sub-forms of a sub-form are ignored.
    #[serde(default)]
    pub sub_forms: Vec<SubForm>,
    /// "Connections" (MD-052): the conductors of the standard cable a cable diagram form
    /// draws, in order.
    #[serde(default)]
    pub connections: Vec<Conductor>,
}

/// How many replacement tables a form has (EDT-049).
pub const FORM_TABLES: u16 = 10;

/// An element of the automatic page description format (MD-038).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DescriptionElement {
    /// The page type: the form type's name.
    PageType,
    /// A property of the form: its name or description.
    FormProperty {
        key: String,
    },
    /// The header object's name, cut to `length` characters (0: whole).
    HeaderName {
        length: u16,
    },
    /// Another property of the header object.
    HeaderProperty {
        key: String,
    },
    FirstDataName,
    LastDataName,
    /// A fixed text, cut or padded with blanks to `length` characters (0: as written).
    Separator {
        text: String,
        length: u16,
    },
}

impl DescriptionElement {
    /// Every kind, as the format dialog offers them.
    pub fn kinds() -> [DescriptionElement; 7] {
        [
            DescriptionElement::PageType,
            DescriptionElement::FormProperty {
                key: "description".into(),
            },
            DescriptionElement::HeaderName { length: 0 },
            DescriptionElement::HeaderProperty { key: String::new() },
            DescriptionElement::FirstDataName,
            DescriptionElement::LastDataName,
            DescriptionElement::Separator {
                text: " ".into(),
                length: 0,
            },
        ]
    }

    pub fn name(&self) -> &'static str {
        match self {
            DescriptionElement::PageType => "Page type/form type",
            DescriptionElement::FormProperty { .. } => "Form property",
            DescriptionElement::HeaderName { .. } => "Name of header object",
            DescriptionElement::HeaderProperty { .. } => "Other property of header object",
            DescriptionElement::FirstDataName => "Name of first data object",
            DescriptionElement::LastDataName => "Name of last data object",
            DescriptionElement::Separator { .. } => "Separator",
        }
    }
}

/// What a generated page offers its automatic description (MD-038): the header objects on
/// it with their names, and the names of its first and last data objects.
pub struct DescriptionInput<'a> {
    pub headers: Vec<(String, Option<&'a crate::object::Object>)>,
    pub first: String,
    pub last: String,
}

fn cut(text: &str, length: u16) -> String {
    if length == 0 {
        text.to_string()
    } else {
        text.chars().take(usize::from(length)).collect()
    }
}

fn one() -> u32 {
    1
}

fn multiple_separator() -> String {
    ";".into()
}

fn range_separator() -> String {
    "...".into()
}

impl Form {
    /// An empty form of type `form_type`.
    pub fn new(name: &str, form_type: &str) -> Form {
        Form {
            name: name.into(),
            form_type: form_type.into(),
            description: String::new(),
            handling: Handling::Static.code(),
            orientation: Orientation::ByRow.code(),
            columns: 1,
            rows: 20,
            column_width: 0.0,
            row_height: 5.0,
            adapt_row_height: false,
            origin: Point::new(0.0, 0.0),
            areas: Vec::new(),
            graphics: Default::default(),
            placeholders: Vec::new(),
            special_texts: Vec::new(),
            next_forms: Vec::new(),
            combine_by: Vec::new(),
            multiple_separator: multiple_separator(),
            range_separator: range_separator(),
            row_frames: false,
            replace_variable_values: false,
            point_specific: false,
            deleted_pages: false,
            connection_diagram: ConnectionDiagram::default(),
            index_graphics: Vec::new(),
            property_graphics: Vec::new(),
            definition_graphics: Vec::new(),
            page_description: Vec::new(),
            header_separator: ", ".into(),
            tables: BTreeMap::new(),
            properties: String::new(),
            sub_forms: Vec::new(),
            connections: Vec::new(),
        }
    }

    /// The point that goes where the form is embedded (MD-027: a next form's insertion
    /// point; EDT-012: a contact image's anchor): the top left of its graphics, else its
    /// origin.
    pub fn top_left(&self) -> Point {
        self.graphics
            .shapes
            .iter()
            .map(seized_geom::Shape::bounds)
            .reduce(seized_geom::Rect::union)
            .map_or(self.origin, |r| Point::new(r.min.x, r.max.y))
    }

    /// The main form with its conditional forms' data areas (MD-029): each sub-form's data
    /// area, with its placeholders and graphics, becomes an area of the main form chosen by
    /// the sub-form's filter. `resolve` gives a sub-form by name; one of another type, not
    /// found, or a static main form adds nothing.
    pub fn with_sub_forms(&self, resolve: impl Fn(&str) -> Option<Form>) -> Form {
        let mut out = self.clone();
        if self.handling() != Handling::Dynamic {
            return out;
        }
        // Below everything the form holds, one band per sub-form.
        let mut bottom = self
            .areas
            .iter()
            .map(|a| a.top - a.height)
            .fold(self.origin.y, f64::min)
            - 1000.0;
        for sub in &self.sub_forms {
            let Some(f) = resolve(&sub.form).filter(|f| f.form_type == self.form_type) else {
                continue;
            };
            let Some(data) = f.area(AreaKind::Data).cloned() else {
                continue;
            };
            let dy = bottom - data.top;
            for p in f.placeholders.iter().filter(|p| data.holds(p.at.y)) {
                let mut p = p.clone();
                p.at.y += dy;
                out.placeholders.push(p);
            }
            let shift = seized_geom::Transform::translate(seized_geom::Point::new(0.0, dy));
            for s in f.graphics.shapes.iter().filter(|s| {
                let v = s.vertices();
                !v.is_empty() && v.iter().all(|q| data.holds(q.y))
            }) {
                out.graphics.shapes.push(s.transform(&shift));
            }
            out.areas.push(Area {
                kind: AreaKind::Conditional.code(),
                top: bottom,
                condition: Condition {
                    trigger: Trigger::SubForm.code(),
                    filter: Some(sub.filter.clone()),
                    ..Condition::default()
                },
                ..data
            });
            bottom -= data.height + 1000.0;
        }
        out
    }

    pub fn handling(&self) -> Handling {
        Handling::from_code(self.handling)
    }

    pub fn orientation(&self) -> Orientation {
        Orientation::from_code(self.orientation)
    }

    pub fn area(&self, kind: AreaKind) -> Option<&Area> {
        self.areas.iter().find(|a| a.kind() == kind)
    }

    /// The conditional area shape `s` lies in, by index (MD-042): its lines are drawn with
    /// each output of the area, not once on the page.
    pub fn conditional_area_of(&self, s: &seized_geom::Shape) -> Option<usize> {
        let pts = s.vertices();
        self.areas.iter().position(|a| {
            a.kind() == AreaKind::Conditional && !pts.is_empty() && pts.iter().all(|p| a.holds(p.y))
        })
    }

    /// The index of the area placeholder `p` lies in (conditional areas told apart).
    pub fn area_index_of(&self, p: &PlaceholderText) -> Option<usize> {
        if self.handling() == Handling::Static {
            return None;
        }
        self.areas.iter().position(|a| a.holds(p.at.y))
    }

    /// The area placeholder `p` lies in; none outside the areas or in a static form.
    pub fn area_of(&self, p: &PlaceholderText) -> Option<AreaKind> {
        if self.handling() == Handling::Static {
            return None;
        }
        self.areas.iter().find(|a| a.holds(p.at.y)).map(Area::kind)
    }

    /// Distributes the alignment boxes of the placeholders in area `kind` by its mode
    /// (MD-050): "fit" makes the last box take the area's width less the others'; "evenly"
    /// gives each the same share, side by side from the area's left edge. Placeholders
    /// without a box keep their position.
    pub fn distribute(&mut self, kind: AreaKind) {
        let Some(a) = self.area(kind).cloned() else {
            return;
        };
        if a.distribution() == Distribution::Retain || a.width <= 0.0 {
            return;
        }
        let mut boxed: Vec<usize> = (0..self.placeholders.len())
            .filter(|k| {
                self.placeholders[*k].alignment_box.is_some()
                    && self.area_of(&self.placeholders[*k]) == Some(kind)
            })
            .collect();
        boxed.sort_by(|x, y| {
            self.placeholders[*x]
                .at
                .x
                .total_cmp(&self.placeholders[*y].at.x)
        });
        let Some((&last, rest)) = boxed.split_last() else {
            return;
        };
        match a.distribution() {
            Distribution::Fit => {
                let others: f64 = rest
                    .iter()
                    .filter_map(|k| self.placeholders[*k].alignment_box.as_ref())
                    .map(|b| b.width)
                    .sum();
                if let Some(b) = self.placeholders[last].alignment_box.as_mut() {
                    b.width = (a.width - others).max(0.0);
                }
            }
            Distribution::Even => {
                let share = a.width / boxed.len() as f64;
                for (n, k) in boxed.iter().enumerate() {
                    let p = &mut self.placeholders[*k];
                    p.at.x = a.left + n as f64 * share;
                    if let Some(b) = p.alignment_box.as_mut() {
                        b.width = share;
                    }
                }
            }
            Distribution::Retain => {}
        }
    }

    /// The graphic placeholder `p` shows for `o` (MD-041): by its index, by `o`'s function
    /// definition, or by the first row of its slot whose value `o`'s property matches.
    pub fn graphic_for(
        &self,
        p: &PlaceholderText,
        o: &crate::object::Object,
        display: &crate::value::DisplayFormat,
    ) -> Option<GraphicRef> {
        match p.graphic? {
            // No symbol: the report draws the macro ([`form_fill::Graphic::PartMacro`]).
            GraphicSource::PartMacro => None,
            GraphicSource::Symbol => crate::component::SymbolRef::of(o).map(|r| GraphicRef {
                library: r.library,
                symbol: r.number,
                variant: r.variant,
            }),
            GraphicSource::Index(n) => self
                .index_graphics
                .iter()
                .find(|g| g.index == n)
                .map(|g| g.graphic.clone()),
            GraphicSource::Definition => {
                let d = o.text(crate::function::DEFINITION_KEY);
                self.definition_graphics
                    .iter()
                    .find(|g| !d.is_empty() && g.definition == d)
                    .map(|g| g.graphic.clone())
            }
            GraphicSource::Property(slot) => self
                .property_graphics
                .iter()
                .filter(|g| g.slot == slot)
                .find(|g| {
                    let v = o
                        .get(&g.property)
                        .map(|v| v.display(display))
                        .unwrap_or_default();
                    crate::filter::wildcard(&g.value, &v)
                })
                .map(|g| g.graphic.clone()),
        }
    }

    /// The automatic description of a generated page (MD-038): the format's elements
    /// concatenated per header object on the page, joined by the header separator; once
    /// when the page has none or the format names no header object element.
    pub fn page_description(
        &self,
        input: &DescriptionInput<'_>,
        display: &crate::value::DisplayFormat,
    ) -> String {
        let one = |header: Option<&(String, Option<&crate::object::Object>)>| -> String {
            self.page_description
                .iter()
                .map(|e| match e {
                    DescriptionElement::PageType => form_type(&self.form_type)
                        .map_or_else(|| self.form_type.clone(), |t| t.name.clone()),
                    DescriptionElement::FormProperty { key } => match key.as_str() {
                        "name" => self.name.clone(),
                        "form_type" => self.form_type.clone(),
                        _ => self.description.clone(),
                    },
                    DescriptionElement::HeaderName { length } => {
                        header.map(|(n, _)| cut(n, *length)).unwrap_or_default()
                    }
                    DescriptionElement::HeaderProperty { key } => header
                        .and_then(|(_, o)| o.as_ref())
                        .and_then(|o| o.get(key))
                        .map(|v| v.display(display))
                        .unwrap_or_default(),
                    DescriptionElement::FirstDataName => input.first.clone(),
                    DescriptionElement::LastDataName => input.last.clone(),
                    DescriptionElement::Separator { text, length } => {
                        if *length == 0 {
                            text.clone()
                        } else {
                            let mut t = cut(text, *length);
                            while t.chars().count() < usize::from(*length) {
                                t.push(' ');
                            }
                            t
                        }
                    }
                })
                .collect()
        };
        // Per header object only when the format names one; else the page has one.
        let per_header = self.page_description.iter().any(|e| {
            matches!(
                e,
                DescriptionElement::HeaderName { .. } | DescriptionElement::HeaderProperty { .. }
            )
        });
        if input.headers.is_empty() || !per_header {
            one(None)
        } else {
            input
                .headers
                .iter()
                .map(|h| one(Some(h)))
                .collect::<Vec<_>>()
                .join(&self.header_separator)
        }
    }

    /// The symbol libraries the graphic assignments name (MD-041: they count as referenced
    /// libraries of the project, MD-013).
    pub fn graphic_libraries(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .index_graphics
            .iter()
            .map(|g| g.graphic.library.as_str())
            .chain(
                self.property_graphics
                    .iter()
                    .map(|g| g.graphic.library.as_str()),
            )
            .chain(
                self.definition_graphics
                    .iter()
                    .map(|g| g.graphic.library.as_str()),
            )
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| e.to_string())
    }

    pub fn from_toml(text: &str) -> Result<Form, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Checks the form and repairs what it can (ADR-0066), returning the messages the form
    /// editor shows on closing: a second area of a kind is dropped (MD-028); a summation its
    /// area does not allow is reset (MD-049); a placeholder of a data element the form type
    /// does not offer is reported (FDEF-047).
    pub fn check(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen: Vec<AreaKind> = Vec::new();
        self.areas.retain(|a| {
            let k = a.kind();
            if seen.contains(&k) {
                out.push(format!("A second {} is ignored", k.name()));
                false
            } else {
                seen.push(k);
                true
            }
        });
        let kinds: Vec<Option<AreaKind>> =
            self.placeholders.iter().map(|p| self.area_of(p)).collect();
        for (p, area) in self.placeholders.iter_mut().zip(kinds) {
            if !p.summation().allowed_in(area) {
                out.push(format!(
                    "{} is not allowed in the {}; it is reset",
                    p.summation().name(),
                    area.map_or("form", AreaKind::name)
                ));
                p.summation = Summation::None.code();
            }
        }
        // MD-045: forks and cable lines need one direction of rows.
        if self.columns > 1
            && self.rows > 1
            && self
                .placeholders
                .iter()
                .any(|p| matches!(p.display(), Display::ConnectionFork | Display::CableLine))
        {
            out.push(
                "Connection forks and cable lines cannot be used in a form with several columns and several rows"
                    .into(),
            );
        }
        if let Some(t) = form_type(&self.form_type) {
            for p in &self.placeholders {
                if !t.elements.iter().any(|e| e.key == p.element) {
                    out.push(format!("{} offers no data element {}", t.name, p.element));
                }
            }
        } else {
            out.push(format!("Unknown form type {}", self.form_type));
        }
        out
    }
}

/// A data element a form type offers (FDEF-047).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Element {
    pub key: String,
    pub name: String,
    /// Repeats as numbered rows or columns.
    #[serde(default)]
    pub indexed: bool,
    /// May stand in the header, evaluated once per header group.
    #[serde(default)]
    pub header: bool,
}

/// A form type and its data elements (FDEF-047…).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FormType {
    pub key: String,
    pub name: String,
    #[serde(rename = "element")]
    pub elements: Vec<Element>,
}

#[derive(Deserialize)]
struct Catalogue {
    form_type: Vec<FormType>,
}

/// Every form type, from the spec's tables (`tools/gen_form_elements.py`).
pub fn form_types() -> &'static [FormType] {
    static C: OnceLock<Vec<FormType>> = OnceLock::new();
    C.get_or_init(|| {
        toml::from_str::<Catalogue>(include_str!("../defs/form_elements.toml"))
            .expect("the form element catalogue reads")
            .form_type
    })
}

pub fn form_type(key: &str) -> Option<&'static FormType> {
    form_types().iter().find(|t| t.key == key)
}

/// The class of the objects data element `element` of form type `form_type` reports, for
/// choosing a placeholder's properties (MD-036, ADR-0075): part references and parts by
/// name, connections, pages and the project; the record of a parts list is its part
/// reference; every other element (devices, terminals, plugs, cables, PLC cards...) is a
/// function.
pub fn element_class(form_type: &str, element: &str) -> &'static str {
    use crate::props::class;
    // FDEF-053: segments, templates and planned PLC rows.
    if let Some(c) = crate::report_preplanning::element_class(form_type, element) {
        return c;
    }
    let parts_list = matches!(form_type, "parts_list" | "summarized_parts_list");
    match element {
        "record" if parts_list => crate::part_reference::CLASS,
        // MFG-018: a drilling view's cut-out records.
        "cut_out" | "record" if form_type == crate::drilling_view::CUT_OUT_LEGEND => {
            crate::drilling::ITEM_CLASS
        }
        "page" => class::PAGE,
        "project" => class::PROJECT,
        // MD-031: the summarized parts list's sums, read from its part references.
        crate::cable_parts::SUMMARY_ELEMENT => "part_reference_summary",
        e if e.contains("part_reference") => crate::part_reference::CLASS,
        e if e == "part"
            || e.ends_with("_part")
            || e.contains("_parts")
            || e.starts_with("part_") =>
        {
            crate::parts::CLASS
        }
        e if (e.starts_with("connection") || e.starts_with("cable_connection"))
            && !e.contains("_point") =>
        {
            crate::connection::CLASS
        }
        _ => crate::function::CLASS,
    }
}

/// The class of a project's copy of a form (ADR-0066).
pub const CLASS: &str = "form";
/// Its name and its definition (the form file's text).
pub const NAME_KEY: &str = "name_form_plot_frame_outline_form_copper";
pub const DEFINITION_KEY: &str = "form_definition";

/// The project's copy of form `name`.
pub fn project_copy(doc: &crate::object::Document, name: &str) -> Option<Form> {
    doc.of_class(CLASS)
        .find(|o| o.text(NAME_KEY) == name)
        .and_then(|o| Form::from_toml(o.text(DEFINITION_KEY)).ok())
}

/// The changes storing `form` in the project (ADR-0066): its copy replaced, or a new one
/// under the project root.
pub fn store_copy(
    doc: &crate::object::Document,
    form: &Form,
) -> Result<Vec<crate::command::Change>, String> {
    use crate::command::Change;
    use crate::value::Value;
    let text = form.to_toml()?;
    if let Some(o) = doc.of_class(CLASS).find(|o| o.text(NAME_KEY) == form.name) {
        return Ok(vec![Change::set(o.id, DEFINITION_KEY, Value::Text(text))]);
    }
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?
        .id;
    let mut o = crate::object::Object::new(CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(form.name.clone()));
    o.props
        .insert_raw("form_type", 0, Value::Text(form.form_type.clone()));
    o.props.insert_raw(DEFINITION_KEY, 0, Value::Text(text));
    Ok(vec![Change::Insert(o)])
}

/// The forms of a folder by name, read from their files; unreadable ones are reported.
pub fn read_all(
    texts: impl IntoIterator<Item = (String, String)>,
) -> (BTreeMap<String, Form>, Vec<String>) {
    let mut forms = BTreeMap::new();
    let mut errors = Vec::new();
    for (file, text) in texts {
        match Form::from_toml(&text) {
            Ok(f) => {
                forms.insert(f.name.clone(), f);
            }
            Err(e) => errors.push(format!("{file}: {e}")),
        }
    }
    (forms, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholder(y: f64, element: &str, summation: Summation) -> PlaceholderText {
        PlaceholderText {
            at: Point::new(10.0, y),
            element: element.into(),
            index: 0,
            format: BlockFormat::default(),
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: summation.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        }
    }

    fn area(kind: AreaKind, top: f64, height: f64) -> Area {
        Area {
            kind: kind.code(),
            top,
            height,
            reuse_for_new_column: false,
            no_line_feed: false,
            sort_headers: 0,
            new_column_per_device: false,
            left: 0.0,
            width: 0.0,
            distribution: 0,
            condition: Condition::default(),
        }
    }

    #[test]
    fn steps_beyond_the_third_repeat_the_first_steps_placeholders() {
        // MD-033: four external steps 20 mm apart; internal in table form, five steps.
        let mut f = Form::new("f", "terminal_connection_diagram");
        for (element, y) in [
            ("target_external_level_1_3", 100.0),
            ("target_internal_level_1_3", 50.0),
        ] {
            let mut p = placeholder(y, element, Summation::None);
            p.at.x = 10.0;
            p.index = 1;
            f.placeholders.push(p);
        }
        assert!(matches!(f.with_steps(), std::borrow::Cow::Borrowed(_)));
        f.connection_diagram.steps = [4, 5];
        f.connection_diagram.interval = [20.0, 5.0];
        f.connection_diagram.table = [false, true];
        let s = f.with_steps();
        let at = |element: &str, index: u16| {
            s.placeholders
                .iter()
                .find(|p| p.element == element && p.index == index)
                .map(|p| (p.at.x, p.at.y))
        };
        assert_eq!(at("target_external_level_1_3", 4), Some((70.0, 100.0)));
        assert_eq!(at("target_external_level_1_3", 5), None);
        assert_eq!(at("target_internal_level_1_3", 5), Some((10.0, 30.0)));
    }

    #[test]
    fn fitting_gives_the_last_box_the_rest_of_the_area() {
        // MD-050 acceptance: in fit mode the last box is the area's width less the others';
        // evenly, every box gets the same share.
        let mut f = Form::new("P", "parts_list");
        f.handling = Handling::Dynamic.code();
        let mut data = area(AreaKind::Data, 100.0, 10.0);
        data.left = 0.0;
        data.width = 180.0;
        data.distribution = Distribution::Fit.code();
        f.areas = vec![data];
        for (x, w) in [(0.0, 40.0), (40.0, 60.0), (100.0, 10.0)] {
            let mut p = placeholder(95.0, "part", Summation::None);
            p.at.x = x;
            p.alignment_box = Some(AlignmentBox {
                width: w,
                height: 5.0,
                remove_breaks: false,
                draw: false,
                wrap: false,
            });
            f.placeholders.push(p);
        }
        f.placeholders
            .push(placeholder(95.0, "part", Summation::None));
        f.distribute(AreaKind::Data);
        let widths: Vec<f64> = f
            .placeholders
            .iter()
            .filter_map(|p| p.alignment_box.as_ref().map(|b| b.width))
            .collect();
        assert_eq!(widths, [40.0, 60.0, 80.0]);
        f.areas[0].distribution = Distribution::Even.code();
        f.distribute(AreaKind::Data);
        let xs: Vec<f64> = f.placeholders[..3].iter().map(|p| p.at.x).collect();
        assert_eq!(xs, [0.0, 60.0, 120.0]);
        assert!(
            f.placeholders[..3]
                .iter()
                .all(|p| p.alignment_box.as_ref().unwrap().width == 60.0)
        );
    }

    #[test]
    fn the_catalogue_has_every_form_type_with_unique_elements() {
        // FDEF-047: each form type offers exactly its listed elements.
        let types = form_types();
        assert_eq!(types.len(), 48);
        let parts = form_type("parts_list").unwrap();
        assert_eq!(parts.elements.len(), 11);
        assert!(
            parts
                .elements
                .iter()
                .any(|e| e.key == "part_placement" && e.indexed)
        );
        let mounting = form_type("mounting_list").unwrap();
        assert!(
            mounting
                .elements
                .iter()
                .any(|e| e.key == "part_header_object" && e.header)
        );
        for t in types {
            let mut keys: Vec<&str> = t.elements.iter().map(|e| e.key.as_str()).collect();
            keys.sort_unstable();
            let n = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), n, "{} has duplicate elements", t.key);
        }
    }

    #[test]
    fn checking_drops_a_second_area_and_resets_disallowed_sums() {
        // MD-028 acceptance: a duplicate data area gives a message and is ignored. MD-049
        // acceptance: a subtotal in the data area is reset to none on closing.
        let mut f = Form::new("P", "parts_list");
        f.handling = Handling::Dynamic.code();
        f.areas = vec![
            area(AreaKind::Header, 200.0, 20.0),
            area(AreaKind::Data, 180.0, 100.0),
            area(AreaKind::Data, 60.0, 10.0),
            area(AreaKind::Footer, 40.0, 10.0),
        ];
        f.placeholders = vec![
            placeholder(150.0, "part", Summation::Subtotal),
            placeholder(35.0, "part", Summation::SubtotalCarry),
            placeholder(195.0, "part", Summation::Total),
            placeholder(195.0, "cable", Summation::None),
        ];
        let messages = f.check();
        assert_eq!(f.areas.len(), 3);
        assert_eq!(f.placeholders[0].summation(), Summation::None, "reset");
        assert_eq!(
            f.placeholders[1].summation(),
            Summation::SubtotalCarry,
            "footer allows it"
        );
        assert_eq!(
            f.placeholders[2].summation(),
            Summation::Total,
            "header allows a total"
        );
        assert_eq!(messages.len(), 3, "{messages:?}");
        assert!(messages.iter().any(|m| m.contains("cable")));
    }

    #[test]
    fn a_project_keeps_a_copy_of_its_forms() {
        // ADR-0066: a project reports without the master data; storing again replaces.
        use crate::command::Session;
        let mut s = Session::new(
            crate::object::Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        let root = crate::object::Object::new(crate::props::class::PROJECT);
        s.commit_system("p", vec![crate::command::Change::Insert(root)])
            .unwrap();
        let mut f = Form::new("Parts", "parts_list");
        s.commit("store", store_copy(&s.doc, &f).unwrap()).unwrap();
        f.rows = 33;
        s.commit("store", store_copy(&s.doc, &f).unwrap()).unwrap();
        assert_eq!(s.doc.of_class(CLASS).count(), 1);
        assert_eq!(project_copy(&s.doc, "Parts").unwrap().rows, 33);
        assert!(project_copy(&s.doc, "Other").is_none());
    }

    #[test]
    fn graphics_are_chosen_by_index_definition_and_property_value() {
        // MD-041: by index always; by the function's definition; by the first row of the
        // slot whose value (wildcards allowed) the property has.
        use crate::symbol::VariantName;
        let g = |n: u32| GraphicRef {
            library: "L".into(),
            symbol: n,
            variant: VariantName::A,
        };
        let mut f = Form::new("T", "terminal_diagram");
        f.index_graphics.push(IndexGraphic {
            index: 2,
            description: String::new(),
            graphic: g(1),
        });
        f.definition_graphics.push(DefinitionGraphic {
            definition: "pe_terminal".into(),
            description: String::new(),
            graphic: g(2),
        });
        for (value, n) in [("A*", 3), ("*", 4)] {
            f.property_graphics.push(PropertyGraphic {
                slot: 1,
                property: "graphical_display_in_reports".into(),
                value: value.into(),
                description: String::new(),
                graphic: g(n),
            });
        }
        let mut o = crate::object::Object::new(crate::function::CLASS);
        o.props.insert_raw(
            crate::function::DEFINITION_KEY,
            0,
            crate::value::Value::Text("pe_terminal".into()),
        );
        o.props.insert_raw(
            "graphical_display_in_reports",
            0,
            crate::value::Value::Text("Abc".into()),
        );
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let mut p = placeholder(0.0, "terminal", Summation::None);
        let pick = |p: &PlaceholderText, o: &crate::object::Object| {
            f.graphic_for(p, o, &fmt).map(|g| g.symbol)
        };
        assert_eq!(pick(&p, &o), None, "a text placeholder");
        p.graphic = Some(GraphicSource::Index(2));
        assert_eq!(pick(&p, &o), Some(1));
        p.graphic = Some(GraphicSource::Index(3));
        assert_eq!(pick(&p, &o), None);
        p.graphic = Some(GraphicSource::Definition);
        assert_eq!(pick(&p, &o), Some(2));
        p.graphic = Some(GraphicSource::Property(1));
        assert_eq!(pick(&p, &o), Some(3));
        o.props.insert_raw(
            "graphical_display_in_reports",
            0,
            crate::value::Value::Text("B".into()),
        );
        assert_eq!(pick(&p, &o), Some(4));
        let key = g(9).key();
        assert_eq!(GraphicRef::from_key(&key), Some(g(9)));
        assert_eq!(GraphicRef::from_key("L"), None);
    }

    #[test]
    fn page_descriptions_are_made_per_header_object() {
        // MD-038: the elements concatenated, per header object, joined by the separator
        // between header objects.
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let mut f = Form::new("T", "terminal_diagram");
        f.page_description = vec![
            DescriptionElement::PageType,
            DescriptionElement::Separator {
                text: " ".into(),
                length: 0,
            },
            DescriptionElement::HeaderName { length: 3 },
            DescriptionElement::Separator {
                text: ":".into(),
                length: 2,
            },
            DescriptionElement::FirstDataName,
            DescriptionElement::Separator {
                text: "-".into(),
                length: 0,
            },
            DescriptionElement::LastDataName,
        ];
        f.header_separator = " / ".into();
        let input = DescriptionInput {
            headers: vec![("-X1A".into(), None), ("-X2".into(), None)],
            first: "1".into(),
            last: "9".into(),
        };
        assert_eq!(
            f.page_description(&input, &fmt),
            "Terminal diagram -X1: 1-9 / Terminal diagram -X2: 1-9"
        );
        let none = DescriptionInput {
            headers: Vec::new(),
            first: String::new(),
            last: String::new(),
        };
        assert_eq!(f.page_description(&none, &fmt), "Terminal diagram : -");
    }

    #[test]
    fn the_connections_of_a_cable_diagram_form_read_back_in_order() {
        // MD-052 AC: three triples are stored and read back in order.
        let mut f = Form::new("Std", "cable_assignment_diagram");
        for (s, t, c) in [("1", "2", "RD"), ("2", "3", "2"), ("3", "4", "BU")] {
            f.connections.push(Conductor {
                source: s.into(),
                target: t.into(),
                connection: c.into(),
            });
        }
        let back = Form::from_toml(&f.to_toml().unwrap()).unwrap();
        assert_eq!(back.connections, f.connections);
        assert_eq!(back.connections[1].connection, "2");
    }

    #[test]
    fn next_forms_follow_the_main_form_type() {
        // MD-027: the parts lists for most; extra pairs for the terminal reports.
        assert_eq!(
            next_form_types("cable_overview"),
            ["summarized_parts_list", "parts_list"]
        );
        assert_eq!(
            next_form_types("terminal_diagram"),
            [
                "summarized_parts_list",
                "parts_list",
                "terminal_diagram",
                "terminal_line_up_diagram"
            ]
        );
        assert_eq!(next_form_types("assembly_module_overview"), ["parts_list"]);
        assert_eq!(
            next_form_types("pre_planning_structure_segment_plan"),
            ["pre_planning_structure_segment_plan"]
        );
        for t in form_types() {
            for n in next_form_types(&t.key) {
                assert!(form_type(n).is_some(), "{n} is a form type");
            }
        }
    }

    #[test]
    fn a_form_round_trips_through_its_file() {
        let mut f = Form::new("Parts", "parts_list");
        f.columns = 4;
        f.row_height = -8.0;
        f.combine_by = vec!["part_number".into()];
        f.placeholders
            .push(placeholder(10.0, "part", Summation::Total));
        let text = f.to_toml().unwrap();
        assert_eq!(Form::from_toml(&text).unwrap(), f);
        let (forms, errors) = read_all([
            ("a.sschform".into(), text),
            ("b.sschform".into(), "x".into()),
        ]);
        assert_eq!(forms.len(), 1);
        assert_eq!(errors.len(), 1);
    }
}
