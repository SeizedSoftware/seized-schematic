//! Device cross-references (T4.9, ADR-0048; spec EDT-001…005, EDT-011, EDT-013…015,
//! EDT-018, EDT-025, EDT-028, DEV-048).
//!
//! The functions of one device (one DT, [`crate::function::device_of`]) refer to each other:
//! the main function to every auxiliary function, each auxiliary function to the main one
//! (EDT-003). A reference is a location in a plot frame, `/page.column` (EDT-001), formatted
//! by the project's general settings (EDT-015) and abbreviated against the referencing page
//! (EDT-014). Which representation types refer to which is the project's display matrix
//! (EDT-018); a contact in the pair cross-reference representation and its wired twin refer
//! to each other instead (EDT-005). Like every derived value, the text is computed from the
//! document as it is, so references are always current.

use crate::boxes;
use crate::device_tag::Completion;
use crate::function::{self, Function, Representation};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageRef, PageStructure, PageType};
use crate::props::class;
use crate::symbol::POINT_DESIGNATION;
use crate::value::Value;

/// The derived cross-reference of functions and interruption points.
pub const KEY: &str = "cross_reference";
/// A function's manual cross-reference, shown before the automatic one (EDT-013).
pub const MANUAL_KEY: &str = "manual_cross_reference";
/// The references a function or interruption point of a subproject has to counterparts left
/// in the original project (PRJ-079), one a line; see [`with_external`].
pub const EXTERNAL_KEY: &str = "cross_reference_external";
/// The line of [`EXTERNAL_KEY`] standing for one of the project's own references.
pub const OWN_MARK: &str = "@";
/// A function's [`Display`] mode (EDT-002).
pub const DISPLAY_KEY: &str = "cross_reference_display_display";
/// A function's references per row (or column); 0 or none: the project's (EDT-002).
pub const PER_LINE_KEY: &str = "cross_reference_display_number_of_rows_columns";
/// The derived cross-reference of a structure box (EDT-028).
pub const BOX_KEY: &str = "cross_reference_main_aux_function";
/// The structure box the others of its DT refer to (EDT-028).
pub const MAIN_PLACEMENT_KEY: &str = "main_placement";

pub const BY_COLUMN_SETTING: &str = "project.cross_references.general.by_column";
pub const PER_LINE_SETTING: &str = "project.cross_references.general.per_line";
pub const BEFORE_PAGE_SETTING: &str = "project.cross_references.general.before_page";
pub const PAGE_COLUMN_SETTING: &str = "project.cross_references.general.page_column";
pub const COLUMN_ROW_SETTING: &str = "project.cross_references.general.column_row";
pub const ROWS_SETTING: &str = "project.cross_references.general.rows";
pub const SWAP_SETTING: &str = "project.cross_references.general.swap";
pub const FULL_STRUCTURE_SETTING: &str = "project.cross_references.general.full_structure";
pub const WITHOUT_PAGE_SETTING: &str = "project.cross_references.general.without_page";
pub const SUPPRESS_IDENTICAL_PAGE_SETTING: &str =
    "project.cross_references.general.suppress_identical_page";
pub const KEEP_PAGE_SEPARATOR_SETTING: &str =
    "project.cross_references.general.keep_page_separator";
pub const PARENTHESES_SETTING: &str = "project.cross_references.general.parentheses";
/// EDT-015: DTs in references (the targets of interruption points) leave out the
/// structure identifiers equal to the referencing page's; only without full structure
/// identifiers.
pub const ABBREVIATE_DTS_SETTING: &str = "project.cross_references.general.abbreviate_dts";
/// EDT-015: the document type is written without its sign in full page names.
pub const SUPPRESS_DOCUMENT_TYPE_SEPARATOR_SETTING: &str =
    "project.cross_references.general.suppress_document_type_separator";
/// The prefix of references to main functions on pages of each type (EDT-011).
pub const PREFIX_SETTINGS: [(PageType, &str); 5] = [
    (
        PageType::SchematicMultiLine,
        "project.cross_references.general.prefix.multi_line",
    ),
    (
        PageType::SchematicSingleLine,
        "project.cross_references.general.prefix.single_line",
    ),
    (
        PageType::Overview,
        "project.cross_references.general.prefix.overview",
    ),
    // PRE-038: the page type / prefix table of the pre-planning.
    (
        PageType::PrePlanning,
        "project.pre_planning.prefix.pre_planning",
    ),
    (
        PageType::ProcessInstrumentation,
        "project.pre_planning.prefix.pandi",
    ),
];
/// PRE-023: segments refer to and from their placements on pre-planning pages, on P&I
/// pages, and to their pre-planning reports.
pub const PRE_PLANNING_SETTING: &str = "project.cross_references.display.pre_planning";
pub const PANDI_SETTING: &str = "project.cross_references.display.pandi";
pub const PRE_PLANNING_REPORTS_SETTING: &str =
    "project.cross_references.display.pre_planning_reports";
pub const MULTI_TO_SINGLE_SETTING: &str =
    "project.cross_references.display.multi_line_to_single_line";
pub const SINGLE_TO_MULTI_SETTING: &str =
    "project.cross_references.display.single_line_to_multi_line";
pub const OVERVIEW_TO_SCHEMATIC_SETTING: &str =
    "project.cross_references.display.overview_to_schematic";
/// EDT-018: supply connection points (PLC supply points) refer between overview and
/// schematic.
pub const AT_SUPPLY_POINTS_SETTING: &str = "project.cross_references.display.at_supply_points";
pub const SCHEMATIC_TO_OVERVIEW_SETTING: &str =
    "project.cross_references.display.schematic_to_overview";
pub const FIRST_ONLY_SETTING: &str = "project.cross_references.display.first_only";
/// The settings of one representation type's references outside the schematic (EDT-010:
/// switched on per pair of page types).
pub struct OutsidePair {
    pub representation: Representation,
    /// Main functions of the representation refer to their device tag list entries.
    pub to_device_tag_list: &'static str,
    /// Main functions refer to their part placements on mounting panels.
    pub to_mounting_panel: &'static str,
    /// Part placements refer to their main function.
    pub from_mounting_panel: &'static str,
}

pub const OUTSIDE_PAIRS: [OutsidePair; 5] = [
    OutsidePair {
        representation: Representation::MultiLine,
        to_device_tag_list: "project.cross_references.display.multi_line_to_device_tag_list",
        to_mounting_panel: "project.cross_references.display.multi_line_to_mounting_panel",
        from_mounting_panel: "project.cross_references.display.mounting_panel_to_multi_line",
    },
    OutsidePair {
        representation: Representation::SingleLine,
        to_device_tag_list: "project.cross_references.display.single_line_to_device_tag_list",
        to_mounting_panel: "project.cross_references.display.single_line_to_mounting_panel",
        from_mounting_panel: "project.cross_references.display.mounting_panel_to_single_line",
    },
    OutsidePair {
        representation: Representation::Overview,
        to_device_tag_list: "project.cross_references.display.overview_to_device_tag_list",
        to_mounting_panel: "project.cross_references.display.overview_to_mounting_panel",
        from_mounting_panel: "project.cross_references.display.mounting_panel_to_overview",
    },
    OutsidePair {
        representation: Representation::FluidPower,
        to_device_tag_list: "project.cross_references.display.fluid_power_to_device_tag_list",
        to_mounting_panel: "project.cross_references.display.fluid_power_to_mounting_panel",
        from_mounting_panel: "project.cross_references.display.mounting_panel_to_fluid_power",
    },
    OutsidePair {
        representation: Representation::PAndI,
        to_device_tag_list: "project.cross_references.display.pandi_to_device_tag_list",
        to_mounting_panel: "project.cross_references.display.pandi_to_mounting_panel",
        from_mounting_panel: "project.cross_references.display.mounting_panel_to_pandi",
    },
];
/// EDT-010: the auxiliary functions of a device refer to its device tag list entry too.
pub const DEVICE_TAG_LIST_AUXILIARY_SETTING: &str =
    "project.cross_references.display.device_tag_list_auxiliary";
/// EDT-011: the marker before references to device tag list entries.
pub const DEVICE_TAG_LIST_MARKER_SETTING: &str =
    "project.cross_references.general.prefix.device_tag_list";
/// EDT-010, EDT-011: the marker before references between main functions and placements.
pub const PANEL_LAYOUT_MARKER_SETTING: &str =
    "project.cross_references.general.prefix.panel_layout";
/// A function's own location (EDT-010: what a device tag list entry shows of its main
/// function), derived.
pub const PLACEMENT_KEY: &str = "cross_reference_placement";

/// Whether a component shows its cross-reference (EDT-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    /// When its displayed DT is not empty.
    #[default]
    Automatic,
    Never,
    Always,
}

impl Display {
    pub const ALL: [Display; 3] = [Display::Automatic, Display::Never, Display::Always];

