//! Connection point logic (T3.1; spec FUN-007, FUN-008): what each connection point of a
//! function does, as a function definition gives it by default and as a single function may
//! override it, and the syntax that names a connection point of another function.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Connection point type (FUN-007).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointKind {
    /// Any number of links.
    #[default]
    Undefined,
    /// A single wire or a core of a cable.
    Conductor,
    /// Bus power jumpers, terminal jumpers.
    Jumper,
    /// Item to item: plug-in card, fuse on a rail, male and female pin.
    Direct,
    OpticalFiber,
    Wireless,
    /// Pipes, tubes, fibres.
    NonElectrical,
    /// PLC configuration logic; never in reports.
    Functional,
    /// Tube or pipe, by project setting.
    Fluid,
    /// Inside the item.
    Internal,
    Process,
    SaddleJumper,
    /// A pair routing a conductor through a current transformer.
    MechanicalFeedthrough,
}

/// Potential type (FUN-007).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Potential {
    #[default]
    #[serde(rename = "undefined")]
    Undefined,
    L,
    N,
    PE,
    PEN,
    #[serde(rename = "+")]
    Plus,
    M,
    #[serde(rename = "-")]
    Minus,
    SH,
}

impl Potential {
    /// Its display name: "Undefined", "L", "PE", "+".
    pub fn label(self) -> String {
        name(&self)
    }

    /// Protective types: a connection to one must carry exactly the same (FUN shared rules).
    pub fn is_protective(self) -> bool {
        matches!(self, Potential::PE | Potential::PEN | Potential::SH)
    }
}

/// Type of signal (FUN-007).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    #[default]
    Undefined,
    Sensor,
    Actuator,
    PowerSupply,
    DevicePowerSupply,
    Source,
    DigitalInput,
    DigitalOutput,
    AnalogInput,
    AnalogOutput,
    BusSource,
    BusInput,
    BusOutput,
    PressureConnection,
    SuctionPort,
}

/// Pressure or control port (FUN-007).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Port {
    #[default]
    Undefined,
    Pressure,
    Control,
    Drain,
    Reservoir,
    Working,
    ProcessMedium,
    HeatingCoolingMedium,
}

/// Source or target of a connection at the point; undefined derives it from the DT or the
/// graphical order (FUN-007).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceTarget {
    #[default]
    Undefined,
    Source,
    Target,
}

/// The row a terminal's or pin's connections take in a cable chart or "via form position"
/// element of a terminal or plug diagram (TRM-027, MD-032); undefined: by side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FormPosition {
    #[default]
    #[serde(rename = "by side")]
    Undefined,
    A,
    B,
    C,
    D,
}

/// Integer codes of the logic enums: their position, as stored in the per-function
/// overrides (`connection_point_logic_*` properties).
macro_rules! codes {
    ($t:ident: $($v:ident)*) => {
        impl $t {
            pub const ALL: &'static [$t] = &[$($t::$v),*];

            pub fn code(self) -> i64 {
                self as i64
            }

            pub fn from_code(code: i64) -> Option<$t> {
                usize::try_from(code).ok().and_then(|i| $t::ALL.get(i).copied())
            }
        }
    };
}
codes!(PointKind: Undefined Conductor Jumper Direct OpticalFiber Wireless NonElectrical Functional Fluid Internal Process SaddleJumper MechanicalFeedthrough);
codes!(Potential: Undefined L N PE PEN Plus M Minus SH);
codes!(Signal: Undefined Sensor Actuator PowerSupply DevicePowerSupply Source DigitalInput DigitalOutput AnalogInput AnalogOutput BusSource BusInput BusOutput PressureConnection SuctionPort);
codes!(Port: Undefined Pressure Control Drain Reservoir Working ProcessMedium HeatingCoolingMedium);
impl crate::format::Choice for Port {
    const ALL: &'static [Self] = Port::ALL;

    fn code(self) -> i64 {
        Port::code(self)
    }

    fn name(self) -> &'static str {
        match self {
            Port::Undefined => "Undefined",
            Port::Pressure => "Pressure line",
            Port::Control => "Control line",
            Port::Drain => "Drain line",
            Port::Reservoir => "Reservoir line",
            Port::Working => "Working line",
            Port::ProcessMedium => "Process medium line",
            Port::HeatingCoolingMedium => "Heating / cooling medium line",
        }
    }
}
codes!(SourceTarget: Undefined Source Target);
codes!(FormPosition: Undefined A B C D);

