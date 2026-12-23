//! Property arrangements of components (T3.7; spec DEV-040, DEV-053, DEV-054, DEV-055).
//!
//! What a component shows of its properties and how: by default the text placeholders of
//! its symbol variant ("Default setting"); once the user changes anything, the component
//! keeps its own arrangement, bound to the variant it was made for. Each placed property
//! has its position relative to the insertion point, alignment, angle, size, visibility,
//! and how its value is shown (display unit, decimals, zero as blank).

use crate::format::Choice;
use crate::symbol::{Placeholder, VariantName};
use crate::text::{Alignment, BoxRules, TextLook};
use crate::units::UnitGroup;
use seized_geom::Point;
use serde::{Deserialize, Serialize};

crate::format::choice_enum!(
    /// Where the sub-properties of a main property go (DEV-056).
    Dock {
        Bottom = 0 => "Bottom",
        Top = 1 => "Top",
        Right = 2 => "Right",
        Left = 3 => "Left",
    }
);

crate::format::choice_enum!(
    /// Which of a block's shown texts are centred on its base point (DEV-056).
    Centering {
        None = 0 => "No centering",
        All = 1 => "All property texts",
        First = 2 => "First one",
        FirstTwo = 3 => "First two",
        FirstThree = 4 => "First three",
    }
);

impl Centering {
    /// How many of `shown` texts are centred.
    fn count(self, shown: usize) -> usize {
        match self {
            Centering::None => 0,
            Centering::All => shown,
            Centering::First => shown.min(1),
            Centering::FirstTwo => shown.min(2),
            Centering::FirstThree => shown.min(3),
        }
    }
}

/// The function property holding a component's own arrangement.
pub const KEY: &str = "property_arrangement";

/// The placed function properties direct editing changes (GED-071), besides the device
/// tag's structure blocks: the displayed DT, texts, designations and the electrical and
/// PLC data. The connection properties of the list come with connections (Phase 4).
const DIRECTLY_EDITABLE: [&str; 28] = [
    crate::symbol_starter::DT_KEY,
    crate::function::FUNCTION_TEXT_KEY,
    "engraving_text",
    "technical_characteristics",
    "terminal_pin_designation",
    "level",
    crate::symbol::POINT_DESIGNATION,
    crate::function::POINT_DESCRIPTION,
    "cable_conduit_type",
    "cable_conduit_number_of_connections",
    "cable_conduit_cross_section_diameter",
    "part_number",
    "plc_address",
    "symbolic_address",
    "plug_designation",
    "channel_designation",
    "position_slot_module",
    "device_description_file_name",
    "plc_type_designation",
    "object_description",
    "version",
    "cpu_name",
    "legend_item",
    "saddle_jumper_option",
    "sort_code_terminal_pin",
    "allow_same_designations",
    "terminal_plug_connection_diagram_form",
    "cables_exchange_source_and_target",
];

/// Whether direct editing changes placed property `key` (GED-071).
pub fn directly_editable(key: &str) -> bool {
    DIRECTLY_EDITABLE.contains(&key)
        || crate::identifier::DEVICE_BLOCKS
            .iter()
            .chain([&crate::identifier::Block::Device])
            .any(|b| b.key() == key)
}

/// One placed property.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedProperty {
    pub property: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slot: u16,
    /// Position relative to the component's insertion point (mm).
    pub at: Point,
    /// Alignment code (see `text::Alignment`).
    #[serde(default)]
    pub align: i64,
    #[serde(default, skip_serializing_if = "is_zero_f")]
    pub angle: f64,
    /// Text height (mm); none takes the property's layer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    /// Values are converted to this unit (DEV-055); none leaves them unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub decimals: u8,
    /// Decimals without zero padding (rounded all the same).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub variable_decimals: bool,
    /// A value of 0 shows as empty.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub zero_blank: bool,
    /// A sub-property docked to the main property before it (DEV-056): placed by the main
    /// property's block, its own position ignored.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub docked: bool,
    /// For a main property: where its sub-properties go (`Dock` code), which texts are
    /// centred (`Centering` code) and the space between the block's texts (mm).
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub dock: i64,
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub centering: i64,
    #[serde(default, skip_serializing_if = "is_zero_f")]
    pub paragraph_spacing: f64,
    /// Row spacing (1 single, 2 double); none takes the layer's (DEV-054).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_spacing: Option<f64>,
    /// The frame around the text (`layers::TextBox` code); none takes the layer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_box: Option<i64>,
    /// The alignment box and how it shapes the text (DEV-054).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_box: Option<BoxRules>,
    /// The Y (X) coordinate comes from the page's or plot frame's value for automatic
    /// placement, the offset added: the text sits path-wise below (line-wise beside) the
    /// drawing (DEV-056).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_y: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_x: bool,
    /// A leader line from the text to the component's insertion point, moving with the
    /// text (DEV-054).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leader: bool,
    /// The symbol's rotated placement, used with the project setting (MD-020, GED-048).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotated: Option<crate::symbol::Rotated>,
    /// Shown as text, as a QR code of the value or as the image file it names (DEV-054,
    /// GED-055), in the alignment box.
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub display: i64,
    /// Date and time patterns of a date value instead of the project's (GED-055); empty
    /// takes the project's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date_format: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub time_format: String,
    /// The language a multilingual value shows in (DEV-054, GED-055, TRN-018): empty for
    /// every display language, `variable` for the project's variable one, `neutral` for the
    /// source text, else a language code.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// The display languages side by side instead of one under the other.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub languages_horizontal: bool,
}

