//! The harness library's external data import (T10.4; spec HLIB-013, HLIB-014, HLIB-015,
//! HLIB-017): text and CSV files with a `[head]` naming the item type, `[columns]` mapping
//! display names (with an optional default unit between slashes) to property keywords, and
//! `[data]` rows, read into parts of the library with the existing-part policy. Pure text in,
//! changes out; the wizard and the command line read the files.

use crate::command::Change;
use crate::harness_cable as hc;
use crate::harness_cable_map as hcm;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_part as hp;
use crate::harness_part_extras as px;
use crate::harness_pins as pn;
use crate::harness_special as hs;
use crate::object::{Document, ObjectId};
use crate::parts;
use crate::units::{Quantity, UnitGroup};
use crate::value::Value;

/// The current keywords of the item types (HLIB-014).
const TYPE_KEYWORDS: &[(&str, ItemType)] = {
    use ItemType::*;
    &[
        ("Connector", Connector),
        ("ConnectableObject", ConnectableObject),
        ("Terminal", Terminal),
        ("SensorSwitchPushbutton", SensorSwitch),
        ("RelayContactor", RelayContactor),
        ("SignalDevice", SignalDevice),
        ("ProtectionDevice", ProtectionDevice),
        ("Converter", Converter),
        ("TransmissionPath", TransmissionPath),
        ("MeasuringInstrumentTestDevice", MeasuringInstrument),
        ("LogicItem", LogicItem),
        ("Transformer", Transformer),
        ("Rectifier", Rectifier),
        ("AmplifierController", AmplifierController),
        ("Brake", Brake),
        ("Coupling", Coupling),
        ("Modulator", Modulator),
        ("FieldDistributionDevice", FieldDistributionDevice),
        ("Heater", Heater),
        ("PowerSwitchgear", PowerSwitchgear),
        ("TerminatorFilter", TerminatorFilter),
        ("Valve", Valve),
        ("VoltageSourceAndGenerator", VoltageSource),
        ("PLC", Plc),
        ("Motor", Motor),
        ("Inductor", Inductor),
        ("Semiconductor", Semiconductor),
        ("Wire", Wire),
        ("Cable", Cable),
        ("PrefabricatedCable", PrefabricatedCable),
        ("FlatCable", RibbonCable),
        ("Splice", Splice),
        ("Capacitor", Capacitor),
        ("Resistor", Resistor),
        ("Fuse", Fuse),
        ("Light", Light),
        ("Part", Part),
        ("Housing", ConnectorHousing),
        ("Backshell", Backshell),
        ("HookUp", HookUp),
        ("LockSystem", LockSystem),
        ("LeadingPart", LeadingPart),
        ("Clip", Clip),
        ("Grommet", Grommet),
        ("Assembly", Assembly),
        ("Device", Device),
        ("CavitySeal", CavitySeal),
        ("MultiplePinSeal", MultipleSeal),
        ("CavityPlug", CavityPlug),
        ("Label", Label),
        ("CustomAccessory", UserDefinedAccessory),
        ("Tie", CableTie),
        ("WireTerminal", WireTerminal),
        ("Applicator", CrimpApplicator),
        ("Tool", Tool),
        ("Loom", Loom),
        ("WrapTape", WrapTape),
        ("FlexTube", FlexibleTubing),
        ("BraidedSleeve", BraidedSleeve),
        ("ShrinkTube", ShrinkTubing),
        ("SurfaceProtection", SurfaceProtection),
        ("Border", DrawingBorder),
        ("DrawingHeader", DrawingHeader),
        ("Nail", Nail),
        ("Symbol2D", Symbol2d),
        ("WireSymbol", WireSymbol),
    ]
};

/// The legacy keywords the spec names whose letters differ from the current ones (HLIB-014);
/// the others are the current keyword in capitals, matched by [`item_type_keyword`].
const LEGACY: &[(&str, ItemType)] = {
    use ItemType::*;
    &[
        ("HEATING", Heater),
        ("LOCKSYSTEMS", LockSystem),
        ("GROMMET_LD", Grommet),
        ("MULTIPLEPIN_SEAL", MultipleSeal),
        ("FLEXTUBING", FlexibleTubing),
        ("SHRINK_TUBING", ShrinkTubing),
        ("LEADING_PART", LeadingPart),
    ]
};

