//! Report pages (T5.18, ADR-0067; spec RPT-018…020, RPT-022, RPT-027, RPT-028): report
//! blocks made from resolved records by the report type's page sorting, filled into a form
//! (ADR-0066) and stored as ordinary pages of type Report with generated graphics and texts.
//! Generating, updating and deleting are pure functions returning changes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::form::{Form, NextForm};
use crate::form_fill::{self, Record};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::page::{NewPage, PageName, PageRef, PageStructure, PageType, SubpageStyle};
use crate::props::class;
use crate::value::{Lang, MlText, Value};

pub const BLOCK_CLASS: &str = "report_block";
pub const TYPE_KEY: &str = "report.type";
pub const FORM_KEY: &str = "report.form";
/// Updates use the block's form instead of the settings' (RPT-028).
pub const USE_FORM_KEY: &str = "report.use_form";
/// The structure identifier values the block covers, `block=value` lines; empty: total.
pub const SCOPE_KEY: &str = "report.scope";
/// The start page's name and its structure, as `block=value` lines.
pub const START_KEY: &str = "report.start";
pub const START_STRUCTURE_KEY: &str = "report.start_structure";
/// On a page: a frozen report page, which no update reaches (RPT-033).
pub const FROZEN_PAGE_KEY: &str = "frozen_report_page";
/// A report page's block, by id.
pub const PAGE_BLOCK_KEY: &str = "report_block";
/// Content a report generated (ADR-0067): replaced on update, not edited by hand.
pub const GENERATED_KEY: &str = "report_generated";
/// The form of the records a block holds when they name their own (RPT-028); empty for
/// the report's form.
pub const RECORD_FORM_KEY: &str = "report.record_form";
/// RPT-034: on a block, the project its data come from, by path; empty: its own project.
pub const SOURCE_PROJECT_KEY: &str = "report.source_project";
/// The page property naming it on the block's pages.
pub const PAGE_SOURCE_PROJECT_KEY: &str = "report_source_project";

/// The source project of report block `b` (RPT-034); empty: its own project.
pub fn source_project_of(b: &Object) -> &str {
    b.text(SOURCE_PROJECT_KEY)
}

/// Report changes `changes` with source project `source` (RPT-034) written on the blocks
/// `blocks` they insert and on those blocks' pages; an empty source writes nothing.
pub fn with_source(changes: &mut [Change], blocks: &[ObjectId], source: &str) {
    if source.is_empty() {
        return;
    }
    let ids: Vec<String> = blocks.iter().map(ObjectId::to_string).collect();
    for c in changes {
        let Change::Insert(o) = c else { continue };
        if blocks.contains(&o.id) {
            o.props
                .insert_raw(SOURCE_PROJECT_KEY, 0, Value::Text(source.to_string()));
        } else if o.class == class::PAGE && ids.iter().any(|b| b == o.text(PAGE_BLOCK_KEY)) {
            o.props
                .insert_raw(PAGE_SOURCE_PROJECT_KEY, 0, Value::Text(source.to_string()));
        }
    }
}

/// User setting (EDT-061): a double-click on a report entry edits the object it was read
/// from instead of the placeholder text.
pub const GLOBAL_EDITING_SETTING: &str = "user.reports.global_editing";
/// User setting (RPT-032, EDT-061): opening a report page updates its report first.
pub const UPDATE_ON_OPEN_SETTING: &str = "user.reports.update_on_open";
/// User setting (MAC-025): printing and exporting update the reports first, templates
/// generated as project reports are.
pub const UPDATE_ON_OUTPUT_SETTING: &str = "user.reports.update_on_output";
/// The object a generated text was read from (EDT-036, EDT-061): its id.
pub const SOURCE_KEY: &str = "report_source";
/// On a report page's element: it is one of its form's static graphics (PAGE-039: written as
/// the form's block).
pub const FORM_GRAPHIC_KEY: &str = "report_form_graphic";
/// The project setting holding the output-to-pages settings of every report type.
pub const OUTPUT_SETTING: &str = "project.reports.output";
/// The report's own settings (RPT-024: filter, sorting and page break), on its block.
pub const SETTINGS_KEY: &str = "report.settings";
/// The project setting: what replaces identical texts in successive rows (RPT-021).
pub const IDENTICAL_SETTING: &str = "project.reports.identical_text";
/// Project settings (RPT-021): what terminal and plug diagrams show in a connection's cells
/// instead of its properties, for individual connections and for cable connections; empty
/// shows the properties.
pub const REPLACE_INDIVIDUAL_SETTING: &str = "project.reports.replace_individual_connections";
pub const REPLACE_CABLE_SETTING: &str = "project.reports.replace_cable_connections";
/// Project setting (RPT-021): what a summarized parts list whose form asks for it shows
/// instead of a value bound to a placeholder object with several value sets.
pub const VARIABLE_VALUES_SETTING: &str = "project.reports.variable_values_text";

/// The settings a report is made with (RPT-024, RPT-025, RPT-019), kept on its blocks so
/// updates apply them again.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReportSettings {
    /// Only records whose object passes (RPT-024).
    #[serde(default)]
    pub filter: Option<crate::filter::Filter>,
    /// Properties the records are sorted by, the first the primary key (RPT-025).
    #[serde(default)]
    pub sorting: Vec<String>,
    /// Properties whose change starts a new page (RPT-025).
    #[serde(default)]
    pub page_break: Vec<String>,
    /// Properties whose change restarts the item numbering (RPT-025; the bill of materials'
    /// position numbering, T5.26, applies it).
    #[serde(default)]
    pub numbering_restart: Vec<String>,
    /// A page description typed for the report's pages; none: the form's automatic one
    /// (RPT-019, MD-038).
    #[serde(default)]
    pub description: Option<String>,
    /// Which cable-related parts part reports output (CAB-032).
    #[serde(default)]
    pub cables: CableParts,
    /// Function-related reports (RPT-024): only devices whose object passes, unless devices
    /// are selected manually; and the devices' order, records keeping theirs within one.
    #[serde(default)]
    pub device_filter: Option<crate::filter::Filter>,
    #[serde(default)]
    pub device_sorting: Vec<String>,
    /// Manual selection (RPT-026): only these devices, by name; none selects all.
    #[serde(default)]
    pub selection: Vec<String>,
}

/// Project settings (CAB-032): the cable-related parts new part reports output.
pub const CABLE_PARTS_SETTING: &str = "project.reports.cable_parts";
pub const CABLE_PROJECT_PARTS_SETTING: &str = "project.reports.cable_project_parts";
pub const CONNECTION_PARTS_SETTING: &str = "project.reports.connection_parts";
pub const CABLE_CONNECTION_PARTS_SETTING: &str = "project.reports.cable_connection_parts";

/// Whether report type `t` reports devices (RPT-024: the device level of filters and
/// sorting, RPT-026: manual selection): every type with a resolver but the overviews of
/// pages, suppliers, symbols, forms, plot frames and potentials.
pub fn is_function_related(t: &str) -> bool {
    !matches!(
        t,
        TABLE_OF_CONTENTS
            | MANUFACTURER_SUPPLIER_LIST
            | SYMBOL_OVERVIEW
            | FORMS_DOCUMENTATION
            | PLOT_FRAME_DOCUMENTATION
            | crate::report_connections::POTENTIAL_OVERVIEW
    )
}

/// The forms the project's strip, plug and cable definitions name for report type
/// `report_type` (RPT-028): what generating it needs the project to hold.
pub fn own_forms(doc: &Document, report_type: &str) -> Vec<String> {
    let mut out = crate::report_terminals::own_forms(doc, report_type);
    out.extend(crate::report_connections::own_forms(doc, report_type));
    out
}

/// The devices report `report_type` lists, by name, in its order (RPT-026: what manual
/// selection offers).
pub fn devices(
    ctx: &crate::derived::Context<'_>,
    report_type: &str,
    settings: &RecordSettings,
    form: &Form,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in records(ctx, report_type, settings, form) {
        if !i.record.device.is_empty() && !out.contains(&i.record.device) {
            out.push(i.record.device);
        }
    }
    out
}

/// The cable-related parts a part report outputs (CAB-032). A block made before has all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CableParts {
    /// Parts of cables and shields.
    pub cables: bool,
    /// The cable project parts of the length summation (CAB-031).
    pub project_parts: bool,
    /// Parts of connections outside cables (definition points or unplaced connections).
    pub connections: bool,
    /// Parts of the connections of cables.
    pub cable_connections: bool,
}

impl Default for CableParts {
    fn default() -> Self {
        CableParts {
            cables: true,
            project_parts: true,
            connections: true,
            cable_connections: true,
        }
    }
}

impl CableParts {
    /// The project's defaults for a new report.
    pub fn from_settings(s: &crate::settings::Settings) -> CableParts {
        CableParts {
            cables: s.bool(CABLE_PARTS_SETTING),
            project_parts: s.bool(CABLE_PROJECT_PARTS_SETTING),
            connections: s.bool(CONNECTION_PARTS_SETTING),
            cable_connections: s.bool(CABLE_CONNECTION_PARTS_SETTING),
        }
    }
}

impl ReportSettings {
    fn to_text(&self) -> String {
        serde_json::to_string(self).expect("report settings serialize")
    }

    /// The settings stored on block `b`; defaults for an older block.
    pub fn of_block(b: &Object) -> ReportSettings {
        serde_json::from_str(b.text(SETTINGS_KEY)).unwrap_or_default()
    }
}

/// The value of property `key` for record `r`: from the first of its objects that has it.
fn record_value(r: &Record<'_>, key: &str, fmt: &crate::value::DisplayFormat) -> String {
    r.objects
        .values()
        .flatten()
        .find_map(|o| trade_name(o, key).or_else(|| o.get(key).map(|v| v.display(fmt))))
        .unwrap_or_default()
}

/// FLU-038: a function's or connection's trade as reports filter and sort it: by name, and
/// derived when none is stored.
fn trade_name(o: &Object, key: &str) -> Option<String> {
    use crate::format::Choice;
    if key != crate::trade::KEY {
        return None;
    }
    let t = if o.class == crate::function::CLASS {
        crate::trade::of(o)
    } else if o.class == crate::connection::CLASS {
        crate::fluid_line::trade_of(o)
    } else {
        return None;
    };
    Some(t.name().to_string())
}

/// One object holding the properties of all of record `r`'s objects, the record's own first
/// (a property of the record wins over one of its part): what a filter on the report's
/// records tests, so its criteria may name any of them (RPT-024).
fn merged(r: &Record<'_>) -> Object {
    let mut out = Object::new("record");
    let own = r.objects.get("record").into_iter().flatten();
    let others = r
        .objects
        .iter()
        .filter(|(k, _)| k.as_str() != "record")
        .flat_map(|(_, v)| v);
    for o in own.chain(others) {
        if let Some(t) = trade_name(o, crate::trade::KEY)
            && out.props.get(crate::trade::KEY, 0).is_none()
        {
            out.props.insert_raw(crate::trade::KEY, 0, Value::Text(t));
        }
        for (key, slot, value) in o.props.iter() {
            if out.props.get(key, slot).is_none() {
                out.props.insert_raw(key, slot, value.clone());
            }
        }
    }
    out
}

/// `items` filtered, sorted and given their page-break values by `s` (RPT-024, RPT-025).
/// The filter tests each record's own object; sorting is stable and natural, so records
/// equal in every key keep the report type's order.
pub(crate) fn apply_settings<'a>(
    mut items: Vec<Item<'a>>,
    s: &ReportSettings,
    fmt: &crate::value::DisplayFormat,
) -> Vec<Item<'a>> {
    // RPT-026, RPT-024: the devices selected, else those passing the device filter.
    if !s.selection.is_empty() {
        items.retain(|i| s.selection.contains(&i.record.device));
    } else if let Some(f) = &s.device_filter {
        items.retain(|i| i.record.header.is_some_and(|h| f.matches(h, fmt)));
    }
    if let Some(f) = &s.filter {
        items.retain(|i| f.matches(&merged(&i.record), fmt));
    }
    if !s.sorting.is_empty() || !s.device_sorting.is_empty() {
        let header_value = |r: &Record<'_>, k: &str| {
            r.header
                .and_then(|h| h.get(k))
                .map(|v| v.display(fmt))
                .unwrap_or_default()
        };
        let mut keyed: Vec<(Vec<String>, Item<'a>)> = items
            .into_iter()
            .map(|i| {
                let keys = s
                    .device_sorting
                    .iter()
                    .map(|k| header_value(&i.record, k))
                    .chain(s.sorting.iter().map(|k| record_value(&i.record, k, fmt)))
                    .collect();
                (keys, i)
            })
            .collect();
        keyed.sort_by(|(a, _), (b, _)| {
            a.iter()
                .zip(b)
                .map(|(x, y)| crate::page::NaturalKey::new(x).cmp(&crate::page::NaturalKey::new(y)))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        items = keyed.into_iter().map(|(_, i)| i).collect();
    }
    // The report type's own breaks (FDEF-051: male and female pins) come first.
    for i in &mut items {
        let scheme = s
            .page_break
            .iter()
            .map(|k| record_value(&i.record, k, fmt))
            .collect::<Vec<_>>()
            .join("\u{1}");
        i.record.page_break = format!("{}\u{2}{scheme}", i.record.page_break);
    }
    items
}

/// The report types with a resolver, by form type key.
pub const PARTS_LIST: &str = "parts_list";
pub const SUMMARIZED_PARTS_LIST: &str = "summarized_parts_list";
pub const TABLE_OF_CONTENTS: &str = "table_of_contents";
pub const MANUFACTURER_SUPPLIER_LIST: &str = "manufacturer_supplier_list";
pub const DEVICE_TAG_LIST: &str = "device_tag_list";
pub const SYMBOL_OVERVIEW: &str = "symbol_overview";
pub const FORMS_DOCUMENTATION: &str = "forms_documentation";
pub const PLOT_FRAME_DOCUMENTATION: &str = "plot_frame_documentation";

pub const ASSEMBLY_MODULE_OVERVIEW: &str = "assembly_module_overview";
/// The placeholder object overview (MAC-023).
pub const PLACEHOLDER_OVERVIEW: &str = "placeholder_object_overview";
/// The project options overview (MAC-031).
pub const PROJECT_OPTIONS_OVERVIEW: &str = "project_options_overview";
/// The revision overview (PDAT-056, RPT-016).
pub const REVISION_OVERVIEW: &str = "revision_overview";

/// Project settings (PART-025): how deep assemblies and modules set "from settings" break up
/// in parts lists and summarized parts lists; 0 keeps them whole.
pub const BREAK_UP_PARTS_LIST_SETTING: &str = "project.parts.break_up_in_parts_list";
pub const BREAK_UP_SUMMARIZED_SETTING: &str = "project.parts.break_up_in_summarized_parts_list";

/// The connection properties a cable chart compares with the project's defaults and merges
/// columns by (MD-032).
pub const CHART_KEYS: [&str; 4] = [
    crate::connection_data::CROSS_SECTION_KEY,
    crate::connection_data::CROSS_SECTION_UNIT_KEY,
    crate::connection_data::COLOR_KEY,
    crate::connection_data::REMARK_KEY,
];

/// Project settings (RPT-021): strips with fewer terminals and plugs with fewer male pins
/// are left out of their reports; 0 restricts nothing.
pub const MIN_TERMINALS_SETTING: &str = "project.reports.restrict_terminal_strips";
pub const MIN_MALE_PINS_SETTING: &str = "project.reports.restrict_plugs";
pub const MIN_CABLE_CONNECTIONS_SETTING: &str = "project.reports.restrict_cables";
pub const CONNECTION_ENDS_SETTING: &str = "project.reports.cable_connection_ends_from_connections";

/// The project's settings for what report records hold (parts, cables, the strips and
/// plugs reported).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecordSettings {
    /// DEV-060: a device's parts by their position, gaps included.
    pub by_position: bool,
    /// PART-025: the project's break-up layer for the parts list and the summarized one.
    pub break_up: Option<crate::part_structure::Setting>,
    pub break_up_summarized: Option<crate::part_structure::Setting>,
    /// CAB-032: the report's own choice, from its settings.
    pub cables: CableParts,
    /// CON-043: PE terminals with rail contact are joined by generated jumpers.
    pub pe_rail: bool,
    /// MD-032: the project's connection defaults a cable chart compares individual
    /// connections with (cross-section, its unit, colour/number, remark).
    pub connection_defaults: Vec<(&'static str, Value)>,
    /// MD-032: with a replacement character for individual connections, the colour joins
    /// the header values a chart column is merged by.
    pub individual_replaced: bool,
    /// RPT-021: the fewest terminals a reported strip has, and male pins a reported plug.
    pub min_terminals: usize,
    pub min_male_pins: usize,
    /// PDAT-029: the part categories part reports include.
    pub include: crate::bom::Include,
    /// RPT-021: the fewest connections a reported cable has.
    pub min_cable_connections: usize,
    /// RPT-021: cable diagrams show each connection's own ends, not its ends in the
    /// cable's direction.
    pub connection_ends: bool,
}

impl RecordSettings {
    pub fn from_settings(s: &crate::settings::Settings) -> RecordSettings {
        let layer = |key: &str| {
            let level = s.int(key);
            Some(if level > 0 {
                crate::part_structure::Setting::Yes(u32::try_from(level).unwrap_or(1))
            } else {
                crate::part_structure::Setting::No
            })
        };
        RecordSettings {
            by_position: s.bool(crate::function::PARTS_BY_POSITION_SETTING),
            break_up: layer(BREAK_UP_PARTS_LIST_SETTING),
            break_up_summarized: layer(BREAK_UP_SUMMARIZED_SETTING),
            cables: CableParts::default(),
            pe_rail: crate::jumper::options(s).0,
            connection_defaults: crate::connection_data::Defaults::from_settings(s)
                .values
                .into_iter()
                .filter(|(k, _)| CHART_KEYS.contains(k))
                .collect(),
            individual_replaced: !s.text(REPLACE_INDIVIDUAL_SETTING).is_empty(),
            min_terminals: usize::try_from(s.int(MIN_TERMINALS_SETTING)).unwrap_or(0),
            min_male_pins: usize::try_from(s.int(MIN_MALE_PINS_SETTING)).unwrap_or(0),
            min_cable_connections: usize::try_from(s.int(MIN_CABLE_CONNECTIONS_SETTING))
                .unwrap_or(0),
            connection_ends: s.bool(CONNECTION_ENDS_SETTING),
            include: crate::bom::Include::from_settings(s),
        }
    }
}

/// Project setting (RPT-020): the report types in the order project reports generate
/// them, one per line; types it does not name follow in [`RESOLVED_TYPES`] order.
pub const TYPE_ORDER_SETTING: &str = "project.reports.type_order";

/// The report types in generation order (RPT-020): the project's order, the others after
/// it, the table of contents always last.
pub fn type_order(settings: &crate::settings::Settings) -> Vec<String> {
    let text = settings.text(TYPE_ORDER_SETTING);
    let mut out: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|t| RESOLVED_TYPES.contains(t) && *t != TABLE_OF_CONTENTS)
        .map(str::to_string)
        .collect();
    out.dedup();
    for t in RESOLVED_TYPES {
        if !out.iter().any(|x| x == t) && t != TABLE_OF_CONTENTS {
            out.push(t.to_string());
        }
    }
    out.push(TABLE_OF_CONTENTS.to_string());
    out
}

/// The order with `report_type` moved one place earlier (`up`) or later, the table of
/// contents staying last (RPT-020).
pub fn moved(order: &[String], report_type: &str, up: bool) -> Vec<String> {
    let mut v = order.to_vec();
    let Some(k) = v.iter().position(|t| t == report_type) else {
        return v;
    };
    let last = v.len().saturating_sub(2);
    if report_type == TABLE_OF_CONTENTS || (up && k == 0) || (!up && k >= last) {
        return v;
    }
    v.swap(k, if up { k - 1 } else { k + 1 });
    v
}