    pub fn code(self) -> i64 {
        match self {
            Display::Automatic => 0,
            Display::Never => 1,
            Display::Always => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Display::Automatic => "Automatic",
            Display::Never => "Never",
            Display::Always => "Always",
        }
    }

    pub fn of(o: &Object) -> Display {
        match o.get(DISPLAY_KEY).and_then(Value::as_int) {
            Some(1) => Display::Never,
            Some(2) => Display::Always,
            _ => Display::Automatic,
        }
    }
}

/// When a reference names the page (EDT-014, EDT-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageShown {
    #[default]
    Always,
    /// "Without page number".
    Never,
    /// "Suppress identical page": not when it is the referencing component's page.
    UnlessSame,
}

/// How a location is written (EDT-001, EDT-014, EDT-015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    /// Ahead of the page.
    pub before_page: String,
    /// Between the page and the first of column and row.
    pub page_column: String,
    /// Between column and row.
    pub column_row: String,
    /// The row too, where the plot frame numbers its rows.
    pub rows: bool,
    /// Page, row, column instead of page, column, row.
    pub swap: bool,
    /// The page's full name with its structure identifiers.
    pub full_structure: bool,
    /// With the full name: structure identifiers equal to the referencing page's are left
    /// out (EDT-014).
    pub abbreviate: bool,
    pub page: PageShown,
    /// The separator ahead of a page left out stays.
    pub keep_page_separator: bool,
    /// The page only, without column and row.
    pub page_only: bool,
    pub parentheses: bool,
    /// DTs in references are abbreviated against the referencing page (EDT-015).
    pub abbreviate_dts: bool,
    /// The document type without its sign in full page names (EDT-015).
    pub suppress_document_type_separator: bool,
}

impl Default for Format {
    fn default() -> Self {
        Format {
            before_page: "/".into(),
            page_column: ".".into(),
            column_row: ".".into(),
            rows: false,
            swap: false,
            full_structure: false,
            abbreviate: true,
            page: PageShown::Always,
            keep_page_separator: true,
            page_only: false,
            parentheses: false,
            abbreviate_dts: false,
            suppress_document_type_separator: false,
        }
    }
}

impl Format {
    pub fn from_settings(s: &crate::settings::Settings) -> Format {
        Format {
            before_page: s.text(BEFORE_PAGE_SETTING),
            page_column: s.text(PAGE_COLUMN_SETTING),
            column_row: s.text(COLUMN_ROW_SETTING),
            rows: s.bool(ROWS_SETTING),
            swap: s.bool(SWAP_SETTING),
            full_structure: s.bool(FULL_STRUCTURE_SETTING),
            abbreviate: true,
            page: if s.bool(WITHOUT_PAGE_SETTING) {
                PageShown::Never
            } else if s.bool(SUPPRESS_IDENTICAL_PAGE_SETTING) {
                PageShown::UnlessSame
            } else {
                PageShown::Always
            },
            keep_page_separator: s.bool(KEEP_PAGE_SEPARATOR_SETTING),
            page_only: false,
            parentheses: s.bool(PARENTHESES_SETTING),
            abbreviate_dts: s.bool(ABBREVIATE_DTS_SETTING),
            suppress_document_type_separator: s.bool(SUPPRESS_DOCUMENT_TYPE_SEPARATOR_SETTING),
        }
    }
}

/// Which representation types refer to which (EDT-004, EDT-018). Multi-line refers to
/// multi-line and single-line to single-line always; overviews never to overviews.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Matrix {
    pub multi_to_single: bool,
    pub single_to_multi: bool,
    pub overview_to_schematic: bool,
    pub schematic_to_overview: bool,
    /// Supply connection points refer between overview and schematic (EDT-018).
    pub at_supply_points: bool,
    /// Only the first reference of each representation type.
    pub first_only: bool,
    /// The representation types referring to the device tag list (EDT-010).
    pub to_device_tag_list: Vec<Representation>,
    /// The auxiliary functions of a device refer to its device tag list entry too.
    pub device_tag_list_auxiliary: bool,
    /// The representation types whose main functions refer to their part placements on
    /// mounting panels, and those the placements refer back to (EDT-010).
    pub to_mounting_panel: Vec<Representation>,
    pub from_mounting_panel: Vec<Representation>,
    /// EDT-006: which type refers to which additional one, or back.
    pub additional: Vec<AdditionalReference>,
    /// PRE-023: to and from segments on pre-planning and P&I pages, and to reports.
    pub pre_planning: bool,
    pub pandi: bool,
    pub pre_planning_reports: bool,
}

/// EDT-006: which representation type refers to which additional one, or back: the rows of
/// the setting, one [`AdditionalReference`] a line.
pub const ADDITIONAL_SETTING: &str = "project.cross_references.display.additional";
/// EDT-006: the palette colour additional representations are drawn in; below 0 their own,
/// as pair cross-references have.
pub const ADDITIONAL_COLOR_SETTING: &str = "user.display.additional_representation_color";
/// EDT-006, EDT-011: the prefix of references to placements of each additional type.
pub const ADDITIONAL_PREFIX_SETTINGS: [(Representation, &str); 3] = [
    (
        Representation::AdditionalMultiLine,
        "project.cross_references.general.prefix.additional_multi_line",
    ),
    (
        Representation::AdditionalFluidPower,
        "project.cross_references.general.prefix.additional_fluid_power",
    ),
    (
        Representation::AdditionalPAndI,
        "project.cross_references.general.prefix.additional_pandi",
    ),
];

/// One row of [`ADDITIONAL_SETTING`]: functions of type `from` refer to their exact
/// counterparts of type `to`. One of the two is an additional type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdditionalReference {
    pub from: Representation,
    pub to: Representation,
}

impl Default for AdditionalReference {
    fn default() -> Self {
        AdditionalReference {
            from: Representation::MultiLine,
            to: Representation::AdditionalPAndI,
        }
    }
}

impl AdditionalReference {
    /// The ordinary types an additional one may refer to (EDT-006).
    pub const ORDINARY: [Representation; 5] = [
        Representation::MultiLine,
        Representation::SingleLine,
        Representation::PAndI,
        Representation::FluidPower,
        Representation::FluidFunctionOverview,
    ];

    /// The types `from` may refer to.
    pub fn offered(from: Representation) -> &'static [Representation] {
        if Representation::ADDITIONAL.contains(&from) {
            &Self::ORDINARY
        } else {
            &Representation::ADDITIONAL
        }
    }

    /// The rows of the setting's text; what names no allowed pair is left out.
    pub fn read(text: &str) -> Vec<AdditionalReference> {
        let one = |s: &str| Representation::from_code(s.trim().parse().ok()?);
        text.lines()
            .filter_map(|l| {
                let (from, to) = l.split_once('>')?;
                Some(AdditionalReference {
                    from: one(from)?,
                    to: one(to)?,
                })
            })
            .filter(|r| Self::offered(r.from).contains(&r.to))
            .collect()
    }

    /// The setting's text for `rows`.
    pub fn write(rows: &[AdditionalReference]) -> String {
        rows.iter()
            .map(|r| format!("{}>{}\n", r.from.code(), r.to.code()))
            .collect()
    }
}

/// The project's cross-reference settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub format: Format,
    /// A list runs down in columns, else along rows.
    pub by_column: bool,
    /// References per row (or column).
    pub per_line: usize,
    pub prefixes: Vec<(PageType, String)>,
    /// The prefixes of references to additional representations (EDT-006).
    pub additional_prefixes: Vec<(Representation, String)>,
    /// The marker of references to device tag list entries (EDT-011).
    pub device_tag_list_marker: String,
    /// The marker of references between main functions and part placements (EDT-010).
    pub panel_layout_marker: String,
    pub matrix: Matrix,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            format: Format::default(),
            by_column: false,
            per_line: 1,
            prefixes: Vec::new(),
            additional_prefixes: Vec::new(),
            device_tag_list_marker: String::new(),
            panel_layout_marker: String::new(),
            matrix: Matrix {
                overview_to_schematic: true,
                at_supply_points: true,
                pre_planning: true,
                pandi: true,
                pre_planning_reports: true,
                ..Matrix::default()
            },
        }
    }
}