fn simplify(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The item type of a head keyword, current or legacy, ignoring case, spaces and
/// underscores (HLIB-014).
pub fn item_type_keyword(keyword: &str) -> Option<ItemType> {
    let k = simplify(keyword);
    if k.is_empty() {
        return None;
    }
    LEGACY
        .iter()
        .chain(TYPE_KEYWORDS)
        .find(|(w, _)| simplify(w) == k)
        .map(|(_, t)| *t)
}

/// What a column fills (HLIB-015, HLIB-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    PartNumber,
    Variant,
    Category,
    /// A property of the part, read as its registry type with the column's default unit.
    Prop(&'static str),
    /// Cost with its currency.
    Cost,
    /// Lead time, stored in days.
    LeadTime,
    /// A range written `low..high`: the minimum and maximum keys.
    Range(&'static str, &'static str),
    /// The external numbers row: number, its type and its company.
    Number,
    NumberType,
    Company,
    /// One of the required flags (HLIB-017: one per part).
    Required,
    /// "use in bill of materials": the inverse of suppress.
    UseInBom,
    /// The wire's cross-section, in mm² or AWG.
    CrossSection,
    /// A range that must be one (HLIB-020, HLIB-021: `0.5-1.2` or `0.5..1.2`, a single value
    /// refused): the minimum and maximum keys.
    Span(&'static str, &'static str),
    /// A free property of the CUSTOM type keyword (HLIB-016), named after the column.
    Free(&'static str),
}

/// The CUSTOM column types (HLIB-016): keyword, the free property type it fills and the
/// unit a value without one gets.
const CUSTOM_TYPES: &[(&str, px::FreeType, &str)] = {
    use px::FreeType::*;
    &[
        ("acceleration", WithUnit, "m/s²"),
        ("angle", WithUnit, "°"),
        ("area", WithUnit, "mm²"),
        ("boolean", YesNo, ""),
        ("color", Color, ""),
        ("conductivity", WithUnit, "S"),
        ("currency", WithUnit, ""),
        ("current", WithUnit, "A"),
        ("date", Date, ""),
        ("density", WithUnit, "g/cm³"),
        ("double", WithUnit, ""),
        ("flow", WithUnit, "m³/s"),
        ("force", WithUnit, "N"),
        ("inertia", WithUnit, "kg·m²"),
        ("lengthrelateddensity", WithUnit, "kg/m"),
        ("length", WithUnit, "mm"),
        ("mass", WithUnit, "g"),
        ("moment", WithUnit, "Nm"),
        ("power", WithUnit, "W"),
        ("pressure", WithUnit, "Pa"),
        ("resistanceperlength", WithUnit, "Ohm/m"),
        ("temperature", WithUnit, "°C"),
        ("text", Text, ""),
        ("time", WithUnit, "s"),
        ("velocity", WithUnit, "m/s"),
        ("viscosity", WithUnit, "Pa·s"),
        ("voltage", WithUnit, "V"),
        ("volume", WithUnit, "m³"),
        ("work", WithUnit, "J"),
    ]
};

/// The CUSTOM type a keyword names (ignoring case, spaces and underscores).
fn custom_type(keyword: &str) -> Option<&'static (&'static str, px::FreeType, &'static str)> {
    let k = simplify(keyword);
    CUSTOM_TYPES.iter().find(|(w, _, _)| simplify(w) == k)
}

/// A CUSTOM cell's text as free property value of `ty` (HLIB-016): booleans as yes or no,
/// dates `YYYY-MM-DD` (also read as `DD.MM.YYYY`), numbers with `unit` when they carry none.
fn free_value(ty: px::FreeType, text: &str, unit: &str) -> Result<String, String> {
    use px::FreeType::*;
    let t = text.trim();
    Ok(match ty {
        YesNo => match t.to_lowercase().as_str() {
            "true" | "yes" | "1" => "yes".into(),
            "false" | "no" | "0" => "no".into(),
            _ => return Err(format!("'{t}' is not true or false")),
        },
        Date => match t.split('.').collect::<Vec<_>>().as_slice() {
            [d, m, y] if y.len() == 4 => format!("{y}-{m:0>2}-{d:0>2}"),
            _ => t.to_string(),
        },
        WithUnit => {
            let number = t.split_whitespace().next().unwrap_or("");
            if number.replace(',', ".").parse::<f64>().is_err() {
                return Err(format!("'{t}' is not a number"));
            }
            if t.contains(char::is_whitespace) || unit.is_empty() {
                t.to_string()
            } else {
                format!("{t} {unit}")
            }
        }
        Color | Text => t.to_string(),
    })
}

/// The property keywords (HLIB-015, HLIB-017), matched ignoring case, spaces and
/// underscores.
const PROPERTY_KEYWORDS: &[(&str, Target)] = {
    use Target::*;
    &[
        ("PartNumber", PartNumber),
        ("Variant", Variant),
        ("Category", Category),
        ("Family", Prop("part.family")),
        ("ErpNumber", Prop("part.erp_pdm_number_n")),
        ("Number", Number),
        ("NumberType", NumberType),
        ("Company", Company),
        ("PartStatus", Prop(hp::STATUS_KEY)),
        ("Creator", Prop(parts::CREATOR_KEY)),
        ("Version", Prop("part.version")),
        ("UseInBom", UseInBom),
        ("UseInBillOfMaterials", UseInBom),
        ("Cost", Cost),
        ("Weight", Prop("part.weight_part")),
        ("LeadTime", LeadTime),
        (
            "TemperatureRange",
            Range("part.temperature_min", "part.temperature_max"),
        ),
        ("ProductColor", Prop("part.color")),
        ("QuantityPerPackaging", Prop("part.quantity_packaging")),
        ("Description", Prop("part.description")),
        ("Designation1", Prop("part.harness_designation_1")),
        ("Designation2", Prop("part.harness_designation_2")),
        ("Designation3", Prop("part.harness_designation_3")),
        ("Gender", Prop(pn::GENDER_KEY)),
        ("Required", Required),
        ("FixedExtraLength", Prop("part.harness_extra_length")),
        ("PreferredCoating", Prop("part.harness_coating")),
        ("StrippingLength", Prop("part.harness_stripping_length")),
        ("CavitySize", Prop("part.harness_cavity_size")),
        ("CrossSection", CrossSection),
        ("OutsideDiameter", Prop(pn::OUTSIDE_DIAMETER_KEY)),
        ("BendingRadius", Prop(pn::BENDING_FACTOR_KEY)),
        ("MaterialCode", Prop("part.harness_material_code")),
        ("MaxResistance", Prop("part.harness_max_resistance")),
        ("MaxVoltage", Prop("part.harness_max_voltage")),
        ("MaxCurrent", Prop("part.harness_max_current")),
        ("ElectricalClass", Prop(pn::ELECTRICAL_CLASS_KEY)),
        ("Color", Prop("part.color")),
        ("Imprint", Prop("part.harness_imprint")),
        ("Strands", Prop("part.harness_strands")),
        ("Insulation", Prop(pn::INSULATED_KEY)),
        ("StripeColor", Prop(crate::harness_pins::STRIPE_COLOR_KEY)),
        // HLIB-018: special electrical components.
        ("Size", Prop(hs::SIZE_KEY)),
        ("Diameter", Prop(hs::SIZE_KEY)),
        ("SpliceType", Prop(hs::SPLICE_CONNECTION_KEY)),
        ("EmbeddedLength", Prop(hs::EMBEDDED_LENGTH_KEY)),
        ("Capacity", Prop(hs::CAPACITY_KEY)),
        ("Resistance", Prop(hs::RESISTANCE_KEY)),
        ("PowerDissipation", Prop(hs::POWER_DISSIPATION_KEY)),
        ("TimeToRespond", Prop(hs::RESPONSE_TIME_KEY)),
        ("RatedCurrent", Prop(hs::RATED_CURRENT_KEY)),
        ("PowerConsumption", Prop(hs::POWER_CONSUMPTION_KEY)),
        // HLIB-020: attached parts and accessories.
        ("ApplicatorId", Prop(hc::APPLICATOR_ID_KEY)),
        ("CrimpForce", Prop(hc::CRIMP_FORCE_KEY)),
        ("ToolOptions", Prop(hc::TOOL_OPTIONS_KEY)),
        (
            "CrossSections",
            Span(hc::SECTION_MIN_KEY, hc::SECTION_MAX_KEY),
        ),
        (
            "Diameters",
            Span("part.outside_diameter_min", "part.outside_diameter_max"),
        ),
        ("BaseMaterial", Prop(hc::BASE_MATERIAL_KEY)),
        ("Coating", Prop("part.harness_coating")),
        ("WithProtection", Prop(hc::PROTECTION_KEY)),
        ("PullOffForce", Prop(hc::PULL_OFF_KEY)),
        ("InsulationCrimpRequired", Prop(hc::INSULATION_CRIMP_KEY)),
        (
            "SealDiameters",
            Span(hs::DIAMETER_MIN_KEY, hs::DIAMETER_MAX_KEY),
        ),
        ("LabelText", Prop(hs::LABEL_TEXT_KEY)),
        ("MaxBundleDiameter", Prop(hs::MAX_BUNDLE_KEY)),
        ("Width", Prop(crate::part_data::WIDTH_KEY)),
        // HLIB-017: cables, prefabricated cables and ribbon cables.
        ("FixedLength", Prop(hc::FIXED_LENGTH_KEY)),
        ("RibbonHeight", Prop(hcm::HEIGHT_KEY)),
        ("RibbonWidth", Prop(hcm::WIDTH_KEY)),
        ("FixedLengthsOnly", Prop(hcm::LENGTHS_ONLY_KEY)),
        ("SuppliedLengths", Prop(hcm::LENGTHS_KEY)),
        ("CableTieWidth", Prop(hs::TIE_WIDTH_KEY)),
        // HLIB-021: surface protections.
        ("MaxDiameter", Prop(hs::DIAMETER_MAX_KEY)),
        ("WallThickness", Prop(hs::WALL_THICKNESS_KEY)),
        ("Thickness", Prop(hs::THICKNESS_KEY)),
        ("Overlap", Prop(hs::OVERLAP_RATIO_KEY)),
        ("InsideDiameter", Prop(hs::INSIDE_DIAMETER_KEY)),
        ("MinBendingRadius", Prop(hc::BENDING_FACTOR_KEY)),
        ("MaxFillRatio", Prop(hs::FILL_RATIO_KEY)),
        (
            "SleeveDiameters",
            Span(hs::DIAMETER_MIN_KEY, hs::DIAMETER_MAX_KEY),
        ),
        ("KnittedDensity", Prop(hs::DENSITY_KEY)),
        ("BraidCrossings", Prop(hs::CROSSINGS_KEY)),
        ("LengthCorrection", Prop(hs::LENGTH_CORRECTION_KEY)),
        ("DiameterBeforeShrinking", Prop(hs::DIAMETER_KEY)),
        ("ShrunkDiameter", Prop(hs::SHRINK_DIAMETER_KEY)),
    ]
};

/// The target of a property keyword.
pub fn property_keyword(keyword: &str) -> Option<Target> {
    let k = simplify(keyword);
    PROPERTY_KEYWORDS
        .iter()
        .find(|(w, _)| simplify(w) == k)
        .map(|(_, t)| *t)
}

/// A declared column: its display name, default unit and target.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub unit: String,
    pub keyword: String,
    pub target: Target,
}