/// Every report type with a resolver (ADR-0067), the table of contents last: generating
/// all reports makes it after the pages it lists (RPT-020).
pub const RESOLVED_TYPES: [&str; 44] = [
    PARTS_LIST,
    SUMMARIZED_PARTS_LIST,
    ASSEMBLY_MODULE_OVERVIEW,
    crate::report_panel::ENCLOSURE_LEGEND,
    crate::drilling_view::CUT_OUT_LEGEND,
    crate::mounting_list::MOUNTING_LIST,
    crate::report_terminals::TERMINAL_DIAGRAM,
    crate::report_terminals::TERMINAL_CONNECTION_DIAGRAM,
    crate::report_terminals::TERMINAL_LINE_UP_DIAGRAM,
    crate::report_terminals::TERMINAL_STRIP_OVERVIEW,
    crate::report_terminals::PLUG_DIAGRAM,
    crate::report_terminals::PIN_CONNECTION_DIAGRAM,
    crate::report_terminals::PLUG_OVERVIEW,
    crate::report_connections::CONNECTION_LIST,
    crate::report_connections::DEVICE_CONNECTION_DIAGRAM,
    crate::report_connections::CABLE_DIAGRAM,
    crate::report_connections::CABLE_OVERVIEW,
    crate::report_connections::CABLE_CONNECTION_DIAGRAM,
    crate::report_connections::CABLE_ASSIGNMENT_DIAGRAM,
    crate::report_connections::POTENTIAL_OVERVIEW,
    crate::report_plc::PLC_DIAGRAM,
    crate::report_plc::PLC_CARD_OVERVIEW,
    crate::report_plc::PLC_ADDRESS_OVERVIEW,
    crate::report_topology::ROUTED,
    crate::report_topology::PATH_DIAGRAM,
    crate::report_topology::PATH_LIST,
    crate::report_preplanning::STRUCTURE_OVERVIEW,
    crate::report_preplanning::STRUCTURE_PLAN,
    crate::report_preplanning::PLANNING_OVERVIEW,
    crate::report_preplanning::PLANNING_PLAN,
    crate::report_preplanning::TEMPLATE_OVERVIEW,
    crate::report_preplanning::TEMPLATE_PLAN,
    crate::report_preplanning::PIPE_CLASS_OVERVIEW,
    crate::report_preplanning::SUBSTANCE_OVERVIEW,
    crate::sequence::FUNCTIONAL_DIAGRAM,
    MANUFACTURER_SUPPLIER_LIST,
    DEVICE_TAG_LIST,
    SYMBOL_OVERVIEW,
    PLACEHOLDER_OVERVIEW,
    PROJECT_OPTIONS_OVERVIEW,
    REVISION_OVERVIEW,
    FORMS_DOCUMENTATION,
    PLOT_FRAME_DOCUMENTATION,
    TABLE_OF_CONTENTS,
];

/// How a report type's pages are split into blocks (RPT-018).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Sorting {
    /// One block for the whole project (alone, or besides the identifier blocks).
    #[serde(default)]
    pub total: bool,
    /// One block per combination of these identifier blocks.
    #[serde(default)]
    pub blocks: Vec<String>,
    /// How much of each identifier block's value counts, by block key (RPT-018: full, main
    /// identifier or sub-identifier); full when not named.
    #[serde(default)]
    pub depths: BTreeMap<String, Depth>,
    /// The identifiers of the page a record lies on count, not its device's (RPT-018 "use
    /// placement").
    #[serde(default)]
    pub use_placement: bool,
    /// The identifiers of a record's source and target count, so a cable or connection
    /// whose ends differ sorts under each (RPT-018 "use source/target").
    #[serde(default)]
    pub use_source_target: bool,
    /// One block per output group (RPT-018); it combines with nothing else.
    #[serde(default)]
    pub output_group: bool,
    /// One block per object documented (RPT-018, PRJ-029: documents belong to objects):
    /// its pages take the object (the record's device) as their object identifier, and of
    /// the start page's structure only the document type.
    #[serde(default)]
    pub object_identifier: bool,
}

/// How much of an identifier value sorts (RPT-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Depth {
    #[default]
    Full,
    /// Up to the first `.`: `A1` of `A1.B2.C3`.
    Main,
    /// Up to the second `.`: `A1.B2` of `A1.B2.C3`.
    Sub,
}

impl Depth {
    pub fn cut(self, value: &str) -> String {
        let keep = match self {
            Depth::Full => return value.to_string(),
            Depth::Main => 1,
            Depth::Sub => 2,
        };
        value.split('.').take(keep).collect::<Vec<_>>().join(".")
    }
}

/// The project setting: the increment of the start page from the second output group on
/// (RPT-021).
pub const GROUP_OFFSET_SETTING: &str = "project.reports.output_group_offset";
/// On a block of an output group report: its output group.
pub const OUTPUT_GROUP_KEY: &str = "report.output_group";
/// The function property naming a function's output group.
pub const OUTPUT_GROUP_PROPERTY: &str = "output_group";

/// The output-to-pages settings of a report type (RPT-020, MD-011).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    #[serde(default)]
    pub form: String,
    #[serde(default)]
    pub sorting: Sorting,
    /// A [`SubpageStyle`] key: none, lower, upper or number.
    #[serde(default = "no_subpage")]
    pub subpage: String,
    /// The first page of a block is a subpage too.
    #[serde(default)]
    pub from_first: bool,
    /// Pages left free after the last used page, and rounding the start up to a multiple.
    #[serde(default)]
    pub blank: u32,
    #[serde(default)]
    pub round: u32,
    /// The partial-output form (RPT-020): blocks of one structure scope use it, a total
    /// output the main form; only for [`PARTIAL_FORM_TYPES`].
    #[serde(default)]
    pub partial_form: String,
    /// Combine (RPT-020): the rows of several devices share a page; off, each device starts
    /// a page of its own.
    #[serde(default = "yes")]
    pub combine: bool,
    /// Minimum rows on a page (RPT-020): combined, a device starts on the next column or
    /// page unless this many of its rows (or all, when fewer) still fit; 0 asks nothing.
    #[serde(default)]
    pub min_rows: u32,
    /// Hide structure identifier if identical (RPT-020): what full DTs on the report leave
    /// out.
    #[serde(default)]
    pub hide_identical: HideIdentical,
    /// Synchronize (RPT-020, MD-002): the form's project copy is updated from the pool when
    /// the project is opened with master data synchronization on.
    #[serde(default)]
    pub synchronize: bool,
}

/// What full DTs on report pages are written against (RPT-020: hide structure identifier
/// if identical): the identifiers equal to it are left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HideIdentical {
    #[default]
    No,
    /// The report page's identifiers.
    Page,
    /// The row's header object's (function-related reports: its device).
    Header,
    /// The page's, header data included.
    All,
}

impl HideIdentical {
    pub const ALL: [HideIdentical; 4] = [
        HideIdentical::No,
        HideIdentical::Page,
        HideIdentical::Header,
        HideIdentical::All,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HideIdentical::No => "No",
            HideIdentical::Page => "Check against page",
            HideIdentical::Header => "Check against header object",
            HideIdentical::All => "Check all against page",
        }
    }
}

fn yes() -> bool {
    true
}

/// The report types with a partial-output form (RPT-020).
pub const PARTIAL_FORM_TYPES: [&str; 2] = [TABLE_OF_CONTENTS, "cable_overview"];

impl Output {
    /// The form a block of `report_type` over `scope` uses (RPT-020): the partial-output
    /// form for a block of one scope when the type has one and it is set, else the main
    /// form.
    pub fn form_for(&self, report_type: &str, scope: &[(Block, String)]) -> &str {
        if !scope.is_empty()
            && !self.partial_form.is_empty()
            && PARTIAL_FORM_TYPES.contains(&report_type)
        {
            &self.partial_form
        } else {
            &self.form
        }
    }
}

/// The scope a report block covers (its structure identifiers; empty for a total output).
pub fn scope_of(b: &Object) -> Vec<(Block, String)> {
    parse_lines(b.text(SCOPE_KEY))
}

/// The start page structure report block `b` was generated with.
pub fn start_structure_of(b: &Object) -> Vec<(Block, String)> {
    parse_lines(b.text(START_STRUCTURE_KEY))
}

fn no_subpage() -> String {
    "none".into()
}

impl Default for Output {
    fn default() -> Self {
        Output {
            form: String::new(),
            sorting: Sorting {
                total: true,
                ..Default::default()
            },
            subpage: no_subpage(),
            from_first: false,
            blank: 0,
            round: 0,
            partial_form: String::new(),
            combine: true,
            min_rows: 0,
            hide_identical: HideIdentical::No,
            synchronize: false,
        }
    }
}

/// The output settings of every report type, from the project setting.
pub fn outputs(settings: &crate::settings::Settings) -> BTreeMap<String, Output> {
    serde_json::from_str(&settings.text(OUTPUT_SETTING)).unwrap_or_default()
}

/// The output settings of `report_type` (defaults when none are set).
pub fn output(settings: &crate::settings::Settings, report_type: &str) -> Output {
    outputs(settings).remove(report_type).unwrap_or_default()
}

/// The setting's value with `report_type`'s output replaced.
pub fn with_output(settings: &crate::settings::Settings, report_type: &str, o: Output) -> Value {
    let mut all = outputs(settings);
    all.insert(report_type.into(), o);
    Value::Text(serde_json::to_string(&all).expect("output settings serialize"))
}

/// A resolved record with the structure identifiers it sorts under.
pub struct Item<'a> {
    pub record: Record<'a>,
    pub identifiers: Vec<(Block, String)>,
    /// The identifiers of the page the record lies on (RPT-018 "use placement").
    pub placement: Vec<(Block, String)>,
    /// Its output group (RPT-018).
    pub output_group: String,
    /// The identifiers of its source and target, for the cable and connection reports that
    /// can sort by them (RPT-018 "use source/target"); empty: the record's own.
    pub ends: Vec<Scope>,
}

/// The identifiers and output group of a record whose object is `o`: the object's own, and
/// its page's.
pub(crate) fn sorting_of(doc: &Document, o: &Object) -> (Scope, Scope, String) {
    let own = crate::device_tag::blocks_of(o)
        .into_iter()
        .filter(|(b, _)| *b != Block::Device)
        .collect();
    let placement = o
        .parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == class::PAGE)
        .map(|p| {
            crate::identifier::PAGE_BLOCKS
                .iter()
                .map(|b| (*b, p.text(b.key()).to_string()))
                .collect()
        })
        .unwrap_or_default();
    (own, placement, o.text(OUTPUT_GROUP_PROPERTY).to_string())
}

/// The records of `report_type` (ADR-0067: the only type-specific part); those of objects
/// that switched-off project options hold are left out (ADR-0089, MAC-026).
pub fn records<'a>(
    ctx: &crate::derived::Context<'a>,
    report_type: &str,
    settings: &RecordSettings,
    form: &Form,
) -> Vec<Item<'a>> {
    let mut items = records_of(ctx, report_type, settings, form);
    let hidden = crate::options::Hidden::of(ctx.doc);
    if !hidden.is_empty() {
        // The record's own object decides: a record of a hidden function or part goes; one
        // that merely shows a hidden object (the options overview's sections) stays.
        items.retain(|i| {
            !i.record
                .objects
                .get("record")
                .into_iter()
                .flatten()
                .any(|o| hidden.hides(ctx.doc, o))
        });
    }
    crate::report_preplanning::add_linked(ctx, report_type, &mut items);
    items
}

fn records_of<'a>(
    ctx: &crate::derived::Context<'a>,
    report_type: &str,
    settings: &RecordSettings,
    form: &Form,
) -> Vec<Item<'a>> {
    let (doc, c) = (ctx.doc, &ctx.completion);
    let break_up = |key: usize, layer| BreakUp {
        key: crate::part_structure::BREAK_UP_KEYS[key],
        layer,
    };
    match report_type {
        PARTS_LIST => parts_list(
            doc,
            c,
            &break_up(0, settings.break_up),
            &settings.cables,
            &settings.include,
        ),
        SUMMARIZED_PARTS_LIST => summarized_parts_list(
            doc,
            c,
            &break_up(1, settings.break_up_summarized),
            &settings.cables,
            &settings.include,
        ),
        ASSEMBLY_MODULE_OVERVIEW => assembly_module_overview(doc, c),
        TABLE_OF_CONTENTS => table_of_contents(doc, &ctx.pages),
        MANUFACTURER_SUPPLIER_LIST => manufacturers(doc),
        DEVICE_TAG_LIST => device_tag_list(doc, c, settings.by_position),
        SYMBOL_OVERVIEW => symbol_overview(doc),
        PROJECT_OPTIONS_OVERVIEW => project_options_overview(doc),
        REVISION_OVERVIEW => revision_overview(doc, &ctx.pages, form.deleted_pages),
        PLACEHOLDER_OVERVIEW => {
            let pages: Vec<ObjectId> = crate::page::pages(doc, &ctx.pages)
                .into_iter()
                .map(|p| p.id())
                .collect();
            placeholder_overview(doc, &pages)
        }
        FORMS_DOCUMENTATION => forms_documentation(doc),
        crate::report_panel::ENCLOSURE_LEGEND => {
            crate::report_panel::records(doc, c, &break_up(0, settings.break_up))
        }
        crate::drilling_view::CUT_OUT_LEGEND => crate::drilling_view::records(doc),
        crate::mounting_list::MOUNTING_LIST => crate::mounting_list::records(doc, c),
        PLOT_FRAME_DOCUMENTATION => plot_frame_documentation(doc),
        // T5.22: terminal and plug reports.
        t => crate::report_terminals::records(doc, c, t, form, settings)
            .or_else(|| crate::report_connections::records(ctx, t, settings, form))
            .or_else(|| crate::report_plc::records(ctx, t))
            .or_else(|| crate::report_topology::records(ctx, t))
            .or_else(|| crate::report_preplanning::records(ctx, t))
            .or_else(|| crate::sequence::records(ctx, t))
            .unwrap_or_default(),
    }
}

/// An item of `record` with its other elements and no identifiers to sort by.
pub(crate) fn plain<'a>(record: Record<'a>) -> Item<'a> {
    Item {
        record,
        identifiers: Vec::new(),
        placement: Vec::new(),
        output_group: String::new(),
        ends: Vec::new(),
    }
}

/// The summarized parts list (RPT-016): the parts list's records by part number, one group
/// per part. The form adds them up into one line per part by combining in a line by the
/// part number and adding up the quantity (MD-051).
pub fn summarized_parts_list<'a>(
    doc: &'a Document,
    c: &crate::device_tag::Completion,
    break_up: &BreakUp,
    cables: &CableParts,
    include: &crate::bom::Include,
) -> Vec<Item<'a>> {
    let mut items = parts_list(doc, c, break_up, cables, include);
    let number = |i: &Item<'_>| {
        i.record
            .objects
            .get("part")
            .and_then(|v| v.first())
            .map(|p| p.text(crate::parts::NUMBER_KEY).to_string())
            .unwrap_or_default()
    };
    items.sort_by(|a, b| {
        crate::page::NaturalKey::new(&number(a)).cmp(&crate::page::NaturalKey::new(&number(b)))
    });
    for i in &mut items {
        i.record.group = number(i);
        // MD-031: the part reference again, for the summary placeholders.
        if let Some(r) = i.record.objects.get("part_reference").cloned() {
            i.record
                .objects
                .insert(crate::cable_parts::SUMMARY_ELEMENT.into(), r);
        }
    }
    items
}

/// The table of contents (RPT-016): every page in page order, report pages included; its
/// record is the page, with the project.
fn table_of_contents<'a>(doc: &'a Document, st: &PageStructure) -> Vec<Item<'a>> {
    let project = doc.of_class(class::PROJECT).next();
    crate::page::pages(doc, st)
        .into_iter()
        .map(|p| {
            let mut record = Record::with("page", p.0);
            record.objects.insert("record".into(), vec![p.0]);
            if let Some(pr) = project {
                record.objects.insert("project".into(), vec![pr]);
            }
            record.name = p.name().to_string();
            let identifiers: Vec<(Block, String)> = crate::identifier::PAGE_BLOCKS
                .iter()
                .map(|b| (*b, p.0.text(b.key()).to_string()))
                .collect();
            record.group = identifiers
                .iter()
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>()
                .join("\u{1}");
            Item {
                record,
                placement: identifiers.clone(),
                identifiers,
                output_group: String::new(),
                ends: Vec::new(),
            }
        })
        .collect()
}

/// The assembly/module overview (RPT-016): for each part reference to an assembly or module,
/// one record per position, with the assembly (header) and its reference; by device tag
/// and row. Assemblies held by planning objects (PRE-035 hook-ups) are one block per
/// assembly, however many objects use it, each block its own page.
fn assembly_module_overview<'a>(
    doc: &'a Document,
    c: &crate::device_tag::Completion,
) -> Vec<Item<'a>> {
    let mut out: Vec<(String, i64, Item<'a>)> = Vec::new();
    let mut hook_ups: Vec<ObjectId> = Vec::new();
    for r in doc.of_class(crate::part_reference::CLASS) {
        let Some(f) = r.parent.and_then(|p| doc.get(p)) else {
            continue;
        };
        let Some(assembly) = crate::part_reference::stored(
            doc,
            r.text(crate::part_reference::NUMBER_KEY),
            r.text(crate::part_reference::VARIANT_KEY),
        )
        .filter(|p| crate::part_structure::has_positions(p)) else {
            continue;
        };
        if f.class == crate::segment_template::CLASS {
            continue;
        }
        let segment = f.class == crate::segments::CLASS;
        if segment {
            if hook_ups.contains(&assembly.id) {
                continue;
            }
            hook_ups.push(assembly.id);
        }
        let dt = if segment {
            assembly.text(crate::parts::NUMBER_KEY).to_string()
        } else {
            crate::device_tag::shown(doc, f, c)
        };
        let row = if segment {
            0
        } else {
            r.get(crate::part_reference::POSITION_KEY)
                .and_then(Value::as_int)
                .unwrap_or(0)
        };
        for (position, part) in crate::part_structure::components(doc, assembly) {
            let mut record = Record::with("record", position);
            record.objects.insert("part".into(), vec![part]);
            record
                .objects
                .insert("part_header_object".into(), vec![assembly]);
            record.objects.insert("part_reference".into(), vec![r]);
            record
                .objects
                .insert("part_reference_header_object".into(), vec![r]);
            record.name = assembly.text(crate::parts::NUMBER_KEY).to_string();
            record.group = format!("{dt}\u{1}{row}");
            record.device = dt.clone();
            record.header = Some(assembly);
            if segment {
                record.page_break.clone_from(&dt);
            }
            let (identifiers, placement, output_group) = sorting_of(doc, f);
            out.push((
                dt.clone(),
                row,
                Item {
                    record,
                    identifiers,
                    placement,
                    output_group,
                    ends: Vec::new(),
                },
            ));
        }
    }
    // Stable: positions keep their order within one reference.
    out.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    out.into_iter().map(|(_, _, i)| i).collect()
}

/// The manufacturer/supplier list (RPT-016): each manufacturer or supplier the project's
/// parts name, by short name; its record is the first part naming it, its address the
/// project's copy when it has one.
fn manufacturers<'a>(doc: &'a Document) -> Vec<Item<'a>> {
    let mut seen: BTreeMap<String, (&'a Object, Option<&'a Object>)> = BTreeMap::new();
    for p in crate::parts::parts(doc) {
        for key in [crate::parts::MANUFACTURER_KEY, crate::parts::SUPPLIER_KEY] {
            let short = p.text(key).trim();
            if !short.is_empty() && !seen.contains_key(short) {
                seen.insert(short.to_string(), (p, crate::parts::address(doc, short)));
            }
        }
    }
    seen.into_iter()
        .map(|(short, (part, address))| {
            let mut record = Record::with("record", part);
            if let Some(a) = address {
                record
                    .objects
                    .insert("manufacturer_supplier".into(), vec![a]);
            }
            record.name = short.clone();
            record.group = short;
            plain(record)
        })
        .collect()
}