impl Settings {
    pub fn from_settings(s: &crate::settings::Settings) -> Settings {
        let pairs = |on: fn(&OutsidePair) -> &'static str| {
            OUTSIDE_PAIRS
                .iter()
                .filter(|p| s.bool(on(p)))
                .map(|p| p.representation)
                .collect()
        };
        Settings {
            format: Format::from_settings(s),
            by_column: s.bool(BY_COLUMN_SETTING),
            per_line: usize::try_from(s.int(PER_LINE_SETTING)).unwrap_or(1).max(1),
            prefixes: PREFIX_SETTINGS
                .iter()
                .map(|(t, path)| (*t, s.text(path)))
                .filter(|(_, p)| !p.is_empty())
                .collect(),
            additional_prefixes: ADDITIONAL_PREFIX_SETTINGS
                .iter()
                .map(|(r, path)| (*r, s.text(path)))
                .filter(|(_, p)| !p.is_empty())
                .collect(),
            device_tag_list_marker: s.text(DEVICE_TAG_LIST_MARKER_SETTING),
            panel_layout_marker: s.text(PANEL_LAYOUT_MARKER_SETTING),
            matrix: Matrix {
                multi_to_single: s.bool(MULTI_TO_SINGLE_SETTING),
                single_to_multi: s.bool(SINGLE_TO_MULTI_SETTING),
                overview_to_schematic: s.bool(OVERVIEW_TO_SCHEMATIC_SETTING),
                schematic_to_overview: s.bool(SCHEMATIC_TO_OVERVIEW_SETTING),
                at_supply_points: s.bool(AT_SUPPLY_POINTS_SETTING),
                first_only: s.bool(FIRST_ONLY_SETTING),
                to_device_tag_list: pairs(|p| p.to_device_tag_list),
                device_tag_list_auxiliary: s.bool(DEVICE_TAG_LIST_AUXILIARY_SETTING),
                pre_planning: s.bool(PRE_PLANNING_SETTING),
                pandi: s.bool(PANDI_SETTING),
                pre_planning_reports: s.bool(PRE_PLANNING_REPORTS_SETTING),
                to_mounting_panel: pairs(|p| p.to_mounting_panel),
                from_mounting_panel: pairs(|p| p.from_mounting_panel),
                additional: AdditionalReference::read(&s.text(ADDITIONAL_SETTING)),
            },
        }
    }

    pub(crate) fn prefix(&self, t: PageType) -> &str {
        self.prefixes
            .iter()
            .find(|(k, _)| *k == t)
            .map_or("", |(_, p)| p.as_str())
    }
}

/// The page `o` lies on, if it is placed on one.
fn page_of<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    o.parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == class::PAGE)
}

/// The location of `target` written in `f` (EDT-001): page, column and row of the plot frame
/// around its anchor; outside the frame the page only. `from` is the referencing page.
pub fn location(
    doc: &Document,
    target: &Object,
    from: Option<ObjectId>,
    st: &PageStructure,
    f: &Format,
) -> String {
    let Some(page) = page_of(doc, target) else {
        return String::new();
    };
    let at = boxes::anchor(target).unwrap_or_default();
    let column = crate::plot_frame::column_at(doc, page, at.x);
    let row = if f.rows && !column.is_empty() {
        crate::plot_frame::row_at(doc, page, at.y)
    } else {
        String::new()
    };
    let parts: Vec<String> = if f.page_only {
        Vec::new()
    } else if f.swap {
        vec![row, column]
    } else {
        vec![column, row]
    };
    let parts: Vec<&String> = parts.iter().filter(|p| !p.is_empty()).collect();
    let same = from == Some(page.id);
    // Without column or row a reference needs its page (EDT-014: never hidden then).
    let show_page = parts.is_empty()
        || match f.page {
            PageShown::Always => true,
            PageShown::Never => false,
            PageShown::UnlessSame => !same,
        };
    let p = PageRef(page);
    let mut s = String::new();
    if show_page {
        let prefix = if f.full_structure {
            let from_page = from.and_then(|id| doc.get(id));
            let shown: Vec<(Block, &str)> = st
                .identifying
                .iter()
                .map(|b| {
                    let v = page.text(b.key());
                    let equal = f.abbreviate && from_page.is_some_and(|q| q.text(b.key()) == v);
                    (*b, if equal { "" } else { v })
                })
                .collect();
            // EDT-015: the document type without its sign, in its place.
            shown
                .into_iter()
                .map(|(b, v)| {
                    if f.suppress_document_type_separator && b == Block::DocumentType {
                        v.to_string()
                    } else {
                        st.syntax.format_blocks(std::iter::once((b, v)))
                    }
                })
                .collect::<String>()
        } else {
            String::new()
        };
        if prefix.is_empty() {
            s.push_str(&f.before_page);
        } else {
            s.push_str(&prefix);
            s.push('/');
        }
        s.push_str(p.name());
    } else if f.keep_page_separator {
        s.push_str(&f.before_page);
    }
    for (k, part) in parts.into_iter().enumerate() {
        s.push_str(if k == 0 {
            &f.page_column
        } else {
            &f.column_row
        });
        s.push_str(part);
    }
    if f.parentheses { format!("({s})") } else { s }
}

/// The references of the project's own, `own`, among the external ones of `external`
/// (PRJ-079): each line `@` stands for the next own one, so a list keeps its order across
/// projects; those left over follow.
pub fn with_external(own: Vec<String>, external: &str) -> Vec<String> {
    let mut own = own.into_iter();
    let mut out: Vec<String> = external
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            if l == OWN_MARK {
                own.next()
            } else {
                Some(l.to_string())
            }
        })
        .collect();
    out.extend(own);
    out
}

/// `refs` laid out `per_line` to a row, or with `by_column` `per_line` to a column read
/// down first (EDT-015: by row with 3 fills 0 1 2 / 3 4 5 / 6, by column 0 3 6 / 1 4 / 2 5).
pub fn layout(refs: &[String], per_line: usize, by_column: bool) -> String {
    let n = per_line.max(1);
    if refs.len() <= 1 {
        return refs.join("");
    }
    if by_column {
        let rows = n.min(refs.len());
        (0..rows)
            .map(|r| {
                refs.iter()
                    .skip(r)
                    .step_by(rows)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        refs.chunks(n)
            .map(|c| c.join(" "))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A device connection point that takes its DT from the device box around it: the box's
/// reference suffices, it has none and is referenced by none (EDT-025).
fn in_own_box(doc: &Document, o: &Object) -> bool {
    boxes::is_device_connection_point(o)
        && boxes::device_box(doc, o)
            .is_some_and(|b| crate::device_tag::blocks_of(b) == crate::device_tag::blocks_of(o))
}

/// The representations that take part in device cross-references.
fn referencing(r: Representation) -> bool {
    matches!(
        r,
        Representation::MultiLine
            | Representation::SingleLine
            | Representation::Overview
            | Representation::PairCrossReference
            // EDT-006: the additional types, and what they may refer to.
            | Representation::AdditionalMultiLine
            | Representation::AdditionalFluidPower
            | Representation::AdditionalPAndI
            | Representation::PAndI
            | Representation::FluidPower
            | Representation::FluidFunctionOverview
    )
}

/// Whether placed function `o` takes part in cross-references at all.
fn eligible(doc: &Document, o: &Object) -> bool {
    let f = Function(o);
    o.class == function::CLASS
        && referencing(f.representation())
        && page_of(doc, o).is_some_and(|p| PageRef(p).page_type().is_logical())
        && !in_own_box(doc, o)
}

fn page_type(doc: &Document, o: &Object) -> Option<PageType> {
    page_of(doc, o).map(|p| PageRef(p).page_type())
}

/// Its connection point designations, in order.
pub fn designations(o: &Object) -> Vec<String> {
    let n = Function(o).point_count();
    (1..=n)
        .map(|k| {
            o.props
                .get(POINT_DESIGNATION, k as u16)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string()
        })
        .collect()
}

/// EDT-003: numeric designations before alphanumeric ones, those shorter first.
fn designation_rank(o: &Object) -> (u8, u64, usize, String) {
    let d = designations(o).into_iter().next().unwrap_or_default();
    if d.is_empty() {
        (2, 0, 0, d)
    } else if let Ok(n) = d.parse::<u64>() {
        (0, n, 0, String::new())
    } else {
        (1, 0, d.chars().count(), d)
    }
}

/// `v` sorted for a list of a device's functions (EDT-003, EDT-007): the functions of the
/// part's device definition first, in its order (T5.8), then the others; among those,
/// numeric designations first, then alphanumeric ones (shorter first), empty last; equal
/// ones in graphical order, the unplaced last.
pub fn sort_for_list(doc: &Document, st: &PageStructure, v: &mut [&Object]) {
    graphic_order(doc, st, v);
    v.sort_by_key(|o| {
        let defined = o
            .get(crate::device_selection::DEFINITION_POSITION_KEY)
            .and_then(Value::as_int);
        (defined.is_none(), defined.unwrap_or(0), designation_rank(o))
    });
}

/// Graphical order: page order, then top to bottom, left to right.
pub fn graphic_order(doc: &Document, st: &PageStructure, v: &mut [&Object]) {
    let mut pages: Vec<PageRef<'_>> = v
        .iter()
        .filter_map(|o| page_of(doc, o))
        .map(PageRef)
        .collect();
    crate::page::sort_pages(doc, &mut pages, st);
    pages.dedup_by_key(|p| p.id());
    let rank = |o: &Object| {
        page_of(doc, o)
            .and_then(|p| pages.iter().position(|q| q.id() == p.id))
            .unwrap_or(usize::MAX)
    };
    let at = |o: &Object| boxes::anchor(o).unwrap_or_default();
    v.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then(at(b).y.total_cmp(&at(a).y))
            .then(at(a).x.total_cmp(&at(b).x))
    });
}

/// Pairs of a pair cross-reference contact and its wired twin among `device` (EDT-005):
/// both on multi-line pages, one in the pair cross-reference representation, the other an
/// auxiliary multi-line function, with one function definition and the same designations.
/// FLU-024: each fluid solenoid of `device` with the electrical coils it refers to: a
/// function on a fluid power schematic of representation type pair cross-reference, trade
/// electrical engineering and not main, and the functions on electrical pages with its
/// definition and designations.
fn actuations<'a>(doc: &Document, device: &[&'a Object]) -> Vec<(&'a Object, &'a Object)> {
    let on_fluid = |o: &Object| page_type(doc, o) == Some(PageType::FluidSchematic);
    let mut out = Vec::new();
    for fl in device.iter().filter(|o| {
        on_fluid(o)
            && Function(o).representation() == Representation::PairCrossReference
            && !Function(o).is_main()
            && crate::trade::of(o) == crate::trade::Trade::ElectricalEngineering
    }) {
        for el in device.iter().filter(|w| {
            w.id != fl.id
                && !on_fluid(w)
                && w.text(function::DEFINITION_KEY) == fl.text(function::DEFINITION_KEY)
                && designations(w) == designations(fl)
        }) {
            out.push((*fl, *el));
        }
    }
    out
}