/// The sections of an import file (HLIB-013).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct File {
    pub head: Option<String>,
    pub columns: Vec<Column>,
    pub data: Vec<String>,
}

/// Parses an import or header file: `[head]`, `[columns]` and `[data]` sections; blank lines
/// are skipped. A file without sections is all data.
pub fn parse(text: &str) -> Result<File, String> {
    let mut f = File::default();
    let mut section = "data";
    let mut seen = false;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim_start_matches('\u{feff}').trim_end_matches('\r');
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            section = match t.to_lowercase().as_str() {
                "[head]" => "head",
                "[columns]" => "columns",
                "[data]" => "data",
                other => return Err(format!("Line {}: unknown section {other}", n + 1)),
            };
            seen = true;
            continue;
        }
        match section {
            "head" => {
                if f.head.is_none() {
                    f.head = Some(t.to_string());
                }
            }
            "columns" => f
                .columns
                .push(column(t).map_err(|e| format!("Line {}: {e}", n + 1))?),
            _ => {
                if !seen && f.head.is_none() && f.columns.is_empty() {
                    seen = true;
                }
                f.data.push(line.to_string());
            }
        }
    }
    Ok(f)
}

/// A `[columns]` line: `Display name /unit/ = Keyword`, or `Display name = Keyword`.
fn column(t: &str) -> Result<Column, String> {
    let (left, keyword) = t
        .split_once('=')
        .ok_or_else(|| format!("'{t}' is not 'name = keyword'"))?;
    let keyword = keyword.trim().to_string();
    let custom = keyword
        .get(..6)
        .filter(|p| p.eq_ignore_ascii_case("custom"))
        .map(|_| keyword[6..].trim());
    let target = match custom {
        // HLIB-016: CUSTOM and a type keyword.
        Some(ty) => Target::Free(
            custom_type(ty)
                .ok_or_else(|| format!("{ty} is not a CUSTOM type"))?
                .0,
        ),
        None => property_keyword(&keyword)
            .ok_or_else(|| format!("unknown property keyword {keyword}"))?,
    };
    let left = left.trim();
    let (name, unit) = match (left.find('/'), left.rfind('/')) {
        (Some(a), Some(b)) if b > a => (left[..a].trim(), left[a + 1..b].trim()),
        _ => (left, ""),
    };
    Ok(Column {
        name: name.to_string(),
        unit: unit.to_string(),
        keyword,
        target,
    })
}

/// What happens to a part already in the library (HLIB-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Existing {
    #[default]
    Overwrite,
    DoNotChange,
    /// The existing parts are deleted and nothing is imported.
    DeleteExisting,
}

/// The wizard's settings (HLIB-013, step 3 and 4).
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub separator: char,
    /// A row whose first cell starts with it is skipped.
    pub ignore: Option<char>,
    /// The 1-based columns and rows used, inclusive; all when none.
    pub columns: Option<(usize, usize)>,
    pub rows: Option<(usize, usize)>,
    pub existing: Existing,
    /// The type, when not the head's.
    pub item_type: Option<ItemType>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            separator: ';',
            ignore: Some('#'),
            columns: None,
            rows: None,
            existing: Existing::Overwrite,
            item_type: None,
        }
    }
}

/// One part read from a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The row's line in the data, 1-based.
    pub line: usize,
    pub number: String,
    pub variant: String,
    pub category: String,
    pub values: Vec<(String, Value)>,
    /// An external number (number, type, company).
    pub external: Option<(String, hp::NumberType, String)>,
    /// Free properties of CUSTOM columns (HLIB-016).
    pub free: Vec<px::Free>,
}

/// What reading the data gave: parts and rejected rows with the reason.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub item_type: Option<ItemType>,
    pub rows: Vec<Row>,
    pub rejected: Vec<(usize, String)>,
}

/// Splits a data line by `sep`, honouring double quotes.
fn cells(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|c| c.trim().to_string()).collect()
}

/// The currency of a cost text and its amount: `12 EUR`, `€12`, `12` (HLIB-015).
pub fn cost(text: &str) -> Result<(f64, String), String> {
    const SYMBOLS: [(&str, &str); 4] = [("$", "USD"), ("€", "EUR"), ("¥", "JPY"), ("£", "GBP")];
    const CODES: [&str; 19] = [
        "EUR", "USD", "GBP", "JPY", "CNY", "CHF", "KRW", "INR", "BRL", "TRY", "RUB", "ILS", "ZAR",
        "HKD", "CZK", "PLN", "HUF", "SEK", "SKK",
    ];
    let mut t = text.trim().to_string();
    let mut currency = String::new();
    for (sym, code) in SYMBOLS {
        if t.contains(sym) {
            t = t.replace(sym, "");
            currency = code.into();
        }
    }
    let upper = t.to_uppercase();
    if let Some(code) = CODES.iter().find(|c| upper.contains(*c)) {
        t = upper.replace(code, "");
        currency = (*code).into();
    }
    let amount: f64 = t
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("'{text}' is not a cost"))?;
    Ok((amount, currency))
}

/// A lead time in days: a number with ms, s, sec, m, min, h, d or w; days without (HLIB-015).
pub fn lead_time_days(text: &str) -> Result<f64, String> {
    let t = text.trim();
    let split = t.find(|c: char| c.is_alphabetic()).unwrap_or(t.len());
    let (num, unit) = t.split_at(split);
    let v: f64 = num
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("'{text}' is not a lead time"))?;
    let day = 86_400.0;
    let seconds = match unit.trim().to_lowercase().as_str() {
        "" | "d" => return Ok(v),
        "ms" => v / 1000.0,
        "s" | "sec" => v,
        "m" | "min" => v * 60.0,
        "h" => v * 3600.0,
        "w" => v * 7.0 * day,
        u => return Err(format!("'{u}' is not a time unit")),
    };
    Ok(seconds / day)
}

