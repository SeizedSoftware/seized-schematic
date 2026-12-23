//! The hose line configurator (T7.14, ADR-0109; spec FLU-041, FLU-045…047): configuration
//! rows read from hose lines, the schemes that say what their choices offer, the
//! identification and type code they produce, and writing them back.

use crate::command::Change;
use crate::connection_data::LengthUnit;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use serde::{Deserialize, Serialize};

/// The configuration schemes (FLU-048), user settings: the add-on's settings are the user's.
pub const SCHEMES_SETTING: &str = "user.hose.schemes";
/// The scheme the configurator uses.
pub const CURRENT_SETTING: &str = "user.hose.scheme";
/// The built-in scheme, after DIN 20066 (2012-01).
pub const DEFAULT_SCHEME: &str = "DIN 20066";

/// The hose line properties write-back fills (FLU-043).
pub const LENGTH_KEY: &str = "hose_line_length";
pub const IDENTIFICATION_KEY: &str = "hose_line_identification";
pub const DATE_KEY: &str = "manufacturing_date";
pub const PRESSURE_KEY: &str = "max_working_pressure";
pub const TORSION_KEY: &str = "torsion_angle";

/// Fittings a selection page shows (FLU-047): two columns of four rows.
pub const PAGE_SIZE: usize = 8;

/// A fitting of the scheme (FLU-048): its construction type, which the type code takes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Fitting {
    pub construction_type: String,
    #[serde(default)]
    pub series: String,
    /// Its part number in parts management; empty: none.
    #[serde(default)]
    pub part: String,
    /// A gif, jpg or png the selection dialog previews.
    #[serde(default)]
    pub image: String,
}

/// A hose type of a hose group (FLU-048).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HoseType {
    pub hose_type: String,
    #[serde(default)]
    pub standard: String,
    #[serde(default)]
    pub part: String,
}

/// A numbered hose group (FLU-048).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HoseGroup {
    pub number: u32,
    #[serde(default)]
    pub types: Vec<HoseType>,
}

/// A hose group assigned to a pressure for nominal diameters `min` to `max` (FLU-048).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GroupRange {
    pub group: u32,
    pub min: f64,
    pub max: f64,
}

/// The hose groups a working pressure (bar) offers (FLU-048).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    pub pressure: f64,
    #[serde(default)]
    pub groups: Vec<GroupRange>,
}

/// A manufacturer: the identification takes its short name (FLU-046).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Manufacturer {
    pub short: String,
    #[serde(default)]
    pub long: String,
}

/// A free property: a name and the values it offers (FLU-048).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FreeProperty {
    pub name: String,
    #[serde(default)]
    pub values: Vec<String>,
}

/// What a type code format element puts in (FLU-049).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementKind {
    #[default]
    Diameter,
    HoseType,
    Length,
    /// The left fitting's construction type.
    PartGroup1,
    /// The right fitting's construction type.
    PartGroup2,
    TorsionAngle,
    /// Its text.
    Separator,
    /// The free property its text names.
    Free,
}

/// A type code format element (FLU-049).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub kind: ElementKind,
    /// A separator's text or a free property's name.
    #[serde(default)]
    pub text: String,
}

impl Element {
    pub fn of(kind: ElementKind) -> Element {
        Element {
            kind,
            text: String::new(),
        }
    }

    pub fn separator(text: &str) -> Element {
        Element {
            kind: ElementKind::Separator,
            text: text.into(),
        }
    }
}

/// A configuration scheme (FLU-048).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    /// New lines' temporary DTs: prefix and sequence number.
    #[serde(default)]
    pub prefix: String,
    /// Empty: a part reference per type code; else the project part template.
    #[serde(default)]
    pub part_template: String,
    #[serde(default)]
    pub format: Vec<Element>,
    /// The unit of hose line lengths, not output in the type code.
    #[serde(default)]
    pub length_unit: String,
    #[serde(default)]
    pub diameters: Vec<f64>,
    #[serde(default)]
    pub manufacturers: Vec<Manufacturer>,
    #[serde(default)]
    pub fittings: Vec<Fitting>,
    #[serde(default)]
    pub groups: Vec<HoseGroup>,
    #[serde(default)]
    pub assignments: Vec<Assignment>,
    #[serde(default)]
    pub free: Vec<FreeProperty>,
}

impl Default for Scheme {
    fn default() -> Self {
        Scheme::din_20066()
    }
}