/// The device tag list (RPT-016): one row per device, its main function (else its first),
/// by device tag. Its part references and their parts are indexed elements: one after the
/// other, or by their position with `by_position` (DEV-060).
fn device_tag_list<'a>(
    doc: &'a Document,
    c: &crate::device_tag::Completion,
    by_position: bool,
) -> Vec<Item<'a>> {
    crate::function::devices(doc, c)
        .into_iter()
        .filter_map(|d| {
            let f = doc.get(d.main.or_else(|| d.functions.first().copied())?)?;
            let mut record = Record::with("record", f);
            // RPT-035: every function of the device, the main one first, so a complex
            // device's inner circuitry (a macro's functions with their connection point
            // properties) is reported, each entry jumping to its placement.
            let mut functions: Vec<&Object> = vec![f];
            functions.extend(
                d.functions
                    .iter()
                    .filter(|id| **id != f.id)
                    .filter_map(|id| doc.get(*id)),
            );
            crate::xref::graphic_order(
                doc,
                &crate::page::PageStructure::default(),
                &mut functions[1..],
            );
            record.objects.insert("function".into(), functions);
            // FUN-021: the functions of the device group's other device.
            let further: Vec<&Object> = crate::groups::device_group_of(doc, f.id)
                .map(|g| crate::groups::device_group_functions(doc, g))
                .unwrap_or_default()
                .into_iter()
                .filter(|id| !d.functions.contains(id))
                .filter_map(|id| doc.get(id))
                .collect();
            if !further.is_empty() {
                record
                    .objects
                    .insert("device_group_further_functions".into(), further);
            }
            record.objects.insert("device_tag".into(), vec![f]);
            let (refs, parts) = parts_of(doc, f);
            let position = |r: &Object| {
                r.get(crate::part_reference::POSITION_KEY)
                    .and_then(Value::as_int)
                    .unwrap_or(0)
            };
            if by_position {
                record.positions.insert(
                    "part_reference".into(),
                    refs.iter().map(|r| position(r)).collect(),
                );
                record.positions.insert(
                    "part".into(),
                    parts.iter().map(|(r, _)| position(r)).collect(),
                );
            }
            record.objects.insert("part_reference".into(), refs);
            record
                .objects
                .insert("part".into(), parts.iter().map(|(_, p)| *p).collect());
            let dt = crate::device_tag::shown(doc, f, c);
            record.name = dt.clone();
            record.device = dt.clone();
            record.group = dt;
            record.header = Some(f);
            let (identifiers, placement, output_group) = sorting_of(doc, f);
            Some(Item {
                record,
                identifiers,
                placement,
                output_group,
                ends: Vec::new(),
            })
        })
        .collect()
}

/// The part references of function `f` by position, and the parts the project holds for
/// them, each with its reference: a part it lacks leaves a gap only when output by position
/// (DEV-060).
pub(crate) type PartsOf<'a> = (Vec<&'a Object>, Vec<(&'a Object, &'a Object)>);

pub(crate) fn parts_of<'a>(doc: &'a Document, f: &Object) -> PartsOf<'a> {
    let refs = crate::part_reference::references(doc, f.id);
    let parts = refs
        .iter()
        .filter_map(|r| {
            crate::part_reference::stored(
                doc,
                r.text(crate::part_reference::NUMBER_KEY),
                r.text(crate::part_reference::VARIANT_KEY),
            )
            .map(|p| (*r, p))
        })
        .collect();
    (refs, parts)
}

/// The symbol overview (RPT-016): each symbol of the project's libraries, by library and
/// number, with its library.
fn symbol_overview<'a>(doc: &'a Document) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for lib in crate::project_symbols::libraries(doc) {
        let Some(l) = doc.get(lib.id) else { continue };
        let mut symbols: Vec<&Object> = doc
            .children(lib.id)
            .filter(|o| o.class == crate::project_symbols::SYMBOL_CLASS)
            .collect();
        symbols.sort_by_key(|o| {
            o.get(crate::project_symbols::NUMBER_KEY)
                .and_then(Value::as_int)
                .unwrap_or(0)
        });
        for s in symbols {
            let mut record = Record::with("record", s);
            record.objects.insert("symbol".into(), vec![s]);
            record.objects.insert("symbol_library".into(), vec![l]);
            record.group = lib.name.clone();
            record.header = Some(l);
            record.name = s.text(crate::project_symbols::SYMBOL_NAME_KEY).to_string();
            out.push(plain(record));
        }
    }
    out
}

/// The placeholder object overview (MAC-023): each placeholder object of the project with
/// its page (its placement), in page order, by name; its name, description and last
/// selected value set are its own properties.
fn placeholder_overview<'a>(doc: &'a Document, pages: &[ObjectId]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for page in pages {
        let Some(p) = doc.get(*page) else { continue };
        let mut on_page: Vec<&Object> = doc
            .children(*page)
            .filter(|o| crate::placeholder::is(o))
            .collect();
        on_page.sort_by(|a, b| {
            crate::page::NaturalKey::new(a.text(crate::placeholder::NAME_KEY)).cmp(
                &crate::page::NaturalKey::new(b.text(crate::placeholder::NAME_KEY)),
            )
        });
        for o in on_page {
            let mut record = Record::with("record", o);
            record.objects.insert("placeholder_object".into(), vec![o]);
            record.objects.insert("page".into(), vec![p]);
            record.name = o.text(crate::placeholder::NAME_KEY).to_string();
            record.group = record.name.clone();
            out.push(plain(record));
        }
    }
    out
}

/// The revision overview (PDAT-056): each completion of each page, pages in page order and
/// their completions in order; the record's slot is the completion's, so its revision index,
/// description, reason, user and date show. Page types on the never-complete list have
/// none. With `deleted` the pages deleted in the revision project follow (PDAT-049), whose
/// entries keep their revision data where a completion keeps its.
fn revision_overview<'a>(doc: &'a Document, st: &PageStructure, deleted: bool) -> Vec<Item<'a>> {
    let project = doc.of_class(class::PROJECT).next();
    let row = |page: &'a Object, slot: u16| {
        let mut record = Record::with("record", page);
        record.objects.insert("page".into(), vec![page]);
        if let Some(pr) = project {
            record.objects.insert("project".into(), vec![pr]);
        }
        record.slots.insert("record".into(), slot);
        record.slots.insert("page".into(), slot);
        record.name = PageRef(page).name().to_string();
        plain(record)
    };
    let mut out: Vec<Item<'a>> = crate::page::pages(doc, st)
        .into_iter()
        .flat_map(|p| {
            crate::revision::completions(p.0)
                .into_iter()
                .map(move |slot| (p.0, slot))
        })
        .map(|(p, slot)| row(p, slot))
        .collect();
    if deleted {
        let gone = crate::revision::deleted_pages(doc);
        out.extend(gone.iter().filter_map(|d| doc.get(d.id)).map(|p| row(p, 1)));
    }
    out
}

/// The project options overview (MAC-031): each project option by group and name, with its
/// group, its sections and the placeholder objects they hold (those that are members, and
/// those on member pages), indexed. Its "switched on" property is the record's, so the
/// report's filter lists only the options switched on.
fn project_options_overview(doc: &Document) -> Vec<Item<'_>> {
    use crate::options as po;
    let groups = po::groups(doc);
    let group_name = |g: Option<ObjectId>| {
        groups
            .iter()
            .find(|x| Some(x.id) == g)
            .map(|x| x.name.clone())
            .unwrap_or_default()
    };
    let mut opts = po::options(doc);
    opts.sort_by(|a, b| {
        crate::page::NaturalKey::new(&group_name(a.group))
            .cmp(&crate::page::NaturalKey::new(&group_name(b.group)))
            .then_with(|| {
                crate::page::NaturalKey::new(&a.name).cmp(&crate::page::NaturalKey::new(&b.name))
            })
    });
    let sections = po::sections(doc);
    let mut out = Vec::new();
    for opt in opts {
        let Some(o) = doc.get(opt.id) else { continue };
        let mut record = Record::with("record", o);
        record.objects.insert("project_option".into(), vec![o]);
        if let Some(g) = opt.group.and_then(|g| doc.get(g)) {
            record
                .objects
                .insert("project_option_group".into(), vec![g]);
        }
        let secs: Vec<&po::Section> = sections
            .iter()
            .filter(|s| s.option == Some(opt.id))
            .collect();
        record.objects.insert(
            "project_option_section".into(),
            secs.iter().filter_map(|s| doc.get(s.id)).collect(),
        );
        let placeholders: Vec<&Object> = po::placeholders_of(doc, opt.id)
            .into_iter()
            .filter_map(|id| doc.get(id))
            .collect();
        record
            .objects
            .insert("placeholder_object".into(), placeholders);
        record.name = opt.name.clone();
        record.group = group_name(opt.group);
        out.push(plain(record));
    }
    out
}

/// The plot frame documentation (FDEF-055): each plot frame the project keeps a copy of, by
/// name; the plot frame editor's editing copies are none.
fn plot_frame_documentation<'a>(doc: &'a Document) -> Vec<Item<'a>> {
    let mut frames: Vec<&Object> = doc
        .of_class(crate::plot_frame::CLASS)
        .filter(|o| {
            !o.text(crate::plot_frame::NAME_KEY)
                .starts_with(crate::frame_page::EDIT_PREFIX)
        })
        .collect();
    frames.sort_by(|a, b| {
        crate::page::NaturalKey::new(a.text(crate::plot_frame::NAME_KEY)).cmp(
            &crate::page::NaturalKey::new(b.text(crate::plot_frame::NAME_KEY)),
        )
    });
    frames
        .into_iter()
        .map(|f| {
            let mut record = Record::with("record", f);
            record.objects.insert("plot_frame".into(), vec![f]);
            record.name = f.text(crate::plot_frame::NAME_KEY).to_string();
            plain(record)
        })
        .collect()
}

/// The forms documentation (RPT-016): each form the project keeps a copy of, by name.
fn forms_documentation<'a>(doc: &'a Document) -> Vec<Item<'a>> {
    let mut forms: Vec<&Object> = doc.of_class(crate::form::CLASS).collect();
    forms.sort_by(|a, b| {
        crate::page::NaturalKey::new(a.text(crate::form::NAME_KEY))
            .cmp(&crate::page::NaturalKey::new(b.text(crate::form::NAME_KEY)))
    });
    forms
        .into_iter()
        .map(|f| {
            let mut record = Record::with("record", f);
            record.objects.insert("form".into(), vec![f]);
            record.name = f.text(crate::form::NAME_KEY).to_string();
            plain(record)
        })
        .collect()
}

/// How a parts list breaks up assemblies and modules (PART-025): the part's key and the
/// layers' answer for "from settings" (the project's; report templates add theirs in
/// T5.25).
pub struct BreakUp {
    pub key: &'static str,
    pub layer: Option<crate::part_structure::Setting>,
}

impl BreakUp {
    /// Never breaking up.
    pub const NONE: BreakUp = BreakUp {
        key: "",
        layer: None,
    };

    /// What `part` is output as: itself, or, broken up, its positions' parts down to the
    /// level its setting gives, each with the position row naming it. A position whose part
    /// the project lacks is left out, like a reference whose part it lacks.
    pub(crate) fn expand<'a>(
        &self,
        doc: &'a Document,
        part: &'a Object,
    ) -> Vec<(Option<&'a Object>, &'a Object)> {
        let level = match self.key {
            "" => 0,
            key => match crate::part_structure::break_up(part, key, &[self.layer]) {
                crate::part_structure::Setting::Yes(n) => n,
                crate::part_structure::Setting::No => 0,
            },
        };
        // PART-026: supplemental parts come only from a break-up whose part includes them.
        let include = crate::part_structure::BREAK_UP_KEYS
            .iter()
            .position(|k| *k == self.key)
            .and_then(|i| crate::part_structure::BREAK_UP_KEYS.get(i + 4))
            .is_some_and(|k| {
                matches!(
                    crate::part_structure::break_up(part, k, &[]),
                    crate::part_structure::Setting::Yes(_)
                )
            });
        let mut out = Vec::new();
        expand_to(doc, part, None, level, &mut out);
        out.retain(|(row, p)| !crate::parts::is_supplemental(p) || (row.is_some() && include));
        // CAB-016: a part suppressed in the bill of materials (a welded plug) is never
        // listed; only the assembly or module holding it is.
        out.retain(|(_, p)| !crate::parts::suppressed(p));
        out
    }
}

fn expand_to<'a>(
    doc: &'a Document,
    part: &'a Object,
    row: Option<&'a Object>,
    level: u32,
    out: &mut Vec<(Option<&'a Object>, &'a Object)>,
) {
    // Positions never contain their own part (PART-023), so the depth ends the recursion.
    if level == 0 || !crate::part_structure::has_positions(part) {
        out.push((row, part));
        return;
    }
    for (position, component) in crate::part_structure::components(doc, part) {
        expand_to(doc, component, Some(position), level - 1, out);
    }
}

/// Every part reference (ADR-0065): its part (the project's copy), the reference and its
/// device, by device tag and row. An assembly or module that breaks up (PART-025) gives one
/// record per part of its positions instead, the position row as its record. `cables`
/// chooses the cable-related parts (CAB-032).
pub fn parts_list<'a>(
    doc: &'a Document,
    c: &crate::device_tag::Completion,
    break_up: &BreakUp,
    cables: &CableParts,
    include: &crate::bom::Include,
) -> Vec<Item<'a>> {
    let mut out: Vec<(String, i64, Item<'a>)> = Vec::new();
    for r in doc.of_class(crate::part_reference::CLASS) {
        let Some(f) = r.parent.and_then(|p| doc.get(p)) else {
            continue;
        };
        // PDAT-029: the categories the project includes.
        let Some(category) = crate::bom::Category::of_reference(doc, r, f) else {
            continue;
        };
        if !include.wants(category) {
            continue;
        }
        let wanted =
            if r.text(crate::cable_parts::PROJECT_PART_KEY) == crate::cable_parts::CABLE_LENGTHS {
                cables.project_parts
            } else if crate::cable::is_cable(f) || crate::cable::is_shield(f) {
                cables.cables
            } else {
                true
            };
        if !wanted {
            continue;
        }
        let dt = if f.class == crate::segments::CLASS {
            crate::segments::full_designation(doc, f)
        } else {
            crate::device_tag::shown(doc, f, c)
        };
        let row = r
            .get(crate::part_reference::POSITION_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0);
        let part = crate::part_reference::stored(
            doc,
            r.text(crate::part_reference::NUMBER_KEY),
            r.text(crate::part_reference::VARIANT_KEY),
        );
        let lines: Vec<(Option<&Object>, Option<&Object>)> = match part {
            Some(p) => break_up
                .expand(doc, p)
                .into_iter()
                .map(|(row, p)| (row, Some(p)))
                .collect(),
            None => vec![(None, None)],
        };
        for (position, part) in lines {
            let mut record = Record::default();
            record.objects.insert("part_reference".into(), vec![r]);
            record.objects.insert("device".into(), vec![f]);
            record
                .objects
                .insert("record".into(), vec![position.unwrap_or(r)]);
            record.name = r.text(crate::part_reference::NUMBER_KEY).to_string();
            if let Some(p) = part {
                record.objects.insert("part".into(), vec![p]);
                record.name = p.text(crate::parts::NUMBER_KEY).to_string();
            }
            record.group = dt.clone();
            record.device = dt.clone();
            record.header = Some(f);
            let (identifiers, placement, output_group) = sorting_of(doc, f);
            out.push((
                dt.clone(),
                row,
                Item {
                    record,
                    identifiers,
                    placement,
                    output_group,
                    ends: Vec::new(),
                },
            ));
        }
    }
    // CON-026: a connection's part counts per connection, whichever definition point gave
    // it; the connection is its record and its "device".
    let in_cables: std::collections::HashSet<ObjectId> = crate::cable::cables(doc, c)
        .into_iter()
        .flat_map(|k| k.connections)
        .collect();
    for k in crate::connection::connections(doc) {
        if !include.wants(crate::bom::Category::Connection) {
            break;
        }
        let number = k.0.text(crate::connection_data::PART_NUMBER_KEY);
        let wanted = if in_cables.contains(&k.0.id) {
            cables.cable_connections
        } else {
            cables.connections
        };
        if number.is_empty() || !wanted {
            continue;
        }
        let mut record = Record::default();
        record.objects.insert("device".into(), vec![k.0]);
        record.objects.insert("record".into(), vec![k.0]);
        if let Some(p) = crate::part_reference::stored(
            doc,
            number,
            k.0.text(crate::connection_data::PART_VARIANT_KEY),
        ) {
            record.objects.insert("part".into(), vec![p]);
        }
        let dt = crate::device_tag::shown(doc, k.0, c);
        record.group = dt.clone();
        record.device = dt.clone();
        record.header = Some(k.0);
        record.name = number.to_string();
        let (identifiers, placement, output_group) = sorting_of(doc, k.0);
        out.push((
            dt,
            0,
            Item {
                record,
                identifiers,
                placement,
                output_group,
                ends: Vec::new(),
            },
        ));
    }
    out.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    out.into_iter().map(|(_, _, i)| i).collect()
}

/// The structure identifier values a block covers.
pub type Scope = Vec<(Block, String)>;

/// The report types that can sort by source and target (RPT-018).
pub const SOURCE_TARGET_TYPES: [&str; 4] = [
    crate::report_connections::CABLE_DIAGRAM,
    crate::report_connections::CABLE_OVERVIEW,
    crate::report_connections::CABLE_CONNECTION_DIAGRAM,
    crate::report_connections::CONNECTION_LIST,
];

/// Item `i` with the identifiers it sorts by (RPT-018), each cut to its block's depth: its
/// page's with "use placement"; with "use source/target", one item per distinct identifiers
/// of its ends, so a record whose ends differ sorts under each.
fn sorted_by<'a>(mut i: Item<'a>, sorting: &Sorting) -> Vec<Item<'a>> {
    if sorting.object_identifier {
        i.identifiers = vec![(Block::ObjectIdentifier, i.record.device.clone())];
        return vec![i];
    }
    let cut = |mut s: Scope| {
        for (b, v) in &mut s {
            if let Some(d) = sorting.depths.get(b.key()) {
                *v = d.cut(v);
            }
        }
        s
    };
    if sorting.use_source_target && !i.ends.is_empty() {
        let mut scopes: Vec<Scope> = Vec::new();
        for s in std::mem::take(&mut i.ends).into_iter().map(cut) {
            if !scopes.contains(&s) {
                scopes.push(s);
            }
        }
        return scopes
            .into_iter()
            .map(|identifiers| Item {
                record: i.record.clone(),
                identifiers,
                placement: i.placement.clone(),
                output_group: i.output_group.clone(),
                ends: Vec::new(),
            })
            .collect();
    }
    if sorting.use_placement {
        i.identifiers = std::mem::take(&mut i.placement);
    }
    i.identifiers = cut(std::mem::take(&mut i.identifiers));
    vec![i]
}

/// Who makes a report and when, in which language.
#[derive(Debug, Clone)]
pub struct Stamp {
    pub creator: String,
    pub now: i64,
    pub lang: Lang,
    /// What replaces identical texts in successive rows (RPT-021, [`IDENTICAL_SETTING`]).
    pub identical: String,
    pub record_settings: RecordSettings,
    /// What stands for individual and for cable connections in terminal and plug diagrams
    /// (RPT-021); empty: their properties.
    pub replace_connections: (String, String),
    /// What stands for a value set's value in summarized parts lists (RPT-021).
    pub variable_values: String,
    /// The macros of parts the forms draw (PRE-035).
    pub part_graphics: PartGraphics,
}

/// The block's output group, for a block of an output group report.
fn output_group_of(b: &Object) -> Option<String> {
    b.get(OUTPUT_GROUP_KEY)
        .and_then(Value::as_text)
        .map(str::to_string)
}

/// The blocks of `items` by `sorting` (RPT-018): one per combination of the sorting's
/// identifier values, plus the total when asked or when no identifiers sort.
/// One report block to make: the identifier values or the output group it covers, and its
/// records.
pub struct BlockOf<'a> {
    pub scope: Scope,
    pub output_group: Option<String>,
    pub records: Vec<Record<'a>>,
}

