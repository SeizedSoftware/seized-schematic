//! Wire fabrication machine data (T8.21, ADR-0137; spec RTE-005, RTE-036…039, RPT-045): the
//! legacy termination mapping and dual-sleeve policy, conductor termination processing and
//! machine commands, the Komax termination rows and their validation, wire master data per
//! machine, and the labeling texts built from format elements.

use serde::{Deserialize, Serialize};

use crate::object::Object;
use crate::value::Value;
use crate::wirefab::Wire;

/// RTE-005 project settings: category→termination table (`code=termination;…`), the
/// default termination and the dual-sleeve policy.
pub const CATEGORY_TERMINATIONS_SETTING: &str = "project.wirefab.category_terminations";
pub const DEFAULT_TERMINATION_SETTING: &str = "project.wirefab.default_termination";
pub const DUAL_SLEEVE_SETTING: &str = "project.wirefab.dual_sleeves";
/// A pattern point's connection category and dual-sleeve flag (PRPA-026).
pub const POINT_CATEGORY_KEY: &str = "cpp_point.connection_category";
pub const POINT_DUAL_SLEEVE_KEY: &str = "cpp_point.dual_sleeve_prescribed";

/// The use of dual sleeves (RTE-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DualSleeves {
    Always,
    #[default]
    WhenPrescribed,
    Never,
}

impl DualSleeves {
    pub const ALL: [DualSleeves; 3] = [
        DualSleeves::Always,
        DualSleeves::WhenPrescribed,
        DualSleeves::Never,
    ];

    pub fn key(self) -> &'static str {
        match self {
            DualSleeves::Always => "always",
            DualSleeves::WhenPrescribed => "when_prescribed",
            DualSleeves::Never => "never",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DualSleeves::Always => "Always use",
            DualSleeves::WhenPrescribed => "Use when prescribed",
            DualSleeves::Never => "Never use",
        }
    }

    pub fn from_key(k: &str) -> DualSleeves {
        DualSleeves::ALL
            .into_iter()
            .find(|d| d.key() == k.trim())
            .unwrap_or_default()
    }

    /// Whether an end shared by `count` wires gets a dual sleeve, its point flagged
    /// `prescribed`.
    pub fn applies(self, count: usize, prescribed: bool) -> bool {
        count >= 2
            && match self {
                DualSleeves::Always => true,
                DualSleeves::WhenPrescribed => prescribed,
                DualSleeves::Never => false,
            }
    }
}

/// The legacy termination procedure (RTE-005): connection category to termination, and a
/// default for points without a category.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Legacy {
    pub by_category: Vec<(String, String)>,
    pub default: String,
    /// The company's own processing types (NEWS-025), by number, with the text a connection
    /// gets for one.
    pub own_types: Vec<(i64, String)>,
}

impl Legacy {
    pub fn from_settings(s: &crate::settings::Settings) -> Legacy {
        Legacy {
            by_category: s
                .text(CATEGORY_TERMINATIONS_SETTING)
                .split(';')
                .filter_map(|p| p.split_once('='))
                .map(|(c, t)| (c.trim().to_string(), t.trim().to_string()))
                .filter(|(c, t)| !c.is_empty() && !t.is_empty())
                .collect(),
            default: s.text(DEFAULT_TERMINATION_SETTING).trim().to_string(),
            own_types: crate::part_lists::own_types(
                &s.text(crate::part_lists::PROCESSING_SETTING),
                &crate::value::Lang::new(s.text("user.gui.language")),
            ),
        }
    }

    /// The termination for pattern point `p`: its category's, else the default; none when
    /// neither is set.
    pub fn termination(&self, p: &Object) -> Option<&str> {
        // The category is a code (PRPA-026); the table names it as typed.
        let category = match p.get(POINT_CATEGORY_KEY) {
            Some(Value::Int(n)) => n.to_string(),
            Some(Value::Text(t)) => t.trim().to_string(),
            _ => String::new(),
        };
        let t = if category.is_empty() {
            self.default.as_str()
        } else {
            self.by_category
                .iter()
                .find(|(c, _)| c.eq_ignore_ascii_case(&category))
                .map_or(self.default.as_str(), |(_, t)| t.as_str())
        };
        (!t.is_empty()).then_some(t)
    }
}

