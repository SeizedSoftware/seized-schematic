//! Property values (T1.1, ADR-0002).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

use crate::units::{Quantity, UnitGroup};

/// A language code such as `en`, `de` or `en_US`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Lang(pub String);

impl Lang {
    pub fn new(code: impl Into<String>) -> Self {
        Lang(code.into())
    }
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Text held in several languages at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlText(pub BTreeMap<Lang, String>);

impl MlText {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn single(lang: Lang, text: impl Into<String>) -> Self {
        let mut m = Self::new();
        m.set(lang, text);
        m
    }

    /// Sets the text for a language; an empty string removes that language.
    pub fn set(&mut self, lang: Lang, text: impl Into<String>) {
        let text = text.into();
        if text.is_empty() {
            self.0.remove(&lang);
        } else {
            self.0.insert(lang, text);
        }
    }

    pub fn get_exact(&self, lang: &Lang) -> Option<&str> {
        self.0.get(lang).map(String::as_str)
    }

    /// Text for `lang`, falling back to `source` (the project source language), then to the
    /// first available language (ADR-0002).
    pub fn get(&self, lang: &Lang, source: &Lang) -> Option<&str> {
        self.get_exact(lang)
            .or_else(|| self.get_exact(source))
            .or_else(|| self.0.values().next().map(String::as_str))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn languages(&self) -> impl Iterator<Item = &Lang> {
        self.0.keys()
    }
}

/// The type of a property value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueType {
    Text,
    MlText,
    Int,
    Dec,
    Bool,
    Quantity(UnitGroup),
    /// A single X or Y length in millimetres.
    Coord,
    /// Seconds since 1970-01-01T00:00:00Z.
    DateTime,
    /// The geometry of a page element (ADR-0007).
    Shape,
}

impl ValueType {
    /// Whether people type values of this type: dates are set by Seized Schematic and geometry is
    /// drawn on the page.
    pub fn is_typed(self) -> bool {
        !matches!(self, ValueType::DateTime | ValueType::Shape)
    }
}

/// A property value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", content = "v", rename_all = "snake_case")]
pub enum Value {
    Text(String),
    MlText(MlText),
    Int(i64),
    Dec(f64),
    Bool(bool),
    Quantity(Quantity),
    Coord(f64),
    DateTime(i64),
    Shape(seized_geom::Shape),
}

impl Value {
    pub fn value_type(&self) -> ValueType {
        match self {
            Value::Text(_) => ValueType::Text,
            Value::MlText(_) => ValueType::MlText,
            Value::Int(_) => ValueType::Int,
            Value::Dec(_) => ValueType::Dec,
            Value::Bool(_) => ValueType::Bool,
            Value::Quantity(q) => ValueType::Quantity(q.group),
            Value::Coord(_) => ValueType::Coord,
            Value::DateTime(_) => ValueType::DateTime,
            Value::Shape(_) => ValueType::Shape,
        }
    }

    /// Whether this value may be stored in a property of type `ty`.
    pub fn fits(&self, ty: ValueType) -> bool {
        self.value_type() == ty
    }