/// The exact counterparts function `f` refers to among `device` across an additional
/// representation (EDT-006): same definition and designations, their types a row of the
/// setting.
fn additional<'a>(m: &Matrix, device: &[&'a Object], f: &Object) -> Vec<&'a Object> {
    let from = Function(f).representation();
    let refers = |to: Representation| m.additional.contains(&AdditionalReference { from, to });
    device
        .iter()
        .copied()
        .filter(|g| g.id != f.id)
        .filter(|g| refers(Function(g).representation()))
        .filter(|g| {
            g.text(function::DEFINITION_KEY) == f.text(function::DEFINITION_KEY)
                && designations(g) == designations(f)
        })
        .collect()
}

fn pairs<'a>(doc: &Document, device: &[&'a Object]) -> Vec<(&'a Object, &'a Object)> {
    let ml = |o: &Object| page_type(doc, o) == Some(PageType::SchematicMultiLine);
    let mut out: Vec<(&Object, &Object)> = Vec::new();
    for p in device
        .iter()
        .filter(|o| Function(o).representation() == Representation::PairCrossReference && ml(o))
    {
        let twin = device.iter().find(|w| {
            Function(w).representation() == Representation::MultiLine
                && !Function(w).is_main()
                && ml(w)
                && w.text(function::DEFINITION_KEY) == p.text(function::DEFINITION_KEY)
                && designations(w) == designations(p)
                && out.iter().all(|(_, taken)| taken.id != w.id)
        });
        if let Some(w) = twin {
            out.push((p, w));
        }
    }
    out
}

/// The pair partner of function `f` (EDT-005, EDT-038): a pair cross-reference contact's
/// wired twin, or the reverse.
pub fn pair_partner(doc: &Document, f: &Object, c: &Completion) -> Option<ObjectId> {
    if !eligible(doc, f) {
        return None;
    }
    let device: Vec<&Object> = function::device_of(doc, f.id, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|o| eligible(doc, o))
        .collect();
    pairs(doc, &device).into_iter().find_map(|(p, w)| {
        if p.id == f.id {
            Some(w.id)
        } else if w.id == f.id {
            Some(p.id)
        } else {
            None
        }
    })
}

/// The placed structure boxes with the DT of box `b`, `b` included (EDT-028).
pub fn same_boxes<'a>(doc: &'a Document, b: &Object) -> Vec<&'a Object> {
    let dt = crate::device_tag::blocks_of(b);
    if dt.iter().all(|(_, v)| v.is_empty()) {
        return doc.get(b.id).into_iter().collect();
    }
    doc.of_class(boxes::STRUCTURE_BOX_CLASS)
        .filter(|o| page_of(doc, o).is_some() && crate::device_tag::blocks_of(o) == dt)
        .collect()
}

/// Whether structure box `o` is its DT's main placement.
pub fn is_main_placement(o: &Object) -> bool {
    matches!(o.get(MAIN_PLACEMENT_KEY), Some(Value::Bool(true)))
}

/// Whether `from` refers to `to` by their representations (EDT-004, EDT-018). Between
/// multi-line and single-line the main function must be the multi-line one.
fn allowed(m: &Matrix, from: &Object, to: &Object) -> bool {
    use Representation::*;
    let (a, b) = (
        Function(from).representation(),
        Function(to).representation(),
    );
    // Of a main and an auxiliary function the main one must be multi-line; two main
    // functions are each their representation's.
    let main_multi = || {
        let main = |o: &Object| Function(o).is_main();
        (main(from) && main(to)) || (main(from) && a == MultiLine) || (main(to) && b == MultiLine)
    };
    match (a, b) {
        (MultiLine, MultiLine) | (SingleLine, SingleLine) => true,
        (MultiLine, SingleLine) => m.multi_to_single && main_multi(),
        (SingleLine, MultiLine) => m.single_to_multi && main_multi(),
        (Overview, MultiLine | SingleLine) => m.overview_to_schematic,
        (MultiLine | SingleLine, Overview) => m.schematic_to_overview,
        _ => false,
    }
}

/// The functions function `f` refers to (EDT-003…005, EDT-018), in the order shown: a main
/// function's auxiliary functions by connection point designation, an auxiliary function's
/// main function, a pair's partner.
pub fn targets<'a>(
    doc: &'a Document,
    f: &Object,
    c: &Completion,
    s: &Settings,
    st: &PageStructure,
) -> Vec<&'a Object> {
    if !eligible(doc, f) {
        return Vec::new();
    }
    // EDT-009: a PLC point refers to its other representations, matched by identity (the
    // card, definition, plug and designation, not the address).
    if crate::plc::is_point(f) {
        // EDT-018: supply points only with "at supply connection points".
        let supply = crate::plc::kind(f) == Some(crate::plc::Kind::Supply);
        if supply && !s.matrix.at_supply_points {
            return Vec::new();
        }
        let mut out: Vec<&Object> = crate::plc::counterparts(doc, f, c)
            .into_iter()
            .filter(|g| eligible(doc, g) && allowed(&s.matrix, f, g))
            .collect();
        graphic_order(doc, st, &mut out);
        return out;
    }
    // TRM-017: the first of associated distributed terminals refers to the others, they to it.
    if crate::distributed::is_distributed(f) {
        let refs = crate::distributed::references(doc, f);
        if !refs.is_empty() {
            return refs.into_iter().filter_map(|id| doc.get(id)).collect();
        }
    }
    // The terminals of a strip share its DT without being representations of one another:
    // each is a terminal of its own, found through the strip's reports. Only distributed
    // terminals (above) refer to each other.
    if crate::terminal::is_terminal(f) {
        return Vec::new();
    }
    let device: Vec<&Object> = function::device_of(doc, f.id, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|o| eligible(doc, o))
        .collect();
    if device.len() < 2 {
        return Vec::new();
    }
    // FLU-015: an overview function (fluid power) refers to every function of its device on
    // the fluid schematic, and with the setting they refer back.
    let is_overview =
        |o: &Object| Function(o).representation() == Representation::FluidFunctionOverview;
    if is_overview(f) {
        if !s.matrix.overview_to_schematic {
            return Vec::new();
        }
        let mut out: Vec<&Object> = device
            .iter()
            .copied()
            .filter(|g| page_type(doc, g) == Some(PageType::FluidSchematic))
            .collect();
        graphic_order(doc, st, &mut out);
        return out;
    }
    let back: Vec<&Object> = device
        .iter()
        .copied()
        .filter(|g| is_overview(g))
        .filter(|_| {
            s.matrix.schematic_to_overview && page_type(doc, f) == Some(PageType::FluidSchematic)
        })
        .collect();
    let mut out = schematic_targets(doc, f, &device, s, st);
    out.extend(back);
    out
}