/// Block `b` split by the records' own forms (RPT-028): one block per form, in the order the
/// forms first appear, so updating one block remakes exactly its records.
fn by_own_form(b: BlockOf<'_>) -> Vec<BlockOf<'_>> {
    let mut out: Vec<BlockOf<'_>> = Vec::new();
    for r in b.records {
        match out
            .iter_mut()
            .find(|x| x.records.first().map(|y| &y.form) == Some(&r.form))
        {
            Some(x) => x.records.push(r),
            None => out.push(BlockOf {
                scope: b.scope.clone(),
                output_group: b.output_group.clone(),
                records: vec![r],
            }),
        }
    }
    if out.is_empty() {
        out.push(BlockOf {
            scope: b.scope,
            output_group: b.output_group,
            records: Vec::new(),
        });
    }
    out
}

pub fn blocks<'a>(items: Vec<Item<'a>>, sorting: &Sorting) -> Vec<BlockOf<'a>> {
    // RPT-018: an output group report has one block per output group, in the order the
    // groups first appear; its scope is the group, under no identifier block.
    if sorting.output_group {
        let mut groups: Vec<(String, Vec<Record<'a>>)> = Vec::new();
        for i in items {
            match groups.iter_mut().find(|(g, _)| *g == i.output_group) {
                Some((_, v)) => v.push(i.record),
                None => groups.push((i.output_group.clone(), vec![i.record])),
            }
        }
        return groups
            .into_iter()
            .map(|(g, records)| BlockOf {
                scope: Vec::new(),
                output_group: Some(g),
                records,
            })
            .collect();
    }
    let items: Vec<Item<'a>> = items
        .into_iter()
        .flat_map(|i| sorted_by(i, sorting))
        .collect();
    let keys: Vec<Block> = if sorting.object_identifier {
        vec![Block::ObjectIdentifier]
    } else {
        sorting
            .blocks
            .iter()
            .filter_map(|k| Block::from_key(k))
            .collect()
    };
    let mut out: Vec<(Scope, Vec<Record<'a>>)> = Vec::new();
    if keys.is_empty() || sorting.total {
        out.push((Vec::new(), items.iter().map(|i| i.record.clone()).collect()));
    }
    let done = |out: Vec<(Scope, Vec<Record<'a>>)>| {
        out.into_iter()
            .map(|(scope, records)| BlockOf {
                scope,
                output_group: None,
                records,
            })
            .collect::<Vec<_>>()
    };
    if keys.is_empty() {
        return done(out);
    }
    let mut groups: BTreeMap<Vec<(Block, String)>, Vec<Record<'a>>> = BTreeMap::new();
    for i in items {
        let scope: Vec<(Block, String)> = keys
            .iter()
            .map(|k| {
                let v = i
                    .identifiers
                    .iter()
                    .find(|(b, _)| b == k)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                (*k, v)
            })
            .collect();
        groups.entry(scope).or_default().push(i.record);
    }
    out.extend(groups);
    done(out)
}

/// The names of a block's `n` pages (RPT-020): from `start` (or after the last used main
/// number plus the blank pages, rounded up), the first a main page (with `from_first` a
/// subpage), the others its subpages in `style`, or without one the next free main names.
pub fn page_names(
    taken: impl Fn(&str) -> bool,
    start: Option<&str>,
    last_main: u64,
    n: usize,
    o: &Output,
) -> Vec<String> {
    let style = SubpageStyle::from_key(&o.subpage).unwrap_or(SubpageStyle::None);
    let first_main = match start
        .and_then(|s| PageName::split(s).ok())
        .map(|(m, _)| m.to_string())
    {
        Some(m) => m,
        None => {
            let mut s = last_main + u64::from(o.blank) + 1;
            if o.round > 0 {
                s = s.div_ceil(u64::from(o.round)) * u64::from(o.round);
            }
            s.to_string()
        }
    };
    let next_main = |from: &str| -> String {
        let mut k: u64 = from.parse().unwrap_or(0);
        loop {
            let name = k.to_string();
            if !taken(&name) {
                return name;
            }
            k += 1;
        }
    };
    let first_sub = match style {
        SubpageStyle::Number => "1",
        SubpageStyle::Lower => "a",
        SubpageStyle::Upper => "A",
        SubpageStyle::None => "",
    };
    let mut out: Vec<String> = Vec::with_capacity(n);
    if style == SubpageStyle::None {
        let mut from = first_main.clone();
        for _ in 0..n {
            let name = next_main(&from);
            from = (name.parse::<u64>().unwrap_or(0) + 1).to_string();
            out.push(name);
        }
        return out;
    }
    let main = next_main(&first_main);
    let mut sub: Option<String> = None;
    for k in 0..n {
        if k == 0 && !o.from_first && n > 0 {
            out.push(main.clone());
            continue;
        }
        let mut s = match &sub {
            None => first_sub.to_string(),
            Some(prev) => style.next(prev).unwrap_or_else(|| first_sub.to_string()),
        };
        while taken(&format!("{main}.{s}")) {
            s = style.next(&s).unwrap_or_default();
        }
        out.push(format!("{main}.{s}"));
        sub = Some(s);
    }
    out
}

/// What to generate: a report type with its form and output settings, where it starts.
pub struct Request<'f> {
    pub report_type: String,
    pub form: &'f Form,
    /// The partial-output form for blocks of one scope (RPT-020); ignored when the report
    /// uses its own form.
    pub partial_form: Option<&'f Form>,
    /// Forms records name of their own (RPT-028), looked up before the project's copies.
    pub own_forms: &'f [Form],
    pub output: Output,
    /// The start page's structure (its identifying blocks) and name; no name appends.
    pub start_structure: Vec<(Block, String)>,
    pub start_name: Option<String>,
    /// Updates use this form instead of the settings' (RPT-028).
    pub use_form: bool,
    /// The report's own filter, sorting, page break and description (RPT-024).
    pub settings: ReportSettings,
    /// What replaces identical texts in successive rows (RPT-021).
    pub identical: String,
    /// The start page's increment from the second output group on (RPT-021).
    pub group_offset: u32,
    /// The macros of parts the forms draw (PRE-035).
    pub part_graphics: &'f PartGraphics,
    pub record_settings: RecordSettings,
    /// RPT-021: what stands for individual and for cable connections; empty: nothing.
    pub replace_connections: (String, String),
    /// RPT-021: what stands for a value set's value in summarized parts lists.
    pub variable_values: String,
    pub creator: String,
    pub now: i64,
    pub lang: Lang,
}

/// The schematic macros of parts as plain graphics, by
/// [`form_fill::part_graphic_key`]: macros are files, which the caller reads.
pub type PartGraphics = BTreeMap<String, crate::symbol::Variant>;

fn lines(v: &[(Block, String)]) -> String {
    v.iter()
        .map(|(b, s)| format!("{}={s}", b.key()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_lines(text: &str) -> Vec<(Block, String)> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            Some((Block::from_key(k)?, v.to_string()))
        })
        .collect()
}

/// Generates `req`'s report (RPT-027): its blocks, each a `report_block` object with its
/// pages, graphics and texts; `ctx` evaluates the placeholders. Returns the changes and the
/// new blocks.
pub fn generate(
    doc: &Document,
    st: &PageStructure,
    ctx: &crate::derived::Context<'_>,
    req: &Request<'_>,
) -> Result<(Vec<Change>, Vec<ObjectId>), String> {
    let project = doc.of_class(class::PROJECT).next().ok_or("No project")?.id;
    let items = apply_settings(
        records(
            ctx,
            &req.report_type,
            &RecordSettings {
                cables: req.settings.cables,
                ..req.record_settings.clone()
            },
            req.form,
        ),
        &req.settings,
        &ctx.display,
    );
    let mut changes = Vec::new();
    let mut made = Vec::new();
    // Names taken so far, this generation's included.
    let mut taken_now: Vec<String> = Vec::new();
    // RPT-021: from the second output group on, the start page moves on by the offset.
    for (
        k,
        BlockOf {
            scope,
            output_group,
            records: recs,
        },
    ) in blocks(items, &req.output.sorting)
        .into_iter()
        .flat_map(by_own_form)
        .enumerate()
    {
        // RPT-028: records naming a form of their own (a strip's, a plug's) get a block with
        // it; the project keeps a copy of it, else the report's form stands in.
        let record_form = recs
            .first()
            .and_then(|r| r.form.clone())
            .unwrap_or_default();
        let own = (!record_form.is_empty())
            .then(|| {
                req.own_forms
                    .iter()
                    .find(|f| f.name == record_form)
                    .cloned()
                    .or_else(|| crate::form::project_copy(doc, &record_form))
            })
            .flatten();
        let start_name = match (&output_group, req.start_name.as_deref()) {
            (Some(_), Some(start)) if k > 0 && req.group_offset > 0 => start
                .parse::<u64>()
                .map(|n| (n + k as u64 * u64::from(req.group_offset)).to_string())
                .ok()
                .or_else(|| Some(start.to_string())),
            (_, start) => start.map(str::to_string),
        };
        let form = match (&own, req.partial_form) {
            (Some(f), _) => f,
            (None, Some(f)) if !scope.is_empty() && !req.use_form => f,
            _ => req.form,
        };
        let req = &Request {
            start_name,
            form,
            settings: req.settings.clone(),
            replace_connections: req.replace_connections.clone(),
            variable_values: req.variable_values.clone(),
            record_settings: req.record_settings.clone(),
            output: req.output.clone(),
            start_structure: req.start_structure.clone(),
            report_type: req.report_type.clone(),
            creator: req.creator.clone(),
            identical: req.identical.clone(),
            lang: req.lang.clone(),
            ..*req
        };
        let mut block = Object::new(BLOCK_CLASS);
        block.parent = Some(project);
        let p = &mut block.props;
        p.insert_raw(TYPE_KEY, 0, Value::Text(req.report_type.clone()));
        p.insert_raw(FORM_KEY, 0, Value::Text(req.form.name.clone()));
        p.insert_raw(USE_FORM_KEY, 0, Value::Bool(req.use_form || own.is_some()));
        p.insert_raw(RECORD_FORM_KEY, 0, Value::Text(record_form.clone()));
        p.insert_raw(SETTINGS_KEY, 0, Value::Text(req.settings.to_text()));
        p.insert_raw(SCOPE_KEY, 0, Value::Text(lines(&scope)));
        if let Some(g) = &output_group {
            p.insert_raw(OUTPUT_GROUP_KEY, 0, Value::Text(g.clone()));
        }
        p.insert_raw(
            START_KEY,
            0,
            Value::Text(req.start_name.clone().unwrap_or_default()),
        );
        p.insert_raw(
            START_STRUCTURE_KEY,
            0,
            Value::Text(lines(&req.start_structure)),
        );
        p.insert_raw("creator", 0, Value::Text(req.creator.clone()));
        p.insert_raw("creation_date", 0, Value::DateTime(req.now));
        let block_id = block.id;
        changes.push(Change::Insert(block));
        changes.extend(block_pages(
            doc,
            st,
            ctx,
            req,
            block_id,
            &scope,
            &recs,
            &mut taken_now,
        )?);
        made.push(block_id);
    }
    Ok((changes, made))
}

/// The pages of one block, filled.
#[allow(clippy::too_many_arguments)]
fn block_pages(
    doc: &Document,
    st: &PageStructure,
    ctx: &crate::derived::Context<'_>,
    req: &Request<'_>,
    block_id: ObjectId,
    scope: &[(Block, String)],
    recs: &[Record<'_>],
    taken_now: &mut Vec<String>,
) -> Result<Vec<Change>, String> {
    let project = doc.of_class(class::PROJECT).next().ok_or("No project")?.id;
    // The block's pages lie in the start's structure, the block's own identifiers over it;
    // under an object identifier only the document type joins it (RPT-018).
    let mut structure = req.start_structure.clone();
    if scope.iter().any(|(b, _)| *b == Block::ObjectIdentifier) {
        structure.retain(|(b, _)| *b == Block::DocumentType);
    }
    for (b, v) in scope {
        if let Some(e) = structure.iter_mut().find(|(x, _)| x == b) {
            e.1 = v.clone();
        } else {
            structure.push((*b, v.clone()));
        }
    }
    let next = next_forms(doc, req);
    let sheets = sheets(doc, ctx, req, recs, &structure, &next);
    let prefix = st.syntax.format_blocks(st.identifying.iter().map(|b| {
        (
            *b,
            structure
                .iter()
                .find(|(x, _)| x == b)
                .map_or("", |(_, v)| v.as_str()),
        )
    }));
    let in_group = |p: &PageRef<'_>| {
        st.identifying.iter().all(|b| {
            p.0.text(b.key())
                == structure
                    .iter()
                    .find(|(x, _)| x == b)
                    .map_or("", |(_, v)| v.as_str())
        })
    };
    let last_main = doc
        .of_class(class::PAGE)
        .map(PageRef)
        .filter(in_group)
        .filter_map(|p| PageName::split(p.name()).ok()?.0.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    let names = {
        let taken_now = taken_now.clone();
        page_names(
            |name| {
                taken_now.contains(&format!("{prefix}/{name}"))
                    || crate::page::find_by_full_name(doc, &format!("{prefix}/{name}"), None, st)
                        .is_some()
            },
            req.start_name.as_deref(),
            last_main,
            sheets.len(),
            &req.output,
        )
    };
    let mut out = Vec::new();
    let mut symbols = Symbols::new();
    // MD-038: each header object's record gives its object to the page description.
    let headers: BTreeMap<&str, &Object> = recs
        .iter()
        .filter_map(|r| Some((r.group.as_str(), r.header?)))
        .collect();
    for (sheet, name) in sheets.iter().zip(&names) {
        let (form, page, _) = &sheet[0];
        taken_now.push(format!("{prefix}/{name}"));
        // RPT-019: a typed description, else the form's automatic one (MD-038).
        let description = match &req.settings.description {
            Some(d) => Some(d.clone()),
            None if !form.page_description.is_empty() => Some(
                form.page_description(
                    &crate::form::DescriptionInput {
                        headers: page
                            .headers
                            .iter()
                            .map(|h| (h.clone(), headers.get(h.as_str()).copied()))
                            .collect(),
                        first: page.first.clone(),
                        last: page.last.clone(),
                    },
                    &ctx.display,
                ),
            ),
            None => None,
        }
        .filter(|d| !d.is_empty())
        .map(|d| (req.lang.clone(), d));
        let spec = NewPage {
            name: name.clone(),
            page_type: PageType::Report,
            description,
            structure: structure.clone(),
            grid_mm: None,
            plot_frame: None,
            document: None,
            creator: req.creator.clone(),
            now: req.now,
        };
        let (pid, mut ch) =
            crate::page::create_page(doc, project, &spec, st).map_err(|e| e.to_string())?;
        if let Some(Change::Insert(o)) = ch.first_mut() {
            o.props
                .insert_raw(PAGE_BLOCK_KEY, 0, Value::Text(block_id.to_string()));
        }
        out.extend(ch);
        for (form, page, shift) in sheet {
            let content = page_content(
                doc,
                pid,
                form,
                page,
                &req.lang,
                req.part_graphics,
                &mut symbols,
            );
            out.extend(content.into_iter().map(|c| shifted(c, *shift)));
        }
    }
    Ok(out)
}

/// The next forms of `req`'s form (MD-027) with their index, from the forms records name
/// or the project's copies; a next form's own insertion points are ignored.
fn next_forms<'n>(doc: &Document, req: &Request<'n>) -> Vec<(usize, &'n NextForm, Form)> {
    req.form
        .next_forms
        .iter()
        .enumerate()
        .filter_map(|(k, n)| {
            let mut f = req
                .own_forms
                .iter()
                .find(|f| f.name == n.form)
                .cloned()
                .or_else(|| crate::form::project_copy(doc, &n.form))?;
            f.next_forms.clear();
            Some((k, n, f))
        })
        .collect()
}

/// What one generated page shows: filled form pages, each moved by its offset.
type Sheet<'f> = Vec<(&'f Form, form_fill::Page, seized_geom::Point)>;

/// The pages of a block (MD-027, MD-040): the main form's, then, per next form, its report
/// of the block's devices. A next form without "new page" starts at its insertion point on
/// the main form's last page; what does not fit there follows all main pages.
fn sheets<'s>(
    doc: &Document,
    ctx: &crate::derived::Context<'_>,
    req: &'s Request<'_>,
    recs: &[Record<'_>],
    structure: &[(Block, String)],
    next: &'s [(usize, &NextForm, Form)],
) -> Vec<Sheet<'s>> {
    let mut sheets: Vec<Sheet<'s>> = fill_form(doc, ctx, req, recs, structure)
        .into_iter()
        .map(|p| vec![(req.form, p, seized_geom::Point::ORIGIN)])
        .collect();
    let main = sheets.len();
    for (k, n, f) in next {
        let items = next_records(ctx, req, n, f, recs);
        if items.is_empty() {
            continue;
        }
        let nreq = Request {
            form: f,
            report_type: n.report_type.clone(),
            settings: req.settings.clone(),
            replace_connections: req.replace_connections.clone(),
            variable_values: req.variable_values.clone(),
            record_settings: req.record_settings.clone(),
            output: req.output.clone(),
            start_structure: req.start_structure.clone(),
            creator: req.creator.clone(),
            identical: req.identical.clone(),
            start_name: None,
            lang: req.lang.clone(),
            ..*req
        };
        let mut pages = fill_form(doc, ctx, &nreq, &items, structure).into_iter();
        if !n.new_page {
            let at = main.checked_sub(1).and_then(|i| {
                let (_, p, _) = &sheets[i][0];
                p.next_forms
                    .iter()
                    .find(|(x, _)| x == k)
                    .map(|(_, at)| (i, *at))
            });
            if let (Some((i, at)), Some(first)) = (at, pages.next()) {
                sheets[i].push((f, first, at - f.top_left()));
            }
        }
        sheets.extend(pages.map(|p| vec![(f, p, seized_geom::Point::ORIGIN)]));
    }
    sheets
}

/// The records of next form `n` (MD-027): its report type's records of the devices the
/// main records report (their header, record, device and cable objects), through the next
/// form's filter and sorting.
fn next_records<'a>(
    ctx: &crate::derived::Context<'a>,
    req: &Request<'_>,
    n: &NextForm,
    f: &Form,
    recs: &[Record<'_>],
) -> Vec<Record<'a>> {
    let mut devices: std::collections::HashSet<ObjectId> = std::collections::HashSet::new();
    for r in recs {
        devices.extend(r.header.map(|h| h.id));
        for key in ["record", "device", "cable"] {
            devices.extend(r.objects.get(key).into_iter().flatten().map(|o| o.id));
        }
    }
    let settings = RecordSettings {
        cables: req.settings.cables,
        ..req.record_settings.clone()
    };
    let items = records(ctx, &n.report_type, &settings, f)
        .into_iter()
        .filter(|i| {
            i.record.header.is_some_and(|h| devices.contains(&h.id))
                || ["record", "device", "cable"].iter().any(|k| {
                    i.record
                        .objects
                        .get(*k)
                        .is_some_and(|v| v.iter().any(|o| devices.contains(&o.id)))
                })
        })
        .collect();
    let own = ReportSettings {
        filter: n.filter.clone(),
        sorting: n.sort.clone(),
        cables: req.settings.cables,
        ..ReportSettings::default()
    };
    apply_settings(items, &own, &ctx.display)
        .into_iter()
        .map(|i| i.record)
        .collect()
}

/// Change `c` with its geometry moved by `d`.
fn shifted(c: Change, d: seized_geom::Point) -> Change {
    if d == seized_geom::Point::ORIGIN {
        return c;
    }
    match c {
        Change::Insert(mut o) => {
            if let Some(s) = crate::graphics::shape_of(&o).cloned() {
                let s = s.transform(&seized_geom::Transform::translate(d));
                o.props
                    .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(s));
            }
            Change::Insert(o)
        }
        other => other,
    }
}

/// The form of `req` filled with `recs` (MD-026): the filled pages, the page identifiers
/// `structure` those of the pages they go on (RPT-020: hide identical identifiers).
fn fill_form<'a>(
    doc: &Document,
    ctx: &crate::derived::Context<'a>,
    req: &Request<'_>,
    recs: &[Record<'a>],
    structure: &[(Block, String)],
) -> Vec<form_fill::Page> {
    let opts = form_fill::Options {
        ctx,
        identical: req.identical.clone(),
        min_rows: usize::try_from(req.output.min_rows).unwrap_or(0),
        // RPT-021: only terminal and plug diagrams replace connections.
        replace_connections: if matches!(
            req.report_type.as_str(),
            crate::report_terminals::TERMINAL_DIAGRAM | crate::report_terminals::PLUG_DIAGRAM
        ) {
            req.replace_connections.clone()
        } else {
            Default::default()
        },
        // RPT-021: only summarized parts lists replace variable values; which properties
        // vary is found by scanning every placeholder object, so only when asked.
        variable_values: (req.report_type == SUMMARIZED_PARTS_LIST
            && req.form.replace_variable_values
            && !req.variable_values.is_empty())
        .then(|| (req.variable_values.clone(), crate::placeholder::varied(doc))),
        hide_identical: match req.output.hide_identical {
            HideIdentical::No => form_fill::Against::Nothing,
            HideIdentical::Header => form_fill::Against::Header,
            HideIdentical::Page => form_fill::Against::Page(structure.to_vec(), false),
            HideIdentical::All => form_fill::Against::Page(structure.to_vec(), true),
        },
    };
    // RPT-020: not combined, each device (group) starts a page.
    let separate: Vec<Record<'_>>;
    let recs = if req.output.combine {
        recs
    } else {
        separate = recs
            .iter()
            .map(|r| Record {
                page_break: format!("{}\u{3}{}", r.page_break, r.group),
                ..r.clone()
            })
            .collect();
        &separate[..]
    };
    // MD-033: steps beyond the third repeat the first step's placeholders.
    // MD-029: with its conditional forms' data areas, from the project's copies.
    let stepped = req
        .form
        .with_steps()
        .with_sub_forms(|name| crate::form::project_copy(doc, name));
    form_fill::fill(&stepped, recs, &opts, |t, n| {
        let page_number = (n + 1).to_string();
        match t.key.as_str() {
            "page_number" => page_number,
            k => doc
                .of_class(class::PROJECT)
                .next()
                .and_then(|p| p.get(k))
                .map(|v| v.display(&ctx.display))
                .unwrap_or_default(),
        }
    })
}