/// The logic of one connection point: the rows of the logic dialog (FUN-007). A function
/// definition fixes everything but the symbol mapping and source/target (FUN-012).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PointLogic {
    /// The symbol connection point this function point maps to (FUN-009); none until placed.
    pub symbol_point: Option<u16>,
    pub source_target: SourceTarget,
    pub kind: PointKind,
    /// Used by automatic cable generation.
    pub cable: bool,
    pub potential: Potential,
    /// Points the potential is transferred to, in reference syntax (FUN-008).
    pub transfer_to: String,
    /// Consumer or source, in reference syntax.
    pub consumer_source_to: String,
    /// PLC target tracking, in reference syntax; its order drives symbolic addresses.
    pub tracking_to: String,
    pub signal: Signal,
    pub port: Port,
    /// How many connections the point may take; 0 is any.
    pub targets: u16,
    /// Saddle jumpers of a terminal point.
    pub saddle_jumpers: u16,
    /// Internal point (device connection diagrams).
    pub internal: bool,
    pub intrinsic_safety: bool,
    /// Several functions of one device may use the same designation at this point.
    pub same_designations: bool,
    /// The row of the point's connections in terminal and plug diagrams (TRM-027).
    pub form_position: FormPosition,
}

impl PointLogic {
    /// The form position of the point's connections, from A = 1 (TRM-027, MD-032): its own,
    /// else external points A and internal points B, the two sides the spec's combined
    /// positions ("A and C", "B and D") pair up.
    pub fn form_position(&self) -> u16 {
        match self.form_position {
            FormPosition::Undefined if self.internal => 2,
            FormPosition::Undefined => 1,
            p => p.code() as u16,
        }
    }
}

/// One row of the logic dialog: what a cell edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    SymbolPoint,
    SourceTarget,
    Kind,
    Cable,
    Potential,
    TransferTo,
    ConsumerSourceTo,
    TrackingTo,
    Signal,
    Port,
    Targets,
    SaddleJumpers,
    Internal,
    IntrinsicSafety,
    SameDesignations,
    FormPosition,
}

impl Field {
    /// The rows of the logic dialog in order (FUN-007).
    pub const ALL: [Field; 16] = [
        Field::SymbolPoint,
        Field::SourceTarget,
        Field::Kind,
        Field::Cable,
        Field::Potential,
        Field::TransferTo,
        Field::ConsumerSourceTo,
        Field::TrackingTo,
        Field::Signal,
        Field::Port,
        Field::Targets,
        Field::SaddleJumpers,
        Field::Internal,
        Field::IntrinsicSafety,
        Field::SameDesignations,
        Field::FormPosition,
    ];

    /// The rows a function definition fixes: all but the symbol mapping and source/target
    /// (the connection point data tab of FUN-012).
    pub fn of_definition() -> impl Iterator<Item = Field> {
        Field::ALL.into_iter().filter(|f| {
            !matches!(
                f,
                Field::SymbolPoint | Field::SourceTarget | Field::FormPosition
            )
        })
    }

    /// Row title.
    pub fn title(self) -> &'static str {
        match self {
            Field::SymbolPoint => "Symbol connection point",
            Field::SourceTarget => "Source / target",
            Field::Kind => "Connection point type",
            Field::Cable => "Cable connection point",
            Field::Potential => "Potential type",
            Field::TransferTo => "Transfer potential to",
            Field::ConsumerSourceTo => "Consumer / source to",
            Field::TrackingTo => "Target tracking (PLC) to",
            Field::Signal => "Type of signal",
            Field::Port => "Pressure / control port",
            Field::Targets => "Number of targets",
            Field::SaddleJumpers => "Saddle jumpers",
            Field::Internal => "Internal",
            Field::IntrinsicSafety => "Intrinsic safety possible",
            Field::SameDesignations => "Allow same connection point designations",
            Field::FormPosition => "Form position",
        }
    }
}

