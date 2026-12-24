//! The hose line configurator (T7.14, ADR-0109; spec FLU-041, FLU-045…047): configuration
//! rows read from hose lines, the schemes that say what their choices offer, the
//! identification and type code they produce, and writing them back (ADR-0274).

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
/// What the hose line's own properties do not tell of its configuration, as JSON: the
/// construction types and series of the fittings, the manufacturer, the pressure unit and the
/// free properties.
pub const CONFIGURATION_KEY: &str = "hose_line_configuration";

/// A hose type, its standard, and its maximum working pressure by nominal diameter.
type Rating = (&'static str, &'static str, &'static [(f64, f64)]);

/// The maximum working pressures (bar) of the hose types the built-in scheme offers, by nominal
/// diameter. EN 854, EN 853, EN 857, EN 856 and ISO 3862 give them.
const RATINGS: [Rating; 12] = {
    const DN: [f64; 11] = NOMINAL_DIAMETERS;
    const fn wire(p: [f64; 11]) -> [(f64, f64); 11] {
        let mut out = [(0.0, 0.0); 11];
        let mut k = 0;
        while k < 11 {
            out[k] = (DN[k], p[k]);
            k += 1;
        }
        out
    }
    // 0: not made in this nominal diameter.
    const TE1: [(f64, f64); 11] = wire([25., 25., 20., 20., 16., 16., 0., 0., 0., 0., 0.]);
    const TE2: [(f64, f64); 11] = wire([80., 75., 68., 63., 58., 50., 45., 40., 0., 0., 0.]);
    const TE3: [(f64, f64); 11] = wire([160., 145., 130., 110., 93., 80., 70., 55., 45., 40., 33.]);
    const SN1: [(f64, f64); 11] =
        wire([250., 225., 215., 180., 160., 130., 105., 88., 63., 50., 40.]);
    const SC1: [(f64, f64); 11] = wire([0., 225., 215., 180., 160., 130., 105., 88., 0., 0., 0.]);
    const SN2: [(f64, f64); 11] = wire([
        415., 400., 350., 330., 275., 250., 215., 165., 125., 90., 80.,
    ]);
    const SC2: [(f64, f64); 11] = wire([0., 400., 350., 330., 275., 250., 215., 165., 0., 0., 0.]);
    const R12: [(f64, f64); 11] =
        wire([0., 0., 0., 280., 280., 280., 280., 280., 210., 175., 175.]);
    const SP4: [(f64, f64); 11] =
        wire([0., 450., 0., 445., 415., 350., 350., 280., 210., 185., 165.]);
    const SH4: [(f64, f64); 11] = wire([0., 0., 0., 0., 0., 0., 420., 380., 325., 290., 250.]);
    const R13: [(f64, f64); 11] = wire([0., 0., 0., 0., 0., 0., 345., 345., 345., 345., 345.]);
    const R15: [(f64, f64); 11] = wire([0., 0., 0., 0., 0., 0., 420., 420., 420., 420., 0.]);
    [
        ("1TE", "EN 854", &TE1),
        ("2TE", "EN 854", &TE2),
        ("3TE", "EN 854", &TE3),
        ("1SN", "EN 853", &SN1),
        ("1SC", "EN 857", &SC1),
        ("2SN", "EN 853", &SN2),
        ("2SC", "EN 857", &SC2),
        ("R12", "EN 856", &R12),
        ("4SP", "EN 856", &SP4),
        ("4SH", "EN 856", &SH4),
        ("R13", "EN 856", &R13),
        ("R15", "ISO 3862", &R15),
    ]
};

/// The nominal diameters of the built-in scheme, mm.
const NOMINAL_DIAMETERS: [f64; 11] = [
    5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 31.0, 38.0, 51.0,
];

/// The working pressures of the built-in scheme, bar.
const PRESSURES: [f64; 14] = [
    16.0, 25.0, 40.0, 63.0, 100.0, 125.0, 160.0, 200.0, 250.0, 280.0, 315.0, 350.0, 400.0, 420.0,
];

/// The hose groups the built-in scheme offers for `pressure`: a hose type for each run of
/// nominal diameters in which it bears that pressure.
fn rated_ranges(pressure: f64) -> Vec<GroupRange> {
    let mut out = Vec::new();
    for (group, (_, _, ratings)) in (1..).zip(RATINGS) {
        for run in ratings.split(|(_, bar)| *bar < pressure) {
            if let [(min, _), ..] = run
                && let [.., (max, _)] = run
            {
                out.push(GroupRange {
                    group,
                    min: *min,
                    max: *max,
                });
            }
        }
    }
    out
}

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
    /// The built-in scheme after DIN 20066 (2012-01), with the hose types of the European
    /// hose standards and the pressures those rate them for.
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
        let manufacturer = |(short, long): (&str, &str)| Manufacturer {
            short: short.into(),
            long: long.into(),
        };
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
            diameters: NOMINAL_DIAMETERS.to_vec(),
            manufacturers: [
                ("Alfagomma", "Alfagomma S.p.A."),
                ("Danfoss", "Danfoss Power Solutions"),
                ("Gates", "Gates Corporation"),
                ("Hansa-Flex", "HANSA-FLEX AG"),
                ("Manuli", "Manuli Hydraulics"),
                ("Parker", "Parker Hannifin Corporation"),
                ("Semperit", "Semperit AG"),
            ]
            .map(manufacturer)
            .to_vec(),
            fittings,
            groups: (1..)
                .zip(RATINGS)
                .map(|(number, (hose_type, standard, _))| HoseGroup {
                    number,
                    types: vec![HoseType {
                        hose_type: hose_type.into(),
                        standard: standard.into(),
                        part: String::new(),
                    }],
                })
                .collect(),
            assignments: PRESSURES
                .iter()
                .map(|p| Assignment {
                    pressure: *p,
                    groups: rated_ranges(*p),
                })
                .collect(),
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

    /// The fitting of `construction_type` in `series`; of any series where that one has none.
    pub fn fitting(&self, construction_type: &str, series: &str) -> Option<&Fitting> {
        let mut of_type = self
            .fittings
            .iter()
            .filter(|f| f.construction_type == construction_type);
        of_type
            .clone()
            .find(|f| f.series == series)
            .or_else(|| of_type.next())
    }

    /// Hose type `name` as the scheme's hose groups give it.
    pub fn hose_type(&self, name: &str) -> Option<&HoseType> {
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
    /// The fittings' series.
    pub left_series: String,
    pub right_series: String,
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
            Field::Left => (&a.left, &a.left_series) == (&b.left, &b.left_series),
            Field::Right => (&a.right, &a.right_series) == (&b.right, &b.right_series),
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
            Field::Left => {
                to.left.clone_from(&from.left);
                to.left_series.clone_from(&from.left_series);
            }
            Field::Right => {
                to.right.clone_from(&from.right);
                to.right_series.clone_from(&from.right_series);
            }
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
/// without value left out with the separator before it: a hose line not routed yet has one
/// without its length (FLU-044). None while no element has a value.
pub fn type_code(row: &Row, scheme: &Scheme) -> Option<String> {
    use ElementKind as E;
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
    Some(out).filter(|code| !code.is_empty())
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
pub const EXCHANGE_COLUMNS: [&str; 15] = [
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
    "Hose type standard",
    "Series left",
    "Series right",
];

/// The rows as the exchange file holds them (FLU-042): a header row, then a row per hose
/// line. Type code and standard are output for reading; import finds them again.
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
            scheme
                .hose_type(&r.hose_type)
                .map(|t| t.standard.clone())
                .unwrap_or_default(),
            r.left_series.clone(),
            r.right_series.clone(),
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
            left_series: get("Series left").to_string(),
            right_series: get("Series right").to_string(),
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

/// What [`CONFIGURATION_KEY`] stores.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Configuration {
    manufacturer: String,
    mpa: bool,
    left: String,
    left_series: String,
    right: String,
    right_series: String,
    free: std::collections::BTreeMap<String, String>,
}

/// The configuration of hose line `o`; for one written before it was stored, what its
/// identification and its part rows tell.
fn configuration(doc: &Document, o: &Object) -> Configuration {
    if let Ok(c) = serde_json::from_str(o.text(CONFIGURATION_KEY)) {
        return c;
    }
    let identification = o.text(IDENTIFICATION_KEY);
    let parts = crate::part_reference::rows(doc, o.id);
    let part = |k: usize| parts.get(k).map(|r| r.number.clone()).unwrap_or_default();
    Configuration {
        manufacturer: identification
            .split(" / ")
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
        mpa: identification.contains(" MPa"),
        left: part(0),
        right: part(1),
        ..Default::default()
    }
}

/// The rows of hose lines `ids` with a DT (FLU-042): their current data, in DT order.
pub fn read(doc: &Document, ids: &[ObjectId], c: &Completion) -> Vec<Row> {
    let dec = |o: &Object, k: &str| o.get(k).and_then(Value::as_dec);
    let mut rows: Vec<Row> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is_hose_line(o) && !o.text(Block::Device.key()).is_empty())
        .map(|o| {
            let configured = configuration(doc, o);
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
                manufacturer: configured.manufacturer,
                date,
                pressure_unit: if configured.mpa {
                    PressureUnit::MPa
                } else {
                    PressureUnit::Bar
                },
                left: configured.left,
                right: configured.right,
                left_series: configured.left_series,
                right_series: configured.right_series,
                torsion: o.text(TORSION_KEY).trim().parse().ok(),
                free: configured.free,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.full_dt).cmp(&crate::page::NaturalKey::new(&b.full_dt))
    });
    rows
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
/// part rows: left fitting, right fitting, hose type, type code. The parts the scheme names
/// come into the project from `central`, the parts database; with a part template the type
/// code becomes a part of the project (FLU-048). Rows matching no hose line are skipped;
/// their DTs are returned.
pub fn write_back(
    doc: &Document,
    central: Option<&Document>,
    rows: &[Row],
    scheme: &Scheme,
    c: &Completion,
) -> Result<(Vec<Change>, Vec<String>), String> {
    let lines: Vec<(ObjectId, String)> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| is_hose_line(o))
        .map(|o| (o.id, full_dt(o, c)))
        .collect();
    let mut out = Written {
        project: doc.clone(),
        changes: Vec::new(),
    };
    let mut missed = Vec::new();
    for row in rows {
        let target = row
            .function
            .filter(|id| lines.iter().any(|(line, _)| line == id))
            .or_else(|| {
                lines
                    .iter()
                    .find(|(_, dt)| *dt == row.full_dt)
                    .map(|(id, _)| *id)
            });
        match target {
            Some(line) => out.row(line, central, row, scheme)?,
            None => missed.push(row.full_dt.clone()),
        }
    }
    Ok((out.changes, missed))
}

