//! Dimensions (T2.19; spec GED-061..069; ADR-0012): the dimension class, its properties with
//! the project's defaults, how its value reads, and how it looks.

use seized_geom::{Dim, DimKind, DimPart, HelpLines, Point, Shape};

use crate::command::Change;
use crate::format::{Choice, number};
use crate::layers::Layer;
use crate::object::{Object, ObjectId};
use crate::props::class;
use crate::settings::Settings;
use crate::value::Value;

pub const PREFIX_KEY: &str = "dimension_prefix";
pub const SUFFIX_KEY: &str = "dimension_suffix";
/// The value is measured; off, [`MANUAL_KEY`] is shown instead (GED-068).
pub const AUTOMATIC_KEY: &str = "dimension_automatic";
pub const MANUAL_KEY: &str = "dimension_manual_value";
pub const UNIT_KEY: &str = "dimension_unit";
pub const DISPLAY_UNITS_KEY: &str = "dimension_display_units";
pub const TWO_UNITS_KEY: &str = "dimension_two_units";
pub const PRECISION_KEY: &str = "dimension_precision";
/// The factor the measured length is multiplied by: a dimension in a model view at 1:n
/// shows the true length (P3D-056, ADR-0124); none: 1.
pub const VALUE_FACTOR_KEY: &str = "dimension_value_factor";
pub const SUPPRESS_ZERO_KEY: &str = "dimension_suppress_zero";
pub const FRACTION_KEY: &str = "dimension_fraction";
pub const HORIZONTAL_KEY: &str = "dimension_horizontal_value";
pub const IN_LINE_KEY: &str = "dimension_value_in_line";
pub const TEXT_DISTANCE_KEY: &str = "dimension_text_distance";
pub const EXTENSION_KEY: &str = "dimension_help_extension";
pub const GAP_1_KEY: &str = "dimension_help_gap_1";
pub const GAP_2_KEY: &str = "dimension_help_gap_2";
pub const SUPPRESS_HELP_1_KEY: &str = "dimension_suppress_help_1";
pub const SUPPRESS_HELP_2_KEY: &str = "dimension_suppress_help_2";
pub const TERMINATION_KEY: &str = "dimension_termination";
pub const SUPPRESS_LINE_KEY: &str = "dimension_suppress_line";
pub const INTERRUPTED_KEY: &str = "dimension_interrupted";

/// What a segment of a chain may have of its own (GED-068: the segments list): each
/// dimension key with its per-segment key, whose slot `n` is segment `n` (from 1). An empty
/// slot takes the dimension's value.
pub const SEGMENT_KEYS: [(&str, &str); 4] = [
    (PREFIX_KEY, "dimension_segment_prefix"),
    (SUFFIX_KEY, "dimension_segment_suffix"),
    (AUTOMATIC_KEY, "dimension_segment_automatic"),
    (MANUAL_KEY, "dimension_segment_manual_value"),
];

/// The per-segment key of dimension key `key`, if segments may have their own.
pub fn segment_key(key: &str) -> Option<&'static str> {
    SEGMENT_KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, s)| *s)
}

/// How many segments dimension `o` has a list for: those of a chain, else none.
pub fn segments(o: &Object) -> usize {
    match crate::graphics::shape_of(o) {
        Some(Shape::Dimension(d)) if d.chain != seized_geom::Chain::Single => {
            d.points.len().saturating_sub(1)
        }
        _ => 0,
    }
}

/// Project setting: incremental dimensions show their start value, 0 (GED-063); it applies
/// to existing dimensions too.
pub const INCREMENTAL_START_SETTING: &str = "project.dimensioning.incremental_start";

/// Units a dimension can show lengths in, as setting keys.
pub const UNITS: &[&str] = &["mm", "cm", "m", "in"];

/// Size of terminations at 1:1 (mm).
pub const END_SIZE: f64 = 2.5;

crate::format::choice_enum!(
    /// How the dimension line ends (GED-061, GED-069).
    Termination {
        Arrow = 0 => "Arrow",
        OpenArrow = 1 => "Open arrow",
        Slash = 2 => "Slash",
        Dot = 3 => "Dot",
        None = 4 => "No termination",
    }
);

