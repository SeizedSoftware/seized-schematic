//! Connection properties (T4.4, ADR-0043; spec CON-026…032, CON-040…042).
//!
//! A placed connection's data is not edited on the connection: it is resolved by the
//! connection update from layers, lowest first (CON shared rules): the connection points
//! (the connection point type, T4.1), the project defaults per trade (CON-042), later
//! potentials, signals, nets, jumpers and shields (T4.7, T4.15, T4.20, Phase 7), and last
//! the connection definition points on the connection (CON-026). The update writes the
//! result onto the connection, which is what reports, numbering and the navigator read.
//!
//! This module holds what the layers are made of: the inherited properties and the pairs
//! that swap with source and target, the units of lengths and cross-sections with their
//! synonyms, the valid-data modes of definition points, the project's defaults, colour
//! table and cross-section table, and the resolution itself.

use std::collections::BTreeMap;

use crate::format::{Choice, choice_enum};
use crate::object::{Object, ObjectId};
use crate::settings::Settings;
use crate::value::{Lang, MlText, Value};

pub const DESIGNATION_KEY: &str = "connection_designation";
pub const DESCRIPTION_KEY: &str = "connection_description";
pub const COLOR_KEY: &str = "connection_color_number";
/// CON-030: the colour's name from the project colour table, derived by the update.
pub const COLOR_NAME_KEY: &str = "connection_color_multilingual";
pub const CROSS_SECTION_KEY: &str = "connection_cross_section_diameter";
pub const CROSS_SECTION_UNIT_KEY: &str = "unit_for_connection_cross_section_diameter";
/// The cross-section with its unit as text ("1.5 mm²"): derived for display.
pub const CROSS_SECTION_WITH_UNIT_KEY: &str = "connection_cross_section_diameter_with_unit";
pub const ALTERNATIVE_KEY: &str = "alternative_connection_cross_section_diameter";
pub const ALTERNATIVE_UNIT_KEY: &str = "unit_for_alternative_connection_cross_section_diameter";
/// The bundle a connection is routed in, and the group that bundle belongs to.
pub const BUNDLE_KEY: &str = "bundle";
pub const BUNDLE_GROUP_KEY: &str = "bundle_group";
pub const LENGTH_KEY: &str = "connection_length";
pub const LENGTH_UNIT_KEY: &str = "connection_unit_of_length";
/// CON-031: the length in the project's length unit, derived by the update.
pub const LENGTH_FULL_KEY: &str = "connection_length_full";
pub const TYPE_DESIGNATION_KEY: &str = "connection_type_designation";
pub const PAIR_INDEX_KEY: &str = "pair_index";
pub const REMARK_KEY: &str = "remark";
/// On a definition point (CON-027): which of its data reach the connection.
pub const VALID_DATA_KEY: &str = "valid_data";

/// User-level project settings of the electrical defaults (CON-042) and units (CON-031).
pub const DEFAULTS_PREFIX: &str = "project.connections.defaults.electrical.";
pub const LENGTH_UNIT_SETTING: &str = "project.connections.length_unit";
pub const CROSS_SECTION_UNIT_SETTING: &str = "project.connections.cross_section_unit";
/// CON-044: the variant of the definition points placed by hand on multi-line and on
/// single-line pages; the value [`MATCHING_THE_LINE`] picks the one matching each line.
pub const MULTI_LINE_VARIANT_SETTING: &str = "project.connections.definition_point.multi_line";
pub const SINGLE_LINE_VARIANT_SETTING: &str = "project.connections.definition_point.single_line";
/// CON-044: the variant of potential definition points placed by hand, whatever the page.
pub const POTENTIAL_VARIANT_SETTING: &str = "project.connections.potential_point";
/// CON-044: the variant of net definition points placed by hand, whatever the page.
pub const NET_VARIANT_SETTING: &str = "project.connections.net_point";
pub const MATCHING_THE_LINE: &str = "Matching the line";

/// The variant a definition point placed by hand on a page of `page_type` takes (CON-044);
/// none: the one matching its line.
pub fn manual_variant(
    s: &Settings,
    page_type: crate::page::PageType,
) -> Option<crate::symbol::VariantName> {
    let path = match page_type {
        crate::page::PageType::SchematicSingleLine => SINGLE_LINE_VARIANT_SETTING,
        _ => MULTI_LINE_VARIANT_SETTING,
    };
    crate::symbol::VariantName::parse(&s.text(path))
}

/// The variant a potential definition point placed by hand takes (CON-044); none: the one
/// matching its line.
pub fn potential_variant(s: &Settings) -> Option<crate::symbol::VariantName> {
    crate::symbol::VariantName::parse(&s.text(POTENTIAL_VARIANT_SETTING))
}

/// The variant a net definition point placed by hand takes (CON-044); none: the one matching
/// its line.
pub fn net_variant(s: &Settings) -> Option<crate::symbol::VariantName> {
    crate::symbol::VariantName::parse(&s.text(NET_VARIANT_SETTING))
}

/// CON-030: the colour table, one row per line (`code`, names, display colour).
pub const COLOR_TABLE_SETTING: &str = "project.connections.color_table";
/// CON-032: the cross-section table, one row per line (`value`, unit).
pub const CROSS_SECTION_TABLE_SETTING: &str = "project.connections.cross_section_table";

choice_enum!(
    /// Which data of a connection definition point count (CON-027).
    ValidData {
        All = 0 => "All data",
        NoDesignation = 1 => "No connection designation",
        OnlyDesignation = 2 => "Only connection designation",
    }
);