/// The project's symbols a report draws, read once per generation (MD-041).
type Symbols = std::collections::HashMap<(String, u32), Option<crate::symbol::Symbol>>;

/// The form's graphics and a filled page's texts and lines on page `page`, flagged as
/// generated (ADR-0067). A placed text shows as its placeholder's display says: as text, as
/// a hyperlink to itself (GED-045), or as the image file or QR code it names in its
/// alignment box (GED-043, GED-047; without a box there is nothing to show it in). A symbol
/// graphic (MD-041) is drawn from the project's copy of its library, its insertion point at
/// the placeholder's.
fn page_content(
    doc: &Document,
    page: ObjectId,
    form: &Form,
    filled: &form_fill::Page,
    lang: &Lang,
    part_graphics: &PartGraphics,
    symbols: &mut Symbols,
) -> Vec<Change> {
    use crate::format::Choice;
    let mark = |c: Change| match c {
        Change::Insert(mut o) => {
            o.props.insert_raw(GENERATED_KEY, 0, Value::Bool(true));
            Change::Insert(o)
        }
        other => other,
    };
    let label = |at: seized_geom::Point, text: &str, size: f64, align: i64, angle: f64| {
        crate::text::new_text(
            page,
            at,
            [
                (
                    crate::text::CONTENT_KEY,
                    Value::MlText(MlText::single(lang.clone(), text.to_string())),
                ),
                (crate::text::SIZE_KEY, Value::Coord(size)),
                (crate::text::ALIGNMENT_KEY, Value::Int(align)),
                (crate::text::ANGLE_KEY, Value::Dec(angle)),
            ],
        )
        .1
    };
    let form_graphic = |c: Change| match mark(c) {
        Change::Insert(mut o) => {
            o.props.insert_raw(FORM_GRAPHIC_KEY, 0, Value::Bool(true));
            Change::Insert(o)
        }
        other => other,
    };
    let mut out = Vec::new();
    // MD-042: a conditional area's graphics come with each output of it.
    for s in form
        .graphics
        .shapes
        .iter()
        .filter(|s| form.conditional_area_of(s).is_none())
    {
        out.push(form_graphic(
            crate::graphics::new_element(page, s.clone()).1,
        ));
    }
    for l in &form.graphics.labels {
        out.push(form_graphic(label(l.at, &l.text, l.size, l.align, 0.0)));
    }
    for (a, b) in &filled.lines {
        out.push(mark(
            crate::graphics::new_element(page, seized_geom::Shape::Line { a: *a, b: *b }).1,
        ));
    }
    // EDT-036, EDT-061: a text read from an object remembers it.
    let sourced = |c: Change, source: Option<ObjectId>| match (mark(c), source) {
        (Change::Insert(mut o), Some(id)) => {
            o.props
                .insert_raw(SOURCE_KEY, 0, Value::Text(id.to_string()));
            Change::Insert(o)
        }
        (other, _) => other,
    };
    // MD-045: the jumper placeholders of one jumper, in one column, become its graphic: a
    // line between the outermost legs and a short leg at each.
    let mut jumpers: BTreeMap<(i64, String, i64), Vec<seized_geom::Point>> = BTreeMap::new();
    for t in &filled.texts {
        let display = crate::form::Display::from_code(t.display);
        if matches!(
            display,
            crate::form::Display::JumperInternal | crate::form::Display::JumperExternal
        ) && !t.text.is_empty()
        {
            let column = (t.at.x * 100.0).round() as i64;
            jumpers
                .entry((t.display, t.text.clone(), column))
                .or_default()
                .push(t.at);
        }
    }
    for legs in jumpers.values().filter(|l| l.len() > 1) {
        let (lo, hi) = legs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
        let x = legs[0].x;
        let mut line = |a: seized_geom::Point, b: seized_geom::Point| {
            out.push(mark(
                crate::graphics::new_element(page, seized_geom::Shape::Line { a, b }).1,
            ));
        };
        line(
            seized_geom::Point::new(x, lo),
            seized_geom::Point::new(x, hi),
        );
        for p in legs {
            line(*p, seized_geom::Point::new(p.x + JUMPER_LEG_MM, p.y));
        }
    }
    out.extend(
        forks_and_cable_lines(&filled.texts)
            .into_iter()
            .map(|(a, b)| {
                mark(crate::graphics::new_element(page, seized_geom::Shape::Line { a, b }).1)
            }),
    );
    for t in &filled.texts {
        if crate::form::Display::from_code(t.display).is_generated_graphic() {
            continue;
        }
        if let Some(g) = &t.graphic {
            let found = match g {
                form_fill::Graphic::Symbol(g) => symbols
                    .entry((g.library.clone(), g.symbol))
                    .or_insert_with(|| crate::project_symbols::find(doc, &g.library, g.symbol))
                    .as_ref()
                    .and_then(|s| s.variants.get(&g.variant)),
                form_fill::Graphic::PartMacro(key) => part_graphics.get(key),
            };
            let Some(v) = found else {
                continue;
            };
            // RPT-015: with an alignment box the graphic is reduced to it and centred in it.
            let v = match t.box_size {
                Some((w, h)) if w > 0.0 && h > 0.0 => {
                    let v = crate::sequence::fitted(v, seized_geom::Point::ORIGIN, (w, h));
                    let middle = crate::macro_graphic::bounds(&v)
                        .map_or(seized_geom::Point::ORIGIN, |b| b.center());
                    let corner = box_corner(t.at, t.align, (w, h));
                    let to = seized_geom::Point::new(corner.x + w / 2.0, corner.y + h / 2.0);
                    v.transformed(
                        &seized_geom::Transform::translate(to - middle),
                        (false, false),
                    )
                }
                _ => v.transformed(&seized_geom::Transform::translate(t.at), (false, false)),
            };
            for s in v.shapes {
                out.push(mark(crate::graphics::new_element(page, s).1));
            }
            for l in v.labels {
                out.push(mark(label(l.at, &l.text, l.size, l.align, 0.0)));
            }
            continue;
        }
        let display = crate::form::Display::from_code(t.display);
        match (display, t.box_size) {
            (crate::form::Display::Image | crate::form::Display::Qr, Some((w, h)))
                if w > 0.0 && h > 0.0 =>
            {
                let corner = box_corner(t.at, t.align, (w, h));
                let frame = seized_geom::Shape::Rectangle {
                    corner,
                    width: w,
                    height: h,
                    angle: 0.0,
                };
                let c = if display == crate::form::Display::Qr {
                    crate::qr::new_qr(page, frame, &t.text).1
                } else {
                    let file = crate::files::FileRef::referenced(t.text.clone());
                    crate::image::new_image(page, frame, &file, (w, h)).1
                };
                out.push(sourced(c, t.source));
            }
            (crate::form::Display::Hyperlink, _) => {
                let mut c = label(t.at, &t.text, t.size, t.align, t.angle);
                if let Change::Insert(o) = &mut c {
                    o.props
                        .insert_raw(crate::text::HYPERLINK_KEY, 0, Value::Text(t.text.clone()));
                }
                out.push(sourced(c, t.source));
            }
            _ => out.push(sourced(
                label(t.at, &t.text, t.size, t.align, t.angle),
                t.source,
            )),
        }
    }
    out
}

/// The lower left corner of the box of `size` that sits on the insertion point `at` as the
/// text alignment `align` says.
fn box_corner(at: seized_geom::Point, align: i64, (w, h): (f64, f64)) -> seized_geom::Point {
    use crate::format::Choice;
    let above = match align % 4 {
        3 => h,
        2 => h / 2.0,
        _ => 0.0,
    };
    let left = crate::text::Alignment::from_code(align).horizontal() * w;
    seized_geom::Point::new(at.x - left, at.y - above)
}

/// The object generated object `o` (a report text) was read from, while it exists
/// (EDT-036, EDT-061).
pub fn source_of<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    doc.get(ObjectId::parse(o.text(SOURCE_KEY))?)
}

/// The generated texts read from object `id`, on every report page (EDT-036: the report
/// entries of an object).
pub fn entries_of(doc: &Document, id: ObjectId) -> Vec<&Object> {
    let key = id.to_string();
    doc.of_class(class::TEXT)
        .filter(|t| t.text(SOURCE_KEY) == key)
        .collect()
}

/// The lines of the connection forks and cable lines of a report page (MD-045). Markers
/// with the same object in one column make one graphic over their rows, as far as they are
/// adjacent (no other marker of the column between them), across the marker's alignment box
/// (without one, three text heights wide):
/// * a fork: a prong from each row to the box's middle, a spine joining them there, and one
///   stem on to the box's far side;
/// * a cable line: with a box height of 0 a line across the rows at the box's middle,
///   perpendicular to the connections; otherwise one slanted line across the box from the
///   first row to the last, as long however many rows it summarizes.
fn forks_and_cable_lines(
    texts: &[form_fill::Placed],
) -> Vec<(seized_geom::Point, seized_geom::Point)> {
    use crate::form::Display;
    use crate::format::Choice;
    use seized_geom::Point;
    let mut columns: BTreeMap<(i64, i64), Vec<&form_fill::Placed>> = BTreeMap::new();
    for t in texts {
        let d = Display::from_code(t.display);
        if matches!(d, Display::ConnectionFork | Display::CableLine) {
            let column = (t.at.x * 100.0).round() as i64;
            columns.entry((t.display, column)).or_default().push(t);
        }
    }
    let mut out = Vec::new();
    for ((display, _), mut markers) in columns {
        markers.sort_by(|a, b| b.at.y.total_cmp(&a.at.y));
        // Runs of adjacent markers with the same object.
        let mut runs: Vec<Vec<&form_fill::Placed>> = Vec::new();
        for m in markers {
            match runs.last_mut() {
                Some(run) if run[0].text == m.text => run.push(m),
                _ => runs.push(vec![m]),
            }
        }
        for run in runs.into_iter().filter(|r| !r[0].text.is_empty()) {
            let first = run[0];
            let (w, h) = first.box_size.unwrap_or((first.size * 3.0, 0.0));
            let x = first.at.x;
            let (top, bottom) = (first.at.y, run[run.len() - 1].at.y);
            let mid = x + w / 2.0;
            if Display::from_code(display) == Display::ConnectionFork {
                for m in &run {
                    out.push((m.at, Point::new(mid, m.at.y)));
                }
                if run.len() > 1 {
                    out.push((Point::new(mid, top), Point::new(mid, bottom)));
                }
                let centre = (top + bottom) / 2.0;
                out.push((Point::new(mid, centre), Point::new(x + w, centre)));
            } else if h == 0.0 {
                let half = first.size / 2.0;
                out.push((Point::new(mid, top + half), Point::new(mid, bottom - half)));
            } else {
                out.push((
                    Point::new(x, top + h / 2.0),
                    Point::new(x + w, top - h / 2.0),
                ));
            }
        }
    }
    out
}

/// The length of a generated jumper's legs (MD-045), in mm.
pub const JUMPER_LEG_MM: f64 = 1.5;

/// The pages of report block `block`, in name order.
pub fn pages_of(doc: &Document, block: ObjectId) -> Vec<&Object> {
    let id = block.to_string();
    doc.of_class(class::PAGE)
        .filter(|p| p.text(PAGE_BLOCK_KEY) == id)
        .collect()
}

/// The report blocks of the project.
pub fn report_blocks(doc: &Document) -> Vec<&Object> {
    doc.of_class(BLOCK_CLASS).collect()
}

/// Deleting report block `block` (RPT-022): the block, its pages and their content.
pub fn delete(doc: &Document, block: ObjectId) -> Vec<Change> {
    let mut out = remove_pages(doc, block);
    if doc.get(block).is_some() {
        out.push(Change::Remove(block));
    }
    out
}

/// What makes block `block`'s output go: its pages with their contents, or the objects of
/// an embedded report (RPT-017).
fn remove_pages(doc: &Document, block: ObjectId) -> Vec<Change> {
    let mut out = Vec::new();
    for p in pages_of(doc, block) {
        out.extend(crate::command::remove_subtree(doc, p.id));
    }
    out.extend(
        embedded_objects(doc, block)
            .iter()
            .map(|o| Change::Remove(o.id)),
    );
    out
}

/// On a report block: the page an embedded report is placed on (RPT-017).
pub const EMBEDDED_PAGE_KEY: &str = "report.embedded_page";
/// On an embedded report block: where its form's origin lies on the page, "x y" in mm.
pub const EMBEDDED_AT_KEY: &str = "report.embedded_at";
/// On an embedded report block: only the devices on its page are reported (RPT-023).
pub const CURRENT_PAGE_KEY: &str = "report.current_page";
/// On the objects of an embedded report: its block.
pub const EMBEDDED_BLOCK_KEY: &str = "report_embedded_block";

/// The page embedded report block `b` is placed on, if it is one (RPT-017).
pub fn embedded_page(b: &Object) -> Option<ObjectId> {
    ObjectId::parse(b.text(EMBEDDED_PAGE_KEY))
}

/// The objects embedded report block `block` placed on its page.
pub fn embedded_objects(doc: &Document, block: ObjectId) -> Vec<&Object> {
    let id = block.to_string();
    let Some(page) = doc.get(block).and_then(embedded_page) else {
        return Vec::new();
    };
    doc.children(page)
        .filter(|o| o.text(EMBEDDED_BLOCK_KEY) == id)
        .collect()
}

/// The objects of an embedded report of `req` with block `block` (RPT-017): the form
/// filled once on `page`, its origin at `at`; with `current_page`, only the records of
/// devices on that page (RPT-023). Records beyond what one form holds are not shown.
#[allow(clippy::too_many_arguments)]
fn embedded_content(
    doc: &Document,
    ctx: &crate::derived::Context<'_>,
    req: &Request<'_>,
    page: ObjectId,
    at: seized_geom::Point,
    current_page: bool,
    block: ObjectId,
) -> Result<Vec<Change>, String> {
    let p = doc.get(page).ok_or("The page is gone")?;
    let items = apply_settings(
        records(
            ctx,
            &req.report_type,
            &RecordSettings {
                cables: req.settings.cables,
                ..req.record_settings.clone()
            },
            req.form,
        ),
        &req.settings,
        &ctx.display,
    );
    let recs: Vec<Record<'_>> = items
        .into_iter()
        .map(|i| i.record)
        .filter(|r| {
            !current_page
                || r.objects
                    .values()
                    .flatten()
                    .copied()
                    .chain(r.header)
                    .any(|o| o.parent == Some(page))
        })
        .collect();
    let structure: Vec<(Block, String)> = crate::identifier::PAGE_BLOCKS
        .iter()
        .map(|b| (*b, p.text(b.key()).to_string()))
        .collect();
    let filled = fill_form(doc, ctx, req, &recs, &structure);
    let Some(first) = filled.first() else {
        return Ok(Vec::new());
    };
    let mut symbols = Symbols::new();
    let shift = seized_geom::Transform::translate(at);
    let mut out = page_content(
        doc,
        page,
        req.form,
        first,
        &req.lang,
        req.part_graphics,
        &mut symbols,
    );
    for c in &mut out {
        if let Change::Insert(o) = c {
            if let Some(Value::Shape(s)) = o.get(crate::graphics::GEOMETRY_KEY).cloned() {
                o.props.insert_raw(
                    crate::graphics::GEOMETRY_KEY,
                    0,
                    Value::Shape(s.transform(&shift)),
                );
            }
            o.props
                .insert_raw(EMBEDDED_BLOCK_KEY, 0, Value::Text(block.to_string()));
        }
    }
    Ok(out)
}

/// An embedded report (RPT-017): a block placed on `page` at `at`, listed with the reports
/// and updated with them, its form filled there instead of on pages of its own.
pub fn generate_embedded(
    doc: &Document,
    ctx: &crate::derived::Context<'_>,
    req: &Request<'_>,
    page: ObjectId,
    at: seized_geom::Point,
    current_page: bool,
) -> Result<(Vec<Change>, ObjectId), String> {
    let project = doc.of_class(class::PROJECT).next().ok_or("No project")?.id;
    let mut block = Object::new(BLOCK_CLASS);
    block.parent = Some(project);
    let p = &mut block.props;
    p.insert_raw(TYPE_KEY, 0, Value::Text(req.report_type.clone()));
    p.insert_raw(FORM_KEY, 0, Value::Text(req.form.name.clone()));
    p.insert_raw(USE_FORM_KEY, 0, Value::Bool(req.use_form));
    p.insert_raw(SETTINGS_KEY, 0, Value::Text(req.settings.to_text()));
    p.insert_raw(EMBEDDED_PAGE_KEY, 0, Value::Text(page.to_string()));
    p.insert_raw(
        EMBEDDED_AT_KEY,
        0,
        Value::Text(format!("{} {}", at.x, at.y)),
    );
    p.insert_raw(CURRENT_PAGE_KEY, 0, Value::Bool(current_page));
    p.insert_raw("creator", 0, Value::Text(req.creator.clone()));
    p.insert_raw("creation_date", 0, Value::DateTime(req.now));
    let id = block.id;
    let mut changes = vec![Change::Insert(block)];
    changes.extend(embedded_content(doc, ctx, req, page, at, current_page, id)?);
    Ok((changes, id))
}

/// Where embedded report block `b` places its form's origin.
fn embedded_at(b: &Object) -> seized_geom::Point {
    let mut v = b
        .text(EMBEDDED_AT_KEY)
        .split_whitespace()
        .map(|x| x.parse::<f64>().unwrap_or(0.0));
    seized_geom::Point::new(v.next().unwrap_or(0.0), v.next().unwrap_or(0.0))
}

/// The embedded report blocks the objects `objects` belong to (RPT-017): copied with them,
/// a report goes along.
pub fn embedded_blocks_of<'a>(doc: &'a Document, objects: &[Object]) -> Vec<&'a Object> {
    let mut out: Vec<&Object> = Vec::new();
    for o in objects {
        let Some(b) = ObjectId::parse(o.text(EMBEDDED_BLOCK_KEY))
            .and_then(|u| doc.get(u))
            .filter(|b| b.class == BLOCK_CLASS)
        else {
            continue;
        };
        if !out.iter().any(|x| x.id == b.id) {
            out.push(b);
        }
    }
    out
}

/// The copy of embedded report block `b` going along with copied objects (RPT-017): a new
/// block under `project`, placed on `page` with its form's origin where `moved` takes it.
/// The copied objects name it through [`EMBEDDED_BLOCK_KEY`].
pub fn travelling_copy(
    b: &Object,
    project: ObjectId,
    page: ObjectId,
    moved: impl Fn(seized_geom::Point) -> seized_geom::Point,
) -> Object {
    let mut c = b.clone();
    c.id = ObjectId::new();
    c.parent = Some(project);
    let at = moved(embedded_at(b));
    c.props
        .insert_raw(EMBEDDED_PAGE_KEY, 0, Value::Text(page.to_string()));
    c.props.insert_raw(
        EMBEDDED_AT_KEY,
        0,
        Value::Text(format!("{} {}", at.x, at.y)),
    );
    c
}

/// The change renaming the devices block `b`'s manual selection names by `names` (RPT-017:
/// a pasted report belongs to the pasted devices); none when nothing changes.
pub fn renamed_selection(
    b: &Object,
    names: &std::collections::HashMap<String, String>,
) -> Option<Change> {
    let mut s = ReportSettings::of_block(b);
    let renamed: Vec<String> = s
        .selection
        .iter()
        .map(|n| names.get(n).cloned().unwrap_or_else(|| n.clone()))
        .collect();
    if renamed == s.selection {
        return None;
    }
    s.selection = renamed;
    Some(Change::set(b.id, SETTINGS_KEY, Value::Text(s.to_text())))
}

/// The report block page `page` belongs to, if any.
pub fn block_of(page: &Object) -> Option<ObjectId> {
    ObjectId::parse(page.text(PAGE_BLOCK_KEY))
}

/// Whether page `o` is a frozen report page (RPT-033).
pub fn is_frozen(o: &Object) -> bool {
    matches!(o.get(FROZEN_PAGE_KEY), Some(Value::Bool(true)))
}