impl Scheme {
    /// The built-in scheme after DIN 20066 (2012-01). Its manufacturers are placeholders:
    /// the scheme is a template, the user's manufacturers come from their parts data.
    pub fn din_20066() -> Scheme {
        use ElementKind as E;
        let fittings = ["L", "S"]
            .into_iter()
            .flat_map(|series| {
                [
                    "D", "N", "N45", "N90", "R", "R45", "R90", "E", "P", "P45", "P90", "S", "S45",
                    "S90",
                ]
                .into_iter()
                .map(move |t| Fitting {
                    construction_type: t.into(),
                    series: series.into(),
                    ..Default::default()
                })
            })
            .collect();
        let group = |number: u32, types: &[(&str, &str)]| HoseGroup {
            number,
            types: types
                .iter()
                .map(|(t, s)| HoseType {
                    hose_type: (*t).into(),
                    standard: (*s).into(),
                    part: String::new(),
                })
                .collect(),
        };
        let range = |group: u32, min: f64, max: f64| GroupRange { group, min, max };
        Scheme {
            prefix: "H".into(),
            part_template: "Fluid-Hose-1".into(),
            format: vec![
                Element::of(E::HoseType),
                Element::separator("/"),
                Element::of(E::Diameter),
                Element::of(E::PartGroup1),
                Element::of(E::PartGroup2),
                Element::separator("/"),
                Element::of(E::Length),
                Element::separator("/"),
                Element::of(E::TorsionAngle),
            ],
            length_unit: "mm".into(),
            diameters: vec![
                5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 31.0, 38.0, 51.0,
            ],
            manufacturers: vec![
                Manufacturer {
                    short: "MFR1".into(),
                    long: "Manufacturer 1".into(),
                },
                Manufacturer {
                    short: "MFR2".into(),
                    long: "Manufacturer 2".into(),
                },
            ],
            fittings,
            groups: vec![
                group(1, &[("1SN", "EN 853")]),
                group(2, &[("2SN", "EN 853")]),
                group(3, &[("4SP", "EN 856")]),
                group(4, &[("4SH", "EN 856"), ("R13", "EN 856")]),
            ],
            assignments: vec![
                Assignment {
                    pressure: 100.0,
                    groups: vec![range(1, 5.0, 51.0)],
                },
                Assignment {
                    pressure: 250.0,
                    groups: vec![range(2, 5.0, 51.0)],
                },
                Assignment {
                    pressure: 350.0,
                    groups: vec![range(3, 6.0, 51.0)],
                },
                Assignment {
                    pressure: 420.0,
                    groups: vec![range(4, 20.0, 51.0)],
                },
            ],
            free: Vec::new(),
        }
    }

    /// The working pressures offered (bar), from the assignments.
    pub fn pressures(&self) -> Vec<f64> {
        let mut v: Vec<f64> = self.assignments.iter().map(|a| a.pressure).collect();
        v.sort_by(f64::total_cmp);
        v
    }

    pub fn length_unit(&self) -> LengthUnit {
        LengthUnit::parse(&self.length_unit).unwrap_or(LengthUnit::Mm)
    }

    /// The hose types offered for `pressure` (bar) and nominal diameter `dn` (FLU-046): the
    /// assignment of the lowest pressure at or above it, its groups whose range takes `dn`.
    pub fn hose_types(&self, pressure: f64, dn: f64) -> Vec<&HoseType> {
        let Some(a) = self
            .assignments
            .iter()
            .filter(|a| a.pressure >= pressure)
            .min_by(|a, b| a.pressure.total_cmp(&b.pressure))
        else {
            return Vec::new();
        };
        a.groups
            .iter()
            .filter(|r| (r.min..=r.max).contains(&dn))
            .filter_map(|r| self.groups.iter().find(|g| g.number == r.group))
            .flat_map(|g| &g.types)
            .collect()
    }

    /// The series of the fittings, in order of first use.
    pub fn series(&self) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        for f in &self.fittings {
            if !v.contains(&f.series.as_str()) {
                v.push(&f.series);
            }
        }
        v
    }

    /// Page `page` (0-based) of the fittings of `series` (all when empty), and the page
    /// count (FLU-047).
    pub fn fittings_page(&self, series: &str, page: usize) -> (Vec<&Fitting>, usize) {
        let all: Vec<&Fitting> = self
            .fittings
            .iter()
            .filter(|f| series.is_empty() || f.series == series)
            .collect();
        let pages = all.len().div_ceil(PAGE_SIZE).max(1);
        let page = page.min(pages - 1);
        let shown = all
            .into_iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .collect();
        (shown, pages)
    }

    fn fitting(&self, construction_type: &str) -> Option<&Fitting> {
        self.fittings
            .iter()
            .find(|f| f.construction_type == construction_type)
    }

    fn hose_type(&self, name: &str) -> Option<&HoseType> {
        self.groups
            .iter()
            .flat_map(|g| &g.types)
            .find(|t| t.hose_type == name)
    }
}