/// A row of the conductor termination processing tab (RTE-036).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Processing {
    pub termination: String,
    pub single: String,
    pub twin: String,
}

/// A row of the machine command tab (RTE-036).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Command {
    pub processing: String,
    /// Upper cross-section limit, mm².
    pub to_cross_section: f64,
    pub command: String,
}

/// The machine command for an end with `termination` (RTE-036): its processing, twin with
/// a dual sleeve, and of that processing's command rows the one with the lowest limit at
/// or above `cross_section`.
pub fn command_for(
    processing: &[Processing],
    commands: &[Command],
    termination: &str,
    twin: bool,
    cross_section: Option<f64>,
) -> Option<String> {
    let p = processing
        .iter()
        .find(|p| p.termination.eq_ignore_ascii_case(termination.trim()))?;
    let name = if twin { &p.twin } else { &p.single };
    if name.trim().is_empty() {
        return None;
    }
    let cs = cross_section.unwrap_or(0.0);
    commands
        .iter()
        .filter(|c| c.processing == *name && c.to_cross_section + 1e-9 >= cs)
        .min_by(|a, b| a.to_cross_section.total_cmp(&b.to_cross_section))
        .map(|c| c.command.clone())
}

/// A length typed in mm (no unit or `mm`) or inch (`in`, `inch`, `"`), in mm.
pub fn parse_mm(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".");
    if t.is_empty() {
        return None;
    }
    let split = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(t.len());
    let (n, unit) = t.split_at(split);
    let v: f64 = n.trim().parse().ok()?;
    match unit.trim() {
        "" | "mm" => Some(v),
        "in" | "inch" | "\"" => Some(v * 25.4),
        _ => None,
    }
}

/// The cross-section of AWG gauge `n`, mm²: d = 0.127 mm · 92^((36 − n) / 39).
pub fn awg_mm2(n: f64) -> f64 {
    let d = 0.127 * 92f64.powf((36.0 - n) / 39.0);
    std::f64::consts::PI * d * d / 4.0
}

/// A cross-section typed in mm² (no unit or `mm2`/`mm²`) or as `AWG n`, in mm².
pub fn parse_cross_section(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".");
    let upper = t.to_ascii_uppercase();
    if let Some(n) = upper
        .strip_prefix("AWG")
        .or_else(|| upper.strip_suffix("AWG"))
    {
        return n.trim().parse().ok().map(awg_mm2);
    }
    let n = t.trim_end_matches("mm²").trim_end_matches("mm2").trim();
    n.parse().ok()
}

/// A Komax machine command (RTE-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum KomaxCommand {
    #[default]
    CutToLength,
    Strip,
    Crimp,
    Tin,
    Compact,
}

impl KomaxCommand {
    pub const ALL: [KomaxCommand; 5] = [
        KomaxCommand::CutToLength,
        KomaxCommand::Strip,
        KomaxCommand::Crimp,
        KomaxCommand::Tin,
        KomaxCommand::Compact,
    ];

    pub fn label(self) -> &'static str {
        match self {
            KomaxCommand::CutToLength => "Cut to length",
            KomaxCommand::Strip => "Strip",
            KomaxCommand::Crimp => "Crimp",
            KomaxCommand::Tin => "Tin",
            KomaxCommand::Compact => "Compact",
        }
    }
}

/// A row of the Komax wire termination processing tab (RTE-037). Lengths and the
/// cross-section are kept as typed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct KomaxRow {
    pub termination: String,
    pub part: String,
    pub command: KomaxCommand,
    pub to_cross_section: String,
    pub terminal_key: String,
    pub stripping: String,
    pub pulloff: String,
    pub compaction: String,
    pub tinning: String,
    pub twist: bool,
}

/// The longest machine key (RTE-037, RTE-038).
pub const KEY_LENGTH: usize = 25;