/// Freezing report block `block` (RPT-033): the block leaves the reports, its pages stay as
/// they are, flagged frozen and belonging to no block, so no update reaches them. Generating
/// the report again makes pages of its own beside them.
pub fn freeze(doc: &Document, block: ObjectId) -> Result<crate::command::Edit, String> {
    // RPT-033: embedded reports cannot be frozen.
    if doc.get(block).and_then(embedded_page).is_some() {
        return Err("Embedded reports cannot be frozen".into());
    }
    let mut system = Vec::new();
    for p in pages_of(doc, block) {
        system.push(Change::set(p.id, FROZEN_PAGE_KEY, Value::Bool(true)));
        system.push(Change::SetProp {
            id: p.id,
            key: PAGE_BLOCK_KEY.into(),
            slot: 0,
            value: None,
        });
    }
    Ok(crate::command::Edit {
        user: vec![Change::Remove(block)],
        system,
    })
}

/// Updating report block `block` (RPT-022): its pages made again from the current data,
/// at the same start, with its form when it uses its own (RPT-028), else `settings_form`.
/// The changes come in two steps, the old pages' removal first.
pub fn update(
    doc: &Document,
    st: &PageStructure,
    ctx: &crate::derived::Context<'_>,
    block: ObjectId,
    form: &Form,
    output: &Output,
    stamp: &Stamp,
) -> Result<(Vec<Change>, Vec<Change>), String> {
    let b = doc.get(block).ok_or("The report block is gone")?;
    let report_type = b.text(TYPE_KEY).to_string();
    let scope = parse_lines(b.text(SCOPE_KEY));
    let record_form = b.text(RECORD_FORM_KEY).to_string();
    let group = output_group_of(b);
    let start = b.text(START_KEY);
    // The first page's name, so the update keeps its place.
    let old_first = pages_of(doc, block)
        .into_iter()
        .map(|p| PageRef(p).name().to_string())
        .min_by(|a, b| crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b)));
    let req = Request {
        report_type: report_type.clone(),
        form,
        partial_form: None,
        own_forms: &[],
        output: output.clone(),
        start_structure: parse_lines(b.text(START_STRUCTURE_KEY)),
        start_name: old_first.or_else(|| (!start.is_empty()).then(|| start.to_string())),
        use_form: matches!(b.get(USE_FORM_KEY), Some(Value::Bool(true))),
        settings: ReportSettings::of_block(b),
        identical: stamp.identical.clone(),
        group_offset: 0,
        record_settings: stamp.record_settings.clone(),
        replace_connections: stamp.replace_connections.clone(),
        part_graphics: &stamp.part_graphics,
        variable_values: stamp.variable_values.clone(),
        creator: stamp.creator.clone(),
        now: stamp.now,
        lang: stamp.lang.clone(),
    };
    let removal = remove_pages(doc, block);
    // RPT-017: an embedded report is filled again where it is placed.
    if let Some(page) = embedded_page(b) {
        let mut without = doc.clone();
        for c in &removal {
            if let Change::Remove(id) = c {
                without.remove(*id);
            }
        }
        let current = matches!(b.get(CURRENT_PAGE_KEY), Some(Value::Bool(true)));
        let content = embedded_content(&without, ctx, &req, page, embedded_at(b), current, block)?;
        return Ok((removal, content));
    }
    // The records of this block's scope, laid out against the document without its pages.
    let mut without = doc.clone();
    for c in &removal {
        if let Change::Remove(id) = c {
            without.remove(*id);
        }
    }
    let items: Vec<Item<'_>> = apply_settings(
        records(
            ctx,
            &report_type,
            &RecordSettings {
                cables: req.settings.cables,
                ..req.record_settings.clone()
            },
            req.form,
        ),
        &req.settings,
        &ctx.display,
    )
    .into_iter()
    .flat_map(|i| sorted_by(i, &req.output.sorting))
    .filter(|i| {
        scope
            .iter()
            .all(|(b, v)| i.identifiers.iter().any(|(x, y)| x == b && y == v))
    })
    .filter(|i| group.as_ref().is_none_or(|g| *g == i.output_group))
    // RPT-028: only the records of this block's form.
    .filter(|i| i.record.form.as_deref().unwrap_or("") == record_form)
    .collect();
    let recs: Vec<Record<'_>> = items.into_iter().map(|i| i.record).collect();
    let mut taken = Vec::new();
    let mut pages = block_pages(&without, st, ctx, &req, block, &scope, &recs, &mut taken)?;
    keep_unchanged_dates(doc, block, &mut pages);
    Ok((removal, pages))
}

/// The page stamps a regenerated page takes from the page it replaces when nothing else
/// differs (RPT-032).
const STAMP_KEYS: [&str; 4] = [
    "creator",
    "creation_date",
    "modification_date_automatic",
    "last_editor_sign_in_name",
];

/// What a page is, for comparing an updated page with the one it replaces: its properties
/// but the stamps and its revision data, and its contents' classes and properties, in a fixed order.
pub(crate) fn page_signature<'a>(
    page: &Object,
    contents: impl Iterator<Item = &'a Object>,
) -> Vec<String> {
    let own: Vec<String> = page
        .props
        .iter()
        .filter(|(k, _, _)| !STAMP_KEYS.contains(k) && !crate::revision::is_bookkeeping(k))
        .map(|(k, slot, v)| format!("{k}#{slot}={v:?}"))
        .collect();
    let mut inner: Vec<String> = contents
        .map(|o| {
            let props: Vec<String> = o
                .props
                .iter()
                .filter(|(k, _, _)| !crate::revision::is_bookkeeping(k))
                .map(|(k, slot, v)| format!("{k}#{slot}={v:?}"))
                .collect();
            format!("{}:{}", o.class, props.join(";"))
        })
        .collect();
    inner.sort();
    let mut out = own;
    out.push(String::new());
    out.extend(inner);
    out
}