/// `text` read as property `key` of a part, with `unit` when it brings none.
fn value_of(key: &str, text: &str, unit: &str) -> Result<Value, String> {
    let def = crate::props::PropertyRegistry::shared()
        .get(parts::CLASS, key)
        .ok_or_else(|| format!("{key} is not a part property"))?;
    if let crate::value::ValueType::Quantity(group) = def.value_type {
        return quantity(group, text, unit).map(Value::Quantity);
    }
    let with_unit = text.trim();
    crate::props::parse_value(def, with_unit, None, &crate::value::Lang::new("en"))?
        .ok_or_else(|| format!("{} is empty", def.name))
}

fn quantity(group: UnitGroup, text: &str, unit: &str) -> Result<Quantity, String> {
    let default = if unit.is_empty() {
        None
    } else {
        Some(
            group
                .unit(unit)
                .ok_or_else(|| format!("'{unit}' is not a unit of {}", group.display_name()))?,
        )
    };
    Quantity::parse(group, text, default).map_err(|e| e.to_string())
}

/// Reads `data` (with the columns of `header` when it has its own none) under `settings`
/// (HLIB-013): every row a part, or a rejected row with its reason.
pub fn read(data: &File, header: Option<&File>, settings: &Settings) -> Result<Read, String> {
    let columns = if data.columns.is_empty() {
        header.map(|h| h.columns.clone()).unwrap_or_default()
    } else {
        data.columns.clone()
    };
    if columns.is_empty() {
        return Err("The file declares no columns; give a header file".into());
    }
    let head = data.head.as_ref().or(header.and_then(|h| h.head.as_ref()));
    let item_type = match settings.item_type {
        Some(t) => t,
        None => {
            let h = head.ok_or("The file names no type; choose one")?;
            item_type_keyword(h).ok_or_else(|| format!("{h} is not a component type keyword"))?
        }
    };
    let mut out = Read {
        item_type: Some(item_type),
        ..Read::default()
    };
    for (k, line) in data.data.iter().enumerate() {
        let n = k + 1;
        if let Some((a, b)) = settings.rows
            && (n < a || n > b)
        {
            continue;
        }
        let mut cs = cells(line, settings.separator);
        if let Some((a, b)) = settings.columns {
            cs = cs
                .into_iter()
                .enumerate()
                .filter(|(i, _)| (a..=b).contains(&(i + 1)))
                .map(|(_, c)| c)
                .collect();
        }
        if let Some(ig) = settings.ignore
            && cs.first().is_some_and(|c| c.starts_with(ig))
        {
            continue;
        }
        match row(n, &cs, &columns, item_type) {
            Ok(r) => out.rows.push(r),
            Err(e) => out.rejected.push((n, e)),
        }
    }
    Ok(out)
}

fn row(line: usize, cs: &[String], columns: &[Column], t: ItemType) -> Result<Row, String> {
    let mut r = Row {
        line,
        number: String::new(),
        variant: String::new(),
        category: String::new(),
        values: Vec::new(),
        external: None,
        free: Vec::new(),
    };
    let (mut number, mut number_type, mut company) =
        (String::new(), hp::NumberType::Internal, String::new());
    let mut required = 0;
    for (c, text) in columns.iter().zip(cs) {
        if text.is_empty() {
            continue;
        }
        let what = |e: String| format!("{}: {e}", c.name);
        match c.target {
            Target::PartNumber => r.number = text.clone(),
            Target::Variant => r.variant = text.clone(),
            // HLIB-015: a backslash separates category levels.
            Target::Category => r.category = text.replace('\\', "/"),
            Target::Prop(key) => r
                .values
                .push((key.into(), value_of(key, text, &c.unit).map_err(what)?)),
            Target::Cost => {
                let (amount, currency) = cost(text).map_err(what)?;
                r.values.push((hp::COST_KEY.into(), Value::Dec(amount)));
                if !currency.is_empty() {
                    r.values
                        .push((hp::CURRENCY_KEY.into(), Value::Text(currency)));
                }
            }
            Target::LeadTime => r.values.push((
                hp::LEAD_TIME_KEY.into(),
                Value::Dec(lead_time_days(text).map_err(what)?),
            )),
            Target::Range(lo, hi) => {
                let (a, b) = text
                    .split_once("..")
                    .map_or((text.as_str(), text.as_str()), |(a, b)| (a, b));
                r.values
                    .push((lo.into(), value_of(lo, a, &c.unit).map_err(what)?));
                r.values
                    .push((hi.into(), value_of(hi, b, &c.unit).map_err(what)?));
            }
            Target::Number => number = text.clone(),
            Target::NumberType => {
                let k = simplify(text);
                number_type = hp::NumberType::ALL
                    .iter()
                    .copied()
                    .find(|t| simplify(t.key()) == k || simplify(t.label()) == k)
                    .ok_or_else(|| what(format!("'{text}' is not a number type")))?;
            }
            Target::Company => company = text.clone(),
            Target::Required => {
                required += 1;
                let key = pn::REQUIRED_KEYS
                    .iter()
                    .find(|(_, label)| {
                        simplify(label) == simplify(text)
                            || simplify(label) == simplify(text.trim_end_matches('s'))
                    })
                    .map(|(k, _)| *k)
                    .ok_or_else(|| what(format!("'{text}' is not a required option")))?;
                r.values.push((key.into(), Value::Bool(true)));
            }
            Target::UseInBom => {
                let on = matches!(text.to_lowercase().as_str(), "true" | "yes" | "1");
                r.values.push((
                    "part.suppress_in_bill_of_materials".into(),
                    Value::Bool(!on),
                ));
            }
            Target::CrossSection => {
                let q = if text.to_lowercase().starts_with("awg")
                    || text.contains('/') && !text.contains("mm")
                {
                    let n = pn::parse_awg(text)
                        .ok_or_else(|| what(format!("'{text}' is not an AWG size")))?;
                    Quantity::in_base(UnitGroup::Area, pn::awg(n).1)
                } else {
                    quantity(
                        UnitGroup::Area,
                        text,
                        if c.unit.is_empty() { "mm²" } else { &c.unit },
                    )
                    .map_err(what)?
                };
                r.values
                    .push((pn::CROSS_SECTION_KEY.into(), Value::Quantity(q)));
            }
            Target::Span(lo, hi) => {
                let (a, b) = span(text)
                    .ok_or_else(|| what(format!("'{text}' is not a range such as 0.5-1.2")))?;
                r.values
                    .push((lo.into(), value_of(lo, a, &c.unit).map_err(what)?));
                r.values
                    .push((hi.into(), value_of(hi, b, &c.unit).map_err(what)?));
            }
            Target::Free(ty) => {
                let (_, kind, unit) = custom_type(ty).expect("a CUSTOM type of the table");
                let unit = if c.unit.is_empty() { *unit } else { &c.unit };
                r.free.push(px::Free {
                    name: c.name.clone(),
                    kind: *kind,
                    value: free_value(*kind, text, unit).map_err(what)?,
                    unit: String::new(),
                    edited: false,
                });
            }
        }
    }
    if required > 1 {
        return Err("Only one required option may be imported per part".into());
    }
    if !number.is_empty() {
        r.external = Some((number, number_type, company));
    }
    let lengths_only = (hcm::LENGTHS_ONLY_KEY, Value::Bool(true));
    if r.values
        .iter()
        .any(|(k, v)| (k.as_str(), v) == (lengths_only.0, &lengths_only.1))
        && !r.values.iter().any(|(k, _)| k == hcm::LENGTHS_KEY)
    {
        return Err("Fixed lengths only needs the supplied lengths".into());
    }
    if r.number.is_empty() {
        return Err("The part number is missing".into());
    }
    if r.category.is_empty() {
        return Err("The category is missing".into());
    }
    // HLIB-017: a wire needs its cross-section and outside diameter; a cable its diameter.
    let has = |k: &str| r.values.iter().any(|(key, _)| key == k);
    match t {
        ItemType::Wire if !has(pn::CROSS_SECTION_KEY) => {
            return Err("A wire needs its cross-section".into());
        }
        ItemType::Wire | ItemType::Cable | ItemType::PrefabricatedCable
            if !has(pn::OUTSIDE_DIAMETER_KEY) =>
        {
            return Err("The outside diameter is missing".into());
        }
        ItemType::RibbonCable if !has(hcm::HEIGHT_KEY) || !has(hcm::WIDTH_KEY) => {
            return Err("A ribbon cable needs its height and width".into());
        }
        // HLIB-020: a wire terminal's cross-section and diameter ranges.
        ItemType::WireTerminal
            if !has(hc::SECTION_MIN_KEY) || !has("part.outside_diameter_min") =>
        {
            return Err("A wire terminal needs its cross-section and diameter ranges".into());
        }
        _ => {}
    }
    // HLIB-018, HLIB-020, HLIB-021: the type's mandatory fields.
    let reg = crate::props::PropertyRegistry::shared();
    if let Some(k) = hs::mandatory(t).iter().find(|k| !has(k)) {
        let name = reg
            .get(parts::CLASS, k)
            .map_or((*k).to_string(), |d| d.name.clone());
        return Err(format!(
            "{name} is mandatory for a {}",
            t.label().to_lowercase()
        ));
    }
    Ok(r)
}