impl KomaxRow {
    /// The messages the row raises (RTE-037); none when it is valid.
    pub fn validate(&self) -> Vec<String> {
        use KomaxCommand as K;
        let mut out = Vec::new();
        let length = |text: &str, what: &str, out: &mut Vec<String>| -> Option<f64> {
            if text.trim().is_empty() {
                return None;
            }
            let v = parse_mm(text);
            if v.is_none() {
                out.push(format!("{what}: write a length in mm or inch"));
            }
            v
        };
        if !self.to_cross_section.trim().is_empty()
            && parse_cross_section(&self.to_cross_section).is_none()
        {
            out.push("To connection cross-section: write mm² or AWG n".into());
        }
        if !self.terminal_key.is_empty() && self.command != K::Crimp {
            out.push("A TerminalKey is only for crimp".into());
        }
        if self.terminal_key.chars().count() > KEY_LENGTH {
            out.push(format!(
                "The TerminalKey has more than {KEY_LENGTH} characters"
            ));
        }
        let stripping = length(&self.stripping, "Stripping length", &mut out);
        let pulloff = length(&self.pulloff, "Partial deduction length", &mut out);
        let compaction = length(&self.compaction, "Compaction length", &mut out);
        let tinning = length(&self.tinning, "Tinning length", &mut out);
        if (stripping.is_some() || pulloff.is_some()) && self.command != K::Strip {
            out.push("Stripping and partial deduction lengths are only for strip".into());
        }
        if stripping.is_some_and(|s| !(0.0..=25.0).contains(&s)) {
            out.push("The stripping length is 0 to 25 mm".into());
        }
        if let (Some(p), Some(s)) = (pulloff, stripping)
            && p >= s
        {
            out.push(
                "The partial deduction length must be smaller than the stripping length".into(),
            );
        }
        if pulloff.is_some() && stripping.is_none() {
            out.push("A partial deduction length needs a stripping length".into());
        }
        for (v, what, cmd, range) in [
            (compaction, "compaction", K::Compact, 1.0..=15.0),
            (tinning, "tinning", K::Tin, 1.0..=12.0),
        ] {
            let Some(v) = v else { continue };
            if self.command != cmd {
                out.push(format!(
                    "The {what} length is only for {}",
                    cmd.label().to_lowercase()
                ));
            }
            if !range.contains(&v) {
                out.push(format!(
                    "The {what} length is {} to {} mm",
                    range.start(),
                    range.end()
                ));
            }
            if stripping.is_some_and(|s| s - v < 1.0) {
                out.push(format!(
                    "Leave 1 mm to the insulation: the {what} length is at most the stripping length minus 1 mm"
                ));
            }
        }
        if self.twist {
            if !matches!(self.command, K::Crimp | K::Tin) {
                out.push("Twist is only for crimp or tin".into());
            }
            if parse_cross_section(&self.to_cross_section).is_some_and(|cs| cs > 2.5 + 1e-9) {
                out.push("Twist is for at most 2.5 mm² (AWG 14)".into());
            }
        }
        out
    }
}

/// The Komax commands for an end with `termination` and the pressed-on `part` (RTE-037), as
/// `command key=value …`: of the rows for one command those with the part, else those without
/// one, and of these the lowest limit at or above `cross_section`, mm². `stripping` is the
/// connection's own stripping length, which comes before the row's.
pub fn komax_commands(
    rows: &[KomaxRow],
    termination: &str,
    part: &str,
    cross_section: Option<f64>,
    stripping: Option<f64>,
) -> Vec<String> {
    let fits = |r: &&KomaxRow| {
        let limit = parse_cross_section(&r.to_cross_section);
        let within = limit.is_none_or(|l| l + 1e-9 >= cross_section.unwrap_or(0.0));
        let same_part = r.part.trim().is_empty() || r.part.trim() == part;
        within && same_part && r.termination.eq_ignore_ascii_case(termination.trim())
    };
    let key = |r: &&KomaxRow| {
        let limit = parse_cross_section(&r.to_cross_section).unwrap_or(f64::INFINITY);
        (r.part.trim().is_empty(), limit)
    };
    let command = |command: KomaxCommand| {
        let of = rows.iter().filter(|r| r.command == command).filter(fits);
        of.min_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        })
    };
    let written = |r: &KomaxRow| {
        let mut out = r.command.label().to_lowercase();
        let mut add = |name: &str, v: Option<f64>| {
            if let Some(v) = v {
                out.push_str(&format!(" {name}={v}"));
            }
        };
        if r.command == KomaxCommand::Strip {
            add("length", stripping.or_else(|| parse_mm(&r.stripping)));
            add("pull-off", parse_mm(&r.pulloff));
        }
        add("compaction", parse_mm(&r.compaction));
        add("tinning", parse_mm(&r.tinning));
        if !r.terminal_key.trim().is_empty() {
            out.push_str(&format!(" terminal={}", r.terminal_key.trim()));
        }
        if r.twist {
            out.push_str(" twist");
        }
        out
    };
    let all = KomaxCommand::ALL.into_iter();
    all.filter_map(command).map(written).collect()
}