/// The schemes (FLU-048), with the built-in one unless redefined.
pub fn schemes(s: &crate::settings::Settings) -> crate::numbering::Schemes<Scheme> {
    let mut v: crate::numbering::Schemes<Scheme> =
        crate::numbering::read_schemes(&s.text(SCHEMES_SETTING));
    v.entry(DEFAULT_SCHEME.to_string())
        .or_insert(crate::numbering::Scheme {
            description: "DIN 20066 (2012-01)".into(),
            value: Scheme::din_20066(),
        });
    v
}

/// The current scheme, else the built-in one.
pub fn scheme(s: &crate::settings::Settings) -> (String, Scheme) {
    let all = schemes(s);
    let current = s.text(CURRENT_SETTING);
    let name = if all.contains_key(&current) {
        current
    } else {
        DEFAULT_SCHEME.to_string()
    };
    let value = all[&name].value.clone();
    (name, value)
}

/// The pressure indication unit (FLU-046).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PressureUnit {
    #[default]
    Bar,
    MPa,
}

/// A hose line's configuration (FLU-045): what the table shows and the edit dialog edits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub full_dt: String,
    /// The hose line it was read from.
    pub function: Option<ObjectId>,
    /// Maximum dynamic working pressure, bar.
    pub pressure: Option<f64>,
    /// Nominal diameter in the scheme's unit, without unit.
    pub diameter: Option<f64>,
    pub hose_type: String,
    /// In the scheme's length unit.
    pub length: Option<f64>,
    /// The manufacturer's short name.
    pub manufacturer: String,
    /// Year and month.
    pub date: Option<(i64, i64)>,
    pub pressure_unit: PressureUnit,
    /// The fittings' construction types.
    pub left: String,
    pub right: String,
    pub torsion: Option<f64>,
    /// Free property values by name.
    pub free: std::collections::BTreeMap<String, String>,
}

impl Row {
    /// `other`'s technical data on `self`: everything but the full DT and the hose line
    /// (FLU-045 "paste technical data").
    pub fn paste_technical(&mut self, other: &Row) {
        let (dt, f) = (std::mem::take(&mut self.full_dt), self.function);
        *self = other.clone();
        self.full_dt = dt;
        self.function = f;
    }

    /// Whether a fitting is an elbow, whose torsion angle the type code shows.
    pub fn has_elbow(&self) -> bool {
        [&self.left, &self.right].iter().any(|t| is_elbow(t))
    }
}

/// The fields of a row the edit dialog edits (FLU-046), for block editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Pressure,
    Diameter,
    HoseType,
    Length,
    Manufacturer,
    Date,
    PressureUnit,
    Left,
    Right,
    Torsion,
    Free,
}

impl Field {
    pub const ALL: [Field; 11] = [
        Field::Pressure,
        Field::Diameter,
        Field::HoseType,
        Field::Length,
        Field::Manufacturer,
        Field::Date,
        Field::PressureUnit,
        Field::Left,
        Field::Right,
        Field::Torsion,
        Field::Free,
    ];

    fn same(self, a: &Row, b: &Row) -> bool {
        match self {
            Field::Pressure => a.pressure == b.pressure,
            Field::Diameter => a.diameter == b.diameter,
            Field::HoseType => a.hose_type == b.hose_type,
            Field::Length => a.length == b.length,
            Field::Manufacturer => a.manufacturer == b.manufacturer,
            Field::Date => a.date == b.date,
            Field::PressureUnit => a.pressure_unit == b.pressure_unit,
            Field::Left => a.left == b.left,
            Field::Right => a.right == b.right,
            Field::Torsion => a.torsion == b.torsion,
            Field::Free => a.free == b.free,
        }
    }

    fn copy(self, from: &Row, to: &mut Row) {
        match self {
            Field::Pressure => to.pressure = from.pressure,
            Field::Diameter => to.diameter = from.diameter,
            Field::HoseType => to.hose_type.clone_from(&from.hose_type),
            Field::Length => to.length = from.length,
            Field::Manufacturer => to.manufacturer.clone_from(&from.manufacturer),
            Field::Date => to.date = from.date,
            Field::PressureUnit => to.pressure_unit = from.pressure_unit,
            Field::Left => to.left.clone_from(&from.left),
            Field::Right => to.right.clone_from(&from.right),
            Field::Torsion => to.torsion = from.torsion,
            Field::Free => to.free.clone_from(&from.free),
        }
    }
}