choice_enum!(
    /// Length units (CON-031). "As in project" takes the project's unit.
    LengthUnit {
        AsInProject = 0 => "As in project",
        Mm = 1 => "mm",
        Cm = 2 => "cm",
        Dm = 3 => "dm",
        M = 4 => "m",
        Km = 5 => "km",
        Ft = 6 => "ft",
        Yd = 7 => "yd",
        Inch = 8 => "inch",
        Mil = 9 => "mil",
    }
);

impl LengthUnit {
    /// Millimetres per unit; none for "as in project".
    pub fn mm(self) -> Option<f64> {
        Some(match self {
            LengthUnit::AsInProject => return None,
            LengthUnit::Mm => 1.0,
            LengthUnit::Cm => 10.0,
            LengthUnit::Dm => 100.0,
            LengthUnit::M => 1000.0,
            LengthUnit::Km => 1.0e6,
            LengthUnit::Ft => 304.8,
            LengthUnit::Yd => 914.4,
            LengthUnit::Inch => 25.4,
            LengthUnit::Mil => 0.0254,
        })
    }

    /// The unit a name or synonym stands for (CON-031: ft/feet/foot, yd/yard, "/inch/in,
    /// mil = 1/1000 inch), any case.
    pub fn parse(s: &str) -> Option<LengthUnit> {
        let s = s.trim().to_lowercase();
        Some(match s.as_str() {
            "mm" => LengthUnit::Mm,
            "cm" => LengthUnit::Cm,
            "dm" => LengthUnit::Dm,
            "m" => LengthUnit::M,
            "km" => LengthUnit::Km,
            "ft" | "feet" | "foot" | "'" => LengthUnit::Ft,
            "yd" | "yard" | "yards" => LengthUnit::Yd,
            "inch" | "in" | "\"" | "inches" => LengthUnit::Inch,
            "mil" => LengthUnit::Mil,
            "as in project" => LengthUnit::AsInProject,
            _ => return None,
        })
    }

    /// `value` in `self` converted into `to`; "as in project" stands for `project`.
    pub fn convert(self, value: f64, to: LengthUnit, project: LengthUnit) -> f64 {
        let resolve = |u: LengthUnit| {
            u.mm()
                .or(project.mm())
                .unwrap_or(LengthUnit::M.mm().expect("metres"))
        };
        value * resolve(self) / resolve(to)
    }
}

/// A length typed with its unit: "5 ft", "1.5m", "20" (no unit: `None`). A decimal comma
/// is read as a point.
pub fn parse_length(text: &str) -> Option<(f64, Option<LengthUnit>)> {
    let t = text.trim().replace(',', ".");
    let split = t
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+'))
        .map_or(t.len(), |(k, _)| k);
    let (number, unit) = t.split_at(split);
    let value: f64 = number.trim().parse().ok()?;
    let unit = unit.trim();
    if unit.is_empty() {
        return Some((value, None));
    }
    Some((value, Some(LengthUnit::parse(unit)?)))
}

choice_enum!(
    /// Cross-section and diameter units (CON-031). "As in project" takes the project's
    /// unit and hides it when placed; "undefined" has none.
    CrossSectionUnit {
        AsInProject = 0 => "As in project",
        Mm2 = 1 => "mm²",
        Awg = 2 => "AWG",
        Mm = 3 => "mm",
        Kcmil = 4 => "kcmil",
        Mcm = 5 => "MCM",
        Inch = 6 => "inch",
        Um = 7 => "µm",
        Um2 = 8 => "µm²",
        Undefined = 9 => "Undefined",
    }
);

impl CrossSectionUnit {
    /// The unit a name or synonym stands for (CON-031: mm²/sqmm, KCM/kcmil), any case.
    pub fn parse(s: &str) -> Option<CrossSectionUnit> {
        let s = s.trim().to_lowercase();
        Some(match s.as_str() {
            "mm²" | "mm2" | "sqmm" | "qmm" => CrossSectionUnit::Mm2,
            "awg" => CrossSectionUnit::Awg,
            "mm" => CrossSectionUnit::Mm,
            "kcmil" | "kcm" => CrossSectionUnit::Kcmil,
            "mcm" => CrossSectionUnit::Mcm,
            "inch" | "in" | "\"" => CrossSectionUnit::Inch,
            "µm" | "um" => CrossSectionUnit::Um,
            "µm²" | "um2" | "µm2" => CrossSectionUnit::Um2,
            "as in project" => CrossSectionUnit::AsInProject,
            "undefined" | "" => CrossSectionUnit::Undefined,
            _ => return None,
        })
    }
}

/// The project's length unit (CON-031), metres unless set.
pub fn project_length_unit(s: &Settings) -> LengthUnit {
    LengthUnit::parse(&s.text(LENGTH_UNIT_SETTING))
        .filter(|u| *u != LengthUnit::AsInProject)
        .unwrap_or(LengthUnit::M)
}

/// The project's cross-section unit (CON-031), mm² unless set.
pub fn project_cross_section_unit(s: &Settings) -> CrossSectionUnit {
    CrossSectionUnit::parse(&s.text(CROSS_SECTION_UNIT_SETTING))
        .filter(|u| *u != CrossSectionUnit::AsInProject)
        .unwrap_or(CrossSectionUnit::Mm2)
}