/// The master data of wire `w` among `rows` (RTE-038): by its part, else by colour and
/// cross-section.
pub fn wire_row<'a>(rows: &'a [WireRow], w: &Wire) -> Option<&'a WireRow> {
    let by_part = rows.iter().find(|r| !w.part.is_empty() && r.part == w.part);
    let same_section = |r: &WireRow| {
        let own = parse_cross_section(&r.cross_section);
        own.zip(w.area).is_some_and(|(a, b)| (a - b).abs() < 1e-3)
    };
    let by_data = || rows.iter().find(|r| r.color == w.color && same_section(r));
    by_part.or_else(by_data)
}

/// Update (RTE-037): a row for every termination of `terminations` no row has yet.
pub fn update_komax_rows(rows: &mut Vec<KomaxRow>, terminations: &[String]) {
    for t in terminations {
        if !t.trim().is_empty() && !rows.iter().any(|r| r.termination == *t) {
            rows.push(KomaxRow {
                termination: t.clone(),
                ..KomaxRow::default()
            });
        }
    }
}

/// A row of wire master data (RTE-038): the CadCabel wires tab or the Komax single
/// conductors tab, each using its own keys.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WireRow {
    pub part: String,
    pub color: String,
    pub cross_section: String,
    /// CadCabel.
    pub wire_type: String,
    pub cable_code: String,
    /// Komax.
    pub wire_key: String,
    pub font_key: String,
    pub tube_key: String,
    /// One of ten sizes, 1…10.
    pub tube_text_size: u8,
    pub layout: String,
}

impl WireRow {
    /// Part selection (RTE-038 AC): the part number with the part's colour and
    /// cross-section.
    pub fn choose_part(&mut self, part: &Object, number: &str) {
        self.part = number.to_string();
        if let Some(c) = crate::connection_data::part_color(part) {
            self.color = c;
        }
        if let Some(cs) = part.get("part.cross_section").and_then(|v| match v {
            Value::Quantity(q) => Some(q.value_in(crate::units::UnitGroup::Area.base())),
            Value::Dec(x) => Some(*x),
            Value::Text(t) => parse_cross_section(t),
            _ => None,
        }) {
            self.cross_section = format!("{cs}");
        }
    }

    /// The Komax keys over their length (RTE-038).
    pub fn validate(&self) -> Vec<String> {
        [
            ("WireKey", &self.wire_key),
            ("FontKey", &self.font_key),
            ("TubeKey", &self.tube_key),
            ("Layout", &self.layout),
        ]
        .into_iter()
        .filter(|(_, v)| v.chars().count() > KEY_LENGTH)
        .map(|(k, _)| format!("The {k} has more than {KEY_LENGTH} characters"))
        .collect()
    }
}

/// Update (RTE-038): a row for each part, colour and cross-section of `wires` that no row
/// has.
pub fn update_wire_rows(rows: &mut Vec<WireRow>, wires: &[Wire]) {
    for w in wires {
        let same = |r: &WireRow| {
            r.color == w.color && r.cross_section == w.cross_section && r.part == w.part
        };
        if !rows.iter().any(same) {
            rows.push(WireRow {
                part: w.part.clone(),
                color: w.color.clone(),
                cross_section: w.cross_section.clone(),
                tube_text_size: 2,
                ..WireRow::default()
            });
        }
    }
}

/// A format element of a label text (RPT-045).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Element {
    SourceDt,
    SourcePoint,
    TargetDt,
    TargetPoint,
    Designation,
    Color,
    CrossSection,
    Bundle,
    Number,
    /// The routing direction at the end the text is printed.
    Direction,
    Text(String),
}

impl Element {
    /// The elements the dialog offers, literal text last.
    pub const AVAILABLE: [Element; 10] = [
        Element::SourceDt,
        Element::SourcePoint,
        Element::TargetDt,
        Element::TargetPoint,
        Element::Designation,
        Element::Color,
        Element::CrossSection,
        Element::Bundle,
        Element::Number,
        Element::Direction,
    ];