/// A range written `a-b` or `a..b` (a leading minus belongs to the number), none for a
/// single value.
fn span(text: &str) -> Option<(&str, &str)> {
    if let Some((a, b)) = text.split_once("..") {
        return Some((a.trim(), b.trim()));
    }
    let k = text.get(1..)?.find('-')? + 1;
    Some((text[..k].trim(), text[k + 1..].trim()))
}

/// The changes importing `read` into the library under `root` (HLIB-013): categories typed
/// that do not exist come into existence; existing parts follow `existing`. Returns the
/// changes and how many parts were created, changed and deleted.
pub fn apply(
    doc: &Document,
    root: ObjectId,
    read: &Read,
    existing: Existing,
) -> Result<(Vec<Change>, Counts), String> {
    let t = read.item_type.ok_or("No type")?;
    let mut counts = Counts::default();
    let mut changes = Vec::new();
    if existing == Existing::DeleteExisting {
        for r in &read.rows {
            if let Some(p) = parts::find(doc, &r.number, &r.variant) {
                changes.push(Change::Remove(p.id));
                counts.deleted += 1;
            }
        }
        return Ok((changes, counts));
    }
    let mut cats = hl::categories(doc);
    let before = cats.len();
    for r in &read.rows {
        if !cats.iter().any(|c| c.key() == r.category) {
            let path: Vec<String> = r
                .category
                .split('/')
                .map(|s| s.trim().to_string())
                .collect();
            // Every level of a new path holds the row's type.
            for k in 1..=path.len() {
                if !cats.iter().any(|c| c.path == path[..k]) {
                    cats = hl::add_category(&cats, &path[..k - 1], &path[k - 1], t)?;
                }
            }
        }
    }
    if cats.len() != before {
        changes.push(Change::set(
            root,
            hl::CATEGORIES_KEY,
            Value::Text(hl::categories_text(&cats)),
        ));
    }
    // A working copy of the document keeps identity checks across the rows.
    let mut seen: Vec<(String, String)> = Vec::new();
    for r in &read.rows {
        let id = (r.number.clone(), r.variant.clone());
        if seen.contains(&id) {
            return Err(format!("Row {}: part {} appears twice", r.line, r.number));
        }
        seen.push(id);
        match parts::find(doc, &r.number, &r.variant) {
            Some(p) if existing == Existing::DoNotChange => {
                let _ = p;
                counts.unchanged += 1;
            }
            Some(p) => {
                changes.push(Change::set(p.id, hl::TYPE_KEY, Value::Text(t.key().into())));
                changes.push(Change::set(
                    p.id,
                    hl::CATEGORY_KEY,
                    Value::Text(r.category.clone()),
                ));
                for (k, v) in &r.values {
                    changes.push(Change::set(p.id, k, v.clone()));
                }
                // HLIB-016: edited free properties stay, untouched ones follow the new part.
                let old = px::free_properties(p);
                let all = px::replaced(&old, &r.free);
                if all != old {
                    changes.push(px::set_free_properties(p, &all)?);
                }
                counts.changed += 1;
            }
            None => {
                let mut starters = r.values.clone();
                if !r.free.is_empty() {
                    starters.push((
                        px::FREE_KEY.into(),
                        Value::Text(
                            serde_json::to_string(&r.free).expect("free properties serialize"),
                        ),
                    ));
                }
                let item = hp::NewItem {
                    number: r.number.clone(),
                    variant: r.variant.clone(),
                    category: r.category.clone(),
                    family: String::new(),
                    starters,
                };
                let (pid, c) = hp::new_item(doc, root, t, &item)?;
                changes.push(c);
                if let Some((number, kind, company)) = &r.external {
                    changes.push(hp::new_external_number(pid, *kind, company, number).1);
                }
                counts.created += 1;
            }
        }
    }
    Ok((changes, counts))
}

/// The current keyword of item type `t` (HLIB-014), for header files.
pub fn keyword_of(t: ItemType) -> &'static str {
    TYPE_KEYWORDS
        .iter()
        .find(|(_, x)| *x == t)
        .map_or("Part", |(k, _)| *k)
}

/// A column for property keyword `keyword`, named after it.
pub fn column_for(keyword: &str, unit: &str) -> Result<Column, String> {
    let target =
        property_keyword(keyword).ok_or_else(|| format!("unknown property keyword {keyword}"))?;
    Ok(Column {
        name: keyword.to_string(),
        unit: unit.to_string(),
        keyword: keyword.to_string(),
        target,
    })
}

/// The keys of the properties a part of type `t` cannot do without beyond its number and
/// category, for the part info sidebar (HLIB-033).
pub fn mandatory_keys(t: ItemType) -> Vec<&'static str> {
    mandatory(t)
        .into_iter()
        .flat_map(|c| match c.target {
            Target::Prop(k) => vec![k],
            Target::Span(a, b) | Target::Range(a, b) => vec![a, b],
            Target::CrossSection => vec![pn::CROSS_SECTION_KEY],
            _ => Vec::new(),
        })
        .collect()
}