/// The fields in which `rows` differ (FLU-046: block editing shows them as "<<...>>").
pub fn differing(rows: &[&Row]) -> Vec<Field> {
    let Some(first) = rows.first() else {
        return Vec::new();
    };
    Field::ALL
        .into_iter()
        .filter(|f| rows.iter().any(|r| !f.same(first, r)))
        .collect()
}

/// Block editing (FLU-046): the fields the user changed from `before` to `after` set on
/// `target`; the others keep `target`'s own values.
pub fn apply_edits(before: &Row, after: &Row, target: &mut Row) {
    for f in Field::ALL {
        if !f.same(before, after) {
            f.copy(after, target);
        }
    }
}

/// Whether construction type `t` is an elbow (45° or 90°).
pub fn is_elbow(t: &str) -> bool {
    t.ends_with("45") || t.ends_with("90")
}

/// A number without trailing zeros: 10, 12.5.
fn number(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A length typed with or without unit, in `scheme`'s unit (FLU-046); none for no number.
pub fn parse_length(text: &str, scheme: &Scheme) -> Option<f64> {
    let (v, unit) = crate::connection_data::parse_length(text)?;
    let to = scheme.length_unit();
    Some(unit.map_or(v, |u| u.convert(v, to, to)))
}

/// The identification (FLU-046): manufacturer short name, working pressure with unit and
/// manufacturing date as YYMM, joined by " / "; empty without a manufacturer.
pub fn identification(row: &Row) -> String {
    if row.manufacturer.is_empty() {
        return String::new();
    }
    let mut parts = vec![row.manufacturer.clone()];
    if let Some(p) = row.pressure {
        parts.push(match row.pressure_unit {
            PressureUnit::Bar => format!("{} bar", number(p)),
            PressureUnit::MPa => format!("{} MPa", number(p / 10.0)),
        });
    }
    if let Some((y, m)) = row.date {
        parts.push(format!("{:02}{m:02}", y.rem_euclid(100)));
    }
    parts.join(" / ")
}

/// The type code (FLU-046, FLU-049): `scheme`'s format elements in order, an element
/// without value left out with the separator before it; none without a length.
pub fn type_code(row: &Row, scheme: &Scheme) -> Option<String> {
    use ElementKind as E;
    row.length?;
    let mut out = String::new();
    let mut pending: Option<&str> = None;
    for e in &scheme.format {
        let value = match e.kind {
            E::Separator => {
                pending = Some(&e.text);
                continue;
            }
            E::Diameter => row.diameter.map(number),
            E::HoseType => Some(row.hose_type.clone()),
            E::Length => row.length.map(number),
            E::PartGroup1 => Some(row.left.clone()),
            E::PartGroup2 => Some(row.right.clone()),
            E::TorsionAngle => row.torsion.filter(|_| row.has_elbow()).map(number),
            E::Free => row.free.get(&e.text).cloned(),
        }
        .filter(|v| !v.is_empty());
        if let Some(v) = value {
            if !out.is_empty()
                && let Some(sep) = pending
            {
                out.push_str(sep);
            }
            out.push_str(&v);
        }
        pending = None;
    }
    Some(out)
}

/// The preview of `scheme`'s format with placeholders (FLU-049).
pub fn preview(scheme: &Scheme) -> String {
    use ElementKind as E;
    scheme
        .format
        .iter()
        .map(|e| match e.kind {
            E::Separator => e.text.clone(),
            E::Diameter => "<DN>".into(),
            E::HoseType => "<Hose type>".into(),
            E::Length => "<Length>".into(),
            E::PartGroup1 => "<Fitting left>".into(),
            E::PartGroup2 => "<Fitting right>".into(),
            E::TorsionAngle => "<Torsion angle>".into(),
            E::Free => format!("<{}>", e.text),
        })
        .collect()
}

/// The fixed columns of the exchange file (FLU-042); the scheme's free properties follow.
pub const EXCHANGE_COLUMNS: [&str; 12] = [
    "Full DT",
    "Working pressure",
    "Nominal diameter",
    "Hose type",
    "Hose line length",
    "Manufacturer",
    "Manufacturing date",
    "Pressure indication",
    "Fitting left",
    "Fitting right",
    "Torsion angle",
    "Type code",
];

/// The rows as the exchange file holds them (FLU-042): a header row, then a row per hose
/// line. The type code is output for reading; import ignores it and computes it again.
pub fn to_table(rows: &[Row], scheme: &Scheme) -> Vec<Vec<String>> {
    let n = |v: Option<f64>| v.map(number).unwrap_or_default();
    let mut header: Vec<String> = EXCHANGE_COLUMNS.iter().map(|c| c.to_string()).collect();
    header.extend(scheme.free.iter().map(|f| f.name.clone()));
    let mut out = vec![header];
    for r in rows {
        let mut cells = vec![
            r.full_dt.clone(),
            n(r.pressure),
            n(r.diameter),
            r.hose_type.clone(),
            n(r.length),
            r.manufacturer.clone(),
            r.date
                .map(|(y, m)| format!("{m:02}/{y:04}"))
                .unwrap_or_default(),
            match r.pressure_unit {
                PressureUnit::Bar => "bar".into(),
                PressureUnit::MPa => "MPa".into(),
            },
            r.left.clone(),
            r.right.clone(),
            n(r.torsion),
            type_code(r, scheme).unwrap_or_default(),
        ];
        cells.extend(
            scheme
                .free
                .iter()
                .map(|f| r.free.get(&f.name).cloned().unwrap_or_default()),
        );
        out.push(cells);
    }
    out
}

/// The rows of an exchange file's table (FLU-042): columns found by their header, missing
/// ones left empty (the data may be incomplete), unknown ones ignored.
pub fn from_table(table: &[Vec<String>], scheme: &Scheme) -> Result<Vec<Row>, String> {
    let header = table.first().ok_or("The file is empty")?;
    let col = |name: &str| header.iter().position(|h| h.trim() == name);
    let dt = col(EXCHANGE_COLUMNS[0]).ok_or("The file has no Full DT column")?;
    let mut out = Vec::new();
    for (k, cells) in table.iter().enumerate().skip(1) {
        let get = |name: &str| {
            col(name)
                .and_then(|c| cells.get(c))
                .map(|v| v.trim())
                .unwrap_or("")
        };
        let num = |name: &str| -> Result<Option<f64>, String> {
            let v = get(name);
            if v.is_empty() {
                return Ok(None);
            }
            v.replace(',', ".")
                .parse()
                .map(Some)
                .map_err(|_| format!("Line {}: {name} {v} is not a number", k + 1))
        };
        let full_dt = cells.get(dt).map(|v| v.trim()).unwrap_or("");
        if full_dt.is_empty() {
            continue;
        }
        let date = match get("Manufacturing date").split_once('/') {
            Some((m, y)) => Some((
                y.trim()
                    .parse()
                    .map_err(|_| format!("Line {}: bad date", k + 1))?,
                m.trim()
                    .parse()
                    .map_err(|_| format!("Line {}: bad date", k + 1))?,
            )),
            None => None,
        };
        let length = match get("Hose line length") {
            "" => None,
            v => Some(
                parse_length(v, scheme)
                    .ok_or_else(|| format!("Line {}: {v} is not a length", k + 1))?,
            ),
        };
        out.push(Row {
            full_dt: full_dt.to_string(),
            function: None,
            pressure: num("Working pressure")?,
            diameter: num("Nominal diameter")?,
            hose_type: get("Hose type").to_string(),
            length,
            manufacturer: get("Manufacturer").to_string(),
            date,
            pressure_unit: if get("Pressure indication").eq_ignore_ascii_case("MPa") {
                PressureUnit::MPa
            } else {
                PressureUnit::Bar
            },
            left: get("Fitting left").to_string(),
            right: get("Fitting right").to_string(),
            torsion: num("Torsion angle")?,
            free: scheme
                .free
                .iter()
                .filter(|f| !get(&f.name).is_empty())
                .map(|f| (f.name.clone(), get(&f.name).to_string()))
                .collect(),
        });
    }
    Ok(out)
}

/// FLU-042: imported rows merged into `rows`: a row of the same full DT takes the
/// imported data and keeps its hose line; the others are added.
pub fn merge_imported(rows: &mut Vec<Row>, imported: Vec<Row>) {
    for new in imported {
        match rows.iter_mut().find(|r| r.full_dt == new.full_dt) {
            Some(r) => r.paste_technical(&new),
            None => rows.push(new),
        }
    }
}

/// The most free properties a scheme holds (FLU-048).
pub const MAX_FREE: usize = 200;

/// What makes `scheme` invalid (FLU-048): a hose group number used twice, an assignment
/// to a group that does not exist, too many free properties, or a format element naming a
/// free property the scheme lacks.
pub fn validate(scheme: &Scheme) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for g in &scheme.groups {
        if !seen.insert(g.number) {
            return Err(format!("Hose group number {} exists already", g.number));
        }
    }
    for a in &scheme.assignments {
        if let Some(r) = a.groups.iter().find(|r| !seen.contains(&r.group)) {
            return Err(format!(
                "Working pressure {} bar is assigned hose group {}, which does not exist",
                number(a.pressure),
                r.group
            ));
        }
    }
    if scheme.free.len() > MAX_FREE {
        return Err(format!("A scheme holds at most {MAX_FREE} free properties"));
    }
    for e in &scheme.format {
        if e.kind == ElementKind::Free && !scheme.free.iter().any(|f| f.name == e.text) {
            return Err(format!(
                "The type code names free property {}, which does not exist",
                e.text
            ));
        }
    }
    Ok(())
}