fn yes() -> bool {
    true
}
fn is_true(v: &bool) -> bool {
    *v
}
fn is_zero(v: &u16) -> bool {
    *v == 0
}
fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}
fn is_zero_f(v: &f64) -> bool {
    *v == 0.0
}
fn is_zero_i(v: &i64) -> bool {
    *v == 0
}

impl PlacedProperty {
    /// A placed property at a symbol placeholder.
    pub fn of(p: &Placeholder) -> PlacedProperty {
        PlacedProperty {
            rotated: p.rotated,
            property: p.property.clone(),
            slot: p.slot,
            at: p.at,
            align: p.align,
            angle: p.angle,
            size: None,
            visible: true,
            unit: None,
            decimals: 0,
            variable_decimals: false,
            zero_blank: false,
            docked: false,
            dock: 0,
            centering: 0,
            paragraph_spacing: 0.0,
            row_spacing: None,
            text_box: None,
            align_box: None,
            auto_y: false,
            auto_x: false,
            leader: false,
            display: 0,
            date_format: String::new(),
            time_format: String::new(),
            language: String::new(),
            languages_horizontal: false,
        }
    }

    /// How it shows (DEV-054).
    pub fn display(&self) -> crate::form::Display {
        use crate::format::Choice;
        crate::form::Display::from_code(self.display)
    }

    /// The format a date value shows in (GED-055): the project's, its patterns replaced by
    /// the property's own where set and known.
    pub fn date_time(
        &self,
        project: &crate::settings::Settings,
    ) -> crate::datetime::DateTimeFormat {
        use crate::datetime::{DateTimeFormat, FormatSpec};
        if self.date_format.is_empty() && self.time_format.is_empty() {
            return crate::value::DisplayFormat::from_settings(
                project,
                crate::value::Lang::new(""),
            )
            .date_time;
        }
        let text = |k: &str| project.text(k);
        let (date, time) = (
            if self.date_format.is_empty() {
                text("project.display.date_format")
            } else {
                self.date_format.clone()
            },
            if self.time_format.is_empty() {
                text("project.display.time_format")
            } else {
                self.time_format.clone()
            },
        );
        let (s1, s2, ts, am, pm) = (
            text("project.display.date_separator_1"),
            text("project.display.date_separator_2"),
            text("project.display.time_separator"),
            text("project.display.am_symbol"),
            text("project.display.pm_symbol"),
        );
        DateTimeFormat::custom(&FormatSpec {
            date: &date,
            separators: [&s1, &s2],
            time: &time,
            time_separator: &ts,
            am: &am,
            pm: &pm,
        })
        .unwrap_or_default()
    }

    /// The value as shown: converted to the display unit, zero as blank (DEV-055).
    pub fn shown(&self, value: &str) -> String {
        shown_value(
            value,
            self.unit.as_deref(),
            self.decimals,
            self.variable_decimals,
            self.zero_blank,
        )
    }
}

/// `value` at the value/unit level (DEV-055, RPT-039): converted to display unit `unit`
/// with `decimals` places (unpadded with `variable`), a zero as blank with `zero_blank`.
pub fn shown_value(
    value: &str,
    unit: Option<&str>,
    decimals: u8,
    variable: bool,
    zero_blank: bool,
) -> String {
    let mut v = match unit {
        Some(u) => convert_values(value, u, usize::from(decimals), variable),
        None => value.to_string(),
    };
    if zero_blank && is_zero_text(&v) {
        v.clear();
    }
    v
}