/// The properties a new dimension takes from the project's dimensioning settings (GED-067):
/// copied when it is made, so later changes of the defaults leave it as it is.
pub const DEFAULTS: &[(&str, &str)] = &[
    (crate::text::FONT_KEY, "project.dimensioning.font"),
    (TEXT_DISTANCE_KEY, "project.dimensioning.text_distance"),
    (UNIT_KEY, "project.dimensioning.unit"),
    (DISPLAY_UNITS_KEY, "project.dimensioning.display_units"),
    (TWO_UNITS_KEY, "project.dimensioning.two_units"),
    (PRECISION_KEY, "project.dimensioning.precision"),
    (SUPPRESS_ZERO_KEY, "project.dimensioning.suppress_zero"),
    (FRACTION_KEY, "project.dimensioning.fraction"),
    (HORIZONTAL_KEY, "project.dimensioning.horizontal_value"),
    (IN_LINE_KEY, "project.dimensioning.value_in_line"),
    (EXTENSION_KEY, "project.dimensioning.help_extension"),
    (TERMINATION_KEY, "project.dimensioning.termination"),
    (INTERRUPTED_KEY, "project.dimensioning.interrupted"),
];

/// A new dimension on `page`, with the project's defaults (GED-067).
pub fn new_dimension(page: ObjectId, dim: Dim, settings: &Settings) -> (ObjectId, Change) {
    let mut o = Object::new(class::DIMENSION);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Dimension(dim)),
    );
    for (key, setting) in DEFAULTS {
        if let Ok(v) = settings.get(setting) {
            // Lengths are coordinates on the dimension, decimals in the settings.
            let v = match v {
                Value::Dec(x) if *key == TEXT_DISTANCE_KEY || *key == EXTENSION_KEY => {
                    Value::Coord(*x)
                }
                // The termination is a choice code.
                Value::Text(t) if *key == TERMINATION_KEY => Value::Int(
                    Termination::ALL
                        .iter()
                        .find(|e| e.name() == t)
                        .map_or(0, |e| e.code()),
                ),
                other => other.clone(),
            };
            o.props.insert_raw(key, 0, v);
        }
    }
    (o.id, Change::Insert(o))
}

/// How a value reads (GED-067, GED-068).
#[derive(Debug, Clone, PartialEq)]
pub struct ValueFormat {
    pub unit: String,
    pub display_units: bool,
    pub two_units: bool,
    /// Decimal places.
    pub precision: u32,
    /// Trailing zeros of the decimals are left out.
    pub suppress_zero: bool,
    /// Exact halves, quarters, eighths and sixteenths read as fractions.
    pub fraction: bool,
    /// The value is an angle in degrees.
    pub angular: bool,
}

impl Default for ValueFormat {
    fn default() -> Self {
        ValueFormat {
            unit: "mm".into(),
            display_units: false,
            two_units: false,
            precision: 2,
            suppress_zero: true,
            fraction: false,
            angular: false,
        }
    }
}