/// Whether `o` is a hose line (FLU-041).
pub fn is_hose_line(o: &Object) -> bool {
    o.class == crate::function::CLASS
        && Function(o).definition_key() == crate::cable::ConduitKind::HoseLine.definition_key()
}

fn full_dt(o: &Object, c: &Completion) -> String {
    crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax)
}

/// The rows of hose lines `ids` with a DT (FLU-042): their current data, in DT order.
pub fn read(doc: &Document, ids: &[ObjectId], c: &Completion) -> Vec<Row> {
    let dec = |o: &Object, k: &str| o.get(k).and_then(Value::as_dec);
    let mut rows: Vec<Row> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is_hose_line(o) && !o.text(Block::Device.key()).is_empty())
        .map(|o| {
            let parts = crate::part_reference::rows(doc, o.id);
            let part = |k: usize| parts.get(k).map(|r| r.number.clone()).unwrap_or_default();
            let date = o.get(DATE_KEY).and_then(|v| match v {
                Value::DateTime(t) => {
                    let (y, m, ..) = crate::datetime::utc(*t);
                    Some((y, m))
                }
                _ => None,
            });
            Row {
                full_dt: full_dt(o, c),
                function: Some(o.id),
                pressure: dec(o, PRESSURE_KEY),
                diameter: o.text(crate::cable::CROSS_SECTION_KEY).trim().parse().ok(),
                hose_type: o.text(crate::cable::TYPE_KEY).to_string(),
                length: dec(o, LENGTH_KEY),
                manufacturer: identification_manufacturer(o.text(IDENTIFICATION_KEY)),
                date,
                left: part(0),
                right: part(1),
                torsion: o.text(TORSION_KEY).trim().parse().ok(),
                ..Default::default()
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.full_dt).cmp(&crate::page::NaturalKey::new(&b.full_dt))
    });
    rows
}