/// What schematic function `f` refers to within its `device` (EDT-003…006, EDT-018).
fn schematic_targets<'a>(
    doc: &'a Document,
    f: &Object,
    device: &[&'a Object],
    s: &Settings,
    st: &PageStructure,
) -> Vec<&'a Object> {
    // FLU-024: a fluid solenoid and the coil of its device on electrical pages.
    let actuations = actuations(doc, device);
    if !actuations.is_empty() {
        let mine: Vec<&Object> = actuations
            .iter()
            .filter_map(|(fl, el)| {
                if fl.id == f.id {
                    Some(*el)
                } else if el.id == f.id {
                    Some(*fl)
                } else {
                    None
                }
            })
            .collect();
        if !mine.is_empty() {
            return mine;
        }
    }
    // EDT-006: an additional representation and its exact counterpart refer to each other,
    // pair-style; a function with none refers on as usual.
    let counterparts = additional(&s.matrix, device, f);
    if Representation::ADDITIONAL.contains(&Function(f).representation()) {
        return counterparts;
    }
    let pairs = pairs(doc, device);
    for (p, w) in &pairs {
        if p.id == f.id {
            return vec![*w];
        }
        if w.id == f.id {
            return vec![*p];
        }
    }
    let me = Function(f);
    if me.representation() == Representation::PairCrossReference {
        return Vec::new();
    }
    let paired = |o: &Object| pairs.iter().any(|(_, w)| w.id == o.id);
    let mut out: Vec<&Object> = device
        .iter()
        .copied()
        .filter(|g| g.id != f.id)
        .filter(|g| {
            !matches!(
                Function(g).representation(),
                Representation::PairCrossReference | Representation::FluidFunctionOverview
            )
        })
        .filter(|g| !(me.is_main() && paired(g)))
        .filter(|g| {
            let other = Function(g);
            let linked = me.is_main() != other.is_main()
                || (me.is_main() && me.representation() != other.representation());
            linked && allowed(&s.matrix, f, g)
        })
        .collect();
    if me.is_main() {
        sort_for_list(doc, st, &mut out);
    } else {
        graphic_order(doc, st, &mut out);
    }
    if s.matrix.first_only {
        let mut seen = Vec::new();
        out.retain(|g| {
            let r = Function(g).representation();
            let first = !seen.contains(&r);
            seen.push(r);
            first
        });
    }
    // EDT-006: the additional representation's counterpart first, as a pair's partner.
    out.retain(|g| counterparts.iter().all(|c| c.id != g.id));
    out.splice(0..0, counterparts);
    out
}

/// What function `f` shows as its cross-reference (EDT-002, EDT-011, EDT-013): its manual
/// cross-reference above the locations of its [`targets`], each reference to a main function
/// with its page type's prefix, laid out in a matrix; nothing when its display mode says so.
pub fn text(
    doc: &Document,
    f: &Object,
    c: &Completion,
    s: &Settings,
    st: &PageStructure,
) -> String {
    let show = match Display::of(f) {
        Display::Never => false,
        Display::Always => true,
        Display::Automatic => {
            !crate::adoption::adopts(doc, f, &c.inheritance)
                && !crate::device_tag::shown(doc, f, c).is_empty()
        }
    };
    if !show || page_of(doc, f).is_none() {
        return String::new();
    }
    let from = f.parent;
    // EDT-007: a contact image takes the main function's list over.
    let listed = !(Function(f).is_main() && crate::contact_image::of(doc, f).is_some());
    let refs: Vec<String> = targets(doc, f, c, s, st)
        .into_iter()
        .filter(|_| listed)
        .map(|g| {
            let own = Function(g).representation();
            let additional = s.additional_prefixes.iter().find(|(r, _)| *r == own);
            let prefix = if let Some((_, p)) = additional {
                p
            } else if Function(g).is_main() {
                page_type(doc, g).map_or("", |t| s.prefix(t))
            } else {
                ""
            };
            format!("{prefix}{}", location(doc, g, from, st, &s.format))
        })
        .collect();
    let refs = with_external(refs, if listed { f.text(EXTERNAL_KEY) } else { "" });
    // EDT-010: the device tag list entries, marked (EDT-011).
    let refs: Vec<String> = refs
        .into_iter()
        .chain(device_tag_list_entries(doc, f, c, s).into_iter().map(|e| {
            format!(
                "{}{}",
                s.device_tag_list_marker,
                location(doc, e, from, st, &s.format)
            )
        }))
        // EDT-010: the device's placements on mounting panels, or a placement's main
        // function, marked.
        .chain(panel_references(doc, f, c, s).into_iter().map(|e| {
            format!(
                "{}{}",
                s.panel_layout_marker,
                location(doc, e, from, st, &s.format)
            )
        }))
        // PRE-023: the planning object or loop it is linked to.
        .chain(crate::segment_graphics::reference_of_function(
            doc, f, s, st,
        ))
        .collect();
    let per_line = f
        .get(PER_LINE_KEY)
        .and_then(Value::as_int)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
        .unwrap_or(s.per_line);
    let automatic = layout(&refs, per_line, s.by_column);
    let manual = f.text(MANUAL_KEY).trim_end().to_string();
    [manual, automatic]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The mounting panel references of function `f` (EDT-010): a placed main function refers to
/// its device's counted part placements in graphic order, and a part placement to its
/// device's main function, each where the display matrix has the main function's
/// representation type on in that direction.
pub fn panel_references<'a>(
    doc: &'a Document,
    f: &Object,
    c: &Completion,
    s: &Settings,
) -> Vec<&'a Object> {
    let on = |to: &[Representation], main: &Object| to.contains(&Function(main).representation());
    if f.class != function::CLASS {
        return Vec::new();
    }
    if crate::panel_layout::is_placement(f) {
        return crate::panel_layout::main_function_of(doc, c, f.id)
            .and_then(|id| doc.get(id))
            .filter(|m| page_of(doc, m).is_some() && on(&s.matrix.from_mounting_panel, m))
            .into_iter()
            .collect();
    }
    if !Function(f).is_main()
        || crate::panel_layout::is_panel(f)
        || !on(&s.matrix.to_mounting_panel, f)
    {
        return Vec::new();
    }
    let mut out: Vec<&Object> = function::device_of(doc, f.id, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|o| crate::panel_layout::is_placement(o) && !crate::panel_layout::is_detailed(o))
        .filter(|o| page_of(doc, o).is_some())
        .collect();
    graphic_order(doc, &PageStructure::default(), &mut out);
    out
}

/// The device tag list entries function `f` refers to (EDT-010): with the display matrix's
/// "to device tag list" on for `f`'s representation type, a main function shown "always" refers to the entries read from it;
/// with "auxiliary functions too", each function of its device does. One per report page,
/// in page order.
pub fn device_tag_list_entries<'a>(
    doc: &'a Document,
    f: &Object,
    c: &Completion,
    s: &Settings,
) -> Vec<&'a Object> {
    if !s
        .matrix
        .to_device_tag_list
        .contains(&Function(f).representation())
    {
        return Vec::new();
    }
    let main = if Function(f).is_main() {
        Some(f.id)
    } else if s.matrix.device_tag_list_auxiliary {
        function::device_of(doc, f.id, c)
            .into_iter()
            .find(|id| doc.get(*id).is_some_and(|o| Function(o).is_main()))
    } else {
        None
    };
    let Some(main) = main.filter(|m| {
        doc.get(*m)
            .is_some_and(|o| Display::of(o) == Display::Always)
    }) else {
        return Vec::new();
    };
    let on_list = |t: &Object| {
        page_of(doc, t)
            .and_then(|p| doc.get(crate::report::block_of(p)?))
            .is_some_and(|b| b.text(crate::report::TYPE_KEY) == crate::report::DEVICE_TAG_LIST)
    };
    let mut seen: Vec<ObjectId> = Vec::new();
    let mut out: Vec<&Object> = Vec::new();
    for e in crate::report::entries_of(doc, main) {
        if !on_list(e) {
            continue;
        }
        let Some(page) = e.parent else { continue };
        if !seen.contains(&page) {
            seen.push(page);
            out.push(e);
        }
    }
    let order =
        |o: &&Object| page_of(doc, o).map(|p| crate::page::NaturalKey::new(PageRef(p).name()));
    out.sort_by(|a, b| order(a).cmp(&order(b)));
    out
}

/// Where a component's links in a PDF lead (PAGE-043, PAGE-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Jumps {
    /// Its left part: the next placement of its device's jump sequence.
    pub next: Option<ObjectId>,
    /// Its middle: an auxiliary function's main function.
    pub main: Option<ObjectId>,
    /// Its right part: the previous placement.
    pub previous: Option<ObjectId>,
}

/// The three-way jumps of placed function `f` (PAGE-043): its device's placements in every
/// representation type, in graphical order, are its jump sequence. With `simplified`
/// (PAGE-047) the component is one link to its first cross-reference, in `main`.
pub fn jumps(
    doc: &Document,
    f: &Object,
    c: &Completion,
    s: &Settings,
    st: &PageStructure,
    page_order: &[ObjectId],
    simplified: bool,
) -> Jumps {
    if simplified {
        return Jumps {
            main: targets(doc, f, c, s, st).first().map(|o| o.id),
            ..Jumps::default()
        };
    }
    if !eligible(doc, f) {
        return Jumps::default();
    }
    let sequence = crate::find::go_to_list(
        doc,
        f.id,
        crate::find::GoTo::AllRepresentations,
        c,
        page_order,
    );
    let at = sequence.iter().position(|id| *id == f.id);
    let main = (!Function(f).is_main())
        .then(|| {
            function::device_of(doc, f.id, c)
                .into_iter()
                .filter_map(|id| doc.get(id))
                .find(|o| o.id != f.id && Function(o).is_main() && page_of(doc, o).is_some())
                .map(|o| o.id)
        })
        .flatten();
    Jumps {
        next: at.and_then(|k| sequence.get(k + 1).copied()),
        main,
        previous: at
            .and_then(|k| k.checked_sub(1))
            .and_then(|k| sequence.get(k).copied()),
    }
}