/// `x` with `places` decimals, trailing zeros left out when `trim`.
fn decimals(x: f64, places: u32, trim: bool) -> String {
    let s = format!("{x:.*}", places as usize);
    if trim && s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// `x` as a fraction of halves to sixteenths, if it is one exactly ("1/4", "2 1/2").
fn fraction(x: f64) -> Option<String> {
    let whole = x.trunc();
    let rest = (x - whole).abs();
    if rest < 1e-9 {
        return None;
    }
    let n = (rest * 16.0).round();
    if (rest * 16.0 - n).abs() > 1e-9 {
        return None;
    }
    let (mut n, mut d) = (n as u32, 16u32);
    while n % 2 == 0 {
        n /= 2;
        d /= 2;
    }
    let sign = if x < 0.0 { "-" } else { "" };
    Some(if whole == 0.0 {
        format!("{sign}{n}/{d}")
    } else {
        format!("{}{} {n}/{d}", sign, whole.abs())
    })
}

/// The value `v` (mm, or degrees when angular) as it reads (GED-067).
pub fn format_value(v: f64, f: &ValueFormat) -> String {
    if f.angular {
        return format!("{}°", decimals(v, f.precision, f.suppress_zero));
    }
    let per_unit = match f.unit.as_str() {
        "cm" => 10.0,
        "m" => 1000.0,
        "in" => 25.4,
        _ => 1.0,
    };
    let x = v / per_unit;
    let mut s = f
        .fraction
        .then(|| fraction(x))
        .flatten()
        .unwrap_or_else(|| decimals(x, f.precision, f.suppress_zero));
    if f.display_units {
        s = format!("{s} {}", if f.unit == "in" { "\"" } else { &f.unit });
    }
    if f.two_units && f.unit != "in" {
        // Metric plus inch in brackets, at most two decimals (GED-067).
        s = format!("{s}[{}\"]", decimals(v / 25.4, 2, true));
    }
    s
}

/// A dimension as drawn: its lines and the text of each part, sizes at the page scale.
#[derive(Debug, Clone, PartialEq)]
pub struct DimLook {
    pub parts: Vec<DimPart>,
    /// Each part's value text, centre and angle (degrees).
    pub labels: Vec<(String, Point, f64)>,
    /// Height of the value text (mm on the page).
    pub text_size: f64,
    pub font: i64,
    pub termination: Termination,
    pub end_size: f64,
    pub suppress_help: (bool, bool),
    pub suppress_line: bool,
    /// The line leaves a gap for a value centred in it.
    pub interrupted: bool,
}

impl DimLook {
    /// The look of dimension `o` on `layer`, on a page at scale 1:`scale` (GED-004: text and
    /// terminations grow with the scale, the value does not).
    pub fn of(o: &Object, layer: &Layer, scale: f64, settings: &Settings) -> Option<DimLook> {
        let Some(Shape::Dimension(dim)) = crate::graphics::shape_of(o) else {
            return None;
        };
        let flag = |k| matches!(o.get(k), Some(Value::Bool(true)));
        let text = |k| o.get(k).and_then(Value::as_text).unwrap_or("").to_string();
        // Segment `n`'s own value of `key` (GED-068), else the dimension's.
        let of_segment = |key: &str, n: usize| {
            segment_key(key)
                .and_then(|s| o.props.get(s, u16::try_from(n + 1).ok()?))
                .or_else(|| o.get(key))
        };
        let scale = scale.max(1e-9);
        let size = number(o, crate::text::SIZE_KEY)
            .filter(|v| *v > 0.0)
            .unwrap_or(layer.font_size)
            * scale;
        let help = HelpLines {
            extension: number(o, EXTENSION_KEY).unwrap_or(2.0) * scale,
            gaps: (
                number(o, GAP_1_KEY).unwrap_or(0.0),
                number(o, GAP_2_KEY).unwrap_or(0.0),
            ),
        };
        let distance = number(o, TEXT_DISTANCE_KEY).unwrap_or(1.0) * scale;
        let in_line = flag(IN_LINE_KEY);
        // The text's centre lies half its height plus the distance off the line.
        let gap = if in_line { 0.0 } else { distance + size / 2.0 };
        let parts = dim.parts(help, gap);
        let f = ValueFormat {
            unit: Some(text(UNIT_KEY))
                .filter(|u| !u.is_empty())
                .unwrap_or("mm".into()),
            display_units: flag(DISPLAY_UNITS_KEY),
            two_units: flag(TWO_UNITS_KEY) && dim.kind != DimKind::Angular,
            precision: o
                .get(PRECISION_KEY)
                .and_then(Value::as_int)
                .unwrap_or(2)
                .clamp(0, 6) as u32,
            suppress_zero: o
                .get(SUPPRESS_ZERO_KEY)
                .is_none_or(|v| matches!(v, Value::Bool(true))),
            fraction: flag(FRACTION_KEY),
            angular: dim.kind == DimKind::Angular,
        };
        let factor = match o.get(VALUE_FACTOR_KEY) {
            Some(Value::Dec(x)) if *x > 0.0 => *x,
            _ => 1.0,
        };
        let horizontal = flag(HORIZONTAL_KEY) || in_line;
        let mut labels: Vec<(String, Point, f64)> = parts
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let text = |k| {
                    of_segment(k, n)
                        .and_then(Value::as_text)
                        .unwrap_or("")
                        .to_string()
                };
                let automatic =
                    of_segment(AUTOMATIC_KEY, n).is_none_or(|v| matches!(v, Value::Bool(true)));
                let (prefix, suffix) = (text(PREFIX_KEY), text(SUFFIX_KEY));
                let value = if automatic {
                    format_value(p.value * factor, &f)
                } else {
                    text(MANUAL_KEY)
                };
                let at = match p.line {
                    seized_geom::DimLine::Straight(a, b) if in_line => a.mid(b),
                    _ => p.text_at,
                };
                let angle = if horizontal { 0.0 } else { p.text_angle };
                (format!("{prefix}{value}{suffix}"), at, angle)
            })
            .collect();
        // GED-063: the start value of incremental dimensions, when the project shows it.
        if dim.chain == seized_geom::Chain::Incremental
            && settings.bool(INCREMENTAL_START_SETTING)
            && let (Some(first), Some(p0)) = (parts.first(), dim.points.first())
            && let seized_geom::DimLine::Straight(a, _) = first.line
        {
            let off = first.text_at
                - match first.line {
                    seized_geom::DimLine::Straight(_, b) => b,
                    seized_geom::DimLine::Arc(_) => *p0,
                };
            labels.insert(0, (format_value(0.0, &f), a + off, first.text_angle));
        }
        Some(DimLook {
            parts,
            labels,
            text_size: size,
            font: o
                .get(crate::text::FONT_KEY)
                .and_then(Value::as_int)
                .unwrap_or(1),
            termination: Termination::from_code(
                o.get(TERMINATION_KEY).and_then(Value::as_int).unwrap_or(0),
            ),
            end_size: END_SIZE * scale,
            suppress_help: (flag(SUPPRESS_HELP_1_KEY), flag(SUPPRESS_HELP_2_KEY)),
            suppress_line: flag(SUPPRESS_LINE_KEY),
            interrupted: in_line
                && o.get(INTERRUPTED_KEY)
                    .is_none_or(|v| matches!(v, Value::Bool(true))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(settings: &Settings) -> Object {
        let dim = Dim {
            kind: DimKind::Linear,
            chain: seized_geom::Chain::Single,
            points: vec![seized_geom::pt(0.0, 0.0), seized_geom::pt(100.0, 0.0)],
            angle: 0.0,
            offset: 10.0,
            radius: 0.0,
            value_at: None,
        };
        let (_, Change::Insert(o)) = new_dimension(ObjectId::new(), dim, settings) else {
            unreachable!()
        };
        o
    }

    fn layer() -> Layer {
        crate::layers::Layers::of(&crate::object::Document::new())
            .get(crate::layers::DIMENSIONS)
            .unwrap()
            .clone()
    }

    #[test]
    fn segments_of_a_chain_have_their_own_prefix_and_value() {
        // GED-068: the segments list; a segment without its own value takes the
        // dimension's.
        let settings = Settings::new(crate::settings::SettingsRegistry::standard());
        let mut o = edge(&settings);
        let Some(Value::Shape(Shape::Dimension(mut dim))) =
            o.get(crate::graphics::GEOMETRY_KEY).cloned()
        else {
            unreachable!()
        };
        assert_eq!(segments(&o), 0, "a single dimension has no list");
        dim.chain = seized_geom::Chain::Continued;
        dim.points.push(seized_geom::pt(150.0, 0.0));
        dim.points.push(seized_geom::pt(180.0, 0.0));
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Dimension(dim)),
        );
        assert_eq!(segments(&o), 3);
        o.props.insert_raw(PREFIX_KEY, 0, Value::Text("L=".into()));
        let seg = |k: &str| segment_key(k).unwrap();
        o.props
            .insert_raw(seg(PREFIX_KEY), 2, Value::Text("~".into()));
        o.props
            .insert_raw(seg(AUTOMATIC_KEY), 3, Value::Bool(false));
        o.props
            .insert_raw(seg(MANUAL_KEY), 3, Value::Text("x".into()));
        let labels: Vec<String> = DimLook::of(&o, &layer(), 1.0, &settings)
            .unwrap()
            .labels
            .into_iter()
            .map(|l| l.0)
            .collect();
        assert_eq!(labels, ["L=100", "~50", "L=x"]);
    }

    #[test]
    fn manual_values_suppressed_lines_and_the_page_scale() {
        let settings = Settings::new(crate::settings::SettingsRegistry::standard());
        let mut o = edge(&settings);
        let look = |o: &Object, scale| DimLook::of(o, &layer(), scale, &settings).unwrap();
        assert_eq!(look(&o, 1.0).labels[0].0, "100");
        // GED-068 acceptance: Automatic off, 123 typed: 123 shows.
        o.props.insert_raw(AUTOMATIC_KEY, 0, Value::Bool(false));
        o.props.insert_raw(MANUAL_KEY, 0, Value::Text("123".into()));
        assert_eq!(look(&o, 1.0).labels[0].0, "123");
        // GED-069 acceptance: the first help line goes, the value stays.
        o.props
            .insert_raw(SUPPRESS_HELP_1_KEY, 0, Value::Bool(true));
        let l = look(&o, 1.0);
        assert_eq!(l.suppress_help, (true, false));
        assert_eq!(l.labels.len(), 1);
        // GED-004 acceptance (dimensions): at 1:2 the text and terminations are twice the
        // size, the value the same.
        o.props.insert_raw(AUTOMATIC_KEY, 0, Value::Bool(true));
        let (one, two) = (look(&o, 1.0), look(&o, 2.0));
        assert!((two.text_size - 2.0 * one.text_size).abs() < 1e-9);
        assert!((two.end_size - 2.0 * one.end_size).abs() < 1e-9);
        assert_eq!(one.labels[0].0, two.labels[0].0);
        // GED-067: a new dimension takes the project's defaults at the time.
        let mut s2 = Settings::new(crate::settings::SettingsRegistry::standard());
        s2.set("project.dimensioning.precision", Value::Int(0))
            .unwrap();
        s2.set(
            "project.dimensioning.termination",
            Value::Text("Dot".into()),
        )
        .unwrap();
        let o2 = edge(&s2);
        assert_eq!(o2.get(PRECISION_KEY), Some(&Value::Int(0)));
        assert_eq!(
            DimLook::of(&o2, &layer(), 1.0, &s2).unwrap().termination,
            Termination::Dot
        );
    }

    #[test]
    fn the_value_is_moved_alone_by_its_handle() {
        // GED-066: dragging the value's handle moves only the value; dragging a measured
        // point (the outer end of a help line) changes the value.
        let settings = Settings::new(crate::settings::SettingsRegistry::standard());
        let o = edge(&settings);
        let Some(Shape::Dimension(d)) = crate::graphics::shape_of(&o).cloned() else {
            panic!()
        };
        let shape = Shape::Dimension(d.clone());
        let handle = d.value_handle().unwrap();
        let window = seized_geom::Rect::from_corners(
            handle - seized_geom::pt(1.0, 1.0),
            handle + seized_geom::pt(1.0, 1.0),
        );
        let Shape::Dimension(moved) = shape.stretch(window, seized_geom::pt(0.0, 20.0)) else {
            panic!()
        };
        assert_eq!(moved.points, d.points, "the points stay");
        assert!(
            moved
                .value_at
                .unwrap()
                .approx_eq(handle + seized_geom::pt(0.0, 20.0))
        );
        let end = seized_geom::Rect::from_corners(
            seized_geom::pt(99.0, -1.0),
            seized_geom::pt(101.0, 1.0),
        );
        let Shape::Dimension(longer) = shape.stretch(end, seized_geom::pt(30.0, 0.0)) else {
            panic!()
        };
        let mut o2 = o.clone();
        o2.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Dimension(longer)),
        );
        assert_eq!(
            DimLook::of(&o2, &layer(), 1.0, &settings).unwrap().labels[0].0,
            "130"
        );
    }

    #[test]
    fn values_read_with_precision_units_and_fractions() {
        let f = ValueFormat::default();
        assert_eq!(format_value(100.0, &f), "100");
        assert_eq!(format_value(12.5, &f), "12.5");
        assert_eq!(
            format_value(
                12.5,
                &ValueFormat {
                    suppress_zero: false,
                    ..f.clone()
                }
            ),
            "12.50"
        );
        // GED-067 acceptance: fractions on, 0.25 reads 1/4 while 0.3 stays decimal.
        let fr = ValueFormat {
            fraction: true,
            ..f.clone()
        };
        assert_eq!(format_value(0.25, &fr), "1/4");
        assert_eq!(format_value(0.3, &fr), "0.3");
        assert_eq!(format_value(2.5, &fr), "2 1/2");
        // Two units: metric with inch in brackets.
        let two = ValueFormat {
            display_units: true,
            two_units: true,
            precision: 0,
            ..f.clone()
        };
        assert_eq!(format_value(88.0, &two), "88 mm[3.46\"]");
        let cm = ValueFormat {
            unit: "cm".into(),
            ..f.clone()
        };
        assert_eq!(format_value(125.0, &cm), "12.5");
        let ang = ValueFormat { angular: true, ..f };
        assert_eq!(format_value(90.0, &ang), "90°");
    }
}