    pub fn label(&self) -> String {
        match self {
            Element::SourceDt => "DT (source)".into(),
            Element::SourcePoint => "Connection point (source)".into(),
            Element::TargetDt => "DT (target)".into(),
            Element::TargetPoint => "Connection point (target)".into(),
            Element::Designation => "Connection designation".into(),
            Element::Color => "Colour/number".into(),
            Element::CrossSection => "Cross-section/diameter".into(),
            Element::Bundle => "Bundle".into(),
            Element::Number => "Wire number".into(),
            Element::Direction => "Routing direction".into(),
            Element::Text(t) => format!("\"{t}\""),
        }
    }

    fn value(&self, w: &Wire, at_target: bool, directions: &[String; 4]) -> String {
        match self {
            Element::SourceDt => w.source.clone(),
            Element::SourcePoint => w.source_point.clone(),
            Element::TargetDt => w.target.clone(),
            Element::TargetPoint => w.target_point.clone(),
            Element::Designation => w.designation.clone(),
            Element::Color => w.color.clone(),
            Element::CrossSection => w.cross_section.clone(),
            Element::Bundle => w.bundle.clone(),
            Element::Number => w.number.to_string(),
            Element::Direction => {
                let d = if at_target {
                    &w.direction_target
                } else {
                    &w.direction_source
                };
                direction_text(d, directions)
            }
            Element::Text(t) => t.clone(),
        }
    }
}

/// The text printed for routing direction `d` (RTE-039: the routing direction texts).
pub(crate) fn direction_text(d: &str, texts: &[String; 4]) -> String {
    match d {
        "Up" => texts[0].clone(),
        "Down" => texts[1].clone(),
        "Left" => texts[2].clone(),
        "Right" => texts[3].clone(),
        other => other.to_string(),
    }
}

/// A label text: its elements joined, cut to `max` characters (RTE-039: default 39).
pub fn render(
    elements: &[Element],
    w: &Wire,
    at_target: bool,
    directions: &[String; 4],
    max: usize,
) -> String {
    let text: String = elements
        .iter()
        .map(|e| e.value(w, at_target, directions))
        .collect();
    text.chars().take(max).collect()
}

/// The dialog's preview (RPT-045): each element's label in angle brackets, literal text as
/// it is.
pub fn preview(elements: &[Element]) -> String {
    elements
        .iter()
        .map(|e| match e {
            Element::Text(t) => t.clone(),
            other => format!("<{}>", other.label()),
        })
        .collect()
}

/// One printed text at a wire end (RTE-039).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EndText {
    pub elements: Vec<Element>,
    /// From the connection end, mm as typed (inch converted).
    pub distance: String,
}

/// The labeling tab (RTE-039).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Labeling {
    /// Rittal WT: source, target and centre texts.
    pub wt: [Vec<Element>; 3],
    /// Komax: print labeling; up to three texts at the start and at the end.
    pub print: bool,
    pub start: Vec<EndText>,
    pub end: Vec<EndText>,
    pub continuous: bool,
    pub continuous_text: Vec<Element>,
    pub spacing: String,
    pub from_length: String,
    /// Marker tubes: print and push on, two lines at each end.
    pub tubes: bool,
    pub tube_start: [Vec<Element>; 2],
    pub tube_end: [Vec<Element>; 2],
    pub hose_length: String,
    pub max_characters: usize,
    /// The longest continuous text, at most 100 characters.
    #[serde(default = "continuous_length")]
    pub max_continuous: usize,
    pub invert: bool,
}

fn continuous_length() -> usize {
    39
}

impl Default for Labeling {
    fn default() -> Self {
        Labeling {
            wt: Default::default(),
            print: false,
            start: Vec::new(),
            end: Vec::new(),
            continuous: false,
            continuous_text: Vec::new(),
            spacing: String::new(),
            from_length: String::new(),
            tubes: false,
            tube_start: Default::default(),
            tube_end: Default::default(),
            hose_length: String::new(),
            max_characters: 39,
            max_continuous: continuous_length(),
            invert: false,
        }
    }
}