impl PointLogic {
    /// The cell of a row as display text.
    pub fn text(&self, f: Field) -> String {
        let flag = |b: bool| if b { "Yes" } else { "No" }.to_string();
        match f {
            Field::SymbolPoint => self.symbol_point.map(|p| p.to_string()).unwrap_or_default(),
            Field::SourceTarget => name(&self.source_target),
            Field::Kind => name(&self.kind),
            Field::Cable => flag(self.cable),
            Field::Potential => name(&self.potential),
            Field::TransferTo => self.transfer_to.clone(),
            Field::ConsumerSourceTo => self.consumer_source_to.clone(),
            Field::TrackingTo => self.tracking_to.clone(),
            Field::Signal => name(&self.signal),
            Field::Port => name(&self.port),
            Field::Targets => self.targets.to_string(),
            Field::SaddleJumpers => self.saddle_jumpers.to_string(),
            Field::Internal => flag(self.internal),
            Field::IntrinsicSafety => flag(self.intrinsic_safety),
            Field::SameDesignations => flag(self.same_designations),
            Field::FormPosition => name(&self.form_position),
        }
    }

    /// Whether a row differs from the default's (highlighted in the logic dialog).
    pub fn differs(&self, default: &PointLogic, f: Field) -> bool {
        self.text(f) != default.text(f)
    }

    /// Restore one row from the default ("Restore default" in the logic dialog).
    pub fn restore(&mut self, default: &PointLogic, f: Field) {
        match f {
            Field::SymbolPoint => self.symbol_point = default.symbol_point,
            Field::SourceTarget => self.source_target = default.source_target,
            Field::Kind => self.kind = default.kind,
            Field::Cable => self.cable = default.cable,
            Field::Potential => self.potential = default.potential,
            Field::TransferTo => self.transfer_to = default.transfer_to.clone(),
            Field::ConsumerSourceTo => self.consumer_source_to = default.consumer_source_to.clone(),
            Field::TrackingTo => self.tracking_to = default.tracking_to.clone(),
            Field::Signal => self.signal = default.signal,
            Field::Port => self.port = default.port,
            Field::Targets => self.targets = default.targets,
            Field::SaddleJumpers => self.saddle_jumpers = default.saddle_jumpers,
            Field::Internal => self.internal = default.internal,
            Field::IntrinsicSafety => self.intrinsic_safety = default.intrinsic_safety,
            Field::SameDesignations => self.same_designations = default.same_designations,
            Field::FormPosition => self.form_position = default.form_position,
        }
    }
}

/// The display name of an enum value from its serialised name: "saddle_jumper" is
/// "Saddle jumper", "PE" and "+" stay.
fn name<T: Serialize>(v: &T) -> String {
    let Ok(serde_json::Value::String(s)) = serde_json::to_value(v) else {
        return String::new();
    };
    let mut out = s.replace('_', " ");
    if let Some(first) = out.get(..1) {
        out.replace_range(..1, &first.to_uppercase());
    }
    out
}

/// A reference to a connection point of another function at the same DT (FUN-008).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointRef {
    /// The starting function's own point the reference belongs to (`2,"4"`), for functions
    /// with several points.
    pub from: Option<u16>,
    /// The target's plug designation: none for the source's own plug, empty for "no plug"
    /// (`:2`), else the plug (`X2:2`).
    pub plug: Option<String>,
    /// The target's connection point designation.
    pub designation: String,
}

impl fmt::Display for PointRef {
    /// The canonical entry: digits quoted, other designations bare.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(n) = self.from {
            write!(f, "{n},")?;
        }
        let target = match &self.plug {
            Some(p) => format!("{p}:{}", self.designation),
            None => self.designation.clone(),
        };
        if target.chars().any(|c| c.is_ascii_digit()) {
            write!(f, "\"{target}\"")
        } else {
            f.write_str(&target)
        }
    }
}

/// Parse a reference entry (FUN-008): `"4"`, `B`, `"X2:2"`, `":2"`, `2,"4"`; several
/// references are separated by semicolons. At a distributed terminal (`terminal`) a plug
/// part is plain designation text, since terminals have no plug designation. An empty
/// entry is no reference.
pub fn parse_refs(text: &str, terminal: bool) -> Result<Vec<PointRef>, String> {
    let mut out = Vec::new();
    for part in text.split(';') {
        let part = part.trim();
        if part.is_empty() {
            if text.trim().is_empty() {
                continue;
            }
            return Err("Empty reference".into());
        }
        out.push(parse_ref(part, terminal)?);
    }
    Ok(out)
}