/// The data of a connection (and of a definition point, which carries the same keys) that
/// the layers resolve, in the order the dialogs show them. Ends of a connection's other
/// data (its ends, kind, administration, pages) are the update's own (ADR-0037).
pub const INHERITED: [&str; 32] = [
    DESIGNATION_KEY,
    DESCRIPTION_KEY,
    COLOR_KEY,
    PAIR_INDEX_KEY,
    CROSS_SECTION_KEY,
    CROSS_SECTION_UNIT_KEY,
    ALTERNATIVE_KEY,
    ALTERNATIVE_UNIT_KEY,
    LENGTH_KEY,
    LENGTH_UNIT_KEY,
    TYPE_DESIGNATION_KEY,
    REMARK_KEY,
    "wire_termination_processing_source",
    "wire_termination_processing_target",
    "source_sleeve_cross_section",
    "target_sleeve_cross_section",
    "stripping_length_source",
    "stripping_length_target",
    "connection_connection_point_length_source",
    "connection_connection_point_length_target",
    "dual_sleeve_prescribed_at_targets_at_the_source",
    "dual_sleeve_prescribed_at_targets_at_the_target",
    crate::connection::EXCHANGE_KEY,
    crate::connection::REPRESENTATION_KEY,
    // TRM-013: the slot of a saddle jumper.
    crate::jumper::SLOT_KEY,
    // CAB-005: the shield a connection runs in.
    crate::cable::SHIELDED_BY_KEY,
    // CON-026, CON-042: the wire's part (a part assigned at a definition point is the part
    // of every connection under it; reports count it per connection).
    PART_NUMBER_KEY,
    PART_VARIANT_KEY,
    // FLU-003, FLU-006: the conductor count, free text such as "3+PE".
    NUMBER_OF_FUNCTIONS_KEY,
    // FLU-040: the dimensions at the ends, compared with the functions'.
    crate::fluid_check::SOURCE_KEY,
    crate::fluid_check::TARGET_KEY,
    // FLU-027, FLU-031: the line type, when a point sets it apart from its ends' ports.
    crate::fluid_line::PORT_KEY,
];

/// The conductor count of a connection (FLU-003): free text such as `3+PE`, drawn at its
/// definition point.
pub const NUMBER_OF_FUNCTIONS_KEY: &str = "number_of_functions";

/// A connection's part (T5.14; CON-026, CON-039, CON-042): number and variant, given by a
/// definition point or the project's electrical defaults.
pub const PART_NUMBER_KEY: &str = "connection_part_number";
pub const PART_VARIANT_KEY: &str = "connection_part_variant";

/// The line format of a connection (CON-041): resolved like the data, drawn by the scene.
pub const FORMAT: [&str; 5] = [
    "autoconnecting_line_layer",
    "autoconnecting_line_color_compatibility",
    "autoconnecting_line_line_thickness",
    "autoconnecting_line_line_type",
    "autoconnecting_line_pattern_length",
];

/// Only a definition point gives these (CON shared rules: DT, function definition and the
/// exchange flag reach a connection through a connection definition point only).
pub fn only_from_definition_points(key: &str) -> bool {
    key == crate::connection::EXCHANGE_KEY
        || key == crate::connection::DEFINITION_KEY
        || key == crate::connection::REPRESENTATION_KEY
        || crate::identifier::DEVICE_BLOCKS
            .iter()
            .any(|b| b.key() == key)
}

/// Every key a definition point hands on: the data, the function definition, the DT (the
/// cable or conduit, CON-029) and the line format.
pub fn definition_point_keys() -> impl Iterator<Item = &'static str> {
    INHERITED
        .into_iter()
        .chain([crate::connection::DEFINITION_KEY])
        .chain(crate::identifier::DEVICE_BLOCKS.iter().map(|b| b.key()))
        .chain(FORMAT)
}

/// The pairs that belong to an end: swapped with source and target (CON-025).
pub const END_PAIRS: [(&str, &str); 6] = [
    (
        crate::fluid_check::SOURCE_KEY,
        crate::fluid_check::TARGET_KEY,
    ),
    (
        "dual_sleeve_prescribed_at_targets_at_the_source",
        "dual_sleeve_prescribed_at_targets_at_the_target",
    ),
    ("source_sleeve_cross_section", "target_sleeve_cross_section"),
    (
        "connection_connection_point_length_source",
        "connection_connection_point_length_target",
    ),
    ("stripping_length_source", "stripping_length_target"),
    (
        "wire_termination_processing_source",
        "wire_termination_processing_target",
    ),
];

/// The connection data a definition point's placed texts edit directly (GED-071).
pub const DIRECTLY_EDITABLE: [&str; 10] = [
    DESIGNATION_KEY,
    DESCRIPTION_KEY,
    COLOR_KEY,
    CROSS_SECTION_KEY,
    CROSS_SECTION_UNIT_KEY,
    LENGTH_KEY,
    LENGTH_UNIT_KEY,
    TYPE_DESIGNATION_KEY,
    PAIR_INDEX_KEY,
    crate::connection::EXCHANGE_KEY,
];

/// Whether definition point `o` takes placed property `key` edited directly (GED-071):
/// one of [`DIRECTLY_EDITABLE`] that its valid-data mode lets through.
pub fn directly_editable(o: &Object, key: &str) -> bool {
    DIRECTLY_EDITABLE.contains(&key) && passes(valid_data(o), key)
}

/// The connection property an indirect property of a definition point shows (CON-027:
/// "properties it does not own", taken from the connection under it): the catalog's
/// `associated_connections_*` keys.
pub fn associated(key: &str) -> Option<&'static str> {
    let rest = key.strip_prefix("associated_connections_")?;
    Some(match rest {
        "connection_designation" => DESIGNATION_KEY,
        "connection_description" => DESCRIPTION_KEY,
        "connection_color_number" => COLOR_KEY,
        "connection_cross_section_diameter" => CROSS_SECTION_KEY,
        "unit_of_connection_cross_section_diameter" => CROSS_SECTION_UNIT_KEY,
        "length" => LENGTH_KEY,
        "remark" => REMARK_KEY,
        "function_definition" => crate::connection::DEFINITION_KEY,
        "exchange_source_and_target" => crate::connection::EXCHANGE_KEY,
        "layer_for_autoconnecting_line" => FORMAT[0],
        "color_of_autoconnecting_line" => FORMAT[1],
        "line_thickness_of_autoconnecting_line" => FORMAT[2],
        "line_type_of_autoconnecting_line" => FORMAT[3],
        "pattern_length_for_autoconnecting_line" => FORMAT[4],
        _ => return None,
    })
}