/// Whether `text` is a zero, with or without a unit after it ("0", "0.0 m").
fn is_zero_text(text: &str) -> bool {
    let t = text.trim();
    let end = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(t.len());
    let (number, rest) = t.split_at(end);
    number.parse::<f64>().is_ok_and(|x| x == 0.0) && !rest.chars().any(|c| c.is_ascii_digit())
}

/// A component's own arrangement: the properties it places, made for one variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arrangement {
    pub variant: VariantName,
    #[serde(default)]
    pub properties: Vec<PlacedProperty>,
}

impl Arrangement {
    /// The "Default setting": the placeholders of the symbol variant.
    pub fn default_for(variant: VariantName, placeholders: &[Placeholder]) -> Arrangement {
        Arrangement {
            variant,
            properties: placeholders.iter().map(PlacedProperty::of).collect(),
        }
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("an arrangement serialises")
    }

    pub fn from_text(text: &str) -> Option<Arrangement> {
        toml::from_str(text).ok()
    }
}

/// Docks and centres the texts of an arrangement (DEV-056). `looks[k]` is entry `k` placed
/// by its own position; `shown[k]` whether it shows (visible and not empty). A main
/// property and the docked entries after it form a block with the main property's
/// alignment and angle: its shown texts follow each other in the dock direction, the space
/// between them the paragraph spacing; a hidden main property's place goes to the first
/// shown text. The centred texts' extent, spacing between them included, is centred on the
/// base point (the main property's position) along the dock direction.
pub fn dock(props: &[PlacedProperty], looks: &mut [TextLook], shown: &[bool]) {
    let mut k = 0;
    while k < props.len() {
        let main = k;
        k += 1;
        while k < props.len() && props[k].docked {
            k += 1;
        }
        let members: Vec<usize> = (main..k).filter(|j| shown[*j]).collect();
        if members.is_empty() {
            continue;
        }
        let p = &props[main];
        let dock = Dock::from_code(p.dock);
        let base = looks[main].at;
        let angle = looks[main].angle;
        let align = looks[main].alignment.code();
        let (h, v) = (align / 4, align % 4);
        let gap = p.paragraph_spacing;
        // Each member's place in the block's own frame: unturned, the base point at 0.
        let mut placed: Vec<(usize, TextLook)> = Vec::new();
        for &j in &members {
            let mut look = looks[j].clone();
            look.angle = 0.0;
            let at = match placed.last() {
                None => {
                    look.alignment = Alignment::from_code(align);
                    Point::new(0.0, 0.0)
                }
                Some((_, prev)) => {
                    let b = prev.bounds();
                    let (code, at) = match dock {
                        Dock::Bottom => (h * 4 + 3, Point::new(prev.at.x, b.min.y - gap)),
                        Dock::Top => (h * 4, Point::new(prev.at.x, b.max.y + gap)),
                        Dock::Right => (v, Point::new(b.max.x + gap, prev.at.y)),
                        Dock::Left => (8 + v, Point::new(b.min.x - gap, prev.at.y)),
                    };
                    look.alignment = Alignment::from_code(code);
                    at
                }
            };
            look.at = at;
            placed.push((j, look));
        }
        let centred = Centering::from_code(p.centering).count(placed.len());
        if centred > 0 {
            let bounds: Vec<_> = placed[..centred].iter().map(|(_, l)| l.bounds()).collect();
            let shift = match dock {
                Dock::Bottom | Dock::Top => {
                    let lo = bounds.iter().map(|b| b.min.y).fold(f64::MAX, f64::min);
                    let hi = bounds.iter().map(|b| b.max.y).fold(f64::MIN, f64::max);
                    Point::new(0.0, -(lo + hi) / 2.0)
                }
                Dock::Right | Dock::Left => {
                    let lo = bounds.iter().map(|b| b.min.x).fold(f64::MAX, f64::min);
                    let hi = bounds.iter().map(|b| b.max.x).fold(f64::MIN, f64::max);
                    Point::new(-(lo + hi) / 2.0, 0.0)
                }
            };
            for (_, l) in &mut placed {
                l.at = Point::new(l.at.x + shift.x, l.at.y + shift.y);
            }
        }
        let turn = seized_geom::Transform::rotate(angle, base);
        for (j, mut l) in placed {
            l.at = turn.apply(Point::new(base.x + l.at.x, base.y + l.at.y));
            l.angle = angle;
            looks[j] = l;
        }
    }
}