/// What structure box `b` shows (EDT-028): with exactly one main placement among the
/// structure boxes of its DT, the main placement lists the others and they list it. The
/// reference display must be on for all of them ("Never" on any turns them off).
pub fn box_text(doc: &Document, b: &Object, s: &Settings, st: &PageStructure) -> String {
    if page_of(doc, b).is_none() {
        return String::new();
    }
    let main = is_main_placement;
    let mut same = same_boxes(doc, b);
    if same.iter().any(|o| Display::of(o) == Display::Never) {
        return String::new();
    }
    if same.iter().filter(|o| main(o)).count() != 1 {
        return String::new();
    }
    graphic_order(doc, st, &mut same);
    let refs: Vec<String> = same
        .into_iter()
        .filter(|o| o.id != b.id && main(o) != main(b))
        .map(|o| location(doc, o, b.parent, st, &s.format))
        .collect();
    layout(&refs, s.per_line, s.by_column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use seized_geom::{Point, pt};

    /// A project with pages named 1…n of the given types (A3: ten 40 mm columns from x = 10,
    /// numbered from 0; six rows A–F).
    fn project(types: &[PageType]) -> (Session, Vec<ObjectId>) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut ids = Vec::new();
        for (k, t) in types.iter().enumerate() {
            let mut page = Object::new(class::PAGE);
            page.parent = Some(root_id);
            page.props
                .insert_raw("page_name", 0, Value::Text((k + 1).to_string()));
            page.props
                .insert_raw("page_type", 0, Value::Text(t.key().into()));
            ids.push(page.id);
            changes.push(Change::Insert(page));
        }
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, ids)
    }

    fn set(s: &mut Session, id: ObjectId, props: &[(&str, u16, Value)]) {
        let c = props
            .iter()
            .map(|(k, slot, v)| Change::SetProp {
                id,
                key: (*k).into(),
                slot: *slot,
                value: Some(v.clone()),
            })
            .collect();
        s.commit("set", c).unwrap();
    }

    /// Starter symbol `number` at `at` with DT `-dt`, main or not, its points designated.
    fn put(
        s: &mut Session,
        page: ObjectId,
        number: u32,
        at: Point,
        dt: &str,
        main: bool,
        points: &[&str],
    ) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, number).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            at,
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        let mut props = vec![
            (Block::Device.key(), 0, Value::Text(dt.into())),
            (function::MAIN_KEY, 0, Value::Bool(main)),
            // The list, not a coil's contact image (EDT-007).
            (
                crate::contact_image::KEY,
                0,
                Value::Text(crate::contact_image::NONE.into()),
            ),
        ];
        for (k, p) in points.iter().enumerate() {
            props.push((POINT_DESIGNATION, k as u16 + 1, Value::Text((*p).into())));
        }
        set(s, id, &props);
        id
    }

    fn refs(s: &Session, f: ObjectId, x: &Settings) -> String {
        let o = s.doc.get(f).unwrap();
        text(
            &s.doc,
            o,
            &Completion::default(),
            x,
            &PageStructure::default(),
        )
    }

    const ML: PageType = PageType::SchematicMultiLine;

    #[test]
    fn main_functions_and_their_panel_placements_refer_to_each_other() {
        // EDT-010: with "schematic to mounting panel", the main function refers to its part
        // placed on a mounting panel, marked, and the placement back.
        let (mut s, pages) = project(&[ML, PageType::PanelLayout]);
        let k1 = put(
            &mut s,
            pages[0],
            1,
            pt(90.0, 150.0),
            "K1",
            true,
            &["A1", "A2"],
        );
        let c = Completion::default();
        let r = seized_geom::Rect::from_corners(pt(0.0, 0.0), pt(400.0, 280.0));
        let (_, ch) = crate::panel_layout::new_panel(
            &s.doc,
            pages[1],
            r,
            &[(Block::Device, "MP1".into())],
            &c,
        )
        .unwrap();
        s.commit("p", ch).unwrap();
        let mut part = Object::new(crate::parts::CLASS);
        for (k, v) in [
            (crate::parts::NUMBER_KEY, Value::Text("A".into())),
            (crate::part_data::WIDTH_KEY, Value::Dec(20.0)),
            (crate::part_data::HEIGHT_KEY, Value::Dec(20.0)),
        ] {
            part.props.insert_raw(k, 0, v);
        }
        let (placed, ch) = crate::panel_layout::place(
            &s.doc,
            pages[1],
            pt(220.0, 100.0),
            &crate::panel_layout::Item::new(&part, vec![(Block::Device, "K1".into())]),
            &Default::default(),
            &c,
        )
        .unwrap();
        s.commit("place", ch).unwrap();
        let mut x = Settings::default();
        assert!(!refs(&s, k1, &x).contains("/2"), "off by default");
        x.panel_layout_marker = "#".into();
        x.matrix.to_mounting_panel = vec![Representation::SingleLine];
        assert!(
            !refs(&s, k1, &x).contains("/2"),
            "on for another page type only"
        );
        x.matrix.to_mounting_panel = vec![Representation::MultiLine];
        assert_eq!(refs(&s, k1, &x), "#/2.5");
        assert_eq!(refs(&s, placed, &x), "", "each direction on its own");
        x.matrix.from_mounting_panel = vec![Representation::MultiLine];
        assert_eq!(refs(&s, placed, &x), "#/1.2");
    }

    #[test]
    fn plc_points_refer_to_their_overview_whatever_their_addresses() {
        // EDT-009 acceptance: -A1:1 on a schematic page and on an overview page refer to each
        // other although their addresses differ; another designation is not referenced.
        let (mut s, p) = project(&[ML, PageType::Overview]);
        let mut x = Settings::default();
        x.matrix.schematic_to_overview = true;
        let a = put(&mut s, p[0], 35, pt(68.0, 200.0), "A1", false, &["1"]);
        let b = put(&mut s, p[1], 35, pt(108.0, 200.0), "A1", false, &["1"]);
        let other = put(&mut s, p[1], 35, pt(148.0, 200.0), "A1", false, &["2"]);
        set(
            &mut s,
            a,
            &[(crate::plc::ADDRESS_KEY, 0, Value::Text("I0.0".into()))],
        );
        set(
            &mut s,
            b,
            &[(crate::plc::ADDRESS_KEY, 0, Value::Text("E1.0".into()))],
        );
        let ids = |s: &Session, f: ObjectId, x: &Settings| -> Vec<ObjectId> {
            targets(
                &s.doc,
                s.doc.get(f).unwrap(),
                &Completion::default(),
                x,
                &PageStructure::default(),
            )
            .iter()
            .map(|o| o.id)
            .collect()
        };
        assert_eq!(ids(&s, a, &x), vec![b]);
        assert_eq!(ids(&s, b, &x), vec![a]);
        assert!(ids(&s, other, &x).is_empty());
        assert!(!refs(&s, a, &x).is_empty() && !refs(&s, b, &x).is_empty());
        // Without the schematic-to-overview option the schematic point shows none.
        x.matrix.schematic_to_overview = false;
        assert!(ids(&s, a, &x).is_empty());
        // EDT-018: as supply connection points they refer only "at supply connection
        // points".
        for f in [a, b] {
            set(
                &mut s,
                f,
                &[(
                    function::DEFINITION_KEY,
                    0,
                    Value::Text(crate::plc::tests::SUPPLY.into()),
                )],
            );
        }
        assert_eq!(ids(&s, b, &x), vec![a]);
        x.matrix.at_supply_points = false;
        assert!(ids(&s, b, &x).is_empty());
    }

    #[test]
    fn a_contact_in_column_8_of_page_2_is_referenced_as_2_8() {
        // EDT-001 acceptance: page 2 plus column 8; a counterpart outside the frame yields a
        // reference without column. EDT-003 acceptance: a coil and two NO contacts on
        // different pages with one DT refer to each other. DEV-048: one DT is one device.
        let (mut s, p) = project(&[ML, ML]);
        let x = Settings::default();
        let k = put(&mut s, p[0], 1, pt(68.0, 200.0), "K1", true, &["A1", "A2"]);
        let a = put(
            &mut s,
            p[1],
            4,
            pt(348.0, 200.0),
            "K1",
            false,
            &["13", "14"],
        );
        let b = put(
            &mut s,
            p[1],
            4,
            pt(428.0, 120.0),
            "K2",
            false,
            &["23", "24"],
        );
        assert_eq!(refs(&s, k, &x), "/2.8");
        assert_eq!(refs(&s, a, &x), "/1.1");
        assert_eq!(refs(&s, b, &x), "", "another device");
        // DEV-048: giving it the coil's DT makes it one of its device.
        set(
            &mut s,
            b,
            &[(Block::Device.key(), 0, Value::Text("K1".into()))],
        );
        assert_eq!(refs(&s, b, &x), "/1.1");
        assert_eq!(
            refs(&s, k, &x),
            "/2.8\n/2",
            "outside the frame: the page only"
        );
    }

    #[test]
    fn a_main_function_lists_numeric_designations_first() {
        // EDT-003: numeric designations before alphanumeric ones, shorter ones first.
        let (mut s, p) = project(&[ML]);
        let x = Settings {
            per_line: 4,
            ..Settings::default()
        };
        let k = put(&mut s, p[0], 1, pt(28.0, 200.0), "K1", true, &["A1", "A2"]);
        put(
            &mut s,
            p[0],
            4,
            pt(108.0, 180.0),
            "K1",
            false,
            &["NO13", "14"],
        );
        put(
            &mut s,
            p[0],
            4,
            pt(148.0, 160.0),
            "K1",
            false,
            &["X1", "14"],
        );
        put(
            &mut s,
            p[0],
            4,
            pt(188.0, 140.0),
            "K1",
            false,
            &["43", "44"],
        );
        put(
            &mut s,
            p[0],
            4,
            pt(228.0, 120.0),
            "K1",
            false,
            &["13", "14"],
        );
        assert_eq!(refs(&s, k, &x), "/1.5 /1.4 /1.3 /1.2");
    }

    #[test]
    fn display_modes_and_the_manual_reference() {
        // EDT-002 acceptance: an empty displayed DT shows no reference in automatic mode and
        // one in always mode. EDT-013 acceptance: a two-line manual reference goes above.
        let (mut s, p) = project(&[ML]);
        let x = Settings::default();
        let k = put(&mut s, p[0], 1, pt(68.0, 200.0), "K1", true, &["A1", "A2"]);
        let a = put(
            &mut s,
            p[0],
            4,
            pt(148.0, 160.0),
            "K1",
            false,
            &["13", "14"],
        );
        assert_eq!(refs(&s, a, &x), "/1.1");
        set(
            &mut s,
            a,
            &[(DISPLAY_KEY, 0, Value::Int(Display::Never.code()))],
        );
        assert_eq!(refs(&s, a, &x), "");
        set(
            &mut s,
            a,
            &[(DISPLAY_KEY, 0, Value::Int(Display::Always.code()))],
        );
        assert_eq!(refs(&s, a, &x), "/1.1");
        set(
            &mut s,
            k,
            &[(MANUAL_KEY, 0, Value::Text("See\nmanual".into()))],
        );
        assert_eq!(refs(&s, k, &x), "See\nmanual\n/1.3");
        // A function whose DT shows empty (the device's DT left out by an empty block).
        let o = s.doc.get(a).unwrap();
        assert_eq!(Display::of(o), Display::Always);
    }

    #[test]
    fn formats_abbreviation_prefix_and_swap() {
        // EDT-014 acceptance: on the same page only the column with "suppress identical
        // page". EDT-015 acceptance: "swap" turns 2.8.C into 2.C.8. EDT-011: a prefix.
        let (mut s, p) = project(&[ML, ML]);
        let k = put(&mut s, p[0], 1, pt(68.0, 200.0), "K1", true, &["A1", "A2"]);
        let a = put(
            &mut s,
            p[0],
            4,
            pt(348.0, 160.0),
            "K1",
            false,
            &["13", "14"],
        );
        let b = put(
            &mut s,
            p[1],
            4,
            pt(348.0, 170.0),
            "K1",
            false,
            &["23", "24"],
        );
        let mut x = Settings {
            per_line: 4,
            ..Settings::default()
        };
        x.format.page = PageShown::UnlessSame;
        assert_eq!(refs(&s, k, &x), "/.8 /2.8");
        x.format.keep_page_separator = false;
        assert_eq!(refs(&s, k, &x), ".8 /2.8");
        x.format.page = PageShown::Always;
        x.format.rows = true;
        // y 170 lies in the third row (C) from the top of the 297 mm sheet.
        assert_eq!(refs(&s, b, &x), "/1.1.B");
        x.format.swap = true;
        assert_eq!(refs(&s, b, &x), "/1.B.1");
        x.format.rows = false;
        x.format.swap = false;
        x.prefixes = vec![(ML, ">".into())];
        x.format.parentheses = true;
        assert_eq!(refs(&s, a, &x), ">(/1.1)", "to the main function: prefixed");
        assert_eq!(refs(&s, k, &x), "(/1.8) (/2.8)", "to auxiliaries: none");
    }

    #[test]
    fn the_document_type_separator_can_be_suppressed() {
        // EDT-015: full structure identifiers, the document type written without its sign.
        let (mut s, p) = project(&[ML, ML]);
        let k = put(&mut s, p[0], 1, pt(68.0, 200.0), "K1", true, &["A1", "A2"]);
        put(
            &mut s,
            p[1],
            4,
            pt(348.0, 170.0),
            "K1",
            false,
            &["23", "24"],
        );
        for (b, v) in [
            (Block::FunctionDesignation, "AA1"),
            (Block::DocumentType, "EFS"),
        ] {
            s.commit_system(
                "structure",
                vec![Change::set(p[1], b.key(), Value::Text(v.into()))],
            )
            .unwrap();
        }
        let mut x = Settings::default();
        x.format.full_structure = true;
        assert_eq!(refs(&s, k, &x), "=AA1&EFS/2.8");
        x.format.suppress_document_type_separator = true;
        assert_eq!(refs(&s, k, &x), "=AA1EFS/2.8");
    }

    #[test]
    fn multi_line_and_single_line_refer_only_when_enabled() {
        // EDT-004 acceptance: -Q1 on a multi-line and on a single-line page refer to each
        // other only after the setting is on.
        let (mut s, p) = project(&[ML, PageType::SchematicSingleLine]);
        let q = put(&mut s, p[0], 15, pt(68.0, 200.0), "Q1", true, &[]);
        let single = put(&mut s, p[1], 15, pt(108.0, 200.0), "Q1", true, &[]);
        set(
            &mut s,
            single,
            &[(
                function::REPRESENTATION_KEY,
                0,
                Value::Int(Representation::SingleLine.code()),
            )],
        );
        let mut x = Settings::default();
        assert_eq!(refs(&s, q, &x), "");
        assert_eq!(refs(&s, single, &x), "");
        x.matrix.multi_to_single = true;
        x.matrix.single_to_multi = true;
        assert_eq!(refs(&s, q, &x), "/2.2");
        assert_eq!(refs(&s, single, &x), "/1.1");
    }

    #[test]
    fn an_additional_pid_placement_and_its_multi_line_counterpart_refer_to_each_other() {
        // EDT-006 acceptance: with the additional P&I type referring to multi-line, a
        // multi-line valve contact and its exact additional P&I counterpart refer to each
        // other; without an exact counterpart (other designations) nothing shows.
        let (mut s, p) = project(&[ML, PageType::ProcessInstrumentation]);
        let ml = put(
            &mut s,
            p[0],
            4,
            pt(108.0, 200.0),
            "Y1",
            false,
            &["13", "14"],
        );
        let pid = put(
            &mut s,
            p[1],
            4,
            pt(108.0, 200.0),
            "Y1",
            false,
            &["13", "14"],
        );
        set(
            &mut s,
            pid,
            &[(
                function::REPRESENTATION_KEY,
                0,
                Value::Int(Representation::AdditionalPAndI.code()),
            )],
        );
        let mut x = Settings::default();
        assert_eq!(refs(&s, pid, &x), "", "off until enabled");
        let to = AdditionalReference::default();
        x.matrix.additional.push(to);
        assert_eq!(refs(&s, ml, &x), "/2.2");
        assert_eq!(refs(&s, pid, &x), "", "each direction has its row");
        x.matrix.additional.push(AdditionalReference {
            from: to.to,
            to: to.from,
        });
        assert_eq!(refs(&s, pid, &x), "/1.2");
        x.additional_prefixes = vec![(Representation::AdditionalPAndI, "+".into())];
        assert_eq!(refs(&s, ml, &x), "+/2.2");
        x.additional_prefixes.clear();
        let rows = &x.matrix.additional;
        assert_eq!(
            &AdditionalReference::read(&AdditionalReference::write(rows)),
            rows
        );
        assert!(AdditionalReference::read("0>0\nx>1\n").is_empty());
        // Other designations: no exact counterpart, no reference.
        set(
            &mut s,
            pid,
            &[(
                crate::symbol::POINT_DESIGNATION,
                1,
                Value::Text("23".into()),
            )],
        );
        assert_eq!(refs(&s, pid, &x), "");
        assert_eq!(refs(&s, ml, &x), "");
    }

    #[test]
    fn a_pair_contact_and_its_wired_twin_refer_to_each_other() {
        // EDT-005 acceptance: with Q1 main and contacts 13;14 and 23;24, a pair contact for
        // 13;14 takes the main function's reference to 13;14 over.
        let (mut s, p) = project(&[ML, ML]);
        let q = put(&mut s, p[0], 15, pt(68.0, 200.0), "Q1", true, &[]);
        let c13 = put(
            &mut s,
            p[1],
            4,
            pt(108.0, 200.0),
            "Q1",
            false,
            &["13", "14"],
        );
        let c23 = put(
            &mut s,
            p[1],
            4,
            pt(148.0, 160.0),
            "Q1",
            false,
            &["23", "24"],
        );
        let x = Settings {
            per_line: 4,
            ..Settings::default()
        };
        assert_eq!(refs(&s, q, &x), "/2.2 /2.3");
        let pair = put(&mut s, p[0], 4, pt(88.0, 200.0), "Q1", false, &["13", "14"]);
        set(
            &mut s,
            pair,
            &[(
                function::REPRESENTATION_KEY,
                0,
                Value::Int(Representation::PairCrossReference.code()),
            )],
        );
        assert_eq!(refs(&s, q, &x), "/2.3", "13;14 no longer");
        assert_eq!(
            refs(&s, c13, &x),
            "/1.1",
            "the wired contact: to the pair contact"
        );
        let o = s.doc.get(pair).unwrap();
        let t = targets(
            &s.doc,
            o,
            &Completion::default(),
            &x,
            &PageStructure::default(),
        );
        assert_eq!(t.iter().map(|o| o.id).collect::<Vec<_>>(), vec![c13]);
        assert_eq!(
            refs(&s, c23, &x),
            "/1.1",
            "23;24 still to the main function"
        );
        // EDT-038: the counterpiece of either is the other.
        let c = Completion::default();
        assert_eq!(crate::find::counterpiece(&s.doc, pair, &c), Some(c13));
        assert_eq!(crate::find::counterpiece(&s.doc, c13, &c), Some(pair));
        assert_eq!(crate::find::counterpiece(&s.doc, c23, &c), Some(q));
    }

    #[test]
    fn only_the_first_of_each_representation_type() {
        // EDT-018: "only show first cross-reference of each representation type".
        let (mut s, p) = project(&[ML]);
        let k = put(&mut s, p[0], 1, pt(28.0, 200.0), "K1", true, &["A1", "A2"]);
        put(
            &mut s,
            p[0],
            4,
            pt(108.0, 180.0),
            "K1",
            false,
            &["13", "14"],
        );
        put(
            &mut s,
            p[0],
            4,
            pt(148.0, 160.0),
            "K1",
            false,
            &["23", "24"],
        );
        let mut x = Settings {
            per_line: 4,
            ..Settings::default()
        };
        x.matrix.first_only = true;
        assert_eq!(refs(&s, k, &x), "/1.2");
    }

    #[test]
    fn a_matrix_by_row_or_by_column() {
        // EDT-015: by row with 3 fills 0 1 2 / 3 4 5 / 6, by column 0 3 6 / 1 4 / 2 5.
        let r: Vec<String> = (0..7).map(|k| k.to_string()).collect();
        assert_eq!(layout(&r, 3, false), "0 1 2\n3 4 5\n6");
        assert_eq!(layout(&r, 3, true), "0 3 6\n1 4\n2 5");
    }

    #[test]
    fn a_structure_box_main_placement_and_the_others() {
        // EDT-028: boxes of one DT refer to the one main placement and it to them.
        let (mut s, p) = project(&[ML, ML]);
        let rect = |x: f64| seized_geom::Shape::Rectangle {
            corner: pt(x, 100.0),
            width: 20.0,
            height: 20.0,
            angle: 0.0,
        };
        let (a, ca) = boxes::new_structure_box(p[0], rect(50.0));
        let (b, cb) = boxes::new_structure_box(p[1], rect(130.0));
        s.commit("boxes", vec![ca, cb]).unwrap();
        for id in [a, b] {
            set(
                &mut s,
                id,
                &[(Block::InstallationSite.key(), 0, Value::Text("A1".into()))],
            );
        }
        let x = Settings::default();
        let shown =
            |s: &Session, id| box_text(&s.doc, s.doc.get(id).unwrap(), &x, &Default::default());
        assert_eq!(shown(&s, a), "", "no main placement");
        set(&mut s, a, &[(MAIN_PLACEMENT_KEY, 0, Value::Bool(true))]);
        assert_eq!(shown(&s, a), "/2.3");
        assert_eq!(shown(&s, b), "/1.1");
        // The display must be on for all of them.
        set(
            &mut s,
            b,
            &[(DISPLAY_KEY, 0, Value::Int(Display::Never.code()))],
        );
        assert_eq!(shown(&s, a), "");
        assert_eq!(shown(&s, b), "");
        set(
            &mut s,
            b,
            &[(DISPLAY_KEY, 0, Value::Int(Display::Automatic.code()))],
        );
        assert_eq!(shown(&s, a), "/2.3");
        // Navigation: the counterpiece is the main placement; Go to lists every box.
        let c = Completion::default();
        assert_eq!(crate::find::counterpiece(&s.doc, b, &c), Some(a));
        let list = crate::find::go_to_list(&s.doc, b, crate::find::GoTo::CrossReferenced, &c, &p);
        assert_eq!(list, vec![a, b]);
    }

    #[test]
    fn a_connection_point_inside_its_box_shows_no_reference() {
        // EDT-025 acceptance: a device connection point inside a box (taking the box's DT)
        // shows no cross-reference; outside the box it is referenced.
        let (mut s, p) = project(&[ML, ML]);
        let (b, c) = boxes::new_device_box(
            &s.doc,
            p[0],
            boxes::DEVICE_BOX_KEY,
            seized_geom::Shape::Rectangle {
                corner: pt(100.0, 100.0),
                width: 60.0,
                height: 60.0,
                angle: 0.0,
            },
            &Completion::default(),
        )
        .unwrap();
        s.commit("box", c).unwrap();
        let dt = s.doc.get(b).unwrap().text(Block::Device.key()).to_string();
        set(&mut s, b, &[(function::MAIN_KEY, 0, Value::Bool(true))]);
        let inside = put(&mut s, p[0], 37, pt(128.0, 140.0), &dt, false, &["1"]);
        let outside = put(&mut s, p[1], 37, pt(228.0, 140.0), &dt, false, &["2"]);
        let x = Settings::default();
        assert_eq!(refs(&s, inside, &x), "");
        assert_eq!(
            refs(&s, outside, &x),
            "/1.2",
            "to the box, its main function"
        );
        assert_eq!(
            refs(&s, b, &x),
            "/2.5",
            "the box lists the outside point only"
        );
    }

    /// The cross-references of one page's 50 components in a project of 10,000 functions
    /// (5,000 devices of a coil and a contact). Run with
    /// `cargo test --release -p seized-core -- --ignored --nocapture perf_`.
    #[test]
    #[ignore]
    fn perf_cross_references_10k() {
        let (mut s, p) = project(&[ML; 100]);
        let key = function::DEFINITION_KEY;
        let coil = crate::function_definitions::library()
            .get(
                crate::component::symbol(&s.doc, symbol_starter::NAME, 1)
                    .unwrap()
                    .function
                    .as_deref()
                    .unwrap(),
            )
            .unwrap()
            .key
            .clone();
        let mut changes = Vec::new();
        for (k, page) in p.iter().enumerate() {
            for j in 0..100 {
                let mut o = Object::new(function::CLASS);
                o.parent = Some(*page);
                o.props.insert_raw(key, 0, Value::Text(coil.clone()));
                let dt = format!("K{}", (k * 100 + j) / 2);
                o.props.insert_raw(Block::Device.key(), 0, Value::Text(dt));
                o.props
                    .insert_raw(function::MAIN_KEY, 0, Value::Bool(j % 2 == 0));
                let at = pt(20.0 + (j % 10) as f64 * 40.0, 40.0 + (j / 10) as f64 * 20.0);
                o.props.insert_raw(
                    crate::graphics::GEOMETRY_KEY,
                    0,
                    Value::Shape(seized_geom::Shape::Point { at }),
                );
                changes.push(Change::Insert(o));
            }
        }
        s.commit_system("bulk", changes).unwrap();
        let x = Settings::default();
        let c = Completion::default();
        let st = PageStructure::default();
        let on_page: Vec<&Object> = s.doc.children(p[50]).take(50).collect();
        let t = std::time::Instant::now();
        let n: usize = on_page
            .iter()
            .map(|o| text(&s.doc, o, &c, &x, &st).len())
            .sum();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert!(n > 0, "references computed");
        println!("50 cross-references among 10,000 functions: {ms:.1} ms");
    }
}