/// The project as writing rows back makes it, and the changes so far: a part two hose lines
/// share is made once.
struct Written {
    project: Document,
    changes: Vec<Change>,
}

impl Written {
    fn push(&mut self, changes: impl IntoIterator<Item = Change>) {
        for c in changes {
            crate::compress::apply_to(&mut self.project, &c);
            self.changes.push(c);
        }
    }

    fn row(
        &mut self,
        line: ObjectId,
        central: Option<&Document>,
        row: &Row,
        scheme: &Scheme,
    ) -> Result<(), String> {
        let text = |v: String| Some(Value::Text(v)).filter(|v| v.as_text() != Some(""));
        let date = row.date.and_then(|(y, m)| {
            crate::datetime::parse_date(&format!("{y:04}-{m:02}-01")).map(Value::DateTime)
        });
        let configuration = Configuration {
            manufacturer: row.manufacturer.clone(),
            mpa: row.pressure_unit == PressureUnit::MPa,
            left: row.left.clone(),
            left_series: row.left_series.clone(),
            right: row.right.clone(),
            right_series: row.right_series.clone(),
            free: row.free.clone(),
        };
        let configuration = serde_json::to_string(&configuration).map_err(|e| e.to_string())?;
        // A part number, or without one what the scheme calls the thing.
        let or_name = |part: Option<&str>, name: &str| match part {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => name.to_string(),
        };
        let fitting =
            |t: &str, series: &str| or_name(scheme.fitting(t, series).map(|f| f.part.as_str()), t);
        let left = fitting(&row.left, &row.left_series);
        let right = fitting(&row.right, &row.right_series);
        let hose = or_name(
            scheme.hose_type(&row.hose_type).map(|h| h.part.as_str()),
            &row.hose_type,
        );
        if let Some(central) = central {
            let wanted: Vec<(String, String)> = [&left, &right, &hose]
                .into_iter()
                .filter(|n| crate::parts::find(central, n, "").is_some())
                .map(|n| (n.clone(), String::new()))
                .collect();
            // Without a known part the project gets no empty parts store.
            if !wanted.is_empty() {
                let parts = crate::part_reference::store_parts(&self.project, central, &wanted)?;
                self.push(parts);
            }
        }
        let dimension = |number: &str| {
            crate::part_reference::stored(&self.project, number, "")
                .and_then(|p| crate::fluid_parts::fitting_dimension(&self.project, p))
        };
        let ends = [
            (crate::fluid_check::SOURCE_KEY, dimension(&left)),
            (crate::fluid_check::TARGET_KEY, dimension(&right)),
        ];
        let code = type_code(row, scheme).unwrap_or_default();
        let mut data = vec![
            (crate::cable::TYPE_KEY, text(row.hose_type.clone())),
            (
                crate::cable::CROSS_SECTION_KEY,
                text(row.diameter.map(number).unwrap_or_default()),
            ),
            (LENGTH_KEY, row.length.map(Value::Dec)),
            (IDENTIFICATION_KEY, text(identification(row))),
            (DATE_KEY, date),
            (
                TORSION_KEY,
                text(row.torsion.map(number).unwrap_or_default()),
            ),
            (PRESSURE_KEY, row.pressure.map(Value::Dec)),
            (CONFIGURATION_KEY, Some(Value::Text(configuration))),
        ];
        // A dimension typed at the hose line stays where the fitting's part gives none.
        data.extend(
            ends.iter()
                .filter_map(|(k, d)| Some((*k, Some(Value::Text(d.clone()?))))),
        );
        self.push(data.into_iter().map(|(key, value)| Change::SetProp {
            id: line,
            key: key.into(),
            slot: 0,
            value,
        }));
        // A code still without its length is no article to order.
        if row.length.is_some() && !code.is_empty() && !scheme.part_template.is_empty() {
            self.project_part(central, &code, row, scheme, &ends)?;
        }
        let rows: Vec<_> = [left, right, hose, code]
            .iter()
            .filter(|n| !n.is_empty())
            .map(|n| crate::part_reference::Row::new(n, ""))
            .collect();
        let references = crate::part_reference::set_rows(&self.project, line, &rows)?;
        self.push(references);
        Ok(())
    }