/// The leader line of a text placed at `look` to `to` (DEV-054): from the middle of the
/// text frame's side nearest `to`.
pub fn leader(look: &TextLook, to: Point) -> (Point, Point) {
    let c = look.corners();
    let from = (0..4)
        .map(|k| {
            let (a, b) = (c[k], c[(k + 1) % 4]);
            Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
        })
        .min_by(|a, b| {
            let d = |p: &Point| (p.x - to.x).powi(2) + (p.y - to.y).powi(2);
            d(a).total_cmp(&d(b))
        })
        .expect("four sides");
    (from, to)
}

/// Component `o`'s arrangement with the placed properties that may be fitted (DEV-054: box
/// active, width and height fixed, fitting permitted) shrunk into their boxes; `value` gives
/// each property's text, `size` the size of one without its own. None when nothing changes.
pub fn fitted(
    arrangement: &Arrangement,
    value: impl Fn(&PlacedProperty) -> String,
    size: impl Fn(&PlacedProperty) -> f64,
) -> Option<Arrangement> {
    let mut out = arrangement.clone();
    let mut changed = false;
    for p in &mut out.properties {
        let Some(rules) = p.align_box.filter(crate::text::BoxRules::can_fit) else {
            continue;
        };
        if p.display() != crate::form::Display::Text {
            continue;
        }
        let content = p.shown(&value(p));
        let s = size(p);
        let look = crate::text::TextLook {
            lines: rules.layout(&content, s),
            at: p.at,
            size: s,
            font: 1,
            bold: false,
            italic: false,
            underline: false,
            alignment: crate::text::Alignment::from_code(p.align),
            angle: p.angle,
            row_spacing: p.row_spacing.unwrap_or(1.0),
            text_box: crate::layers::TextBox::from_code(0),
            align_box: Some((rules.width, rules.height)),
        };
        if let Some(fit) = crate::text::fit_look(look, &rules, &content) {
            p.size = Some(fit);
            changed = true;
        }
    }
    changed.then_some(out)
}

/// A component's own arrangement, when made for `variant` (ADR-0019).
pub fn own(o: &crate::object::Object, variant: VariantName) -> Option<Arrangement> {
    o.get(KEY)
        .and_then(crate::value::Value::as_text)
        .and_then(Arrangement::from_text)
        .filter(|a| a.variant == variant)
}

/// The display unit `symbol` with its group.
fn display_unit(symbol: &str) -> Option<(UnitGroup, &'static crate::units::Unit)> {
    if symbol.is_empty() {
        // The basic unit has no symbol; an empty display unit means "none".
        return None;
    }
    UnitGroup::ALL
        .iter()
        .find_map(|g| g.unit(symbol).map(|u| (*g, u)))
}