fn parse_ref(s: &str, terminal: bool) -> Result<PointRef, String> {
    let (from, rest) = match s.split_once(',') {
        Some((n, rest)) => {
            let n = n.trim();
            let from = n
                .parse::<u16>()
                .ok()
                .filter(|v| *v > 0 && n.chars().all(|c| c.is_ascii_digit()))
                .ok_or_else(|| format!("\"{n}\" is not a connection point number"))?;
            (Some(from), rest.trim())
        }
        None => (None, s),
    };
    let target = if let Some(inner) = rest.strip_prefix('"') {
        inner
            .strip_suffix('"')
            .filter(|t| !t.contains('"'))
            .ok_or_else(|| format!("Unbalanced quotes in {rest}"))?
    } else {
        if rest.contains('"') {
            return Err(format!("Unbalanced quotes in {rest}"));
        }
        if rest.chars().any(|c| c.is_ascii_digit()) {
            return Err(format!(
                "Designations with digits must be quoted: \"{rest}\""
            ));
        }
        rest
    };
    if target.trim() != target {
        return Err(format!("Spaces around {target}"));
    }
    let (plug, designation) = match target.rsplit_once(':') {
        Some((p, d)) if !terminal => (Some(p.to_string()), d.to_string()),
        _ => (None, target.to_string()),
    };
    if designation.is_empty() {
        return Err(format!("No connection point designation in {s}"));
    }
    Ok(PointRef {
        from,
        plug,
        designation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(from: Option<u16>, plug: Option<&str>, d: &str) -> PointRef {
        PointRef {
            from,
            plug: plug.map(str::to_string),
            designation: d.into(),
        }
    }

    #[test]
    fn references_parse_per_fun_008() {
        assert_eq!(parse_refs("\"4\"", false), Ok(vec![r(None, None, "4")]));
        assert_eq!(parse_refs("B", false), Ok(vec![r(None, None, "B")]));
        assert_eq!(
            parse_refs("\"X2:2\"", false),
            Ok(vec![r(None, Some("X2"), "2")])
        );
        assert_eq!(
            parse_refs("\":2\"", false),
            Ok(vec![r(None, Some(""), "2")])
        );
        // The acceptance example: designation 2 of the function with plug X2, from point 2.
        assert_eq!(
            parse_refs("2,\"X2:2\"", false),
            Ok(vec![r(Some(2), Some("X2"), "2")])
        );
        assert_eq!(
            parse_refs("1,\"13\"; 2,\"14\"", false),
            Ok(vec![r(Some(1), None, "13"), r(Some(2), None, "14")])
        );
        assert_eq!(parse_refs("  ", false), Ok(vec![]));
    }

    #[test]
    fn a_plug_part_at_a_terminal_is_plain_designation() {
        assert_eq!(
            parse_refs("\"X2:2\"", true),
            Ok(vec![r(None, None, "X2:2")])
        );
    }

    #[test]
    fn malformed_references_are_rejected() {
        for bad in [
            "4", "\"4", "4\"", "x,\"4\"", "0,\"4\"", "\"X2:\"", "\"4\";", "2,", "\"a\"b\"",
        ] {
            assert!(parse_refs(bad, false).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn references_print_canonically_and_round_trip() {
        for s in ["\"4\"", "B", "\"X2:2\"", "\":2\"", "2,\"X2:2\"", "1,B"] {
            let refs = parse_refs(s, false).unwrap();
            assert_eq!(refs[0].to_string(), s);
        }
    }

    #[test]
    fn differing_cells_are_found_and_restored() {
        let default = PointLogic {
            kind: PointKind::Conductor,
            ..PointLogic::default()
        };
        let mut p = default.clone();
        p.potential = Potential::PE;
        let changed: Vec<Field> = Field::ALL
            .into_iter()
            .filter(|f| p.differs(&default, *f))
            .collect();
        assert_eq!(changed, vec![Field::Potential]);
        p.restore(&default, Field::Potential);
        assert_eq!(p, default);
    }

    #[test]
    fn enum_cells_show_their_names() {
        let p = PointLogic {
            kind: PointKind::SaddleJumper,
            potential: Potential::Plus,
            ..PointLogic::default()
        };
        assert_eq!(p.text(Field::Kind), "Saddle jumper");
        assert_eq!(p.text(Field::Potential), "+");
        assert_eq!(Field::of_definition().count(), 13);
    }
}