/// A connection designation made only of question marks counts as undefined (CON-026).
pub fn is_undefined_designation(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c == '?')
}

pub fn is_empty(v: &Value) -> bool {
    match v {
        Value::Text(s) => s.is_empty(),
        Value::MlText(m) => m.is_empty(),
        _ => false,
    }
}

/// What a definition point's valid-data mode lets through for `key` (CON-027).
pub fn passes(mode: ValidData, key: &str) -> bool {
    match mode {
        ValidData::All => true,
        ValidData::NoDesignation => key != DESIGNATION_KEY,
        ValidData::OnlyDesignation => key == DESIGNATION_KEY,
    }
}

/// A definition point's valid-data mode.
pub fn valid_data(o: &Object) -> ValidData {
    o.get(VALID_DATA_KEY)
        .and_then(Value::as_int)
        .map_or(ValidData::All, ValidData::from_code)
}

/// The project defaults of new connections (CON-042) as connection properties: what the
/// project layer of the resolution gives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Defaults {
    pub values: Vec<(&'static str, Value)>,
}

/// The settings of the defaults: (setting suffix, connection key, label). Electrical
/// engineering has them all, a fluid trade the first [`FLUID_DEFAULT_SETTINGS`] (FLU-029).
pub const DEFAULT_SETTINGS: [(&str, &str, &str); 14] = [
    (
        "cross_section",
        CROSS_SECTION_KEY,
        "Cross-section / diameter",
    ),
    (
        "cross_section_unit",
        CROSS_SECTION_UNIT_KEY,
        "Cross-section / diameter: unit",
    ),
    (
        "alternative",
        ALTERNATIVE_KEY,
        "Alternative cross-section / diameter",
    ),
    (
        "alternative_unit",
        ALTERNATIVE_UNIT_KEY,
        "Alternative cross-section / diameter: unit",
    ),
    ("length", LENGTH_KEY, "Length"),
    ("length_unit", LENGTH_UNIT_KEY, "Length: unit"),
    ("type_designation", TYPE_DESIGNATION_KEY, "Type designation"),
    (
        "wire_termination_processing_source",
        "wire_termination_processing_source",
        "Wire termination processing (source)",
    ),
    (
        "wire_termination_processing_target",
        "wire_termination_processing_target",
        "Wire termination processing (target)",
    ),
    (
        "sleeve_cross_section_source",
        "source_sleeve_cross_section",
        "Sleeve cross-section (source)",
    ),
    (
        "sleeve_cross_section_target",
        "target_sleeve_cross_section",
        "Sleeve cross-section (target)",
    ),
    (
        "stripping_length_source",
        "stripping_length_source",
        "Stripping length (source)",
    ),
    (
        "stripping_length_target",
        "stripping_length_target",
        "Stripping length (target)",
    ),
    ("part_number", PART_NUMBER_KEY, "Part number"),
];

/// How many of [`DEFAULT_SETTINGS`] the fluid trades have: those of the line itself, without
/// the wire ends' ones and the part.
pub const FLUID_DEFAULT_SETTINGS: usize = 7;

impl Defaults {
    /// The defaults the project settings under `prefix` set: empty texts and zero numbers set
    /// nothing; units are stored by name and become their codes. A trade declares those of
    /// the settings it has.
    pub fn from_settings(s: &Settings, prefix: &str) -> Defaults {
        let mut values = Vec::new();
        for (suffix, key, _) in DEFAULT_SETTINGS {
            let path = format!("{prefix}{suffix}");
            let Ok(v) = s.get(&path) else { continue };
            let v = match (key, v.clone()) {
                (CROSS_SECTION_UNIT_KEY | ALTERNATIVE_UNIT_KEY, Value::Text(t)) => {
                    match CrossSectionUnit::parse(&t) {
                        Some(u) => Value::Int(u.code()),
                        None => continue,
                    }
                }
                (LENGTH_UNIT_KEY, Value::Text(t)) => match LengthUnit::parse(&t) {
                    Some(u) => Value::Int(u.code()),
                    None => continue,
                },
                (_, Value::Dec(0.0)) => continue,
                (_, v) if is_empty(&v) => continue,
                (_, v) => v,
            };
            values.push((key, v));
        }
        // A unit without its value means nothing.
        let has = |k: &str, values: &[(&str, Value)]| values.iter().any(|(x, _)| *x == k);
        let mut kept = values.clone();
        for (value, unit) in [
            (CROSS_SECTION_KEY, CROSS_SECTION_UNIT_KEY),
            (ALTERNATIVE_KEY, ALTERNATIVE_UNIT_KEY),
            (LENGTH_KEY, LENGTH_UNIT_KEY),
        ] {
            if !has(value, &values) {
                kept.retain(|(k, _)| *k != unit);
            }
        }
        Defaults { values: kept }
    }
}

/// One row of the colour table (CON-030).
#[derive(Debug, Clone, PartialEq)]
pub struct ColorEntry {
    /// The code (IEC 60757), matched case-sensitively.
    pub code: String,
    pub name: MlText,
    /// The colour routed connections show in layout space (palette number).
    pub display: u8,
}

/// The delivered colour table: IEC 60757 codes with English and German names.
pub const DEFAULT_COLOR_TABLE: &str = "BK\ten=Black;de=Schwarz\t0
BN\ten=Brown;de=Braun\t3
RD\ten=Red;de=Rot\t45
OG\ten=Orange;de=Orange\t54
YE\ten=Yellow;de=Gelb\t70
GN\ten=Green;de=Grün\t13
BU\ten=Blue;de=Blau\t166
VT\ten=Violet;de=Violett\t26
GY\ten=Grey;de=Grau\t242
WH\ten=White;de=Weiß\t245
PK\ten=Pink;de=Rosa\t231
GD\ten=Gold;de=Gold\t62
TQ\ten=Turquoise;de=Türkis\t141
SR\ten=Silver;de=Silber\t244
GNYE\ten=Green-yellow;de=Grün-gelb\t76";