/// Every number in `text` (with the unit written after it, if any) converted to the
/// display unit `unit` with `decimals` places (DEV-055). A number without a unit, or with a
/// unit of another group, is taken in the display unit's base unit. The text is otherwise
/// kept; an unknown display unit leaves it unchanged.
pub fn convert_values(text: &str, unit: &str, decimals: usize, variable: bool) -> String {
    let Some((group, display)) = display_unit(unit) else {
        return text.to_string();
    };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let starts_number = chars[i].is_ascii_digit()
            && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '.'));
        if !starts_number {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == ',') {
            i += 1;
        }
        let number: String = chars[start..i].iter().collect();
        let Ok(value) = number
            .replace(',', ".")
            .trim_end_matches('.')
            .parse::<f64>()
        else {
            out.push_str(&number);
            continue;
        };
        // The unit written after the number, with or without a blank.
        let mut j = i;
        while j < chars.len() && chars[j] == ' ' {
            j += 1;
        }
        let k = (j..chars.len())
            .find(|&k| !chars[k].is_alphanumeric() && chars[k] != '°' && chars[k] != 'µ')
            .unwrap_or(chars.len());
        let written: String = chars[j..k].iter().collect();
        let base = match group.unit(&written) {
            Some(u) => {
                i = k;
                u.to_base(value)
            }
            None => {
                // Another group's unit (or none): the value is in the base unit; a foreign
                // unit symbol is dropped with it.
                if !written.is_empty() && display_unit(&written).is_some() {
                    i = k;
                }
                value
            }
        };
        let shown = display.from_base(base);
        let mut s = format!("{shown:.decimals$}");
        if variable && s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        out.push_str(&s);
        out.push(' ');
        out.push_str(display.symbol);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(property: &str, rules: Option<BoxRules>) -> PlacedProperty {
        let mut p = PlacedProperty::of(&Placeholder {
            property: property.into(),
            slot: 0,
            at: Point::new(0.0, 0.0),
            align: 0,
            angle: 0.0,
            rotated: None,
        });
        p.align_box = rules;
        p
    }

    #[test]
    fn placed_texts_fit_their_alignment_boxes_and_never_grow() {
        // DEV-054: a placed property with all fitting settings shrinks into its box; one
        // without fitting permitted, or shown as a QR code, keeps its size.
        let fit = BoxRules {
            width: 10.0,
            height: 3.0,
            width_fixed: true,
            height_fixed: true,
            fitting: true,
            ..Default::default()
        };
        let a = Arrangement {
            variant: VariantName::A,
            properties: vec![
                placed("function_text", Some(fit)),
                placed(
                    "engraving_text",
                    Some(BoxRules {
                        fitting: false,
                        ..fit
                    }),
                ),
                placed("technical_characteristics", None),
            ],
        };
        let long = |_: &PlacedProperty| "a rather long function text".to_string();
        let out = fitted(&a, long, |_| 2.5).expect("one shrinks");
        let size = out.properties[0].size.unwrap();
        assert!(size < 2.5 && size > 0.0, "{size}");
        assert_eq!(out.properties[1].size, None);
        assert_eq!(out.properties[2].size, None);
        // Fitted already: nothing changes; a short value never grows it again.
        assert!(fitted(&out, long, |p| p.size.unwrap_or(2.5)).is_none());
        assert!(fitted(&out, |_| "x".into(), |p| p.size.unwrap_or(2.5)).is_none());
        let mut qr = a.clone();
        qr.properties[0].display = crate::form::Display::Qr.code();
        assert!(fitted(&qr, long, |_| 2.5).is_none());
    }

    #[test]
    fn a_placed_date_takes_its_own_patterns() {
        // GED-055: Date/time patterns of a placed property beat the project's.
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let mut p = placed("creation_date", None);
        let t = 1_767_225_600; // 2026-01-01 00:00 UTC
        let project = p.date_time(&settings).date(t);
        p.date_format = "DDMMYYYY".into();
        let own = p.date_time(&settings).date(t);
        assert!(own.starts_with("01") && own.ends_with("2026"), "{own}");
        assert_ne!(own, project);
    }

    #[test]
    fn values_convert_to_the_display_unit() {
        // DEV-055 acceptance: kW with 3 decimals on "750 W" shows "0.750 kW".
        assert_eq!(convert_values("750 W", "kW", 3, false), "0.750 kW");
        assert_eq!(
            convert_values("Power A: 750 W, power B: 500 W", "kW", 3, false),
            "Power A: 0.750 kW, power B: 0.500 kW"
        );
        // Another group's unit: the numbers are in the display unit's base unit (V).
        assert_eq!(
            convert_values("Power A: 750 W, power B: 500 W", "mV", 0, false),
            "Power A: 750000 mV, power B: 500000 mV"
        );
        // No unit: the base unit.
        assert_eq!(convert_values("2", "kW", 2, false), "0.00 kW");
        assert_eq!(convert_values("1500", "kW", 3, true), "1.5 kW");
        assert_eq!(convert_values("x", "nonsense", 1, false), "x");
        // Names with digits are not numbers.
        assert_eq!(convert_values("K1 1000 W", "kW", 1, false), "K1 1.0 kW");
    }

    #[test]
    fn direct_editing_is_limited_to_the_listed_properties() {
        // GED-071: listed and structure properties, not the rest.
        for key in [
            "dt_displayed",
            "technical_characteristics",
            "function_designation",
            "device_identifier",
            "connection_point_designation",
        ] {
            assert!(directly_editable(key), "{key}");
        }
        for key in ["function_definition", "representation_type", KEY] {
            assert!(!directly_editable(key), "{key}");
        }
        // Every listed key is a function property.
        let reg = crate::props::PropertyRegistry::shared();
        for key in DIRECTLY_EDITABLE.iter().skip(1) {
            assert!(reg.get(crate::function::CLASS, key).is_some(), "{key}");
        }
    }

    fn look(text: &str, at: Point) -> TextLook {
        TextLook {
            lines: vec![text.to_string()],
            at,
            size: 2.5,
            font: 1,
            bold: false,
            italic: false,
            underline: false,
            alignment: Alignment::UpperRight,
            angle: 0.0,
            row_spacing: 1.0,
            text_box: crate::layers::TextBox::None,
            align_box: None,
        }
    }

    fn block(n: usize) -> Vec<PlacedProperty> {
        (0..n)
            .map(|k| {
                let mut p = PlacedProperty::of(&Placeholder {
                    rotated: None,
                    property: format!("p{k}"),
                    slot: 0,
                    at: Point::new(0.0, 0.0),
                    align: Alignment::UpperRight.code(),
                    angle: 0.0,
                });
                p.docked = k > 0;
                p
            })
            .collect()
    }

    #[test]
    fn docked_texts_stack_below_their_main_text() {
        // DEV-056 example: five texts docking bottom, upper right, base point 8 mm right of
        // the insertion point; a hidden one leaves no gap.
        let mut props = block(5);
        props[0].paragraph_spacing = 1.0;
        let base = Point::new(108.0, 200.0);
        let mut looks: Vec<TextLook> = (0..5).map(|k| look(&format!("T{k}"), base)).collect();
        let shown = [true, true, false, true, true];
        dock(&props, &mut looks, &shown);
        let pitch = 2.5 * crate::text::LINE_PITCH;
        let tops: Vec<f64> = [0, 1, 3, 4]
            .iter()
            .map(|&k| looks[k].bounds().max.y)
            .collect();
        for (n, top) in tops.iter().enumerate() {
            let want = 200.0 - n as f64 * (pitch + 1.0);
            assert!((top - want).abs() < 1e-9, "text {n}: {top} != {want}");
        }
        assert!(
            [0, 1, 3, 4]
                .iter()
                .all(|&k| (looks[k].bounds().max.x - 108.0).abs() < 1e-9)
        );
        // Centred, all: the block's middle is on the base point.
        props[0].centering = Centering::All.code();
        let mut looks: Vec<TextLook> = (0..5).map(|k| look(&format!("T{k}"), base)).collect();
        dock(&props, &mut looks, &shown);
        let top = looks[0].bounds().max.y;
        let bottom = looks[4].bounds().min.y;
        assert!(
            ((top + bottom) / 2.0 - 200.0).abs() < 1e-9,
            "{top} / {bottom}"
        );
        // Docked to the right instead: side by side from the main text.
        props[0].dock = Dock::Right.code();
        props[0].centering = 0;
        let mut looks: Vec<TextLook> = (0..2).map(|k| look(&format!("T{k}"), base)).collect();
        dock(&props[..2], &mut looks, &[true, true]);
        assert!((looks[1].bounds().min.x - (108.0 + 1.0)).abs() < 1e-9);
    }

    #[test]
    fn a_leader_line_leaves_the_side_nearest_the_component() {
        let l = look("K1", Point::new(110.0, 200.0));
        // Upper right at (110, 200): the text lies left and below; the component is right.
        let (from, to) = leader(&l, Point::new(130.0, 195.0));
        assert_eq!(to, Point::new(130.0, 195.0));
        assert!((from.x - 110.0).abs() < 1e-9, "the right side: {from:?}");
    }

    #[test]
    fn zero_shows_blank_when_asked() {
        let mut p = PlacedProperty::of(&Placeholder {
            rotated: None,
            property: "technical_characteristics".into(),
            slot: 0,
            at: Point::new(0.0, 0.0),
            align: 0,
            angle: 0.0,
        });
        assert_eq!(p.shown("0"), "0");
        p.zero_blank = true;
        assert_eq!(p.shown("0"), "");
        assert_eq!(p.shown("0.0"), "");
        assert_eq!(p.shown("4"), "4");
    }

    #[test]
    fn a_components_arrangement_is_bound_to_its_variant() {
        let ph = vec![Placeholder {
            rotated: None,
            property: "dt_displayed".into(),
            slot: 0,
            at: Point::new(-4.0, -4.0),
            align: 10,
            angle: 0.0,
        }];
        let mut o = crate::object::Object::new(crate::function::CLASS);
        let mut own = Arrangement::default_for(VariantName::A, &ph);
        own.properties[0].at = Point::new(-8.0, 0.0);
        o.props
            .insert_raw(KEY, 0, crate::value::Value::Text(own.to_text()));
        assert_eq!(super::own(&o, VariantName::A), Some(own));
        // Turned to B, it does not apply.
        assert_eq!(super::own(&o, VariantName::B), None);
    }
}