/// The manufacturer an identification starts with.
fn identification_manufacturer(id: &str) -> String {
    id.split(" / ").next().unwrap_or("").trim().to_string()
}

/// The temporary DT of a new row (FLU-048): the prefix and the next number its rows lack.
pub fn new_dt(rows: &[Row], scheme: &Scheme) -> String {
    (1..)
        .map(|n| format!("{}{n}", scheme.prefix))
        .find(|dt| !rows.iter().any(|r| r.full_dt.ends_with(dt.as_str())))
        .expect("unbounded")
}

/// The changes writing `rows` back (FLU-043): each to its hose line, else to the hose line
/// whose full DT matches. The data go to the conduit / line properties, the parts to four
/// part rows: left fitting, right fitting, hose type, type code. Rows matching no hose line
/// are skipped; their DTs are returned.
pub fn write_back(
    doc: &Document,
    rows: &[Row],
    scheme: &Scheme,
    c: &Completion,
) -> Result<(Vec<Change>, Vec<String>), String> {
    let lines: Vec<&Object> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| is_hose_line(o))
        .collect();
    let mut out = Vec::new();
    let mut missed = Vec::new();
    for row in rows {
        let target = row
            .function
            .and_then(|id| doc.get(id))
            .filter(|o| is_hose_line(o))
            .or_else(|| lines.iter().copied().find(|o| full_dt(o, c) == row.full_dt));
        let Some(o) = target else {
            missed.push(row.full_dt.clone());
            continue;
        };
        let text = |v: String| Value::Text(v);
        let opt_dec = |v: Option<f64>| v.map(Value::Dec);
        let set = |k: &str, v: Option<Value>| Change::SetProp {
            id: o.id,
            key: k.into(),
            slot: 0,
            value: v,
        };
        let date = row.date.and_then(|(y, m)| {
            crate::datetime::parse_date(&format!("{y:04}-{m:02}-01")).map(Value::DateTime)
        });
        out.extend([
            set(crate::cable::TYPE_KEY, Some(text(row.hose_type.clone()))),
            set(
                crate::cable::CROSS_SECTION_KEY,
                Some(text(row.diameter.map(number).unwrap_or_default())),
            ),
            set(LENGTH_KEY, opt_dec(row.length)),
            set(IDENTIFICATION_KEY, Some(text(identification(row)))),
            set(DATE_KEY, date),
            set(
                TORSION_KEY,
                Some(text(row.torsion.map(number).unwrap_or_default())),
            ),
            set(PRESSURE_KEY, opt_dec(row.pressure)),
        ]);
        let fitting = |t: &str| {
            scheme
                .fitting(t)
                .map(|f| f.part.clone())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| t.to_string())
        };
        let hose = scheme
            .hose_type(&row.hose_type)
            .map(|h| h.part.clone())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| row.hose_type.clone());
        let parts: Vec<crate::part_reference::Row> = [
            fitting(&row.left),
            fitting(&row.right),
            hose,
            type_code(row, scheme).unwrap_or_default(),
        ]
        .iter()
        .map(|n| crate::part_reference::Row::new(n, ""))
        .collect();
        out.extend(crate::part_reference::set_rows(doc, o.id, &parts)?);
    }
    Ok((out, missed))
}