/// The free property types a CUSTOM column takes (HLIB-016), for the wizard.
pub fn custom_types() -> impl Iterator<Item = &'static str> {
    CUSTOM_TYPES.iter().map(|(k, _, _)| *k)
}

/// A free property column named `name` of CUSTOM type `ty` (HLIB-016).
pub fn free_column(name: &str, ty: &str, unit: &str) -> Result<Column, String> {
    if name.trim().is_empty() {
        return Err("A free property needs a name".into());
    }
    let unit = if unit.trim().is_empty() {
        String::new()
    } else {
        format!(" /{}/", unit.trim())
    };
    column(&format!("{}{unit} = CUSTOM {ty}", name.trim()))
}

/// `columns` with the CUSTOM length and mass columns that name no unit given `length` and
/// `mass`, the units settings' (HLIB-016).
pub fn with_default_units(columns: &[Column], length: &str, mass: &str) -> Vec<Column> {
    columns
        .iter()
        .cloned()
        .map(|mut c| {
            if c.unit.is_empty()
                && let Target::Free(ty) = c.target
            {
                match ty {
                    "length" => c.unit = length.into(),
                    "mass" => c.unit = mass.into(),
                    _ => {}
                }
            }
            c
        })
        .collect()
}

/// The delivered sample files (HLIB-013): their names and texts. The wires come as a header
/// file and a data file without one.
pub const SAMPLES: [(&str, &str); 4] = [
    (
        "cavity-plugs.txt",
        include_str!("../defs/harness_import/cavity-plugs.txt"),
    ),
    (
        "wires-header.txt",
        include_str!("../defs/harness_import/wires-header.txt"),
    ),
    (
        "wires-data.csv",
        include_str!("../defs/harness_import/wires-data.csv"),
    ),
    (
        "connectors-free-properties.txt",
        include_str!("../defs/harness_import/connectors-free-properties.txt"),
    ),
];

/// The units a column can name (HLIB-013: delivered with the samples), one group a line.
pub fn units_text() -> String {
    UnitGroup::ALL
        .iter()
        .map(|g| {
            let units: Vec<&str> = g.units().iter().map(|u| u.symbol).collect();
            format!("{}: {}\n", g.display_name(), units.join(", "))
        })
        .collect()
}

/// The property keywords offered in the wizard's property table.
pub fn keywords() -> impl Iterator<Item = &'static str> {
    PROPERTY_KEYWORDS.iter().map(|(k, _)| *k)
}

/// The mandatory columns of item type `t` (HLIB-013's Mandatory button; HLIB-015, HLIB-017).
pub fn mandatory(t: ItemType) -> Vec<Column> {
    let mut out = vec!["PartNumber", "Category"];
    match t {
        ItemType::Wire => out.extend(["CrossSection", "OutsideDiameter"]),
        ItemType::Cable | ItemType::PrefabricatedCable => out.push("OutsideDiameter"),
        ItemType::RibbonCable => out.extend(["RibbonHeight", "RibbonWidth"]),
        ItemType::WireTerminal => out.extend(["CrossSections", "Diameters"]),
        _ => {}
    }
    // HLIB-018, HLIB-020, HLIB-021: the type's mandatory fields, by the first keyword
    // filling each (a range once).
    for key in hs::mandatory(t) {
        // A keyword filling the key alone wins over a range.
        let plain = PROPERTY_KEYWORDS
            .iter()
            .find_map(|(w, target)| match target {
                Target::Prop(k) if k == key => Some(*w),
                _ => None,
            });
        let keyword = plain.or_else(|| {
            PROPERTY_KEYWORDS
                .iter()
                .find_map(|(w, target)| match target {
                    Target::Span(lo, hi) if lo == key || hi == key => Some(*w),
                    _ => None,
                })
        });
        if let Some(w) = keyword
            && !out.contains(&w)
        {
            out.push(w);
        }
    }
    out.into_iter()
        .map(|k| column_for(k, "").expect("a known keyword"))
        .collect()
}

/// A header file of type `t` with `columns` (HLIB-013: saved from the define-properties
/// step).
pub fn header_text(t: ItemType, columns: &[Column]) -> String {
    let mut out = format!("[head]\n{}\n[columns]\n", keyword_of(t));
    for c in columns {
        if c.unit.is_empty() {
            out.push_str(&format!("{} = {}\n", c.name, c.keyword));
        } else {
            out.push_str(&format!("{} /{}/ = {}\n", c.name, c.unit, c.keyword));
        }
    }
    out
}

/// A template file: the separator, the ignore character and the existing-part handling
/// (HLIB-013: saved in the last step).
pub fn template_text(s: &Settings) -> String {
    let existing = match s.existing {
        Existing::Overwrite => "overwrite",
        Existing::DoNotChange => "keep",
        Existing::DeleteExisting => "delete",
    };
    format!(
        "separator = {:?}\nignore = {:?}\nexisting = {existing:?}\n",
        s.separator.to_string(),
        s.ignore.map(String::from).unwrap_or_default()
    )
}

/// Settings `base` with a template file's values.
pub fn apply_template(base: &Settings, text: &str) -> Result<Settings, String> {
    let mut out = base.clone();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("'{line}' is not 'name = value'"))?;
        let v = v.trim().trim_matches('"');
        match k.trim() {
            "separator" => out.separator = v.chars().next().ok_or("The separator is empty")?,
            "ignore" => out.ignore = v.chars().next(),
            "existing" => {
                out.existing = match v {
                    "overwrite" => Existing::Overwrite,
                    "keep" => Existing::DoNotChange,
                    "delete" => Existing::DeleteExisting,
                    o => return Err(format!("unknown existing-part handling {o}")),
                }
            }
            o => return Err(format!("unknown template setting {o}")),
        }
    }
    Ok(out)
}

/// Reads `data` with the wizard's own `columns` and type, ignoring the file's (HLIB-013:
/// step 2 edits the property table).
pub fn read_with(data: &File, columns: &[Column], settings: &Settings) -> Result<Read, String> {
    let f = File {
        head: settings.item_type.map(|t| keyword_of(t).to_string()),
        columns: columns.to_vec(),
        data: data.data.clone(),
    };
    read(&f, None, settings)
}