/// A text printed on a wire (RTE-039).
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// At the target end; false at the source.
    pub at_target: bool,
    pub text: String,
    /// From the end, mm.
    pub distance: f64,
    /// 0 or 180 degrees: reading from the end's routing direction, turned when inverted.
    pub rotation: u16,
}

/// The rotation of a text at an end leaving towards `direction` (RTE-039): texts read
/// horizontally or from the right, so ends leaving left or down are turned; `invert`
/// turns them all.
pub fn rotation(direction: &str, invert: bool) -> u16 {
    let turned = matches!(direction, "Left" | "Down");
    if turned != invert { 180 } else { 0 }
}

impl Labeling {
    /// The Komax texts of wire `w` (RTE-039), when labeling is printed; routing directions
    /// written as the scheme's `directions` (up, down, left, right).
    pub fn komax_labels(&self, w: &Wire, directions: &[String; 4]) -> Vec<Label> {
        if !self.print {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (at_target, texts) in [(false, &self.start), (true, &self.end)] {
            let direction = if at_target {
                &w.direction_target
            } else {
                &w.direction_source
            };
            for t in texts.iter().take(3) {
                let text = render(&t.elements, w, at_target, directions, self.max_characters);
                if text.is_empty() {
                    continue;
                }
                out.push(Label {
                    at_target,
                    text,
                    distance: parse_mm(&t.distance).unwrap_or(0.0),
                    rotation: rotation(direction, self.invert),
                });
            }
        }
        out
    }

    /// The Komax text repeated along wire `w` and the distance between two of it, mm
    /// (RTE-039); none on a wire shorter than asked for.
    pub fn continuous_label(&self, w: &Wire, directions: &[String; 4]) -> Option<(String, f64)> {
        let from = parse_mm(&self.from_length).unwrap_or(0.0);
        if !self.continuous || w.length < from {
            return None;
        }
        let text = render(
            &self.continuous_text,
            w,
            false,
            directions,
            self.max_continuous,
        );
        (!text.is_empty()).then(|| (text, parse_mm(&self.spacing).unwrap_or(0.0)))
    }

    /// The lines on the Komax marker tubes of wire `w` at its source and target (RTE-039),
    /// when tubes are pushed on.
    pub fn tube_texts(&self, w: &Wire, directions: &[String; 4]) -> Option<[[String; 2]; 2]> {
        let ends = [(&self.tube_start, false), (&self.tube_end, true)];
        self.tubes.then(|| {
            ends.map(|(lines, at_target)| {
                [0, 1].map(|k| render(&lines[k], w, at_target, directions, self.max_characters))
            })
        })
    }

    /// The Rittal WT texts of wire `w` (RTE-039): source, target and centre.
    pub fn wt_texts(&self, w: &Wire, directions: &[String; 4]) -> [String; 3] {
        [0, 1, 2].map(|k| render(&self.wt[k], w, k == 1, directions, self.max_characters))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::ObjectId;

    pub(crate) fn wire() -> Wire {
        Wire {
            connection: ObjectId::new(),
            number: 3,
            color: "BK".into(),
            cross_section: "1.5".into(),
            area: Some(1.5),
            stripping_source: None,
            stripping_target: None,
            part: String::new(),
            termination_part_source: String::new(),
            termination_part_target: String::new(),
            source: "-K1".into(),
            source_point: "A1".into(),
            target: "-K2".into(),
            target_point: "13".into(),
            length: 455.0,
            termination_source: "Crimp".into(),
            termination_target: String::new(),
            direction_source: "Left".into(),
            direction_target: "Up".into(),
            bundle: "1".into(),
            designation: "W1".into(),
            track: String::new(),
            space: None,
            dual_sleeve_source: false,
            dual_sleeve_target: false,
            command_source: String::new(),
            command_target: String::new(),
        }
    }

    #[test]
    fn crimp_maps_to_a_sleeve_command_up_to_its_cross_section() {
        // RTE-036 AC.
        let processing = [Processing {
            termination: "Crimp".into(),
            single: "Sleeve".into(),
            twin: "Twin sleeve".into(),
        }];
        let commands = [
            Command {
                processing: "Sleeve".into(),
                to_cross_section: 2.5,
                command: "CRIMP S 2.5".into(),
            },
            Command {
                processing: "Sleeve".into(),
                to_cross_section: 6.0,
                command: "CRIMP S 6".into(),
            },
            Command {
                processing: "Twin sleeve".into(),
                to_cross_section: 6.0,
                command: "CRIMP T".into(),
            },
        ];
        let c = |t, twin, cs| command_for(&processing, &commands, t, twin, Some(cs));
        assert_eq!(c("Crimp", false, 1.5).as_deref(), Some("CRIMP S 2.5"));
        assert_eq!(c("crimp", false, 4.0).as_deref(), Some("CRIMP S 6"));
        assert_eq!(c("Crimp", false, 10.0), None, "above every limit");
        assert_eq!(c("Crimp", true, 1.5).as_deref(), Some("CRIMP T"));
        assert_eq!(c("Stripped", false, 1.5), None);
    }

    #[test]
    fn a_pull_off_longer_than_the_stripping_is_refused() {
        // RTE-037 AC: pull-off 6 with stripping 5 shows a validation message.
        let mut row = KomaxRow {
            termination: "Stripped".into(),
            command: KomaxCommand::Strip,
            stripping: "5".into(),
            pulloff: "6".into(),
            ..KomaxRow::default()
        };
        assert!(
            row.validate()
                .iter()
                .any(|m| m.contains("smaller than the stripping length")),
            "{:?}",
            row.validate()
        );
        row.pulloff = "3".into();
        assert!(row.validate().is_empty(), "{:?}", row.validate());
        // Inch converted; 1 inch is over 25 mm.
        row.stripping = "1 inch".into();
        assert!(row.validate().iter().any(|m| m.contains("0 to 25")));
        // TerminalKey only for crimp; twist up to 2.5 mm².
        let crimp = KomaxRow {
            command: KomaxCommand::Crimp,
            terminal_key: "x".repeat(26),
            to_cross_section: "AWG 12".into(),
            twist: true,
            ..KomaxRow::default()
        };
        let m = crimp.validate();
        assert!(m.iter().any(|m| m.contains("25 characters")), "{m:?}");
        assert!(
            m.iter().any(|m| m.contains("2.5 mm²")),
            "AWG 12 is 3.3 mm²: {m:?}"
        );
        // Compaction leaves 1 mm to the insulation.
        let compact = KomaxRow {
            command: KomaxCommand::Compact,
            compaction: "5".into(),
            ..KomaxRow::default()
        };
        assert!(compact.validate().is_empty(), "{:?}", compact.validate());
    }

    #[test]
    fn komax_rows_apply_by_part_cross_section_and_command() {
        // RTE-037: a row's part decides when it was pressed on; else termination and limit.
        let row = |part: &str, command, to: &str, key: &str| KomaxRow {
            termination: "Crimp".into(),
            part: part.into(),
            command,
            to_cross_section: to.into(),
            terminal_key: key.into(),
            ..KomaxRow::default()
        };
        let mut strip = row("", KomaxCommand::Strip, "", "");
        strip.stripping = "8".into();
        let rows = [
            row("", KomaxCommand::Crimp, "6", "WIDE"),
            row("", KomaxCommand::Crimp, "AWG 14", "NARROW"),
            row("FER.1", KomaxCommand::Crimp, "6", "FERRULE"),
            strip,
        ];
        let of = |part: &str, cs, own| komax_commands(&rows, "crimp", part, Some(cs), own);
        assert_eq!(
            of("", 1.5, None),
            ["strip length=8", "crimp terminal=NARROW"]
        );
        assert_eq!(
            of("", 4.0, Some(10.0))[0],
            "strip length=10",
            "its own first"
        );
        assert_eq!(of("", 4.0, None)[1], "crimp terminal=WIDE");
        assert_eq!(of("FER.1", 1.5, None)[1], "crimp terminal=FERRULE");
        assert_eq!(of("", 10.0, None).len(), 1, "above the crimp limits");
    }

    #[test]
    fn continuous_texts_and_marker_tubes_follow_the_labeling() {
        // RTE-039: repeated along wires from a length on; two lines on each tube.
        let d: [String; 4] = Default::default();
        let mut l = Labeling {
            continuous: true,
            continuous_text: vec![Element::Designation, Element::Text(" ".into())],
            spacing: "2 inch".into(),
            from_length: "400".into(),
            ..Labeling::default()
        };
        let mut w = wire();
        assert_eq!(l.continuous_label(&w, &d), Some(("W1 ".into(), 50.8)));
        assert_eq!(l.tube_texts(&w, &d), None);
        w.length = 399.0;
        assert_eq!(l.continuous_label(&w, &d), None);
        l.tubes = true;
        l.tube_end[1] = vec![Element::TargetDt];
        let [start, end] = l.tube_texts(&w, &d).unwrap();
        assert_eq!((start[0].as_str(), end[1].as_str()), ("", "-K2"));
    }

    #[test]
    fn choosing_a_wire_part_fills_colour_and_cross_section() {
        // RTE-038 AC.
        let mut part = Object::new(crate::parts::CLASS);
        part.props.insert_raw(
            "part.color",
            0,
            Value::MlText(crate::value::MlText::single(
                crate::value::Lang::new("en"),
                "BU",
            )),
        );
        part.props
            .insert_raw("part.cross_section", 0, Value::Dec(2.5));
        let mut row = WireRow::default();
        row.choose_part(&part, "H07V-K 2.5 BU");
        assert_eq!(
            (
                row.part.as_str(),
                row.color.as_str(),
                row.cross_section.as_str()
            ),
            ("H07V-K 2.5 BU", "BU", "2.5")
        );
        // Update adds what the routed wires use and no row has.
        let mut rows = vec![row];
        let mut w = wire();
        w.part = "H07V-K 1.5 BK".into();
        assert!(wire_row(&rows, &w).is_none());
        update_wire_rows(&mut rows, &[w.clone(), w]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].tube_text_size, 2);
        let mut plain = wire();
        assert_eq!(wire_row(&rows, &plain), Some(&rows[1]), "by its data");
        plain.color = "RD".into();
        assert!(wire_row(&rows, &plain).is_none());
        assert!((awg_mm2(14.0) - 2.08).abs() < 0.01);
        assert_eq!(
            parse_cross_section("AWG 14").map(|x| (x * 100.0).round()),
            Some(208.0)
        );
    }

    #[test]
    fn labels_print_the_source_dt_at_their_distance_and_invert_turns_them() {
        // RTE-039 AC; RPT-045 AC: two moved elements preview together.
        let mut l = Labeling {
            print: true,
            start: vec![EndText {
                elements: vec![
                    Element::SourceDt,
                    Element::Text(":".into()),
                    Element::SourcePoint,
                ],
                distance: "20".into(),
            }],
            ..Labeling::default()
        };
        let w = wire();
        let d = ["up", "down", "left", "right"].map(String::from);
        let labels = l.komax_labels(&w, &d);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].text, "-K1:A1");
        assert_eq!(labels[0].distance, 20.0);
        assert_eq!(labels[0].rotation, 180, "leaving left reads turned");
        l.invert = true;
        assert_eq!(l.komax_labels(&w, &d)[0].rotation, 0);
        l.max_characters = 3;
        assert_eq!(l.komax_labels(&w, &d)[0].text, "-K1");
        assert_eq!(
            preview(&[Element::TargetDt, Element::Color]),
            "<DT (target)><Colour/number>"
        );
        let mut wt = Labeling::default();
        wt.wt[2] = vec![Element::Direction];
        assert_eq!(wt.wt_texts(&w, &d)[2], "left");
    }

    #[test]
    fn dual_sleeves_and_legacy_terminations_follow_the_settings() {
        // RTE-005.
        assert!(!DualSleeves::WhenPrescribed.applies(2, false));
        assert!(DualSleeves::WhenPrescribed.applies(2, true));
        assert!(DualSleeves::Always.applies(2, false));
        assert!(!DualSleeves::Always.applies(1, true));
        assert!(!DualSleeves::Never.applies(3, true));
        let legacy = Legacy {
            by_category: vec![("3".into(), "Crimp".into())],
            default: "Stripped".into(),
            ..Legacy::default()
        };
        let mut p = Object::new("cpp_point");
        assert_eq!(legacy.termination(&p), Some("Stripped"));
        p.props.insert_raw(POINT_CATEGORY_KEY, 0, Value::Int(3));
        assert_eq!(legacy.termination(&p), Some("Crimp"));
        assert_eq!(Legacy::default().termination(&p), None);
    }
}