/// Hose lengths from 3D routing (FLU-044, ADR-0136): each hose line whose connections are
/// routed in 3D takes the longest route, in `scheme`'s length unit, and its type code is
/// written again. Hose lines whose length is already that are left alone.
pub fn routed_lengths(
    doc: &Document,
    scheme: &Scheme,
    c: &Completion,
) -> Result<Vec<Change>, String> {
    let per_mm = scheme.length_unit().mm().unwrap_or(1.0);
    let mut rows = Vec::new();
    for cable in crate::cable::cables(doc, c) {
        let Some(line) = cable
            .functions
            .iter()
            .filter_map(|id| doc.get(*id))
            .find(|o| is_hose_line(o))
        else {
            continue;
        };
        let longest = cable
            .connections
            .iter()
            .filter_map(|k| crate::routing::routing_connection_of(doc, *k))
            .filter(|r| crate::route3d::is_routed(r))
            .filter_map(|r| r.get(crate::routing::LENGTH_KEY).and_then(Value::as_dec))
            .fold(None, |m: Option<f64>, l| Some(m.map_or(l, |m| m.max(l))));
        let Some(mm) = longest else { continue };
        let length = (mm / per_mm * 1000.0).round() / 1000.0;
        let Some(mut row) = read(doc, &[line.id], c).pop() else {
            continue;
        };
        if row.length == Some(length) {
            continue;
        }
        row.length = Some(length);
        rows.push(row);
    }
    write_back(doc, &rows, scheme, c).map(|(changes, _)| changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured() -> Row {
        Row {
            full_dt: "=A1-H1".into(),
            pressure: Some(140.0),
            diameter: Some(10.0),
            hose_type: "2SN".into(),
            length: Some(800.0),
            manufacturer: "MFR1".into(),
            date: Some((2016, 8)),
            left: "N".into(),
            right: "N90".into(),
            torsion: Some(90.0),
            ..Default::default()
        }
    }

    #[test]
    fn a_configured_line_gives_type_code_and_identification() {
        // FLU-046 acceptance: 140 bar, nominal 10, fittings and length 800.
        let s = Scheme::din_20066();
        let row = configured();
        assert_eq!(type_code(&row, &s).as_deref(), Some("2SN/10NN90/800/90"));
        assert_eq!(identification(&row), "MFR1 / 140 bar / 1608");
        let straight = Row {
            right: "N".into(),
            ..row.clone()
        };
        assert_eq!(
            type_code(&straight, &s).as_deref(),
            Some("2SN/10NN/800"),
            "no torsion angle without an elbow, nor its separator"
        );
        let mpa = Row {
            pressure_unit: PressureUnit::MPa,
            ..row.clone()
        };
        assert_eq!(identification(&mpa), "MFR1 / 14 MPa / 1608");
        let no_length = Row {
            length: None,
            ..row
        };
        assert_eq!(type_code(&no_length, &s), None);
    }

    #[test]
    fn hose_types_follow_pressure_and_diameter() {
        let s = Scheme::din_20066();
        let names = |p, dn| -> Vec<String> {
            s.hose_types(p, dn)
                .into_iter()
                .map(|t| t.hose_type.clone())
                .collect()
        };
        assert_eq!(names(140.0, 10.0), ["2SN"]);
        assert_eq!(names(80.0, 10.0), ["1SN"]);
        assert_eq!(names(400.0, 25.0), ["4SH", "R13"]);
        assert!(names(400.0, 10.0).is_empty(), "4SH starts at DN 20");
        assert!(names(500.0, 10.0).is_empty());
    }

    #[test]
    fn ten_fittings_take_two_pages() {
        // FLU-047 acceptance: a series of ten fittings offers two pages.
        let mut s = Scheme::din_20066();
        s.fittings.retain(|f| f.series == "L");
        s.fittings.truncate(10);
        let (first, pages) = s.fittings_page("L", 0);
        assert_eq!((first.len(), pages), (8, 2));
        let (second, _) = s.fittings_page("L", 1);
        assert_eq!(second.len(), 2);
    }

    #[test]
    fn block_editing_sets_only_what_was_changed() {
        let a = configured();
        let b = Row {
            full_dt: "=A1-H2".into(),
            length: Some(1200.0),
            ..configured()
        };
        assert_eq!(differing(&[&a, &b]), [Field::Length]);
        let before = a.clone();
        let after = Row {
            manufacturer: "MFR2".into(),
            ..before.clone()
        };
        let mut target = b.clone();
        apply_edits(&before, &after, &mut target);
        assert_eq!(target.manufacturer, "MFR2");
        assert_eq!(target.length, Some(1200.0), "its own length kept");
    }

    #[test]
    fn pasting_technical_data_keeps_the_dt() {
        // FLU-045 acceptance: only the full DT remains different.
        let from = configured();
        let mut to = Row {
            full_dt: "=A1-H2".into(),
            ..Default::default()
        };
        to.paste_technical(&from);
        assert_eq!(to.full_dt, "=A1-H2");
        assert_eq!(
            Row {
                full_dt: from.full_dt.clone(),
                ..to
            },
            from
        );
    }

    #[test]
    fn lengths_take_the_scheme_unit() {
        let s = Scheme::din_20066();
        assert_eq!(parse_length("800", &s), Some(800.0));
        assert_eq!(parse_length("0.8 m", &s), Some(800.0));
        assert_eq!(parse_length("x", &s), None);
        assert_eq!(new_dt(&[configured()], &s), "H2");
    }

    #[test]
    fn a_duplicate_group_number_is_rejected() {
        // FLU-048 acceptance.
        let mut s = Scheme::din_20066();
        assert!(validate(&s).is_ok());
        s.groups.push(HoseGroup {
            number: 2,
            types: Vec::new(),
        });
        assert_eq!(
            validate(&s).unwrap_err(),
            "Hose group number 2 exists already"
        );
    }

    #[test]
    fn a_separator_and_a_free_property_show_in_the_preview() {
        // FLU-049 acceptance.
        let mut s = Scheme::din_20066();
        s.free.push(FreeProperty {
            name: "Protection".into(),
            values: vec!["SG".into()],
        });
        s.format.push(Element::separator("-"));
        s.format.push(Element {
            kind: ElementKind::Free,
            text: "Protection".into(),
        });
        assert!(validate(&s).is_ok());
        assert!(
            preview(&s).ends_with("<Torsion angle>-<Protection>"),
            "{}",
            preview(&s)
        );
        let mut row = configured();
        row.free.insert("Protection".into(), "SG".into());
        assert_eq!(type_code(&row, &s).as_deref(), Some("2SN/10NN90/800/90-SG"));
    }

    #[test]
    fn rows_round_trip_through_the_exchange_table() {
        // FLU-042 acceptance: export, edit, re-import shows the edits.
        let s = Scheme::din_20066();
        let rows = vec![configured()];
        let mut table = to_table(&rows, &s);
        assert_eq!(table[1][11], "2SN/10NN90/800/90");
        // Edited in a spreadsheet: the length.
        table[1][4] = "1200".into();
        let back = from_table(&table, &s).unwrap();
        assert_eq!(back[0].length, Some(1200.0));
        assert_eq!(
            Row {
                length: Some(800.0),
                function: None,
                ..back[0].clone()
            },
            Row {
                function: None,
                ..configured()
            }
        );
        let mut mine = vec![Row {
            full_dt: "=A1-H1".into(),
            function: Some(ObjectId::new()),
            ..Default::default()
        }];
        merge_imported(&mut mine, back);
        assert_eq!(mine.len(), 1);
        assert!(mine[0].function.is_some(), "the hose line is kept");
        assert_eq!(mine[0].length, Some(1200.0));
        // Incomplete data reads.
        let partial = vec![vec!["Full DT".to_string()], vec!["=A1-H9".to_string()]];
        assert_eq!(from_table(&partial, &s).unwrap()[0].full_dt, "=A1-H9");
    }

    #[test]
    fn schemes_round_trip_through_toml() {
        let mut all = crate::numbering::Schemes::new();
        all.insert(
            "Mine".to_string(),
            crate::numbering::Scheme {
                description: String::new(),
                value: Scheme::din_20066(),
            },
        );
        let text = crate::numbering::write_schemes(&all);
        let back: crate::numbering::Schemes<Scheme> = crate::numbering::read_schemes(&text);
        assert_eq!(back, all);
    }
}