/// Reads the colour table (one row per line: code, names as `lang=name;…`, display
/// colour; tab-separated). Malformed rows are left out.
pub fn parse_color_table(text: &str) -> Vec<ColorEntry> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let code = cols.next()?.trim();
            if code.is_empty() {
                return None;
            }
            let mut name = MlText::new();
            for part in cols.next().unwrap_or("").split(';') {
                if let Some((lang, text)) = part.split_once('=') {
                    name.set(Lang::new(lang.trim()), text.trim());
                }
            }
            let display = cols.next().and_then(|c| c.trim().parse().ok()).unwrap_or(7);
            Some(ColorEntry {
                code: code.to_string(),
                name,
                display,
            })
        })
        .collect()
}

/// Writes the colour table as [`parse_color_table`] reads it.
pub fn color_table_text(rows: &[ColorEntry]) -> String {
    rows.iter()
        .map(|r| {
            let names: Vec<String> = r
                .name
                .0
                .iter()
                .map(|(l, t)| format!("{}={}", l.0, t.replace([';', '\t', '\n'], " ")))
                .collect();
            format!("{}\t{}\t{}", r.code, names.join(";"), r.display)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The multilingual colour name of `code` (CON-030): the table's name, matched
/// case-sensitively; a code the table lacks stays as it is.
pub fn color_name(table: &[ColorEntry], code: &str, source: &Lang) -> Option<MlText> {
    if code.is_empty() {
        return None;
    }
    match table.iter().find(|r| r.code == code) {
        Some(r) if !r.name.is_empty() => Some(r.name.clone()),
        _ => Some(MlText::single(source.clone(), code)),
    }
}

/// One row of the cross-section table (CON-032).
#[derive(Debug, Clone, PartialEq)]
pub struct CrossSection {
    pub value: String,
    pub unit: CrossSectionUnit,
}

/// The delivered cross-section table: the IEC series in mm² and the common AWG sizes.
pub const DEFAULT_CROSS_SECTION_TABLE: &str = "0.14\tmm²\n0.25\tmm²\n0.34\tmm²\n0.5\tmm²
0.75\tmm²\n1\tmm²\n1.5\tmm²\n2.5\tmm²\n4\tmm²\n6\tmm²\n10\tmm²\n16\tmm²\n25\tmm²\n35\tmm²
50\tmm²\n70\tmm²\n95\tmm²\n120\tmm²\n24\tAWG\n22\tAWG\n20\tAWG\n18\tAWG\n16\tAWG\n14\tAWG
12\tAWG\n10\tAWG";

/// Reads the cross-section table (one row per line: value, unit; tab-separated).
pub fn parse_cross_section_table(text: &str) -> Vec<CrossSection> {
    text.lines()
        .filter_map(|line| {
            let (value, unit) = line.split_once('\t').unwrap_or((line, ""));
            let value = value.trim();
            (!value.is_empty()).then(|| CrossSection {
                value: value.to_string(),
                unit: CrossSectionUnit::parse(unit).unwrap_or(CrossSectionUnit::Undefined),
            })
        })
        .collect()
}

pub fn cross_section_table_text(rows: &[CrossSection]) -> String {
    rows.iter()
        .map(|r| format!("{}\t{}", r.value, r.unit.name()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The cross-section with its unit as shown (CON-031): "as in project" shows the value
/// alone, "undefined" too.
pub fn cross_section_text(o: &Object) -> String {
    let value = o.text(CROSS_SECTION_KEY).trim();
    if value.is_empty() {
        return String::new();
    }
    let unit = o
        .get(CROSS_SECTION_UNIT_KEY)
        .and_then(Value::as_int)
        .map_or(CrossSectionUnit::AsInProject, CrossSectionUnit::from_code);
    match unit {
        CrossSectionUnit::AsInProject | CrossSectionUnit::Undefined => value.to_string(),
        u => format!("{value} {}", u.name()),
    }
}

/// Where the definition points of one connection contradict each other (CON-026): per
/// property, the first point giving another non-empty value than the graphically first;
/// placeholder designations of question marks never contradict.
pub fn contradictions(points: &[&Object]) -> Vec<(ObjectId, &'static str)> {
    let mut out = Vec::new();
    for key in definition_point_keys() {
        let mut first: Option<&Value> = None;
        for p in points {
            let Some(v) = p.get(key).filter(|v| !is_empty(v)) else {
                continue;
            };
            if v.as_text()
                .is_some_and(|t| !t.is_empty() && t.chars().all(|c| c == '?'))
            {
                continue;
            }
            match first {
                None => first = Some(v),
                Some(f) if f != v => {
                    out.push((p.id, key));
                    break;
                }
                Some(_) => {}
            }
        }
    }
    out
}

/// The resolved data of one connection: each inherited property from the highest layer
/// that gives it (CON-028). `points` are the connection's definition points in graphical
/// order. For each property the graphically first definition point giving it wins; a
/// designation of question marks only counts only when no point gives a real one, then the
/// first non-empty one (CON-026). A point's valid-data mode filters what it gives.
pub fn resolve(defaults: &Defaults, points: &[&Object]) -> BTreeMap<&'static str, Value> {
    resolve_layers(defaults, &[], points, false)
}

/// CAB-019: autoconnecting lines coloured by potential instead of by cable: a cable's
/// definition points give no line format, so the potential's applies.
pub const LINE_BY_POTENTIAL_SETTING: &str = "project.cables.line_by_potential";

/// [`resolve`] with the layers between the project defaults and the definition points
/// (CON-028): `layers` lowest first (the potential's definition point, then the signal's,
/// T4.7). A layer gives the connection data a definition point may give, except what only a
/// connection definition point gives. With `by_potential` (CAB-019) the definition points
/// of a cable give no line format.
pub fn resolve_layers(
    defaults: &Defaults,
    layers: &[&Object],
    points: &[&Object],
    by_potential: bool,
) -> BTreeMap<&'static str, Value> {
    let mut out: BTreeMap<&'static str, Value> = BTreeMap::new();
    for (k, v) in &defaults.values {
        if !only_from_definition_points(k) {
            out.insert(k, v.clone());
        }
    }
    // A value keeps the unit of the layer that gives it: given without one, it takes none
    // from the layers below.
    const UNITS: [(&str, &str); 3] = [
        (CROSS_SECTION_KEY, CROSS_SECTION_UNIT_KEY),
        (ALTERNATIVE_KEY, ALTERNATIVE_UNIT_KEY),
        (LENGTH_KEY, LENGTH_UNIT_KEY),
    ];
    for layer in layers {
        for (value, unit) in UNITS {
            if layer.get(value).is_some_and(|v| !is_empty(v)) {
                out.remove(unit);
            }
        }
        for key in definition_point_keys().filter(|k| !only_from_definition_points(k)) {
            if let Some(v) = layer.get(key).filter(|v| !is_empty(v)) {
                out.insert(key, v.clone());
            }
        }
    }
    for key in definition_point_keys() {
        // CAB-002: an individual connection's point gives no cable DT.
        let dt = crate::identifier::DEVICE_BLOCKS
            .iter()
            .any(|b| b.key() == key);
        let format = FORMAT.contains(&key);
        let given = |o: &&Object| {
            if dt && !crate::cable::passes_dt(o) {
                return None;
            }
            if format && by_potential && crate::cable::is_cable_point(o) {
                return None;
            }
            o.get(key)
                .filter(|v| !is_empty(v) && passes(valid_data(o), key))
                .cloned()
        };
        let value = if key == DESIGNATION_KEY {
            points
                .iter()
                .filter_map(given)
                .find(|v| !v.as_text().is_some_and(is_undefined_designation))
                .or_else(|| points.iter().find_map(given))
        } else {
            points.iter().find_map(given)
        };
        if let Some(v) = value {
            out.insert(key, v);
        }
    }
    for (value, unit) in UNITS {
        let from_point = points.iter().find(|o| {
            o.get(value)
                .is_some_and(|v| !is_empty(v) && passes(valid_data(o), value))
        });
        if let Some(o) = from_point {
            match o.get(unit).filter(|_| passes(valid_data(o), unit)) {
                Some(u) => out.insert(unit, u.clone()),
                None => out.remove(unit),
            };
        }
    }
    out
}

/// The derived data of a connection from its resolved data (CON-030, CON-031): the colour
/// name and the length in the project's unit.
pub fn derived(
    resolved: &BTreeMap<&'static str, Value>,
    colors: &[ColorEntry],
    source: &Lang,
    project_length: LengthUnit,
) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    if let Some(name) = resolved
        .get(COLOR_KEY)
        .and_then(Value::as_text)
        .and_then(|c| color_name(colors, c, source))
    {
        out.push((COLOR_NAME_KEY, Value::MlText(name)));
    }
    if let Some(len) = resolved.get(LENGTH_KEY).and_then(Value::as_dec) {
        let unit = resolved
            .get(LENGTH_UNIT_KEY)
            .and_then(Value::as_int)
            .map_or(LengthUnit::AsInProject, LengthUnit::from_code);
        out.push((
            LENGTH_FULL_KEY,
            Value::Dec(unit.convert(len, project_length, project_length)),
        ));
    }
    out
}

/// The next free connection designation after `typed` (CON-027, Ctrl+N): its text before
/// the trailing number, followed by one more than the highest number any connection or
/// definition point uses with that text; "1" after an empty one.
pub fn next_free_designation(doc: &crate::object::Document, typed: &str) -> String {
    let prefix = typed.trim_end_matches(|c: char| c.is_ascii_digit());
    let highest = doc
        .iter()
        .filter(|o| {
            o.class == crate::connection::CLASS || o.class == crate::definition_point::CLASS
        })
        .filter_map(|o| o.text(DESIGNATION_KEY).strip_prefix(prefix))
        .filter_map(|rest| rest.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", highest + 1)
}

/// A part's colour text (`part.color`, multilingual in the catalogue, plain where imported):
/// the first language's text that is set.
pub fn part_color(part: &Object) -> Option<String> {
    match part.get("part.color")? {
        Value::MlText(t) => t.0.values().find(|s| !s.trim().is_empty()).cloned(),
        Value::Text(t) => Some(t.clone()).filter(|t| !t.trim().is_empty()),
        _ => None,
    }
}

/// The colour a colour text names, for drawing (RTE-001, HPRT-018): an IEC 60757 code or
/// English name, or `#rrggbb`; none for anything else.
pub fn rgba(text: &str) -> Option<[f32; 4]> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix('#')
        && hex.len() == 6
    {
        let n = u32::from_str_radix(hex, 16).ok()?;
        let b = |shift: u32| ((n >> shift) & 0xff) as f32 / 255.0;
        return Some([b(16), b(8), b(0), 1.0]);
    }
    let c = |r: f32, g: f32, b: f32| Some([r, g, b, 1.0]);
    match t.to_ascii_uppercase().as_str() {
        "BK" | "BLACK" => c(0.05, 0.05, 0.05),
        "BN" | "BROWN" => c(0.45, 0.25, 0.1),
        "RD" | "RED" => c(0.85, 0.1, 0.1),
        "OG" | "ORANGE" => c(0.95, 0.5, 0.1),
        "YE" | "YELLOW" => c(0.95, 0.85, 0.1),
        "GN" | "GREEN" => c(0.1, 0.6, 0.2),
        "BU" | "BLUE" => c(0.1, 0.3, 0.85),
        "VT" | "VIOLET" => c(0.5, 0.2, 0.7),
        "GY" | "GREY" | "GRAY" => c(0.5, 0.5, 0.5),
        "WH" | "WHITE" => c(0.95, 0.95, 0.95),
        "PK" | "PINK" => c(0.95, 0.6, 0.7),
        "GD" | "GOLD" => c(0.85, 0.65, 0.13),
        "TQ" | "TURQUOISE" => c(0.25, 0.88, 0.82),
        "SR" | "SILVER" => c(0.75, 0.75, 0.75),
        "GNYE" | "GREEN-YELLOW" => c(0.6, 0.75, 0.1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_points_contradict_only_where_they_differ() {
        // CON-026: complementing points are fine, differing values contradict at the later
        // point; question marks never contradict.
        let point = |pairs: &[(&str, &str)]| {
            let mut o = Object::new("definition_point");
            for (k, v) in pairs {
                o.props.insert_raw(k, 0, Value::Text((*v).into()));
            }
            o
        };
        let a = point(&[(COLOR_KEY, "BK"), (DESIGNATION_KEY, "????")]);
        let b = point(&[(CROSS_SECTION_KEY, "1.5"), (DESIGNATION_KEY, "W1")]);
        let c = point(&[(COLOR_KEY, "BU")]);
        assert!(contradictions(&[&a, &b]).is_empty());
        assert_eq!(contradictions(&[&a, &b, &c]), [(c.id, COLOR_KEY)]);
    }

    fn cdp(props: &[(&str, Value)]) -> Object {
        let mut o = Object::new(crate::definition_point::CLASS);
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        o
    }

    fn text(s: &str) -> Value {
        Value::Text(s.into())
    }

    #[test]
    fn a_layers_value_keeps_its_own_unit() {
        // CON-028: AWG from the project, a potential's 0.75 without a unit is not AWG; a
        // signal that gives only a unit leaves the value to the layers below.
        let d = Defaults {
            values: vec![
                (CROSS_SECTION_KEY, text("18")),
                (CROSS_SECTION_UNIT_KEY, Value::Int(2)),
                (LENGTH_KEY, Value::Dec(20.0)),
                (LENGTH_UNIT_KEY, Value::Int(3)),
            ],
        };
        let mut potential = Object::new(crate::potential::CLASS);
        potential
            .props
            .insert_raw(CROSS_SECTION_KEY, 0, text("0.75"));
        let got = resolve_layers(&d, &[&potential], &[], false);
        assert_eq!(got.get(CROSS_SECTION_KEY), Some(&text("0.75")));
        assert_eq!(got.get(CROSS_SECTION_UNIT_KEY), None);
        assert_eq!(got.get(LENGTH_UNIT_KEY), Some(&Value::Int(3)));
        let mut signal = Object::new(crate::potential::CLASS);
        signal
            .props
            .insert_raw(CROSS_SECTION_UNIT_KEY, 0, Value::Int(1));
        let got = resolve_layers(&d, &[&potential, &signal], &[], false);
        assert_eq!(got.get(CROSS_SECTION_KEY), Some(&text("0.75")));
        assert_eq!(got.get(CROSS_SECTION_UNIT_KEY), Some(&Value::Int(1)));
    }

    #[test]
    fn lines_by_cable_or_by_potential() {
        // CAB-019: cable-oriented, a cable's definition point colours the line;
        // potential-oriented, the potential's colour applies; an individual point wins in both.
        let mut pdp = Object::new(crate::potential::CLASS);
        pdp.props.insert_raw(FORMAT[1], 0, Value::Int(1));
        let mut cable = Object::new(crate::definition_point::CLASS);
        cable
            .props
            .insert_raw(crate::cable::DEFINED_BY_KEY, 0, Value::Text("line".into()));
        cable.props.insert_raw(FORMAT[1], 0, Value::Int(2));
        let d = Defaults::default();
        let color = |by: bool, points: &[&Object]| {
            resolve_layers(&d, &[&pdp], points, by)
                .get(FORMAT[1])
                .cloned()
        };
        assert_eq!(color(false, &[&cable]), Some(Value::Int(2)));
        assert_eq!(color(true, &[&cable]), Some(Value::Int(1)));
        let mut own = Object::new(crate::definition_point::CLASS);
        own.props.insert_raw(FORMAT[1], 0, Value::Int(3));
        assert_eq!(color(true, &[&own]), Some(Value::Int(3)));
    }

    #[test]
    fn question_mark_designations_count_as_undefined() {
        // CON-026 acceptance: L1 and ??? on one connection give L1, either order.
        let a = cdp(&[(DESIGNATION_KEY, text("???"))]);
        let b = cdp(&[(DESIGNATION_KEY, text("L1"))]);
        let d = Defaults::default();
        assert_eq!(resolve(&d, &[&a, &b])[DESIGNATION_KEY], text("L1"));
        assert_eq!(resolve(&d, &[&b, &a])[DESIGNATION_KEY], text("L1"));
        // Only question marks: the first non-empty one.
        assert_eq!(resolve(&d, &[&a])[DESIGNATION_KEY], text("???"));
    }

    #[test]
    fn the_graphically_first_point_wins_and_definition_points_override_defaults() {
        // CON-028: project length 20, definition point 500 gives 500.
        let d = Defaults {
            values: vec![
                (LENGTH_KEY, Value::Dec(20.0)),
                (CROSS_SECTION_KEY, text("1.5")),
            ],
        };
        let first = cdp(&[(LENGTH_KEY, Value::Dec(500.0))]);
        let second = cdp(&[(LENGTH_KEY, Value::Dec(50.0)), (COLOR_KEY, text("BK"))]);
        let r = resolve(&d, &[&first, &second]);
        assert_eq!(r[LENGTH_KEY], Value::Dec(500.0));
        assert_eq!(r[COLOR_KEY], text("BK"));
        assert_eq!(r[CROSS_SECTION_KEY], text("1.5"));
        assert_eq!(resolve(&d, &[])[LENGTH_KEY], Value::Dec(20.0));
    }

    #[test]
    fn valid_data_modes_filter_what_a_point_gives() {
        let only = cdp(&[
            (DESIGNATION_KEY, text("W1")),
            (CROSS_SECTION_KEY, text("2.5")),
            (
                VALID_DATA_KEY,
                Value::Int(ValidData::OnlyDesignation.code()),
            ),
        ]);
        let none = cdp(&[
            (DESIGNATION_KEY, text("W2")),
            (CROSS_SECTION_KEY, text("4")),
            (VALID_DATA_KEY, Value::Int(ValidData::NoDesignation.code())),
        ]);
        let r = resolve(&Defaults::default(), &[&only, &none]);
        assert_eq!(r[DESIGNATION_KEY], text("W1"));
        assert_eq!(r[CROSS_SECTION_KEY], text("4"));
        let r = resolve(&Defaults::default(), &[&none]);
        assert!(!r.contains_key(DESIGNATION_KEY));
    }

    #[test]
    fn the_exchange_flag_and_the_dt_come_only_from_definition_points() {
        let d = Defaults {
            values: vec![(crate::connection::EXCHANGE_KEY, Value::Bool(true))],
        };
        assert!(resolve(&d, &[]).is_empty());
        let p = cdp(&[
            (crate::connection::EXCHANGE_KEY, Value::Bool(true)),
            ("device_tag", text("W1")),
        ]);
        let r = resolve(&d, &[&p]);
        assert_eq!(r[crate::connection::EXCHANGE_KEY], Value::Bool(true));
    }

    #[test]
    fn units_take_synonyms_and_convert() {
        // CON-031 acceptance: 5 ft reads 1.524 m.
        let (v, u) = parse_length("5 ft").unwrap();
        let m = u.unwrap().convert(v, LengthUnit::M, LengthUnit::M);
        assert!((m - 1.524).abs() < 1e-9);
        for s in ["feet", "foot", "FT"] {
            assert_eq!(LengthUnit::parse(s), Some(LengthUnit::Ft));
        }
        assert_eq!(LengthUnit::parse("yard"), Some(LengthUnit::Yd));
        assert_eq!(LengthUnit::parse("\""), Some(LengthUnit::Inch));
        assert!((LengthUnit::Mil.mm().unwrap() - 0.0254).abs() < 1e-12);
        assert_eq!(parse_length("1,5"), Some((1.5, None)));
        assert_eq!(parse_length("x"), None);
        assert_eq!(CrossSectionUnit::parse("sqmm"), Some(CrossSectionUnit::Mm2));
        assert_eq!(
            CrossSectionUnit::parse("KCM"),
            Some(CrossSectionUnit::Kcmil)
        );
        // "As in project" takes the project's unit.
        let cm = LengthUnit::AsInProject.convert(2.0, LengthUnit::Cm, LengthUnit::M);
        assert!((cm - 200.0).abs() < 1e-9);
    }

    #[test]
    fn colour_codes_map_case_sensitively() {
        // CON-030 acceptance: BK maps to Black; bk stays bk.
        let t = parse_color_table(DEFAULT_COLOR_TABLE);
        let en = Lang::new("en");
        let black = color_name(&t, "BK", &en).unwrap();
        assert_eq!(black.get(&en, &en), Some("Black"));
        let bk = color_name(&t, "bk", &en).unwrap();
        assert_eq!(bk.get(&en, &en), Some("bk"));
        assert_eq!(parse_color_table(&color_table_text(&t)), t);
    }

    #[test]
    fn the_cross_section_table_gives_value_and_unit() {
        // CON-032 acceptance: an entry fills both value and unit.
        let t = parse_cross_section_table(DEFAULT_CROSS_SECTION_TABLE);
        let awg = t.iter().find(|r| r.unit == CrossSectionUnit::Awg).unwrap();
        assert_eq!(awg.value, "24");
        assert_eq!(parse_cross_section_table(&cross_section_table_text(&t)), t);
        let mut o = cdp(&[(CROSS_SECTION_KEY, text("1.5"))]);
        assert_eq!(cross_section_text(&o), "1.5");
        o.props.insert_raw(
            CROSS_SECTION_UNIT_KEY,
            0,
            Value::Int(CrossSectionUnit::Mm2.code()),
        );
        assert_eq!(cross_section_text(&o), "1.5 mm²");
    }

    #[test]
    fn a_point_s_value_keeps_its_own_unit() {
        let d = Defaults {
            values: vec![
                (LENGTH_KEY, Value::Dec(20.0)),
                (LENGTH_UNIT_KEY, Value::Int(LengthUnit::M.code())),
            ],
        };
        let p = cdp(&[(LENGTH_KEY, Value::Dec(5.0))]);
        let r = resolve(&d, &[&p]);
        assert_eq!(r[LENGTH_KEY], Value::Dec(5.0));
        assert!(!r.contains_key(LENGTH_UNIT_KEY));
        let derived = derived(&r, &[], &Lang::new("en"), LengthUnit::M);
        assert_eq!(derived, vec![(LENGTH_FULL_KEY, Value::Dec(5.0))]);
    }
}