/// What an import did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub created: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub deleted: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;

    fn library() -> (Session, ObjectId) {
        crate::harness_part::test_library::library_named(&[])
    }

    const HEADER: &str = "[head]\nConnector\n[columns]\nPart number = PartNumber\nCategory = Category\nCavity size /mm/ = CavitySize\nCost = Cost\nWeight /g/ = Weight\nVariant = Variant\n";

    #[test]
    fn a_csv_with_a_header_file_and_an_ignored_row_imports_with_units() {
        // HLIB-013 AC.
        let (mut s, root) = library();
        let header = parse(HEADER).unwrap();
        let data = parse("#Part;Cat;Cavity;Cost;Weight;Var\nC-1;Connectors\\Sealed;2.5;12 EUR;3;\nC-2;Connectors\\Sealed;0.1 in;€4,5;0.01 lb;A\n").unwrap();
        let r = read(&data, Some(&header), &Settings::default()).unwrap();
        assert_eq!(r.rows.len(), 2);
        assert!(r.rejected.is_empty());
        let (changes, counts) = apply(&s.doc, root, &r, Existing::Overwrite).unwrap();
        assert_eq!(counts.created, 2);
        s.commit("import", changes).unwrap();
        let c1 = parts::find(&s.doc, "C-1", "").unwrap();
        assert_eq!(hl::item_type(c1), Some(ItemType::Connector));
        assert_eq!(c1.text(hl::CATEGORY_KEY), "Connectors/Sealed");
        // Units applied: 2.5 mm, and 0.1 in as 2.54 mm.
        let mm =
            |o: &crate::object::Object, k| o.get(k).and_then(Value::as_quantity).map(|q| q.base);
        assert_eq!(mm(c1, "part.harness_cavity_size"), Some(2.5));
        let c2 = parts::find(&s.doc, "C-2", "A").unwrap();
        assert!((mm(c2, "part.harness_cavity_size").unwrap() - 2.54).abs() < 1e-9);
        // HLIB-015 AC: cost 12 EUR and a weight in lb kept with their units.
        assert_eq!(c1.get(hp::COST_KEY), Some(&Value::Dec(12.0)));
        assert_eq!(c1.text(hp::CURRENCY_KEY), "EUR");
        assert_eq!(c2.text(hp::CURRENCY_KEY), "EUR");
        let kg = c2
            .get("part.weight_part")
            .and_then(Value::as_quantity)
            .unwrap()
            .base;
        assert!((kg - 0.004_535_9).abs() < 1e-6, "{kg}");
        // The categories came into existence holding connectors.
        assert!(
            hl::categories(&s.doc)
                .iter()
                .all(|c| c.item_type == ItemType::Connector)
        );
    }

    #[test]
    fn current_and_legacy_keywords_give_the_same_parts() {
        // HLIB-014 AC.
        let body = "[columns]\nPN = PartNumber\nCat = Category\n[data]\nS-1;Seals\n";
        let a = read(
            &parse(&format!("[head]\nMultiplePinSeal\n{body}")).unwrap(),
            None,
            &Settings::default(),
        )
        .unwrap();
        let b = read(
            &parse(&format!("[head]\nMULTIPLEPIN_SEAL\n{body}")).unwrap(),
            None,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(a, b);
        assert_eq!(a.item_type, Some(ItemType::MultipleSeal));
        assert_eq!(item_type_keyword("FLAT_CABLE"), Some(ItemType::RibbonCable));
        assert_eq!(
            item_type_keyword("connectableobject"),
            Some(ItemType::ConnectableObject)
        );
        assert_eq!(item_type_keyword("HEATING"), Some(ItemType::Heater));
        assert_eq!(item_type_keyword("Spaceship"), None);
    }

    #[test]
    fn a_wire_without_outside_diameter_is_rejected() {
        // HLIB-017 AC.
        let f = parse("[head]\nWire\n[columns]\nPN = PartNumber\nCat = Category\nCS /mm²/ = CrossSection\nOD /mm/ = OutsideDiameter\n[data]\nW-1;Wires;1.5;2.9\nW-2;Wires;AWG 20;\nW-3;Wires;;3\n").unwrap();
        let r = read(&f, None, &Settings::default()).unwrap();
        assert_eq!(r.rows.len(), 1);
        assert_eq!(r.rejected.len(), 2);
        assert!(r.rejected[0].1.contains("outside diameter"));
        assert!(r.rejected[1].1.contains("cross-section"));
    }

    #[test]
    fn existing_parts_follow_the_policy_and_values_parse() {
        let (mut s, root) = library();
        let f = parse(&format!("{HEADER}[data]\nC-1;Connectors;2;1 USD;5;\n")).unwrap();
        let r = read(&f, None, &Settings::default()).unwrap();
        s.commit("a", apply(&s.doc, root, &r, Existing::Overwrite).unwrap().0)
            .unwrap();
        let f2 = parse(&format!("{HEADER}[data]\nC-1;Connectors;3;2 USD;5;\n")).unwrap();
        let r2 = read(&f2, None, &Settings::default()).unwrap();
        let (c, n) = apply(&s.doc, root, &r2, Existing::DoNotChange).unwrap();
        assert_eq!((c.len(), n.unchanged), (0, 1));
        let (c, n) = apply(&s.doc, root, &r2, Existing::Overwrite).unwrap();
        assert_eq!(n.changed, 1);
        s.commit("b", c).unwrap();
        assert_eq!(
            parts::find(&s.doc, "C-1", "").unwrap().get(hp::COST_KEY),
            Some(&Value::Dec(2.0))
        );
        let (c, n) = apply(&s.doc, root, &r2, Existing::DeleteExisting).unwrap();
        assert_eq!(n.deleted, 1);
        s.commit("c", c).unwrap();
        assert!(parts::find(&s.doc, "C-1", "").is_none());
        // Values.
        assert_eq!(cost("£3").unwrap(), (3.0, "GBP".into()));
        assert_eq!(cost("7").unwrap(), (7.0, String::new()));
        assert!((lead_time_days("2 w").unwrap() - 14.0).abs() < 1e-9);
        assert!((lead_time_days("36h").unwrap() - 1.5).abs() < 1e-9);
        assert_eq!(cells("a;\"b;c\";d", ';'), vec!["a", "b;c", "d"]);
        // Column and row ranges.
        let st = Settings {
            rows: Some((2, 2)),
            ..Settings::default()
        };
        let f3 = parse(&format!(
            "{HEADER}[data]\nX-1;Connectors;1;;;\nX-2;Connectors;1;;;\n"
        ))
        .unwrap();
        let r3 = read(&f3, None, &st).unwrap();
        assert_eq!(r3.rows.len(), 1);
        assert_eq!(r3.rows[0].number, "X-2");
        assert!(parse("[columns]\nfoo = NoSuchKeyword\n").is_err());
        // Header and template files round-trip.
        let cols = mandatory(ItemType::Wire);
        assert_eq!(cols.len(), 4);
        let h = parse(&header_text(ItemType::Wire, &cols)).unwrap();
        assert_eq!(h.head.as_deref(), Some("Wire"));
        assert_eq!(h.columns, cols);
        let st = Settings {
            separator: ',',
            ignore: None,
            existing: Existing::DeleteExisting,
            ..Settings::default()
        };
        let back = apply_template(&Settings::default(), &template_text(&st)).unwrap();
        assert_eq!(
            (back.separator, back.ignore, back.existing),
            (',', None, Existing::DeleteExisting)
        );
    }

    fn import(s: &mut Session, root: ObjectId, text: &str) -> Read {
        let r = read(&parse(text).unwrap(), None, &Settings::default()).unwrap();
        let (cs, _) = apply(&s.doc, root, &r, Existing::Overwrite).unwrap();
        s.commit("import", cs).unwrap();
        r
    }

    #[test]
    fn boolean_and_colour_free_properties_import_as_checkbox_and_colour() {
        use px::{FreeType, free_properties};
        let (mut s, root) = library();
        // T10.30 AC (HLIB-016).
        let r = import(
            &mut s,
            root,
            "[head]\nConnector\n[columns]\nPart number = PartNumber\nCategory = Category\nSealed = CUSTOM boolean\nHousing color = CUSTOM color\nHolding force = CUSTOM force\nReleased = CUSTOM date\n[data]\nC-1;Connectors;true;#ff0000;12;24.12.2026\n",
        );
        assert!(r.rejected.is_empty(), "{:?}", r.rejected);
        let c = parts::find(&s.doc, "C-1", "").unwrap();
        let free = free_properties(c);
        let get = |n: &str| free.iter().find(|f| f.name == n).unwrap().clone();
        assert_eq!(
            (get("Sealed").kind, get("Sealed").value.as_str()),
            (FreeType::YesNo, "yes")
        );
        assert_eq!(get("Housing color").kind, FreeType::Color);
        assert_eq!(get("Holding force").value, "12 N");
        assert_eq!(get("Released").value, "2026-12-24");
        // A second import: untouched properties follow the new part, edited and hand-made
        // ones stay.
        let part = parts::find(&s.doc, "C-1", "").unwrap().clone();
        let mut mine = free.clone();
        mine.iter_mut()
            .find(|f| f.name == "Holding force")
            .unwrap()
            .value = "15 N".into();
        let mine = px::mark_edited(&free, &mine);
        s.commit("edit", vec![px::set_free_properties(&part, &mine).unwrap()])
            .unwrap();
        import(
            &mut s,
            root,
            "[head]\nConnector\n[columns]\nPart number = PartNumber\nCategory = Category\nSealed = CUSTOM boolean\nHolding force = CUSTOM force\n[data]\nC-1;Connectors;no;3\n",
        );
        let free = free_properties(parts::find(&s.doc, "C-1", "").unwrap());
        let get = |n: &str| free.iter().find(|f| f.name == n).map(|f| f.value.as_str());
        assert_eq!(get("Holding force"), Some("15 N"), "edited, so kept");
        assert_eq!(get("Sealed"), Some("no"), "untouched, so overwritten");
        assert_eq!(
            free.len(),
            2,
            "untouched and not in the new set, so removed"
        );
        assert!(parse("[columns]\nX = CUSTOM weird\n").is_err());
    }

    #[test]
    fn mandatory_special_and_protection_data_and_ranges_are_enforced() {
        let (mut s, root) = library();
        let rejected = |text: &str| {
            read(&parse(text).unwrap(), None, &Settings::default())
                .unwrap()
                .rejected
        };
        // T10.30 AC: a fuse without size.
        let r = rejected(
            "[head]\nFuse\n[columns]\nPart number = PartNumber\nCategory = Category\nRated current /A/ = RatedCurrent\n[data]\nF-1;Fuses;10\n",
        );
        assert!(r[0].1.contains("Size"), "{r:?}");
        // A wire terminal with a scalar cross-section (a range is required).
        let r = rejected(
            "[head]\nWireTerminal\n[columns]\nPart number = PartNumber\nCategory = Category\nCross-sections /mm²/ = CrossSections\nDiameters /mm/ = Diameters\n[data]\nT-1;Terminals;0.5;1.2-2.0\nT-2;Terminals;0.5-1.0;1.2-2.0\n",
        );
        assert_eq!(r.len(), 1);
        assert!(r[0].1.contains("range"), "{r:?}");
        // A loom without wall thickness.
        let r = rejected(
            "[head]\nLoom\n[columns]\nPart number = PartNumber\nCategory = Category\nMax diameter /mm/ = MaxDiameter\n[data]\nL-1;Looms;20\n",
        );
        assert!(r[0].1.contains("Wall thickness"), "{r:?}");
        // A backshell with part number, category and description only (HLIB-019).
        let r = import(
            &mut s,
            root,
            "[head]\nBackshell\n[columns]\nPart number = PartNumber\nCategory = Category\nDescription = Description\n[data]\nB-1;Shells;Straight backshell\n",
        );
        assert!(r.rejected.is_empty(), "{:?}", r.rejected);
        assert_eq!(
            hl::item_type(parts::find(&s.doc, "B-1", "").unwrap()),
            Some(ItemType::Backshell)
        );
        // The wizard's Mandatory button offers the same columns.
        let keywords: Vec<String> = mandatory(ItemType::Loom)
            .into_iter()
            .map(|c| c.keyword)
            .collect();
        assert_eq!(
            keywords,
            ["PartNumber", "Category", "MaxDiameter", "WallThickness"]
        );
        assert!(span("-3").is_none());
        assert_eq!(span("-3--1"), Some(("-3", "-1")));
    }

    #[test]
    fn ribbon_cables_need_their_size_and_cables_take_a_fixed_length() {
        // HLIB-017.
        let (mut s, root) = library();
        let r = import(
            &mut s,
            root,
            "[head]\nFlatCable\n[columns]\nPart number = PartNumber\nCategory = Category\nHeight /mm/ = RibbonHeight\nWidth /mm/ = RibbonWidth\nFixed = FixedLengthsOnly\nLengths = SuppliedLengths\n[data]\nR-1;Ribbons;1.3;20;true;500,1000\nR-2;Ribbons;;20;false;\nR-3;Ribbons;1.3;20;true;\n",
        );
        assert_eq!(r.rejected.len(), 2, "{:?}", r.rejected);
        let p = parts::find(&s.doc, "R-1", "").unwrap();
        assert_eq!(p.get(hcm::WIDTH_KEY).and_then(Value::as_dec), Some(20.0));
        assert_eq!(
            p.get(hcm::LENGTHS_ONLY_KEY).and_then(Value::as_bool),
            Some(true)
        );
        let names: Vec<String> = mandatory(ItemType::RibbonCable)
            .into_iter()
            .map(|c| c.keyword)
            .collect();
        assert!(names.contains(&"RibbonHeight".to_string()));
        let r = import(
            &mut s,
            root,
            "[head]\nCable\n[columns]\nPart number = PartNumber\nCategory = Category\nDiameter /mm/ = OutsideDiameter\nLength /m/ = FixedLength\n[data]\nK-1;Cables;8;5\n",
        );
        assert!(r.rejected.is_empty(), "{:?}", r.rejected);
        let p = parts::find(&s.doc, "K-1", "").unwrap();
        assert!(p.get(hc::FIXED_LENGTH_KEY).is_some());
    }

    #[test]
    fn the_delivered_samples_import() {
        // HLIB-013 AC: a header file and a row to ignore; units applied.
        let (mut s, root) = library();
        let text = |n: &str| SAMPLES.iter().find(|(k, _)| *k == n).unwrap().1;
        for n in ["cavity-plugs.txt", "connectors-free-properties.txt"] {
            let r = import(&mut s, root, text(n));
            assert!(r.rejected.is_empty(), "{n}: {:?}", r.rejected);
            assert!(!r.rows.is_empty(), "{n}");
        }
        let header = parse(text("wires-header.txt")).unwrap();
        let data = parse(text("wires-data.csv")).unwrap();
        let settings = Settings {
            item_type: Some(ItemType::Wire),
            ignore: Some('#'),
            ..Settings::default()
        };
        let r = read_with(&data, &header.columns, &settings).unwrap();
        assert!(r.rejected.is_empty(), "{:?}", r.rejected);
        assert_eq!(r.rows.len(), 4);
        assert!(units_text().contains("mm²"));
    }
}