    /// The type's natural empty/default value.
    pub fn default_for(ty: ValueType) -> Value {
        match ty {
            ValueType::Text => Value::Text(String::new()),
            ValueType::MlText => Value::MlText(MlText::new()),
            ValueType::Int => Value::Int(0),
            ValueType::Dec => Value::Dec(0.0),
            ValueType::Bool => Value::Bool(false),
            ValueType::Quantity(g) => Value::Quantity(Quantity::in_base(g, 0.0)),
            ValueType::Coord => Value::Coord(0.0),
            ValueType::DateTime => Value::DateTime(0),
            ValueType::Shape => Value::Shape(seized_geom::Shape::Point {
                at: seized_geom::Point::ORIGIN,
            }),
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_ml(&self) -> Option<&MlText> {
        match self {
            Value::MlText(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_dec(&self) -> Option<f64> {
        match self {
            Value::Dec(d) => Some(*d),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Human-readable text for navigators and property panels.
    /// Text for display: multilingual texts in the display language, quantities in the units
    /// of the format (HDOC-068), dates in the project's format (PRJ-015).
    pub fn display(&self, f: &DisplayFormat) -> String {
        match self {
            Value::Text(s) => s.clone(),
            Value::MlText(m) => m.get(&f.lang, &f.source).unwrap_or("").to_string(),
            Value::Int(i) => i.to_string(),
            Value::Dec(d) => {
                let s = format!("{d:.6}");
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            }
            Value::Bool(b) => if *b { "Yes" } else { "No" }.into(),
            Value::Quantity(q) => {
                let unit = f.units.of(q.group);
                f.with_unit(&q.format_number(unit, f.units.decimals), unit.symbol)
            }
            Value::Coord(c) => f.with_unit(&c.to_string(), "mm"),
            Value::DateTime(t) => f.date_time.date_time(*t),
            // Geometry is edited on the page; as text, its kind and extent.
            Value::Shape(shape) => {
                let b = shape.bounds();
                let mm = |v: f64| {
                    let s = format!("{v:.2}");
                    s.trim_end_matches('0').trim_end_matches('.').to_string()
                };
                format!(
                    "{} ({} x {} mm)",
                    shape.kind_name(),
                    mm(b.width()),
                    mm(b.height())
                )
            }
        }
    }

    pub fn as_shape(&self) -> Option<&seized_geom::Shape> {
        match self {
            Value::Shape(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_quantity(&self) -> Option<Quantity> {
        match self {
            Value::Quantity(q) => Some(*q),
            _ => None,
        }
    }
}

/// How values are written for people: languages, date/time format and whether a blank
/// separates a number from its unit (PRJ-015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayFormat {
    pub lang: Lang,
    pub source: Lang,
    pub date_time: crate::datetime::DateTimeFormat,
    /// "Numbers output unit with blanks".
    pub unit_blank: bool,
    pub units: crate::units::DisplayUnits,
}

impl DisplayFormat {
    /// The project's date, time and number format from `s`, values shown in `lang` with the
    /// project's source language as fallback (PRJ-015).
    pub fn from_settings(s: &crate::settings::Settings, lang: Lang) -> Self {
        use crate::datetime::{DateTimeFormat, FormatSpec};
        let date_time = if s.bool("project.display.os_date_format") {
            DateTimeFormat::os()
        } else {
            let (date, sep1, sep2) = (
                s.text("project.display.date_format"),
                s.text("project.display.date_separator_1"),
                s.text("project.display.date_separator_2"),
            );
            let (time, time_sep) = (
                s.text("project.display.time_format"),
                s.text("project.display.time_separator"),
            );
            let (am, pm) = (
                s.text("project.display.am_symbol"),
                s.text("project.display.pm_symbol"),
            );
            // The settings only offer known patterns; anything else falls back to the OS.
            DateTimeFormat::custom(&FormatSpec {
                date: &date,
                separators: [&sep1, &sep2],
                time: &time,
                time_separator: &time_sep,
                am: &am,
                pm: &pm,
            })
            .unwrap_or_default()
        };
        Self {
            lang,
            source: Lang::new(s.text("project.language.source")),
            date_time,
            unit_blank: s.bool("project.display.unit_blank"),
            units: crate::harness_unit_prefs::project(s),
        }
    }

    /// The given languages, the operating system's date format, a blank before units.
    pub fn new(lang: Lang, source: Lang) -> Self {
        Self {
            lang,
            source,
            date_time: crate::datetime::DateTimeFormat::os(),
            unit_blank: true,
            units: Default::default(),
        }
    }

    /// `number` followed by `unit`, with or without a blank between.
    pub fn with_unit(&self, number: &str, unit: &str) -> String {
        // "2" and "1/min" without a blank read as 21/min.
        if self.unit_blank || unit.starts_with(|c: char| c.is_ascii_digit()) {
            format!("{number} {unit}")
        } else {
            format!("{number}{unit}")
        }
    }
}

/// Parses `YYYY-MM-DD` as midnight UTC, in seconds since the epoch (the inverse of the
/// operating-system date format, [`crate::datetime::DateTimeFormat::os`]). `None` for anything
/// else, including impossible dates.
pub fn parse_date_utc(text: &str) -> Option<i64> {
    let mut parts = text.trim().splitn(3, '-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days_in_month = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&m) || d < 1 || d > days_in_month[(m - 1) as usize] {
        return None;
    }
    // Days-from-civil (H. Hinnant), the inverse of the algorithm in datetime::civil.
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        for text in ["1970-01-01", "2000-02-29", "2026-11-04", "1999-12-31"] {
            let secs = parse_date_utc(text).unwrap();
            let iso = crate::datetime::DateTimeFormat::os();
            assert_eq!(iso.date_time(secs), format!("{text} 00:00"));
        }
        assert_eq!(parse_date_utc("1970-01-02"), Some(86_400));
        for bad in [
            "2025-02-29",
            "2026-13-01",
            "2026-00-10",
            "26-1",
            "today",
            "",
        ] {
            assert_eq!(parse_date_utc(bad), None, "{bad}");
        }
    }

    #[test]
    fn decimals_are_stored_exactly() {
        // The project database keeps values as JSON. The first is a position of the pilot
        // cabinet that came back one digit off.
        let third = (1..2000).map(|k| f64::from(k) * 100.0 / 3.0 + 0.1);
        for x in [235.000_000_000_000_06].into_iter().chain(third) {
            let json = serde_json::to_string(&Value::Dec(x)).unwrap();
            let back: Value = serde_json::from_str(&json).unwrap();
            assert_eq!(back, Value::Dec(x), "{json}");
        }
    }

    fn en() -> Lang {
        Lang::new("en")
    }
    fn de() -> Lang {
        Lang::new("de")
    }

    #[test]
    fn multilingual_fallback_order() {
        let mut t = MlText::new();
        t.set(de(), "Motor");
        assert_eq!(t.get(&en(), &de()), Some("Motor"));
        t.set(en(), "Engine");
        assert_eq!(t.get(&en(), &de()), Some("Engine"));
        let fr = Lang::new("fr");
        let it = Lang::new("it");
        assert_eq!(t.get(&fr, &it), Some("Motor"), "first available (de < en)");
        t.set(en(), "");
        assert_eq!(t.languages().count(), 1);
    }

    #[test]
    fn value_types_and_fit() {
        let q = Value::Quantity(Quantity::in_base(UnitGroup::Power, 7500.0));
        assert!(q.fits(ValueType::Quantity(UnitGroup::Power)));
        assert!(!q.fits(ValueType::Quantity(UnitGroup::Voltage)));
        assert!(!Value::Int(1).fits(ValueType::Dec));
        assert_eq!(
            Value::default_for(ValueType::Text),
            Value::Text(String::new())
        );
    }

    #[test]
    fn display_formats() {
        let mut f = DisplayFormat::new(en(), de());
        assert_eq!(Value::DateTime(0).display(&f), "1970-01-01 00:00");
        assert_eq!(
            Value::DateTime(1_800_000_000).display(&f),
            "2027-01-15 08:00"
        );
        assert_eq!(Value::DateTime(951_782_400).display(&f), "2000-02-29 00:00");
        assert_eq!(Value::Dec(1.5).display(&f), "1.5");
        assert_eq!(Value::Bool(true).display(&f), "Yes");
        let q = Value::Quantity(Quantity::in_base(UnitGroup::Length, 4.0));
        assert_eq!(q.display(&f), "4 mm");
        f.unit_blank = false;
        assert_eq!(
            q.display(&f),
            "4mm",
            "PRJ-015: no blank between number and unit"
        );
    }

    #[test]
    fn serde_round_trip() {
        let vals = vec![
            Value::Text("x".into()),
            Value::MlText(MlText::single(en(), "hi")),
            Value::Int(-3),
            Value::Bool(true),
            Value::Quantity(Quantity::in_base(UnitGroup::Length, 12.5)),
            Value::DateTime(1_700_000_000),
        ];
        let json = serde_json::to_string(&vals).unwrap();
        let back: Vec<Value> = serde_json::from_str(&json).unwrap();
        assert_eq!(vals, back);
    }
}