    /// FLU-048: the project part of type code `code`, made from the scheme's part template
    /// (without one of that number, from nothing), with the hose line's data.
    fn project_part(
        &mut self,
        central: Option<&Document>,
        code: &str,
        row: &Row,
        scheme: &Scheme,
        ends: &[(&str, Option<String>)],
    ) -> Result<(), String> {
        use crate::{part_reference as pr, parts};
        let (code, _) = parts::identity(code, "")?;
        if pr::stored(&self.project, &code, "").is_none() {
            let template = &scheme.part_template;
            // The template from the parts database, unless the project has it.
            let central = central.filter(|c| parts::find(c, template, "").is_some());
            let store = match central {
                Some(c) => pr::store_parts(&self.project, c, &[(template.clone(), String::new())])?,
                None => pr::store_parts(&self.project, &Document::new(), &[])?,
            };
            self.push(store);
            let made = pr::project_part(&self.project, &code, template)?;
            self.push(made);
        }
        let part = pr::stored(&self.project, &code, "")
            .ok_or("The project part was not made")?
            .id;
        let mut data = vec![(parts::MANUFACTURER_KEY, row.manufacturer.clone())];
        for ((_, dimension), (key, _)) in ends.iter().zip(crate::fluid_parts::PART_ENDS) {
            data.push((key, dimension.clone().unwrap_or_default()));
        }
        self.push(
            data.into_iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| Change::set(part, k, Value::Text(v))),
        );
        Ok(())
    }
}