/// RPT-032: a regenerated page whose content equals the page of its name it replaces keeps
/// that page's creation and modification stamps, so a filter on the modification date
/// finds exactly the report pages that changed.
fn keep_unchanged_dates(doc: &Document, block: ObjectId, pages: &mut [Change]) {
    let old: BTreeMap<String, (Vec<String>, &Object)> = pages_of(doc, block)
        .into_iter()
        .map(|p| {
            (
                PageRef(p).name().to_string(),
                (page_signature(p, doc.children(p.id)), p),
            )
        })
        .collect();
    let new_pages: Vec<(usize, ObjectId)> = pages
        .iter()
        .enumerate()
        .filter_map(|(n, c)| match c {
            Change::Insert(o) if o.class == class::PAGE => Some((n, o.id)),
            _ => None,
        })
        .collect();
    for (n, id) in new_pages {
        let contents: Vec<&Object> = pages
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) if o.parent == Some(id) => Some(o),
                _ => None,
            })
            .collect();
        let Change::Insert(page) = &pages[n] else {
            continue;
        };
        let Some((sig, before)) = old.get(PageRef(page).name()) else {
            continue;
        };
        if page_signature(page, contents.into_iter()) != *sig {
            continue;
        }
        let stamps: Vec<(&str, Value)> = STAMP_KEYS
            .iter()
            .filter_map(|k| Some((*k, before.get(k)?.clone())))
            .collect();
        if let Change::Insert(page) = &mut pages[n] {
            for (k, v) in stamps {
                page.props.insert_raw(k, 0, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(subpage: &str, from_first: bool) -> Output {
        Output {
            subpage: subpage.into(),
            from_first,
            ..Default::default()
        }
    }

    #[test]
    fn the_revision_overview_lists_each_completion() {
        // PDAT-056 AC: the overview lists the revision indices of the completed pages.
        use crate::revision as rv;
        let mut s = crate::command::Session::new(
            Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        let root = Object::new(class::PROJECT);
        let r = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(r);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let p = page.id;
        s.commit_system("root", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let scheme = rv::IndexScheme::parse("A-Z", 0, '0').unwrap();
        for index in ["A", "B"] {
            let data = rv::Completion {
                index: index.into(),
                ..Default::default()
            };
            let c = rv::complete_pages(&s.doc, &[p], &data, &scheme);
            s.commit_system("complete", c).unwrap();
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let items = records(
            &ctx,
            REVISION_OVERVIEW,
            &RecordSettings::default(),
            &Form::new("f", REVISION_OVERVIEW),
        );
        let indices: Vec<&str> = items
            .iter()
            .map(|i| {
                let slot = i.record.slots["record"];
                i.record.objects["page"][0]
                    .props
                    .get(rv::INDEX_KEY, slot)
                    .and_then(Value::as_text)
                    .unwrap_or("")
            })
            .collect();
        assert_eq!(indices, ["A", "B"]);
        assert!(RESOLVED_TYPES.contains(&REVISION_OVERVIEW));
        drop(items);
        drop(ctx);
        // PDAT-049: with the form's property the deleted pages follow, by full name.
        let (_, c) = rv::generate(&s.doc, r, "R1", &Default::default(), "me", 1).unwrap();
        s.commit_system("revision", c).unwrap();
        s.commit("delete", vec![Change::Remove(p)]).unwrap();
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let names = |deleted_pages: bool| -> Vec<Option<Value>> {
            let form = Form {
                deleted_pages,
                ..Form::new("f", REVISION_OVERVIEW)
            };
            records(&ctx, REVISION_OVERVIEW, &RecordSettings::default(), &form)
                .iter()
                .map(|i| {
                    let page = i.record.objects["page"][0];
                    crate::derived::value(&ctx, page, crate::derived::PAGE_NAME_FULL_KEY, 1)
                })
                .collect()
        };
        assert_eq!(names(true), [Some(Value::Text("/1".into()))]);
        assert!(names(false).is_empty());
    }

    #[test]
    fn the_project_options_overview_lists_options_and_filters_the_switched_on() {
        // MAC-031 AC: with the filter on "switched on", only switched-on options are
        // listed; each record has its group, sections and placeholders.
        use crate::options as po;
        use crate::value::MlText;
        let mut s = crate::command::Session::new(
            Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        let root = Object::new(class::PROJECT);
        let r = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(r);
        let p = page.id;
        s.commit_system("root", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let (ph, c) = crate::placeholder::new(
            p,
            seized_geom::Point::new(0.0, 0.0),
            "Motor",
            &crate::placeholder::Data::default(),
        );
        s.commit("ph", vec![c]).unwrap();
        let (g, c) = po::new_group(&s.doc, r, "Voltage", &MlText::default()).unwrap();
        s.commit("g", vec![c]).unwrap();
        let (o1, c) = po::new_option(&s.doc, r, "400 V", &MlText::default(), Some(g)).unwrap();
        s.commit("o1", c).unwrap();
        let (_, c) = po::new_section(&s.doc, r, o1, "Supply", &MlText::default(), &[p]).unwrap();
        s.commit("s", c).unwrap();
        let (_, c) = po::new_option(&s.doc, r, "480 V", &MlText::default(), Some(g)).unwrap();
        s.commit("o2", c).unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt.clone());
        let form = Form::new("f", PROJECT_OPTIONS_OVERVIEW);
        let all = records(
            &ctx,
            PROJECT_OPTIONS_OVERVIEW,
            &RecordSettings::default(),
            &form,
        );
        let names: Vec<&str> = all.iter().map(|i| i.record.name.as_str()).collect();
        assert_eq!(names, ["400 V", "480 V"]);
        assert!(all.iter().all(|i| i.record.group == "Voltage"));
        let first = &all[0].record.objects;
        assert_eq!(first["project_option_section"].len(), 1);
        assert_eq!(
            first["placeholder_object"][0].id, ph,
            "the placeholder on its page"
        );
        let yes = Value::Bool(true).display(&fmt);
        let only_on = ReportSettings {
            filter: Some(crate::filter::Filter {
                rows: vec![crate::filter::Row::Criterion(
                    crate::filter::Criterion::new(po::ON_KEY, crate::filter::Operator::Equal, &yes),
                )],
            }),
            ..Default::default()
        };
        let on = apply_settings(all, &only_on, &fmt);
        let names: Vec<&str> = on.iter().map(|i| i.record.name.as_str()).collect();
        assert_eq!(names, ["480 V"], "the new option is on, its peer off");
    }

    #[test]
    fn page_names_follow_the_subpage_rules() {
        // RPT-020 acceptance: three strips of two, one and two pages with numeric subpages
        // give 1, 1.1, 5, 6, 6.1 (pages 2 to 4 taken).
        let taken = |n: &str| ["2", "3", "4"].contains(&n);
        let o = out("number", false);
        let mut names = Vec::new();
        let mut used: Vec<String> = Vec::new();
        for (start, n) in [(Some("1"), 2), (None, 1), (None, 2)] {
            let last = used
                .iter()
                .filter_map(|x| x.split('.').next()?.parse::<u64>().ok())
                .chain([4])
                .max()
                .unwrap();
            let is_taken = |x: &str| taken(x) || used.iter().any(|u| u == x);
            let got = page_names(
                is_taken,
                start,
                if start.is_some() { 0 } else { last },
                n,
                &o,
            );
            used.extend(got.clone());
            names.extend(got);
        }
        assert_eq!(names, ["1", "1.1", "5", "6", "6.1"]);
        // Without a subpage every page takes the next free main name.
        assert_eq!(
            page_names(taken, Some("1"), 0, 4, &out("none", false)),
            ["1", "5", "6", "7"]
        );
        // From the first page: 2.a, 2.b, 2.c.
        assert_eq!(
            page_names(|_| false, Some("2"), 0, 3, &out("lower", true)),
            ["2.a", "2.b", "2.c"]
        );
        // RPT-019 acceptance: a taken start takes the next free name.
        assert_eq!(
            page_names(|n| n == "7", Some("7"), 0, 1, &out("none", false)),
            ["8"]
        );
    }

    #[test]
    fn blank_pages_and_rounding_place_an_appended_block() {
        // RPT-020: blank 4, round 10: after page 47 the report starts at 60, after 45 at 50.
        let o = Output {
            blank: 4,
            round: 10,
            ..Default::default()
        };
        assert_eq!(page_names(|_| false, None, 47, 1, &o), ["60"]);
        assert_eq!(page_names(|_| false, None, 45, 1, &o), ["50"]);
    }

    #[test]
    fn output_settings_round_trip_per_report_type() {
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let o = Output {
            form: "Parts".into(),
            subpage: "number".into(),
            ..Default::default()
        };
        let v = with_output(&settings, PARTS_LIST, o.clone());
        settings.set(OUTPUT_SETTING, v).unwrap();
        assert_eq!(output(&settings, PARTS_LIST), o);
        assert_eq!(output(&settings, "cable_overview"), Output::default());
    }

    #[test]
    fn a_parts_list_spans_three_pages_and_updates_after_a_change() {
        // T5.18 AC: a parts list spans three pages automatically; it updates after a change.
        use crate::block_format::{BlockFormat, Element, PropertyElement};
        use crate::command::Session;
        use crate::form::{Display, PlaceholderText, Summation};
        use crate::format::Choice;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        page.props
            .insert_raw("page_type", 0, Value::Text("schematic".into()));
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        // Five devices with a part each, and the project's copies of the parts.
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        let mut functions = Vec::new();
        for n in 1..=5 {
            let tag = [(Block::Device, format!("K{n}"))];
            let (f, c) =
                crate::function::create(&s.doc, page_id, coil, &tag, &Default::default()).unwrap();
            s.commit("f", c).unwrap();
            let (_, Change::Insert(p)) =
                crate::parts::new_part(&central, db_id, &format!("P{n}"), "").unwrap()
            else {
                panic!()
            };
            central.insert(p);
            let mut c = crate::part_reference::store_parts(
                &s.doc,
                &central,
                &[(format!("P{n}"), String::new())],
            )
            .unwrap();
            c.extend(
                crate::part_reference::set_rows(
                    &s.doc,
                    f,
                    &[crate::part_reference::Row::new(&format!("P{n}"), "")],
                )
                .unwrap(),
            );
            s.commit("part", c).unwrap();
            functions.push(f);
        }
        let mut form = Form::new("Parts", PARTS_LIST);
        form.rows = 2;
        form.row_height = 5.0;
        form.placeholders.push(PlaceholderText {
            at: seized_geom::pt(20.0, 250.0),
            element: "part".into(),
            index: 0,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: crate::parts::NUMBER_KEY.into(),
                    slot: 0,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let st = PageStructure::default();
        let generate_now = |s: &Session| {
            let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
            let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
            let req = Request {
                report_type: PARTS_LIST.into(),
                form: &form,
                partial_form: None,
                own_forms: &[],
                output: Output {
                    subpage: "number".into(),
                    ..Default::default()
                },
                start_structure: Vec::new(),
                start_name: Some("10".into()),
                use_form: false,
                settings: ReportSettings::default(),
                identical: "=".into(),
                group_offset: 0,
                part_graphics: &Default::default(),
                record_settings: RecordSettings::default(),
                replace_connections: Default::default(),
                variable_values: Default::default(),
                creator: "me".into(),
                now: 0,
                lang: Lang::new("en"),
            };
            generate(&s.doc, &st, &ctx, &req).unwrap()
        };
        let (changes, blocks) = generate_now(&s);
        s.commit("report", changes).unwrap();
        assert_eq!(blocks.len(), 1);
        let names = |s: &Session| {
            let mut v: Vec<String> = pages_of(&s.doc, blocks[0])
                .iter()
                .map(|p| PageRef(p).name().to_string())
                .collect();
            v.sort();
            v
        };
        assert_eq!(names(&s), ["10", "10.1", "10.2"]);
        let texts: Vec<String> = pages_of(&s.doc, blocks[0])
            .iter()
            .flat_map(|p| s.doc.children(p.id))
            .filter(|o| o.class == class::TEXT)
            .map(|o| crate::text::content_of(o, &Lang::new("en")))
            .collect();
        assert_eq!(texts.len(), 5);
        assert!(texts.contains(&"P3".to_string()));
        // EDT-036, EDT-038: the entry of P3 leads to its part, the device's part assemblies
        // list it, and the device's Go to list holds no entry (the form reads parts only).
        let p3 = crate::part_reference::stored(&s.doc, "P3", "").unwrap().id;
        let entries = entries_of(&s.doc, p3);
        assert_eq!(entries.len(), 1);
        let entry = entries[0].id;
        let c = crate::device_tag::Completion::default();
        assert_eq!(crate::find::counterpiece(&s.doc, entry, &c), Some(p3));
        let order: Vec<ObjectId> = crate::page::pages(&s.doc, &st)
            .iter()
            .map(|p| p.0.id)
            .collect();
        let go = |which| crate::find::go_to_list(&s.doc, functions[2], which, &c, &order);
        assert_eq!(go(crate::find::GoTo::PartAssemblies), [entry]);
        assert!(!go(crate::find::GoTo::CrossReferenced).contains(&entry));
        // From the entry itself, the part assemblies of P3's device.
        assert_eq!(
            crate::find::go_to_list(&s.doc, entry, crate::find::GoTo::PartAssemblies, &c, &order),
            Vec::<ObjectId>::new(),
            "a part is no device: it has no part assemblies of its own"
        );
        let update_at = |s: &mut Session, now: i64| {
            let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
            let (removal, pages) = {
                let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
                update(
                    &s.doc,
                    &st,
                    &ctx,
                    blocks[0],
                    &form,
                    &Output {
                        subpage: "number".into(),
                        ..Default::default()
                    },
                    &Stamp {
                        part_graphics: Default::default(),
                        creator: "me".into(),
                        now,
                        lang: Lang::new("en"),
                        identical: "=".into(),
                        record_settings: RecordSettings::default(),
                        replace_connections: Default::default(),
                        variable_values: Default::default(),
                    },
                )
                .unwrap()
            };
            let mut all = removal;
            all.extend(pages);
            s.commit("update", all).unwrap();
        };
        let dates = |s: &Session| {
            let mut v: Vec<(String, Option<Value>)> = pages_of(&s.doc, blocks[0])
                .iter()
                .map(|p| {
                    (
                        PageRef(p).name().to_string(),
                        p.get("modification_date_automatic").cloned(),
                    )
                })
                .collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        // RPT-032 acceptance: an update without a data change keeps the modification dates.
        let before = dates(&s);
        update_at(&mut s, 1);
        assert_eq!(dates(&s), before);
        // A device loses its part: the update makes two pages, both changed.
        let c = crate::part_reference::set_rows(&s.doc, functions[0], &[]).unwrap();
        s.commit("remove", c).unwrap();
        update_at(&mut s, 2);
        assert!(
            dates(&s)
                .iter()
                .all(|(_, d)| *d == Some(Value::DateTime(2)))
        );
        assert_eq!(names(&s), ["10", "10.1"]);
        // Deleting the block removes it with its pages.
        let c = delete(&s.doc, blocks[0]);
        s.commit("delete", c).unwrap();
        assert!(pages_of(&s.doc, blocks[0]).is_empty());
        assert!(report_blocks(&s.doc).is_empty());
    }

    #[test]
    fn placeholders_show_as_graphics_images_qr_codes_and_hyperlinks() {
        // MD-041 acceptance: index 2 mapped to a symbol; its placeholder renders that symbol.
        // GED-043, GED-045, GED-047: placeholders shown as QR code and hyperlink on report
        // pages.
        use crate::command::Session;
        use crate::form::{
            AlignmentBox, Display, GraphicRef, GraphicSource, IndexGraphic, PlaceholderText,
            Summation,
        };
        use crate::format::Choice;
        use crate::symbol::{Symbol, SymbolLibrary, Variant, VariantName};
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let mut lib = SymbolLibrary::new("Forms", "");
        let mut v = Variant::default();
        v.shapes.push(seized_geom::Shape::Circle {
            center: seized_geom::pt(0.0, 0.0),
            radius: 2.0,
        });
        lib.symbols.insert(
            7,
            Symbol {
                number: 7,
                name: "Screw".into(),
                description: String::new(),
                function: None,
                point_descriptions: Vec::new(),
                default_variant: None,
                prevent_placement: false,
                logic: Vec::new(),
                arrangements: Vec::new(),
                default_arrangements: Default::default(),
                block_formats: Vec::new(),
                connection: None,
                pct_type: None,
                variants: [(VariantName::A, v)].into_iter().collect(),
            },
        );
        let c = crate::project_symbols::add(&s.doc, root_id, &lib)
            .unwrap()
            .1;
        s.commit("lib", c).unwrap();
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let (f, c) = crate::function::create(
            &s.doc,
            page_id,
            coil,
            &[(Block::Device, "K1".into())],
            &Default::default(),
        )
        .unwrap();
        s.commit("f", c).unwrap();
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        let (_, Change::Insert(p)) =
            crate::parts::new_part(&central, db_id, "https://example.com/p1", "").unwrap()
        else {
            panic!()
        };
        central.insert(p);
        let mut c = crate::part_reference::store_parts(
            &s.doc,
            &central,
            &[("https://example.com/p1".into(), String::new())],
        )
        .unwrap();
        c.extend(
            crate::part_reference::set_rows(
                &s.doc,
                f,
                &[crate::part_reference::Row::new(
                    "https://example.com/p1",
                    "",
                )],
            )
            .unwrap(),
        );
        s.commit("part", c).unwrap();
        let number = |at: seized_geom::Point, display: Display, boxed: bool| PlaceholderText {
            at,
            element: "part".into(),
            index: 0,
            format: crate::block_format::BlockFormat {
                elements: vec![crate::block_format::Element::Property(
                    crate::block_format::PropertyElement {
                        path: Vec::new(),
                        key: crate::parts::NUMBER_KEY.into(),
                        slot: 0,
                        options: Default::default(),
                    },
                )],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: boxed.then_some(AlignmentBox {
                width: 20.0,
                height: 20.0,
                remove_breaks: true,
                draw: false,
                wrap: false,
            }),
            display: display.code(),
            graphic: None,
        };
        let mut form = Form::new("Parts", PARTS_LIST);
        form.placeholders = vec![
            PlaceholderText {
                graphic: Some(GraphicSource::Index(2)),
                ..number(seized_geom::pt(10.0, 250.0), Display::Text, false)
            },
            number(seized_geom::pt(50.0, 250.0), Display::Qr, true),
            number(seized_geom::pt(100.0, 250.0), Display::Hyperlink, false),
        ];
        form.index_graphics.push(IndexGraphic {
            index: 2,
            description: String::new(),
            graphic: GraphicRef {
                library: "Forms".into(),
                symbol: 7,
                variant: VariantName::A,
            },
        });
        assert_eq!(form.graphic_libraries(), ["Forms"]);
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let req = Request {
            report_type: PARTS_LIST.into(),
            form: &form,
            partial_form: None,
            own_forms: &[],
            output: Output::default(),
            start_structure: Vec::new(),
            start_name: Some("10".into()),
            use_form: false,
            settings: ReportSettings::default(),
            identical: "=".into(),
            group_offset: 0,
            part_graphics: &Default::default(),
            record_settings: RecordSettings::default(),
            replace_connections: Default::default(),
            variable_values: Default::default(),
            creator: "me".into(),
            now: 0,
            lang: Lang::new("en"),
        };
        let (changes, blocks) = generate(&s.doc, &PageStructure::default(), &ctx, &req).unwrap();
        drop(ctx);
        s.commit("report", changes).unwrap();
        let content: Vec<&Object> = pages_of(&s.doc, blocks[0])
            .iter()
            .flat_map(|p| s.doc.children(p.id))
            .collect();
        let circle = content
            .iter()
            .find_map(|o| match crate::graphics::shape_of(o) {
                Some(seized_geom::Shape::Circle { center, radius }) => Some((*center, *radius)),
                _ => None,
            });
        assert_eq!(circle, Some((seized_geom::pt(10.0, 250.0), 2.0)));
        let qr: Vec<&&Object> = content
            .iter()
            .filter(|o| o.class == class::QR_CODE)
            .collect();
        assert_eq!(qr.len(), 1);
        assert_eq!(qr[0].text(crate::qr::CONTENT_KEY), "https://example.com/p1");
        let link = content
            .iter()
            .find(|o| crate::text::hyperlink_of(o).is_some())
            .expect("the hyperlink text");
        assert_eq!(
            crate::text::hyperlink_of(link),
            Some("https://example.com/p1")
        );
    }

    #[test]
    fn report_settings_filter_sort_break_and_describe_pages() {
        // RPT-024 acceptance in kind: a filter limits the records; RPT-025: sorting orders
        // them and a page-break scheme starts a new page where its value changes; MD-038,
        // RPT-019: pages get the form's automatic description; settings stay on the block.
        use crate::command::Session;
        use crate::form::{DescriptionElement, Display, PlaceholderText, Summation};
        use crate::format::Choice;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        // K1..K4 with parts of types B, A, B, A; K4's part is filtered out by its maker.
        for (n, ty, maker) in [(1, "B", "X"), (2, "A", "X"), (3, "B", "X"), (4, "A", "Y")] {
            let (f, c) = crate::function::create(
                &s.doc,
                page_id,
                coil,
                &[(Block::Device, format!("K{n}"))],
                &Default::default(),
            )
            .unwrap();
            s.commit("f", c).unwrap();
            let (_, Change::Insert(mut p)) =
                crate::parts::new_part(&central, db_id, &format!("P{n}"), "").unwrap()
            else {
                panic!()
            };
            p.props
                .insert_raw("part.type_number", 0, Value::Text(ty.into()));
            p.props
                .insert_raw("part.manufacturer", 0, Value::Text(maker.into()));
            central.insert(p);
            let mut c = crate::part_reference::store_parts(
                &s.doc,
                &central,
                &[(format!("P{n}"), String::new())],
            )
            .unwrap();
            c.extend(
                crate::part_reference::set_rows(
                    &s.doc,
                    f,
                    &[crate::part_reference::Row::new(&format!("P{n}"), "")],
                )
                .unwrap(),
            );
            s.commit("part", c).unwrap();
        }
        let mut form = Form::new("Parts", PARTS_LIST);
        form.rows = 10;
        form.placeholders.push(PlaceholderText {
            at: seized_geom::pt(20.0, 250.0),
            element: "part".into(),
            index: 0,
            format: crate::block_format::BlockFormat {
                elements: vec![crate::block_format::Element::Property(
                    crate::block_format::PropertyElement {
                        path: Vec::new(),
                        key: crate::parts::NUMBER_KEY.into(),
                        slot: 0,
                        options: Default::default(),
                    },
                )],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        form.page_description = vec![
            DescriptionElement::FirstDataName,
            DescriptionElement::Separator {
                text: "-".into(),
                length: 0,
            },
            DescriptionElement::LastDataName,
        ];
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let report_settings = ReportSettings {
            filter: Some(crate::filter::Filter {
                rows: vec![crate::filter::Row::Criterion(
                    crate::filter::Criterion::new(
                        "part.manufacturer",
                        crate::filter::Operator::Equal,
                        "X",
                    ),
                )],
            }),
            sorting: vec!["part.type_number".into(), crate::parts::NUMBER_KEY.into()],
            page_break: vec!["part.type_number".into()],
            numbering_restart: Vec::new(),
            description: None,
            cables: CableParts::default(),
            ..Default::default()
        };
        let req = Request {
            report_type: PARTS_LIST.into(),
            form: &form,
            partial_form: None,
            own_forms: &[],
            output: Output::default(),
            start_structure: Vec::new(),
            start_name: Some("10".into()),
            use_form: false,
            settings: report_settings.clone(),
            identical: "=".into(),
            group_offset: 0,
            part_graphics: &Default::default(),
            record_settings: RecordSettings::default(),
            replace_connections: Default::default(),
            variable_values: Default::default(),
            creator: "me".into(),
            now: 0,
            lang: Lang::new("en"),
        };
        let (changes, blocks) = generate(&s.doc, &PageStructure::default(), &ctx, &req).unwrap();
        drop(ctx);
        s.commit("report", changes).unwrap();
        let mut pages: Vec<(String, String, Vec<String>)> = pages_of(&s.doc, blocks[0])
            .iter()
            .map(|p| {
                let mut texts: Vec<String> = s
                    .doc
                    .children(p.id)
                    .filter(|o| o.class == class::TEXT)
                    .map(|o| crate::text::content_of(o, &Lang::new("en")))
                    .collect();
                texts.sort();
                (
                    PageRef(p).name().to_string(),
                    PageRef(p)
                        .description(&Lang::new("en"), &Lang::new("en"))
                        .to_string(),
                    texts,
                )
            })
            .collect();
        pages.sort();
        assert_eq!(
            pages,
            [
                ("10".into(), "P2-P2".into(), vec!["P2".to_string()]),
                ("11".into(), "P1-P3".into(), vec!["P1".into(), "P3".into()]),
            ],
            "type A first, a new page for type B, P4 filtered out"
        );
        let b = s.doc.get(blocks[0]).unwrap();
        assert_eq!(ReportSettings::of_block(b), report_settings);
    }

    #[test]
    fn identifier_depths_and_placement_choose_what_sorts() {
        // RPT-018: per block a depth (full, main, sub-identifier); "use placement" sorts by
        // the page's identifiers.
        assert_eq!(Depth::Full.cut("A1.B2.C3"), "A1.B2.C3");
        assert_eq!(Depth::Main.cut("A1.B2.C3"), "A1");
        assert_eq!(Depth::Sub.cut("A1.B2.C3"), "A1.B2");
        let item = |device: &str, page: &str| Item {
            record: Record::default(),
            identifiers: vec![(Block::FunctionDesignation, device.into())],
            placement: vec![(Block::FunctionDesignation, page.into())],
            output_group: String::new(),
            ends: Vec::new(),
        };
        let mut sorting = Sorting {
            blocks: vec![Block::FunctionDesignation.key().into()],
            ..Default::default()
        };
        sorting
            .depths
            .insert(Block::FunctionDesignation.key().into(), Depth::Main);
        let scopes = |s: &Sorting| -> Vec<Scope> {
            blocks(
                vec![item("A1.X", "P1"), item("A1.Y", "P2"), item("B1", "P1")],
                s,
            )
            .into_iter()
            .map(|b| b.scope)
            .collect()
        };
        assert_eq!(
            scopes(&sorting),
            [
                vec![(Block::FunctionDesignation, "A1".to_string())],
                vec![(Block::FunctionDesignation, "B1".to_string())],
            ]
        );
        sorting.use_placement = true;
        sorting.depths.clear();
        assert_eq!(
            scopes(&sorting),
            [
                vec![(Block::FunctionDesignation, "P1".to_string())],
                vec![(Block::FunctionDesignation, "P2".to_string())],
            ]
        );
    }

    #[test]
    fn adjacent_connections_of_one_cable_make_one_cable_line() {
        // MD-045 acceptance: two adjacent rows of cable W1 give one line; W2's row its own.
        // A fork joins the rows of one target with a spine and one stem.
        use crate::format::Choice;
        let marker =
            |text: &str, y: f64, display: crate::form::Display, h: f64| form_fill::Placed {
                text: text.into(),
                at: seized_geom::pt(10.0, y),
                size: 2.0,
                align: 0,
                angle: 0.0,
                display: display.code(),
                box_size: Some((6.0, h)),
                graphic: None,
                source: None,
            };
        let line = crate::form::Display::CableLine;
        let lines = forks_and_cable_lines(&[
            marker("W1", 100.0, line, 0.0),
            marker("W1", 95.0, line, 0.0),
            marker("W2", 90.0, line, 0.0),
        ]);
        assert_eq!(
            lines,
            [
                (seized_geom::pt(13.0, 101.0), seized_geom::pt(13.0, 94.0)),
                (seized_geom::pt(13.0, 91.0), seized_geom::pt(13.0, 89.0)),
            ]
        );
        // With a box height, one slanted line of the same length however many rows.
        let slanted = forks_and_cable_lines(&[
            marker("W1", 100.0, line, 4.0),
            marker("W1", 95.0, line, 4.0),
        ]);
        assert_eq!(
            slanted,
            [(seized_geom::pt(10.0, 102.0), seized_geom::pt(16.0, 98.0))]
        );
        let fork = crate::form::Display::ConnectionFork;
        let forks = forks_and_cable_lines(&[
            marker("M1", 100.0, fork, 0.0),
            marker("M1", 96.0, fork, 0.0),
        ]);
        assert_eq!(forks.len(), 4, "two prongs, the spine, the stem");
        assert!(forks.contains(&(seized_geom::pt(13.0, 98.0), seized_geom::pt(16.0, 98.0))));
    }

    #[test]
    fn the_type_order_is_the_projects_with_the_table_of_contents_last() {
        // RPT-020: the row order is the generation order; the table of contents is last.
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let order = type_order(&settings);
        assert_eq!(order.len(), RESOLVED_TYPES.len());
        assert_eq!(order.last().unwrap(), TABLE_OF_CONTENTS);
        settings
            .set(
                TYPE_ORDER_SETTING,
                Value::Text(format!("{DEVICE_TAG_LIST}\n{TABLE_OF_CONTENTS}\nnonsense")),
            )
            .unwrap();
        let order = type_order(&settings);
        assert_eq!(order[0], DEVICE_TAG_LIST);
        assert_eq!(order.last().unwrap(), TABLE_OF_CONTENTS);
        let up = moved(&order, PARTS_LIST, true);
        assert_eq!(&up[..2], [PARTS_LIST, DEVICE_TAG_LIST]);
        assert_eq!(moved(&up, PARTS_LIST, true), up, "already first");
        let n = order.len();
        let down = moved(&order, &order[n - 2], false);
        assert_eq!(down, order, "the table of contents stays last");
    }

    #[test]
    fn object_identifier_sorting_makes_a_block_per_object() {
        // RPT-018: one block per record object, scoped by it as the object identifier.
        let item = |device: &str| Item {
            record: Record {
                device: device.into(),
                ..Record::default()
            },
            identifiers: vec![(Block::FunctionalAssignment, "A1".into())],
            placement: Vec::new(),
            output_group: String::new(),
            ends: Vec::new(),
        };
        let sorting = Sorting {
            object_identifier: true,
            blocks: vec![Block::FunctionalAssignment.key().into()],
            ..Default::default()
        };
        let scopes: Vec<Scope> = blocks(vec![item("-K1"), item("-K2"), item("-K1")], &sorting)
            .into_iter()
            .map(|b| b.scope)
            .collect();
        assert_eq!(
            scopes,
            [
                vec![(Block::ObjectIdentifier, "-K1".to_string())],
                vec![(Block::ObjectIdentifier, "-K2".to_string())],
            ]
        );
    }

    #[test]
    fn source_and_target_sort_a_cable_under_each_end() {
        // RPT-018 "use source/target": a cable whose ends lie in =A1 and =B1 appears in
        // both blocks; ends in one block put it there once; items without ends keep their own.
        let fd = |v: &str| vec![(Block::FunctionDesignation, v.to_string())];
        let item = |own: &str, ends: &[&str], name: &str| Item {
            record: Record {
                name: name.into(),
                ..Record::default()
            },
            identifiers: fd(own),
            placement: Vec::new(),
            output_group: String::new(),
            ends: ends.iter().map(|e| fd(e)).collect(),
        };
        let mut sorting = Sorting {
            blocks: vec![Block::FunctionDesignation.key().into()],
            ..Default::default()
        };
        let run = |s: &Sorting| -> Vec<(Scope, Vec<String>)> {
            blocks(
                vec![
                    item("C1", &["A1", "B1"], "W1"),
                    item("C1", &["A1", "A1"], "W2"),
                    item("C1", &[], "W3"),
                ],
                s,
            )
            .into_iter()
            .map(|b| (b.scope, b.records.iter().map(|r| r.name.clone()).collect()))
            .collect()
        };
        assert_eq!(
            run(&sorting),
            [(fd("C1"), vec!["W1".into(), "W2".into(), "W3".into()])]
        );
        sorting.use_source_target = true;
        assert_eq!(
            run(&sorting),
            [
                (fd("A1"), vec!["W1".into(), "W2".into()]),
                (fd("B1"), vec!["W1".into()]),
                (fd("C1"), vec!["W3".into()]),
            ]
        );
    }

    #[test]
    fn the_placeholder_overview_lists_each_placeholder_with_its_page() {
        // MAC-023: name, last selected value set (the placeholder's) and placement (its page).
        use crate::command::Session;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let pid = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let mut c = Vec::new();
        for name in ["Motor", "Feeder"] {
            let (_, ch) = crate::placeholder::new(
                pid,
                seized_geom::Point::new(0.0, 0.0),
                name,
                &Default::default(),
            );
            c.push(ch);
        }
        s.commit("placeholders", c).unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::new(
            crate::value::Lang::new("en"),
            crate::value::Lang::new("en"),
        );
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let items = records(
            &ctx,
            PLACEHOLDER_OVERVIEW,
            &RecordSettings::default(),
            &Form::new("f", PLACEHOLDER_OVERVIEW),
        );
        let names: Vec<&str> = items.iter().map(|i| i.record.name.as_str()).collect();
        assert_eq!(names, ["Feeder", "Motor"]);
        assert!(items.iter().all(|i| i.record.objects["page"][0].id == pid));
        assert!(RESOLVED_TYPES.contains(&PLACEHOLDER_OVERVIEW));
    }

    #[test]
    fn overview_reports_resolve_their_records() {
        // T5.20 (RPT-016): the table of contents, summarized parts list, manufacturer/supplier
        // list, device tag list, symbol overview and forms documentation.
        use crate::command::Session;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut changes = vec![Change::Insert(root)];
        let mut pages = Vec::new();
        for name in ["2", "1"] {
            let mut page = Object::new(class::PAGE);
            page.parent = Some(root_id);
            page.props
                .insert_raw("page_name", 0, Value::Text(name.into()));
            page.props
                .insert_raw("page_type", 0, Value::Text("schematic".into()));
            pages.push(page.id);
            changes.push(Change::Insert(page));
        }
        s.commit_system("p", changes).unwrap();
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        for (number, manufacturer, supplier) in [("P2", "SIE", "RS"), ("P1", "ABB", "")] {
            let (_, Change::Insert(mut p)) =
                crate::parts::new_part(&central, db_id, number, "").unwrap()
            else {
                panic!()
            };
            p.props.insert_raw(
                crate::parts::MANUFACTURER_KEY,
                0,
                Value::Text(manufacturer.into()),
            );
            p.props
                .insert_raw(crate::parts::SUPPLIER_KEY, 0, Value::Text(supplier.into()));
            central.insert(p);
        }
        for (tag, part) in [("K2", "P1"), ("K1", "P2"), ("K3", "P1")] {
            let tag = [(Block::Device, tag.to_string())];
            let (f, c) =
                crate::function::create(&s.doc, pages[1], coil, &tag, &Default::default()).unwrap();
            s.commit("f", c).unwrap();
            let mut c = crate::part_reference::store_parts(
                &s.doc,
                &central,
                &[(part.to_string(), String::new())],
            )
            .unwrap();
            c.extend(
                crate::part_reference::set_rows(
                    &s.doc,
                    f,
                    &[crate::part_reference::Row::new(part, "")],
                )
                .unwrap(),
            );
            s.commit("part", c).unwrap();
        }
        let lib = crate::symbol_starter::library();
        let (_, c) = crate::project_symbols::add(&s.doc, root_id, &lib).unwrap();
        s.commit_system("library", c).unwrap();
        for name in ["Parts B", "Parts A"] {
            let c = crate::form::store_copy(&s.doc, &Form::new(name, PARTS_LIST)).unwrap();
            s.commit("form", c).unwrap();
        }
        for name in ["Frame B", "Frame A"] {
            let mut frame = crate::plot_frame::built_in()[0].clone();
            frame.name = name.into();
            let c = crate::plot_frame::store_copy(&s.doc, &frame).unwrap();
            s.commit("frame", c).unwrap();
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let names = |t: &str| -> Vec<String> {
            records(&ctx, t, &RecordSettings::default(), &Form::new("f", t))
                .into_iter()
                .map(|i| i.record.name)
                .collect()
        };
        assert_eq!(names(TABLE_OF_CONTENTS), ["1", "2"], "pages in page order");
        assert_eq!(names(MANUFACTURER_SUPPLIER_LIST), ["ABB", "RS", "SIE"]);
        assert_eq!(names(FORMS_DOCUMENTATION), ["Parts A", "Parts B"]);
        assert_eq!(names(PLOT_FRAME_DOCUMENTATION), ["Frame A", "Frame B"]);
        let tags = names(DEVICE_TAG_LIST);
        assert_eq!(tags.len(), 3);
        for (t, want) in tags.iter().zip(["K1", "K2", "K3"]) {
            assert!(t.ends_with(want), "{t} by device tag");
        }
        let devices = records(
            &ctx,
            DEVICE_TAG_LIST,
            &RecordSettings::default(),
            &Form::new("f", DEVICE_TAG_LIST),
        );
        assert!(
            devices
                .iter()
                .all(|i| i.record.objects.contains_key("part"))
        );
        // Summed by the form (MD-051): one group per part number, in order.
        let groups: Vec<String> = records(
            &ctx,
            SUMMARIZED_PARTS_LIST,
            &RecordSettings::default(),
            &Form::new("f", SUMMARIZED_PARTS_LIST),
        )
        .into_iter()
        .map(|i| i.record.group)
        .collect();
        assert_eq!(groups, ["P1", "P1", "P2"]);
        let symbols = records(
            &ctx,
            SYMBOL_OVERVIEW,
            &RecordSettings::default(),
            &Form::new("f", SYMBOL_OVERVIEW),
        );
        assert_eq!(symbols.len(), lib.symbols.len());
        assert!(symbols.iter().all(|i| i.record.group == lib.name));
        let numbers: Vec<i64> = symbols
            .iter()
            .map(|i| {
                i.record.objects["symbol"][0]
                    .get(crate::project_symbols::NUMBER_KEY)
                    .and_then(Value::as_int)
                    .unwrap()
            })
            .collect();
        assert!(numbers.windows(2).all(|w| w[0] < w[1]), "by number");
        // DEV-060: a part the project lacks leaves a gap only when output by position. K1
        // gets a second row, P9, which the project does not hold.
        let k1 = s
            .doc
            .of_class(crate::function::CLASS)
            .find(|f| crate::device_tag::shown(&s.doc, f, &ctx.completion).ends_with("K1"))
            .unwrap()
            .id;
        let rows = [
            crate::part_reference::Row::new("P9", ""),
            crate::part_reference::Row::new("P2", ""),
        ];
        let c = crate::part_reference::set_rows(&s.doc, k1, &rows).unwrap();
        drop(ctx);
        s.commit("rows", c).unwrap();
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let second_part = |by_position: bool| {
            let items = device_tag_list(&s.doc, &ctx.completion, by_position);
            let r = &items
                .iter()
                .find(|i| i.record.name.ends_with("K1"))
                .unwrap()
                .record;
            (
                r.object("part", 1)
                    .map(|p| p.text(crate::parts::NUMBER_KEY).to_string()),
                r.object("part", 2)
                    .map(|p| p.text(crate::parts::NUMBER_KEY).to_string()),
            )
        };
        assert_eq!(second_part(false), (Some("P2".into()), None));
        assert_eq!(second_part(true), (None, Some("P2".into())));
    }

    #[test]
    fn assemblies_break_up_by_their_layers_and_list_their_positions() {
        // PART-025 acceptance: a module set to "no" stays one line though the project breaks
        // up; "from settings" follows the project, to its level. RPT-016: the
        // assembly/module overview lists an assembly's positions.
        use crate::command::Session;
        use crate::format::Choice as _;
        use crate::part_structure::{BREAK_UP_KEYS, BreakUp as Choice, POSITIONS, Setting};
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        let mut ids = BTreeMap::new();
        for (number, kind) in [
            ("ASM", crate::parts::RecordType::Assembly),
            ("SUB", crate::parts::RecordType::Assembly),
            ("MOD", crate::parts::RecordType::Module),
            ("P1", crate::parts::RecordType::Component),
            ("P2", crate::parts::RecordType::Component),
            ("SUP", crate::parts::RecordType::Supplemental),
        ] {
            let (id, Change::Insert(mut p)) =
                crate::parts::new_part(&central, db_id, number, "").unwrap()
            else {
                panic!()
            };
            p.props
                .insert_raw(crate::parts::RECORD_TYPE_KEY, 0, Value::Int(kind.code()));
            central.insert(p);
            ids.insert(number, id);
        }
        let text = |v: &str| Value::Text(v.into());
        for (parent, child) in [
            ("ASM", "SUB"),
            ("ASM", "P1"),
            ("ASM", "SUP"),
            ("SUB", "P2"),
            ("MOD", "P1"),
        ] {
            let (_, c) = POSITIONS.add(
                &central,
                ids[parent],
                &[(crate::part_structure::POS_PART_KEY, text(child))],
            );
            let Change::Insert(o) = c else { panic!() };
            central.insert(o);
        }
        // PART-026: the assembly's parts list includes supplemental parts, its summarized
        // list does not.
        central.get_mut(ids["ASM"]).unwrap().props.insert_raw(
            BREAK_UP_KEYS[4],
            0,
            Value::Int(Choice::Yes.code()),
        );
        // CAB-016: P2 (a welded plug) is suppressed in the bill of materials.
        central.get_mut(ids["P2"]).unwrap().props.insert_raw(
            crate::parts::SUPPRESS_KEY,
            0,
            Value::Bool(true),
        );
        // The module is never broken up, whatever the settings.
        central.get_mut(ids["MOD"]).unwrap().props.insert_raw(
            BREAK_UP_KEYS[0],
            0,
            Value::Int(Choice::No.code()),
        );
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        for (tag, part) in [("K1", "ASM"), ("K2", "MOD")] {
            let tag = [(Block::Device, tag.to_string())];
            let (f, c) =
                crate::function::create(&s.doc, page_id, coil, &tag, &Default::default()).unwrap();
            s.commit("f", c).unwrap();
            let all: Vec<(String, String)> = ["ASM", "SUB", "MOD", "P1", "P2", "SUP"]
                .iter()
                .map(|n| (n.to_string(), String::new()))
                .collect();
            let mut c = crate::part_reference::store_parts(&s.doc, &central, &all).unwrap();
            c.extend(
                crate::part_reference::set_rows(
                    &s.doc,
                    f,
                    &[crate::part_reference::Row::new(part, "")],
                )
                .unwrap(),
            );
            s.commit("part", c).unwrap();
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let lines = |t: &str, level: Option<Setting>| -> Vec<String> {
            let parts = RecordSettings {
                break_up: level,
                break_up_summarized: level,
                ..Default::default()
            };
            records(&ctx, t, &parts, &Form::new("f", t))
                .into_iter()
                .map(|i| i.record.name)
                .collect()
        };
        assert_eq!(lines(PARTS_LIST, Some(Setting::No)), ["ASM", "MOD"]);
        assert_eq!(
            lines(PARTS_LIST, Some(Setting::Yes(1))),
            ["SUB", "P1", "SUP", "MOD"]
        );
        assert_eq!(
            lines(PARTS_LIST, Some(Setting::Yes(2))),
            ["P1", "SUP", "MOD"],
            "the suppressed P2 is never listed"
        );
        // The module's "no" is for the parts list: the summarized list has its own key.
        assert_eq!(
            lines(SUMMARIZED_PARTS_LIST, Some(Setting::Yes(2))),
            ["P1", "P1"]
        );
        // A broken-up line's record is the position naming its part.
        let items = records(
            &ctx,
            PARTS_LIST,
            &RecordSettings {
                break_up: Some(Setting::Yes(1)),
                ..Default::default()
            },
            &Form::new("f", PARTS_LIST),
        );
        assert_eq!(items[0].record.objects["record"][0].class, POSITIONS.class);
        // The overview: K1's assembly with its two positions, K2's module with one.
        let overview = records(
            &ctx,
            ASSEMBLY_MODULE_OVERVIEW,
            &RecordSettings::default(),
            &Form::new("f", ASSEMBLY_MODULE_OVERVIEW),
        );
        let rows: Vec<(String, String)> = overview
            .iter()
            .map(|i| {
                let number = |e: &str| {
                    i.record.objects[e][0]
                        .text(crate::parts::NUMBER_KEY)
                        .to_string()
                };
                (number("part_header_object"), number("part"))
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("ASM".to_string(), "SUB".to_string()),
                ("ASM".into(), "P1".into()),
                // PART-026: the overview documents what the assembly is made of.
                ("ASM".into(), "SUP".into()),
                ("MOD".into(), "P1".into()),
            ]
        );
    }

    #[test]
    fn sub_outputs_use_the_partial_output_form() {
        // RPT-020: a total table of contents uses the main form, the blocks per function
        // designation the partial-output form; an update keeps each block's form.
        let mut doc = Document::new();
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        for (name, fd) in [("1", "A1"), ("2", "A2")] {
            let mut page = Object::new(class::PAGE);
            page.parent = Some(root_id);
            page.props
                .insert_raw("page_name", 0, Value::Text(name.into()));
            page.props
                .insert_raw(Block::FunctionDesignation.key(), 0, Value::Text(fd.into()));
            doc.insert(page);
        }
        let main = Form::new("Contents", TABLE_OF_CONTENTS);
        let partial = Form::new("Contents per FD", TABLE_OF_CONTENTS);
        let output = Output {
            form: main.name.clone(),
            partial_form: partial.name.clone(),
            sorting: Sorting {
                total: true,
                blocks: vec![Block::FunctionDesignation.key().into()],
                ..Default::default()
            },
            ..Default::default()
        };
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&doc, &settings, fmt);
        let req = Request {
            report_type: TABLE_OF_CONTENTS.into(),
            form: &main,
            partial_form: Some(&partial),
            own_forms: &[],
            output: output.clone(),
            start_structure: Vec::new(),
            start_name: Some("100".into()),
            use_form: false,
            settings: ReportSettings::default(),
            identical: String::new(),
            group_offset: 0,
            part_graphics: &Default::default(),
            record_settings: RecordSettings::default(),
            replace_connections: Default::default(),
            variable_values: Default::default(),
            creator: "me".into(),
            now: 0,
            lang: Lang::new("en"),
        };
        let (changes, blocks) = generate(&doc, &PageStructure::default(), &ctx, &req).unwrap();
        drop(ctx);
        for c in changes {
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
        }
        let forms: Vec<(usize, String)> = blocks
            .iter()
            .map(|b| {
                let b = doc.get(*b).unwrap();
                (scope_of(b).len(), b.text(FORM_KEY).to_string())
            })
            .collect();
        assert_eq!(
            forms.len(),
            3,
            "the total and one block per function designation"
        );
        for (scope, form) in &forms {
            let want = if *scope == 0 {
                "Contents"
            } else {
                "Contents per FD"
            };
            assert_eq!(form, want);
            assert_eq!(
                output.form_for(
                    TABLE_OF_CONTENTS,
                    &vec![(Block::FunctionDesignation, String::new()); *scope]
                ),
                want
            );
        }
        // Types without a partial-output form always use the main form.
        assert_eq!(
            output.form_for(PARTS_LIST, &[(Block::FunctionDesignation, "A1".into())]),
            "Contents"
        );
    }

    #[test]
    fn a_device_tag_list_reports_every_function_and_a_device_groups_further_ones() {
        // RPT-035: a complex device's functions are the record's indexed functions, the main
        // one first, each a jump target; FUN-021: a device group's other device is its
        // further functions.
        use crate::command::Session;
        use crate::function::{MAIN_KEY, REPRESENTATION_KEY, Representation};
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let make = |s: &mut Session, dt: &str| {
            let (id, c) = crate::function::create(
                &s.doc,
                page_id,
                coil,
                &[(Block::Device, dt.to_string())],
                &Default::default(),
            )
            .unwrap();
            s.commit("f", c).unwrap();
            id
        };
        let k1 = make(&mut s, "K1");
        let k1b = make(&mut s, "K1");
        let q1 = make(&mut s, "Q1");
        s.commit(
            "kinds",
            vec![
                Change::set(k1b, MAIN_KEY, Value::Bool(false)),
                Change::set(
                    q1,
                    REPRESENTATION_KEY,
                    Value::Int(Representation::PairCrossReference.code()),
                ),
            ],
        )
        .unwrap();
        let (_, c) = crate::groups::device_group(page_id, &[k1, q1]);
        s.commit("group", c).unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let completion = crate::device_tag::Completion::new(Default::default(), &settings);
        let items = device_tag_list(&s.doc, &completion, false);
        let k = items.iter().find(|i| i.record.name.contains("K1")).unwrap();
        let ids = |key: &str| -> Vec<ObjectId> {
            k.record
                .objects
                .get(key)
                .map(|v| v.iter().map(|o| o.id).collect())
                .unwrap_or_default()
        };
        assert_eq!(ids("function"), [k1, k1b], "the main function first");
        assert_eq!(ids("device_group_further_functions"), [q1]);
    }

    #[test]
    fn main_functions_refer_to_their_device_tag_list_entries() {
        // EDT-010 acceptance: after generating a device tag list, each main function shows a
        // reference with the configured marker to its list entry (EDT-011: ">"), and the list
        // entry refers to it.
        use crate::block_format::{BlockFormat, Element, PropertyElement};
        use crate::command::Session;
        use crate::form::{Display, PlaceholderText, Summation};
        use crate::format::Choice as _;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let tag = [(Block::Device, "K1".to_string())];
        let (k1, c) =
            crate::function::create(&s.doc, page_id, coil, &tag, &Default::default()).unwrap();
        s.commit("f", c).unwrap();
        s.commit(
            "always",
            vec![Change::set(
                k1,
                crate::xref::DISPLAY_KEY,
                Value::Int(crate::xref::Display::Always.code()),
            )],
        )
        .unwrap();
        assert!(crate::function::Function(s.doc.get(k1).unwrap()).is_main());
        let mut form = Form::new("DT list", DEVICE_TAG_LIST);
        form.rows = 5;
        form.row_height = 5.0;
        form.placeholders.push(PlaceholderText {
            at: seized_geom::pt(20.0, 250.0),
            element: "function".into(),
            index: 0,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: crate::xref::PLACEMENT_KEY.into(),
                    slot: 0,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        for (k, v) in [
            (
                crate::xref::OUTSIDE_PAIRS[0].to_device_tag_list,
                Value::Bool(true),
            ),
            (
                crate::xref::DEVICE_TAG_LIST_MARKER_SETTING,
                Value::Text(">".into()),
            ),
        ] {
            settings.set(k, v).unwrap();
        }
        let st = PageStructure::default();
        let (changes, _) = {
            let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
            let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
            let req = Request {
                report_type: DEVICE_TAG_LIST.into(),
                form: &form,
                partial_form: None,
                own_forms: &[],
                output: Output::default(),
                start_structure: Vec::new(),
                start_name: Some("20".into()),
                use_form: false,
                settings: ReportSettings::default(),
                identical: String::new(),
                group_offset: 0,
                part_graphics: &Default::default(),
                record_settings: RecordSettings::default(),
                replace_connections: Default::default(),
                variable_values: Default::default(),
                creator: "me".into(),
                now: 0,
                lang: Lang::new("en"),
            };
            generate(&s.doc, &st, &ctx, &req).unwrap()
        };
        s.commit("report", changes).unwrap();
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let f = s.doc.get(k1).unwrap();
        let entries = entries_of(&s.doc, k1);
        assert_eq!(entries.len(), 1);
        // The entry shows where K1 is.
        assert_eq!(
            crate::text::content_of(entries[0], &Lang::new("en")),
            crate::xref::location(&s.doc, f, None, &st, &ctx.xref.format)
        );
        let text = crate::xref::text(&s.doc, f, &ctx.completion, &ctx.xref, &st);
        assert!(text.starts_with(">/20"), "{text}");
        // Off in the display matrix, or not "always": no reference.
        let mut off = ctx.xref.clone();
        off.matrix.to_device_tag_list.clear();
        assert!(crate::xref::device_tag_list_entries(&s.doc, f, &ctx.completion, &off).is_empty());
    }

    #[test]
    fn identical_structure_identifiers_are_hidden_against_the_report_page() {
        // RPT-020: hide structure identifier if identical, checked against the page: on a
        // report page under =A1, K1 of =A1 shows as -K1.
        use crate::block_format::{BlockFormat, Element, PropertyElement};
        use crate::command::Session;
        use crate::form::{Display, PlaceholderText, Summation};
        use crate::format::Choice as _;
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let coil = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let tag = [
            (Block::FunctionDesignation, "A1".to_string()),
            (Block::Device, "K1".to_string()),
        ];
        let (_, c) =
            crate::function::create(&s.doc, page_id, coil, &tag, &Default::default()).unwrap();
        s.commit("f", c).unwrap();
        let mut form = Form::new("DT list", DEVICE_TAG_LIST);
        form.rows = 5;
        form.row_height = 5.0;
        form.placeholders.push(PlaceholderText {
            at: seized_geom::pt(20.0, 250.0),
            element: "function".into(),
            index: 0,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: crate::derived::DT_FULL_KEY.into(),
                    slot: 0,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: Display::Text.code(),
            graphic: None,
        });
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let lang = Lang::new("en");
        let fmt = crate::value::DisplayFormat::from_settings(&settings, lang.clone());
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let st = PageStructure::from_settings(&settings).unwrap();
        let text = |hide: HideIdentical| {
            let req = Request {
                report_type: DEVICE_TAG_LIST.into(),
                form: &form,
                partial_form: None,
                own_forms: &[],
                output: Output {
                    hide_identical: hide,
                    ..Output::default()
                },
                start_structure: vec![(Block::FunctionDesignation, "A1".into())],
                start_name: Some("20".into()),
                use_form: false,
                settings: ReportSettings::default(),
                identical: String::new(),
                group_offset: 0,
                part_graphics: &Default::default(),
                record_settings: RecordSettings::default(),
                replace_connections: Default::default(),
                variable_values: Default::default(),
                creator: "me".into(),
                now: 0,
                lang: lang.clone(),
            };
            let (changes, _) = generate(&s.doc, &st, &ctx, &req).unwrap();
            changes
                .into_iter()
                .find_map(|c| match c {
                    Change::Insert(o) if o.class == class::TEXT => {
                        Some(crate::text::content_of(&o, &lang))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let full = text(HideIdentical::No);
        assert!(full.contains("A1") && full.ends_with("K1"), "{full}");
        let short = text(HideIdentical::Page);
        assert!(!short.contains("A1") && short.ends_with("K1"), "{short}");
        // Nothing stays set on the context once the report is filled.
        assert!(ctx.dt_against.borrow().is_none());
    }

    #[test]
    fn output_groups_make_blocks_in_their_order() {
        // RPT-018: one block per output group, combined with nothing else.
        let item = |g: &str| Item {
            record: Record::default(),
            identifiers: Vec::new(),
            placement: Vec::new(),
            output_group: g.into(),
            ends: Vec::new(),
        };
        let sorting = Sorting {
            output_group: true,
            total: true,
            ..Default::default()
        };
        let made = blocks(vec![item("CD"), item("AB"), item("CD")], &sorting);
        let groups: Vec<(Option<String>, usize)> = made
            .iter()
            .map(|b| (b.output_group.clone(), b.records.len()))
            .collect();
        assert_eq!(groups, [(Some("CD".into()), 2), (Some("AB".into()), 1)]);
        assert!(made.iter().all(|b| b.scope.is_empty()));
    }
}