/// Hose lengths from 3D routing (FLU-044, ADR-0136): each hose line whose connections are
/// routed in 3D takes the longest route, in `scheme`'s length unit, and its type code is
/// written again. Hose lines whose length is already that are left alone.
pub fn routed_lengths(
    doc: &Document,
    central: Option<&Document>,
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
    write_back(doc, central, &rows, scheme, c).map(|(changes, _)| changes)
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
        assert_eq!(
            type_code(&no_length, &s).as_deref(),
            Some("2SN/10NN90/90"),
            "FLU-044: until it is routed"
        );
        assert_eq!(type_code(&Row::default(), &s), None);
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
        assert_eq!(
            names(140.0, 10.0),
            ["1SN", "1SC", "2SN", "2SC", "R12", "4SP"],
            "3TE bears 110 bar there"
        );
        assert_eq!(names(400.0, 25.0), ["R15"]);
        assert_eq!(names(100.0, 51.0), ["R12", "4SP", "4SH", "R13"]);
        assert_eq!(names(400.0, 10.0), ["4SP"], "4SH starts at DN 20");
        assert!(names(500.0, 10.0).is_empty());
    }

    #[test]
    fn no_hose_type_is_offered_above_its_rating() {
        let s = Scheme::din_20066();
        for p in s.pressures() {
            for dn in &s.diameters {
                for t in s.hose_types(p, *dn) {
                    let (_, _, ratings) = RATINGS
                        .iter()
                        .find(|(name, ..)| *name == t.hose_type)
                        .unwrap();
                    let bar = ratings.iter().find(|(d, _)| d == dn).unwrap().1;
                    assert!(bar >= p, "{} DN{dn} bears {bar}, not {p} bar", t.hose_type);
                }
            }
        }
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
