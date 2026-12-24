//! Block properties and their formats (T3.19; spec EDT-048…053, ADR-0031).
//!
//! A block property (`block_property[n]`, n = 1…100) is read-only text made from other
//! properties by its format (`block_property_format[n]`): an ordered list of property
//! elements and separators, each property element reached through navigation levels (the
//! main function, the page, the project, a structure identifier) and shaped by its own
//! options. The format is stored as TOML text in the format property, like a component's
//! property arrangement.
//!
//! The value is computed whenever it is shown or queried, never stored: it cannot go stale,
//! and a nested block property is evaluated before the format that uses it.
//!
//! A function without a format of its own takes the project's format of the same index for
//! its kind of function (EDT-049); a page takes the project's page format.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::derived::Context;
use crate::identifier::{Block, DEVICE_BLOCKS, PAGE_BLOCKS};
use crate::object::Object;
use crate::props::class;
use crate::segment_levels::PlanningLevel;
use crate::value::{Lang, Value};

/// The block property: the format's result.
pub const VALUE_KEY: &str = "block_property";
/// The block property's format.
pub const FORMAT_KEY: &str = "block_property_format";
/// The project's replacement text tables (EDT-049).
pub const REPLACEMENT_KEY: &str = "block_property_replacement_text";
/// Indices run from 1 to this.
pub const SLOTS: u16 = 100;
/// Nesting deeper than this yields nothing: a format using itself, directly or not, ends.
pub(crate) const MAX_DEPTH: u8 = 8;

/// A block format (EDT-050).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlockFormat {
    #[serde(default)]
    pub elements: Vec<Element>,
    /// The local replacement text table (EDT-049): carried with the format.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table: Vec<Replacement>,
    /// One comment, after every element, never output (EDT-053).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// How a calculated format's result is written (MD-043); used only when the format
    /// holds an operator.
    #[serde(default, skip_serializing_if = "Rounding::is_default")]
    pub rounding: Rounding,
}

/// The decimals of a calculated result (MD-043): a fixed number of places, or as many as
/// it needs up to that number ("variable decimals").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rounding {
    pub decimals: u8,
    pub variable: bool,
}

impl Default for Rounding {
    fn default() -> Self {
        Rounding {
            decimals: 2,
            variable: true,
        }
    }
}

impl Rounding {
    fn is_default(&self) -> bool {
        *self == Rounding::default()
    }

    /// `x` written with these decimals, rounded half away from zero.
    pub fn write(self, x: f64) -> String {
        let scale = 10f64.powi(i32::from(self.decimals));
        let rounded = (x * scale).round() / scale;
        let fixed = format!("{rounded:.*}", usize::from(self.decimals));
        if self.variable && fixed.contains('.') {
            fixed
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        } else {
            fixed
        }
    }
}

/// An arithmetic operator of a calculated format (MD-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operator {
    #[serde(rename = "+")]
    Plus,
    #[serde(rename = "-")]
    Minus,
    #[serde(rename = "*")]
    Times,
    #[serde(rename = "/")]
    Divide,
}

impl Operator {
    pub const ALL: [Operator; 4] = [
        Operator::Plus,
        Operator::Minus,
        Operator::Times,
        Operator::Divide,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            Operator::Plus => "+",
            Operator::Minus => "-",
            Operator::Times => "*",
            Operator::Divide => "/",
        }
    }

    fn binds_tightly(self) -> bool {
        matches!(self, Operator::Times | Operator::Divide)
    }

    fn apply(self, a: f64, b: f64) -> Option<f64> {
        match self {
            Operator::Plus => Some(a + b),
            Operator::Minus => Some(a - b),
            Operator::Times => Some(a * b),
            Operator::Divide => (b != 0.0).then(|| a / b),
        }
    }
}

/// The number at the start of `text` (a property value such as "5", "2,5" or "12 m"); empty
/// counts as 0, text without a number as nothing.
pub(crate) fn leading_number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    let end = t
        .char_indices()
        .take_while(|(i, c)| c.is_ascii_digit() || *c == '.' || *c == ',' || (*i == 0 && *c == '-'))
        .map(|(i, c)| i + c.len_utf8())
        .last()?;
    t[..end].replace(',', ".").parse().ok()
}

/// `operands[0] op[0] operands[1] ...` with times and divide before plus and minus, left
/// to right; nothing when an operand is missing or a division is by zero.
fn calculate(operands: &[f64], ops: &[Operator]) -> Option<f64> {
    if operands.len() != ops.len() + 1 {
        return None;
    }
    // Fold the tight operators into terms first, then add the terms up.
    let mut terms = vec![operands[0]];
    let mut signs = Vec::new();
    for (op, b) in ops.iter().zip(&operands[1..]) {
        if op.binds_tightly() {
            let a = terms.pop()?;
            terms.push(op.apply(a, *b)?);
        } else {
            signs.push(*op);
            terms.push(*b);
        }
    }
    let mut total = terms[0];
    for (op, t) in signs.iter().zip(&terms[1..]) {
        total = op.apply(total, *t)?;
    }
    Some(total)
}

/// One element of a format, in output order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Element {
    Property(PropertyElement),
    /// Blanks, tabulators, line breaks and other characters, output as written (EDT-053).
    Separator {
        text: String,
    },
    /// A constant of a calculated format (MD-043).
    Number {
        value: f64,
    },
    /// An operator: a format holding one is calculated (MD-043).
    Operator {
        op: Operator,
    },
}

/// A property reached from the formatted object through `path`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropertyElement {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<Level>,
    pub key: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slot: u16,
    #[serde(default)]
    pub options: Options,
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

/// A navigation level (EDT-051): where a property element reads its property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Level {
    /// The main function of the function's device; the function itself when it is one.
    MainFunction,
    /// The page the object lies on.
    Page,
    Project,
    /// The structure identifier the object uses in this block (its description, PDAT-002).
    Structure(Block),
    /// The `n`th (1 to 5) single-line bus port of a PLC box's or bus-capable device's device
    /// (PLC-002).
    BusPort(u8),
    /// The connection at a function's connection point `n` (1 to 4, EDT-048: objects
    /// linked by connections).
    Connection(u8),
    /// The function at the other end of that connection.
    Target(u8),
    /// A connection's source function.
    ConnectionSource,
    /// A connection's target function.
    ConnectionTarget,
    /// The cable a connection runs in: its main function (EDT-048).
    Cable,
    /// The device the function's device lies in, by its DT (`-A1` for `-A1-K1`): its main
    /// function.
    SuperiorDevice,
    /// The `n`th (1 to 50) device directly below the function's device (`-A1-K1` for
    /// `-A1`), in DT order: its main function.
    SubordinateDevice(u8),
    /// The function's representation of this type (EDT-048: the device's other
    /// representations, ADR-0062).
    Representation(crate::function::Representation),
    /// The `n`th (1 to 50) 3D part placement directly below a 3D placement, in mounting
    /// list order (NEWS-018: a rail showing the part number of the terminal on it).
    SubordinatePlacement3d(u8),
    /// Pre-planning data (PRE-006, PRE-057).
    Planning(PlanningLevel),
    /// The `n`th (1 to 50) other function of the function's device group (FUN-021), its main
    /// function first; 0: every other one, a line each.
    DeviceGroup(u8),
}

/// The connection points a block format reaches connections through.
pub const CONNECTION_LEVELS: u8 = 4;

/// The subordinate devices a block format reaches (EDT-051: up to 50, by index).
pub const SUBORDINATE_LEVELS: u8 = 50;

/// The classes with block properties: functions, pages and the connection objects (EDT-048);
/// pre-planning segments and piping definition points (PRE-057, EDT-051).
pub const CLASSES: [&str; 8] = [
    crate::function::CLASS,
    class::PAGE,
    crate::connection::CLASS,
    crate::definition_point::CLASS,
    crate::interruption::CLASS,
    crate::potential::CLASS,
    crate::segments::CLASS,
    crate::piping::CLASS,
];

impl Level {
    /// The levels reachable from an object of `class`, in the order the format editor offers
    /// them.
    pub fn from_class(class: &str) -> Vec<Level> {
        let mut out = Level::beside_planning(class);
        out.extend(
            PlanningLevel::from_class(class)
                .into_iter()
                .map(Level::Planning),
        );
        out
    }

    fn beside_planning(class: &str) -> Vec<Level> {
        let structure = |blocks: &[Block]| {
            blocks
                .iter()
                .filter(|b| !matches!(b, Block::Device | Block::ObjectIdentifier))
                .map(|b| Level::Structure(*b))
                .collect::<Vec<_>>()
        };
        use crate::function::Representation as R;
        match class {
            crate::function::CLASS => [Level::MainFunction, Level::Page, Level::Project]
                .into_iter()
                .chain(structure(&DEVICE_BLOCKS))
                .chain((1..=crate::plc::BLOCK_BUS_PORTS).map(Level::BusPort))
                .chain((1..=CONNECTION_LEVELS).map(Level::Connection))
                .chain((1..=CONNECTION_LEVELS).map(Level::Target))
                .chain([Level::SuperiorDevice])
                .chain((1..=SUBORDINATE_LEVELS).map(Level::SubordinateDevice))
                .chain((1..=SUBORDINATE_LEVELS).map(Level::SubordinatePlacement3d))
                .chain((0..=SUBORDINATE_LEVELS).map(Level::DeviceGroup))
                .chain(
                    [
                        R::MultiLine,
                        R::SingleLine,
                        R::Overview,
                        R::PairCrossReference,
                    ]
                    .map(Level::Representation),
                )
                .collect(),
            crate::connection::CLASS => vec![
                Level::ConnectionSource,
                Level::ConnectionTarget,
                Level::Cable,
                Level::Page,
                Level::Project,
            ],
            crate::interruption::CLASS => [Level::Page, Level::Project]
                .into_iter()
                .chain(structure(&DEVICE_BLOCKS))
                .collect(),
            crate::definition_point::CLASS | crate::potential::CLASS | crate::piping::CLASS => {
                vec![Level::Page, Level::Project]
            }
            crate::segment_graphics::CLASS => vec![Level::Page, Level::Project],
            c if c == crate::segments::CLASS || c == crate::layout_space::CLASS => {
                vec![Level::Project]
            }
            class::PAGE => std::iter::once(Level::Project)
                .chain(structure(&PAGE_BLOCKS))
                .collect(),
            crate::identifier_db::CLASS => vec![Level::Project],
            _ => Vec::new(),
        }
    }

    /// The class of the objects this level reaches.
    pub fn class(self) -> &'static str {
        match self {
            Level::MainFunction => crate::function::CLASS,
            Level::Page => class::PAGE,
            Level::Project => class::PROJECT,
            Level::Structure(_) => crate::identifier_db::CLASS,
            Level::Connection(_) => crate::connection::CLASS,
            Level::Planning(l) => l.class(),
            Level::BusPort(_)
            | Level::Target(_)
            | Level::ConnectionSource
            | Level::ConnectionTarget
            | Level::Cable
            | Level::SuperiorDevice
            | Level::SubordinateDevice(_)
            | Level::SubordinatePlacement3d(_)
            | Level::DeviceGroup(_)
            | Level::Representation(_) => crate::function::CLASS,
        }
    }

    /// English name for people.
    pub fn label(self) -> String {
        match self {
            Level::MainFunction => "Main function".into(),
            Level::Page => "Page".into(),
            Level::Project => "Project".into(),
            Level::Structure(b) => format!("Structure identifier: {}", b.label()),
            Level::BusPort(n) => format!("Network / bus cable connection point (single-line) {n}"),
            Level::Connection(n) => format!("Connection at connection point {n}"),
            Level::Target(n) => format!("Target at connection point {n}"),
            Level::ConnectionSource => "Source".into(),
            Level::ConnectionTarget => "Target".into(),
            Level::Cable => "Cable".into(),
            Level::SuperiorDevice => "Superior device".into(),
            Level::SubordinateDevice(n) => format!("Subordinate device {n}"),
            Level::SubordinatePlacement3d(n) => format!("Subordinate 3D part placement {n}"),
            Level::DeviceGroup(0) => "Device group (further functions)".into(),
            Level::DeviceGroup(n) => format!("Device group: further function {n}"),
            Level::Representation(r) => format!("Representation: {}", r.label()),
            Level::Planning(l) => l.label(),
        }
    }

    /// The level one index lower, of the levels offered as far as an object has them.
    pub fn previous(self) -> Option<Level> {
        match self {
            Level::SubordinateDevice(n) if n > 1 => Some(Level::SubordinateDevice(n - 1)),
            Level::SubordinatePlacement3d(n) if n > 1 => Some(Level::SubordinatePlacement3d(n - 1)),
            Level::DeviceGroup(n) if n > 0 => Some(Level::DeviceGroup(n - 1)),
            Level::Planning(l) => l.previous().map(Level::Planning),
            _ => None,
        }
    }

    /// The objects this level reaches from `o`: one, except for the whole device group
    /// (FUN-021).
    fn reach_all<'a>(self, ctx: &Context<'a>, o: &'a Object) -> Vec<&'a Object> {
        match self {
            Level::DeviceGroup(0) => further_functions(ctx.doc, o),
            l => l.reach(ctx, o).into_iter().collect(),
        }
    }

    /// The object this level reaches from `o`, the first of several; `None` when there is
    /// none (an unplaced function's page), which reads as empty.
    pub fn reach<'a>(self, ctx: &Context<'a>, o: &'a Object) -> Option<&'a Object> {
        let doc = ctx.doc;
        match self {
            Level::Planning(l) => l.reach(doc, o),
            Level::MainFunction => {
                if o.class != crate::function::CLASS {
                    return None;
                }
                crate::function::device_of(doc, o.id, &ctx.completion)
                    .into_iter()
                    .filter_map(|id| doc.get(id))
                    .find(|f| crate::function::Function(f).is_main())
            }
            // A connection lies on the pages it is drawn on: the first.
            Level::Page if o.class == crate::connection::CLASS => {
                crate::connection::ConnectionRef(o)
                    .pages()
                    .first()
                    .and_then(|p| doc.get(*p))
            }
            Level::Page => crate::find::page_of(doc, o).and_then(|p| doc.get(p)),
            Level::Project => doc.of_class(class::PROJECT).next(),
            Level::Structure(b) => {
                let value = o.text(b.key());
                if value.is_empty() {
                    return None;
                }
                crate::identifier_db::identifiers(doc, b)
                    .into_iter()
                    .find(|r| r.identifier() == value)
                    .and_then(|r| doc.get(r.id()))
            }
            Level::BusPort(n) => {
                if o.class != crate::function::CLASS {
                    return None;
                }
                crate::plc::single_line_bus_ports(doc, o, &ctx.completion)
                    .into_iter()
                    .nth(usize::from(n).checked_sub(1)?)
            }
            Level::Connection(n) | Level::Target(n) => {
                if o.class != crate::function::CLASS {
                    return None;
                }
                // Connection points count from 1, as their designations do.
                let end = crate::connection::End {
                    function: o.id,
                    point: usize::from(n),
                };
                let c = crate::connection::connections(doc)
                    .find(|c| c.source() == Some(end) || c.target() == Some(end))?;
                if matches!(self, Level::Connection(_)) {
                    return Some(c.0);
                }
                let other = if c.source() == Some(end) {
                    c.target()
                } else {
                    c.source()
                };
                doc.get(other?.function)
            }
            Level::ConnectionSource | Level::ConnectionTarget => {
                if o.class != crate::connection::CLASS {
                    return None;
                }
                let c = crate::connection::ConnectionRef(o);
                let end = if self == Level::ConnectionSource {
                    c.source()
                } else {
                    c.target()
                };
                doc.get(end?.function)
            }
            Level::Cable => {
                if o.class != crate::connection::CLASS {
                    return None;
                }
                crate::cable::cables(doc, &ctx.completion)
                    .into_iter()
                    .find(|x| x.connections.contains(&o.id))
                    .and_then(|x| x.main(doc))
                    .and_then(|m| doc.get(m))
            }
            Level::SuperiorDevice => {
                if o.class != crate::function::CLASS {
                    return None;
                }
                let sign = ctx.completion.syntax.sign(Block::Device);
                let mut blocks = crate::device_tag::blocks_of(o);
                let device = blocks.iter_mut().find(|(b, _)| *b == Block::Device)?;
                let (superior, _) = device.1.rsplit_once(sign)?;
                device.1 = superior.to_string();
                device_main(doc, &blocks)
            }
            Level::SubordinateDevice(n) => {
                if o.class != crate::function::CLASS {
                    return None;
                }
                let sign = ctx.completion.syntax.sign(Block::Device);
                let blocks = crate::device_tag::blocks_of(o);
                let device = |b: &[(Block, String)]| {
                    b.iter()
                        .find(|(k, _)| *k == Block::Device)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default()
                };
                let own = device(&blocks);
                if own.is_empty() {
                    return None;
                }
                let prefix = format!("{own}{sign}");
                // The devices one DT level below: same other blocks, the device's
                // designation followed by exactly one more part.
                let mut below: Vec<Vec<(Block, String)>> = doc
                    .of_class(crate::function::CLASS)
                    .map(crate::device_tag::blocks_of)
                    .filter(|b| {
                        b.iter()
                            .zip(&blocks)
                            .all(|(x, y)| x.0 == Block::Device || x == y)
                            && device(b)
                                .strip_prefix(&prefix)
                                .is_some_and(|rest| !rest.is_empty() && !rest.contains(sign))
                    })
                    .collect();
                below.sort_by_cached_key(|b| natural_key(&device(b)));
                below.dedup();
                device_main(doc, below.get(usize::from(n).checked_sub(1)?)?)
            }
            Level::SubordinatePlacement3d(n) => {
                if !crate::placement3d::is_item(o) {
                    return None;
                }
                crate::mounting_list::rows(doc, o)
                    .into_iter()
                    .nth(usize::from(n).checked_sub(1)?)
            }
            Level::DeviceGroup(n) => further_functions(doc, o)
                .into_iter()
                .nth(usize::from(n.max(1)) - 1),
            Level::Representation(r) => {
                if o.class != crate::function::CLASS {
                    return None;
                }
                crate::global::representations(doc, o, &ctx.completion)
                    .into_iter()
                    .find(|f| f.id != o.id && crate::function::Function(f).representation() == r)
            }
        }
    }
}

/// The other functions of the device group function `o` is in (FUN-021), the group's main
/// function first; none outside a group.
fn further_functions<'a>(doc: &'a crate::object::Document, o: &Object) -> Vec<&'a Object> {
    crate::groups::device_group_of(doc, o.id)
        .map(|g| crate::groups::device_group_functions(doc, g))
        .unwrap_or_default()
        .into_iter()
        .filter(|id| *id != o.id)
        .filter_map(|id| doc.get(id))
        .collect()
}

/// The main function of the device with `blocks`; its first function when it has none.
fn device_main<'a>(
    doc: &'a crate::object::Document,
    blocks: &[(Block, String)],
) -> Option<&'a Object> {
    let functions: Vec<&Object> = doc
        .of_class(crate::function::CLASS)
        .filter(|f| crate::device_tag::blocks_of(f) == blocks)
        .collect();
    functions
        .iter()
        .find(|f| crate::function::Function(f).is_main())
        .or(functions.first())
        .copied()
}

/// Orders designations by their letters, then their number (`K2` before `K10`).
fn natural_key(s: &str) -> (String, u64, String) {
    let digits = s.len() - s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (head, tail) = s.split_at(s.len() - digits);
    (head.to_string(), tail.parse().unwrap_or(0), s.to_string())
}

impl From<Level> for String {
    fn from(l: Level) -> String {
        match l {
            Level::MainFunction => "main_function".into(),
            Level::Page => "page".into(),
            Level::Project => "project".into(),
            Level::Structure(b) => format!("structure:{}", b.key()),
            Level::BusPort(n) => format!("bus_port:{n}"),
            Level::Connection(n) => format!("connection:{n}"),
            Level::Target(n) => format!("target:{n}"),
            Level::ConnectionSource => "connection_source".into(),
            Level::ConnectionTarget => "connection_target".into(),
            Level::Cable => "cable".into(),
            Level::SuperiorDevice => "superior_device".into(),
            Level::SubordinateDevice(n) => format!("subordinate_device:{n}"),
            Level::SubordinatePlacement3d(n) => format!("subordinate_placement3d:{n}"),
            Level::DeviceGroup(n) => format!("device_group:{n}"),
            Level::Representation(r) => format!("representation:{}", r.code()),
            Level::Planning(l) => l.into(),
        }
    }
}

impl TryFrom<String> for Level {
    type Error = String;

    fn try_from(s: String) -> Result<Level, String> {
        match s.as_str() {
            "main_function" => Ok(Level::MainFunction),
            "page" => Ok(Level::Page),
            "project" => Ok(Level::Project),
            "connection_source" => Ok(Level::ConnectionSource),
            "connection_target" => Ok(Level::ConnectionTarget),
            "cable" => Ok(Level::Cable),
            "superior_device" => Ok(Level::SuperiorDevice),
            other if PlanningLevel::try_from(other).is_ok() => PlanningLevel::try_from(other)
                .map(Level::Planning)
                .map_err(|()| s),
            other => other
                .strip_prefix("structure:")
                .and_then(Block::from_key)
                .map(Level::Structure)
                .or_else(|| {
                    other
                        .strip_prefix("bus_port:")
                        .and_then(|n| n.parse().ok())
                        .filter(|n| (1..=crate::plc::BLOCK_BUS_PORTS).contains(n))
                        .map(Level::BusPort)
                })
                .or_else(|| {
                    let n = |p: &str| {
                        other
                            .strip_prefix(p)
                            .and_then(|n| n.parse::<u8>().ok())
                            .filter(|n| (1..=CONNECTION_LEVELS).contains(n))
                    };
                    n("connection:")
                        .map(Level::Connection)
                        .or_else(|| n("target:").map(Level::Target))
                })
                .or_else(|| {
                    other
                        .strip_prefix("subordinate_device:")
                        .and_then(|n| n.parse().ok())
                        .filter(|n| (1..=SUBORDINATE_LEVELS).contains(n))
                        .map(Level::SubordinateDevice)
                })
                .or_else(|| {
                    other
                        .strip_prefix("subordinate_placement3d:")
                        .and_then(|n| n.parse().ok())
                        .filter(|n| (1..=SUBORDINATE_LEVELS).contains(n))
                        .map(Level::SubordinatePlacement3d)
                })
                .or_else(|| {
                    other
                        .strip_prefix("device_group:")
                        .and_then(|n| n.parse().ok())
                        .filter(|n| *n <= SUBORDINATE_LEVELS)
                        .map(Level::DeviceGroup)
                })
                .or_else(|| {
                    other
                        .strip_prefix("representation:")
                        .and_then(|c| c.parse().ok())
                        .and_then(crate::function::Representation::from_code)
                        .map(Level::Representation)
                })
                .ok_or_else(|| format!("unknown level {other}")),
        }
    }
}

/// When a property element is left out (EDT-052).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hide {
    #[default]
    Never,
    /// Its value is empty, or its object is not found.
    Empty,
    /// Its value matches the pattern (`*`, `?`, `#` and `[…]` as in Find).
    HasValue,
    /// Its value does not match the pattern.
    LacksValue,
    /// The property element before it is hidden.
    PreviousHidden,
    /// The property element before it is shown.
    PreviousShown,
}

/// The language a multilingual value is output in (EDT-052).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// One language, the one shown (falling back to the source language).
    #[default]
    Variable,
    /// Every displayed language, one per line.
    AllDisplayed,
    /// Displayed language n (1…5).
    Displayed(u8),
    /// No language: a multilingual value outputs nothing.
    Neutral,
    /// This language exactly.
    Specific(String),
    /// The project's source language.
    Source,
}

/// Which replacement text table a property element uses (EDT-049).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableChoice {
    #[default]
    None,
    /// The format's own table.
    Local,
    /// The project's table n (1…100).
    Project(u16),
}

/// One row of a replacement text table: a value and the text output for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replacement {
    pub value: String,
    pub text: String,
}

/// A replacement text table as the project stores it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    #[serde(default)]
    pub rows: Vec<Replacement>,
}

impl Table {
    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("a table serialises")
    }

    pub fn from_text(text: &str) -> Result<Table, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }
}

/// The options of a property element (EDT-052).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Shorter values are padded to this many characters; 0 leaves them as they are.
    pub min_digits: u8,
    pub filler: char,
    /// Pad on the left (`7` → `007`), else on the right.
    pub pad_left: bool,
    /// A structure identifier equal to the page's is left out (the document type never).
    pub compare_to_parent: bool,
    pub hide: Hide,
    /// The pattern of `HasValue` and `LacksValue`.
    pub hide_value: String,
    /// A hidden element takes the separator before it with it.
    pub hide_separator_before: bool,
    /// A hidden element takes the separator after it with it.
    pub hide_separator_after: bool,
    /// Yes/no values and values of a value list as their names in `text_language`, not as
    /// stored numbers.
    pub as_text: bool,
    pub text_language: String,
    pub table: TableChoice,
    pub language: Language,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            min_digits: 0,
            filler: '0',
            pad_left: true,
            compare_to_parent: false,
            hide: Hide::Never,
            hide_value: String::new(),
            hide_separator_before: false,
            hide_separator_after: false,
            as_text: false,
            text_language: "en".into(),
            table: TableChoice::None,
            language: Language::Variable,
        }
    }
}

impl BlockFormat {
    /// A format of property `key` of the formatted object alone.
    pub fn of_property(key: &str) -> BlockFormat {
        BlockFormat {
            elements: vec![Element::Property(PropertyElement {
                path: Vec::new(),
                key: key.into(),
                slot: 0,
                options: Options::default(),
            })],
            ..Default::default()
        }
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("a block format serialises")
    }

    pub fn from_text(text: &str) -> Result<BlockFormat, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// The format's result for object `o` (EDT-048): the elements in order, hidden ones and
    /// the separators they take with them left out. Separators show only between what is
    /// output, so a format of hidden properties outputs nothing.
    pub fn evaluate(&self, ctx: &Context<'_>, o: &Object) -> String {
        self.evaluate_with(ctx, o, &BTreeMap::new())
    }

    /// [`Self::evaluate`] for a form's placeholder (EDT-049): the form's replacement tables
    /// (by index, up to ten) take priority over the project's tables of the same index.
    pub fn evaluate_with(
        &self,
        ctx: &Context<'_>,
        o: &Object,
        form_tables: &BTreeMap<u16, Table>,
    ) -> String {
        if self
            .elements
            .iter()
            .any(|e| matches!(e, Element::Operator { .. }))
        {
            return self.calculated(ctx, o, form_tables);
        }
        enum Out {
            Text(String, bool),
            Separator(String),
        }
        let mut out: Vec<Out> = Vec::with_capacity(self.elements.len());
        let mut previous_hidden = false;
        for e in &self.elements {
            match e {
                Element::Separator { text } => out.push(Out::Separator(text.clone())),
                // Only a calculated format (returned above) holds operators.
                Element::Number { .. } | Element::Operator { .. } => {}
                Element::Property(p) => {
                    let (text, hidden) = self.property(ctx, o, p, previous_hidden, form_tables);
                    previous_hidden = hidden;
                    if hidden {
                        if p.options.hide_separator_before
                            && matches!(out.last(), Some(Out::Separator(_)))
                        {
                            out.pop();
                        }
                        out.push(Out::Text(String::new(), p.options.hide_separator_after));
                    } else {
                        out.push(Out::Text(text, false));
                    }
                }
            }
        }
        let mut s = String::new();
        let mut skip_separator = false;
        for o in out {
            match o {
                Out::Text(t, takes_next) => {
                    s.push_str(&t);
                    skip_separator = takes_next;
                }
                Out::Separator(t) => {
                    if !skip_separator {
                        s.push_str(&t);
                    }
                    skip_separator = false;
                }
            }
        }
        s
    }

    /// The properties the format reads for `o`, in order (MCP-007): the path it takes, the
    /// objects it reaches and what they give.
    pub fn sources(&self, ctx: &Context<'_>, o: &Object) -> Vec<Source> {
        let elements = self.elements.iter().filter_map(|e| match e {
            Element::Property(p) => Some(p),
            _ => None,
        });
        elements
            .map(|p| {
                let (text, hidden) = self.property(ctx, o, p, false, &BTreeMap::new());
                Source {
                    path: p.path.iter().map(|l| String::from(*l)).collect(),
                    objects: reached(ctx, o, &p.path).iter().map(|t| t.id).collect(),
                    key: p.key.clone(),
                    slot: p.slot,
                    text,
                    hidden,
                }
            })
            .collect()
    }

    /// This format with `slot` for the property elements naming none (TRM-016: a row's
    /// connection point).
    pub fn with_slot(&self, slot: u16) -> BlockFormat {
        let mut f = self.clone();
        for e in &mut f.elements {
            if let Element::Property(p) = e
                && p.slot == 0
            {
                p.slot = slot;
            }
        }
        f
    }

    /// A calculated format's result (MD-043): its properties and numbers are operands, its
    /// operators combine them, its separators are left out. Empty when it does not read as
    /// a calculation (an operand missing, a property that is no number, a division by 0).
    fn calculated(
        &self,
        ctx: &Context<'_>,
        o: &Object,
        form_tables: &BTreeMap<u16, Table>,
    ) -> String {
        let mut operands = Vec::new();
        let mut ops = Vec::new();
        for e in &self.elements {
            // Operands and operators alternate, an operand first and last.
            let wants_operand = operands.len() == ops.len();
            match e {
                Element::Separator { .. } => {}
                Element::Number { .. } | Element::Property(_) if !wants_operand => {
                    return String::new();
                }
                Element::Operator { .. } if wants_operand => return String::new(),
                Element::Number { value } => operands.push(Some(*value)),
                Element::Property(p) => {
                    let (text, _) = self.property(ctx, o, p, false, form_tables);
                    operands.push(leading_number(&text));
                }
                Element::Operator { op } => ops.push(*op),
            }
        }
        let Some(operands) = operands.into_iter().collect::<Option<Vec<f64>>>() else {
            return String::new();
        };
        calculate(&operands, &ops).map_or_else(String::new, |x| self.rounding.write(x))
    }

    /// One property element's text and whether it is hidden.
    fn property(
        &self,
        ctx: &Context<'_>,
        o: &Object,
        p: &PropertyElement,
        previous_hidden: bool,
        form_tables: &BTreeMap<u16, Table>,
    ) -> (String, bool) {
        let targets = reached(ctx, o, &p.path);
        let opts = &p.options;
        let raw = targets
            .iter()
            .filter_map(|t| {
                let v = crate::derived::value(ctx, t, &p.key, p.slot)?;
                Some(text_of(ctx, &v, &p.key, &t.class, opts))
            })
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let hidden = match opts.hide {
            Hide::Never => false,
            Hide::Empty => raw.is_empty(),
            Hide::HasValue => pattern(&opts.hide_value).matches(&raw),
            Hide::LacksValue => !pattern(&opts.hide_value).matches(&raw),
            Hide::PreviousHidden => previous_hidden,
            Hide::PreviousShown => !previous_hidden,
        } || (opts.compare_to_parent
            && targets
                .first()
                .is_some_and(|t| same_as_page(ctx, t, &p.key)));
        if hidden {
            return (String::new(), true);
        }
        let replaced = match opts.table {
            TableChoice::None => raw,
            TableChoice::Local => replace(&self.table, raw),
            TableChoice::Project(n) => match form_tables.get(&n) {
                Some(t) => replace(&t.rows, raw),
                None => replace(&project_table(ctx, n).rows, raw),
            },
        };
        (pad(&replaced, opts), false)
    }
}

/// The text of value `v` of property `key` of a `class` object, in the element's language.
fn text_of(ctx: &Context<'_>, v: &Value, key: &str, class: &str, opts: &Options) -> String {
    let d = &ctx.display;
    match v {
        Value::MlText(m) => {
            let one = |l: &Lang| m.get(l, &d.source).unwrap_or("").to_string();
            match &opts.language {
                Language::Variable | Language::Displayed(1) => one(&d.lang),
                Language::AllDisplayed => ctx
                    .displayed_languages()
                    .iter()
                    .map(&one)
                    .collect::<Vec<_>>()
                    .join("\n"),
                Language::Displayed(n) => ctx
                    .displayed_languages()
                    .get(usize::from(*n).saturating_sub(1))
                    .map(one)
                    .unwrap_or_default(),
                Language::Neutral => String::new(),
                Language::Specific(code) => {
                    m.get_exact(&Lang::new(code.as_str())).unwrap_or("").into()
                }
                Language::Source => m.get_exact(&d.source).unwrap_or("").into(),
            }
        }
        Value::Bool(b) if opts.as_text => {
            ctx.translate(&opts.text_language, if *b { "Yes" } else { "No" })
        }
        Value::Bool(b) => if *b { "1" } else { "0" }.into(),
        _ => {
            let choice = opts
                .as_text
                .then(|| ctx.registry.get(class, key))
                .flatten()
                .and_then(|def| match &def.editor {
                    crate::props::Editor::Choice(c) => {
                        c.iter().find(|(x, _)| x == v).map(|(_, name)| name.clone())
                    }
                    _ => None,
                });
            match choice {
                Some(name) => ctx.translate(&opts.text_language, &name),
                None => v.display(d),
            }
        }
    }
}

fn pattern(p: &str) -> crate::find::Pattern {
    crate::find::Pattern::new(p, false, true)
}

/// Whether structure identifier `key` of `o` equals its page's (EDT-052 "compare to parent
/// level"); the document type is always shown.
fn same_as_page(ctx: &Context<'_>, o: &Object, key: &str) -> bool {
    let Some(block) = Block::from_key(key) else {
        return false;
    };
    if block == Block::DocumentType || o.class != crate::function::CLASS {
        return false;
    }
    Level::Page
        .reach(ctx, o)
        .is_some_and(|page| page.text(key) == o.text(key))
}

fn replace(rows: &[Replacement], value: String) -> String {
    rows.iter()
        .find(|r| r.value == value)
        .map_or(value, |r| r.text.clone())
}

/// The project's replacement text table `n`; empty when it has none or it does not read.
pub fn project_table(ctx: &Context<'_>, n: u16) -> Table {
    ctx.doc
        .of_class(class::PROJECT)
        .next()
        .and_then(|p| p.props.get(REPLACEMENT_KEY, n))
        .and_then(Value::as_text)
        .and_then(|t| Table::from_text(t).ok())
        .unwrap_or_default()
}

fn pad(text: &str, opts: &Options) -> String {
    let len = text.chars().count();
    let n = usize::from(opts.min_digits);
    if len >= n {
        return text.to_string();
    }
    let fill: String = std::iter::repeat_n(opts.filler, n - len).collect();
    if opts.pad_left {
        fill + text
    } else {
        text.to_string() + &fill
    }
}

/// What one property element of a format reads (MCP-007).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// The navigation levels from the formatted object; none: the object itself.
    pub path: Vec<String>,
    /// The objects reached.
    pub objects: Vec<crate::object::ObjectId>,
    pub key: String,
    pub slot: u16,
    /// What it adds to the result; empty where hidden.
    pub text: String,
    pub hidden: bool,
}

/// The objects `path` leads to from `o`.
fn reached<'a>(ctx: &Context<'a>, o: &'a Object, path: &[Level]) -> Vec<&'a Object> {
    path.iter().fold(vec![o], |targets, level| {
        targets
            .into_iter()
            .flat_map(|t| level.reach_all(ctx, t))
            .collect()
    })
}

/// The project property holding the format every object like `o` takes when it has none
/// of its own (EDT-049): by page, or by the kind of function.
pub fn project_format_key(o: &Object) -> Option<&'static str> {
    use crate::function_definitions::ReportRole as R;
    match o.class.as_str() {
        class::PAGE => return Some("block_property_format_page"),
        c if c == crate::interruption::CLASS => {
            return Some("block_property_format_interruption_point");
        }
        c if c == crate::potential::CLASS => {
            return Some("block_property_format_potential_definition");
        }
        c if c == crate::connection::CLASS || c == crate::definition_point::CLASS => {
            return Some("block_property_format_connection");
        }
        c if c == crate::piping::CLASS => return Some("block_property_format_piping_definition"),
        // PRE-057: PCT loops and loop functions by their kind, other segments together.
        c if c == crate::segments::CLASS => {
            return Some(match o.text(crate::segments::DEFINITION_KEY) {
                d if d == crate::segments::Basic::PctLoop.builtin_name() => {
                    "block_property_format_pct_loop"
                }
                d if d == crate::segments::Basic::PctLoopFunction.builtin_name() => {
                    "block_property_format_pct_loop_function"
                }
                _ => "block_property_format_pre_planning",
            });
        }
        c if c == crate::function::CLASS => {}
        _ => return None,
    }
    let def = crate::function::Function(o).definition()?;
    Some(match def.report {
        R::Terminal => "block_property_format_terminal",
        R::TerminalStrip => "block_property_format_terminal_strip_definition",
        R::Pin => "block_property_format_pin",
        R::Plug => "block_property_format_plug_definition",
        R::PlcPoint => "block_property_format_plc_connection_point",
        R::PlcBox => "block_property_format_plc_box",
        R::Shield => "block_property_format_cable_shield",
        R::DeviceBox => "block_property_format_device_box",
        R::DeviceConnectionPoint => "block_property_format_device_connection_point",
        R::Busbar | R::BusbarConnectionPoint => "block_property_format_busbar",
        R::Connection => "block_property_format_connection",
        _ => match def.path[0].as_str() {
            "Mechanics" => "block_property_format_mechanical",
            "Fluid power" => "block_property_format_fluid_device",
            "Process engineering" => "block_property_format_process_engineering",
            _ => "block_property_format_general_devices",
        },
    })
}

/// The format properties `symbol` gives function `o` at insertion (EDT-049): its formats
/// for the indices `o` has none of.
pub fn from_symbol(symbol: &crate::symbol::Symbol, o: &Object) -> Vec<(u16, Value)> {
    symbol
        .block_formats
        .iter()
        .filter(|f| (1..=SLOTS).contains(&f.index) && o.props.get(FORMAT_KEY, f.index).is_none())
        .map(|f| (f.index, Value::Text(f.format.to_text())))
        .collect()
}

/// The format text that applies to block property `slot` of `o`: its own, else the
/// project's for its kind (EDT-049).
pub fn format_text<'a>(ctx: &Context<'a>, o: &'a Object, slot: u16) -> Option<&'a str> {
    if let Some(t) = o.props.get(FORMAT_KEY, slot).and_then(Value::as_text) {
        return Some(t);
    }
    let key = project_format_key(o)?;
    ctx.doc
        .of_class(class::PROJECT)
        .next()?
        .props
        .get(key, slot)
        .and_then(Value::as_text)
}

/// The indices of `o` that have a format, its own or the project's, ascending.
pub fn slots(ctx: &Context<'_>, o: &Object) -> Vec<u16> {
    let mut out: Vec<u16> = o
        .props
        .iter()
        .filter(|(k, _, _)| *k == FORMAT_KEY)
        .map(|(_, s, _)| s)
        .collect();
    if let Some(key) = project_format_key(o)
        && let Some(p) = ctx.doc.of_class(class::PROJECT).next()
    {
        out.extend(
            p.props
                .iter()
                .filter(|(k, _, _)| *k == key)
                .map(|(_, s, _)| s),
        );
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Block property `slot` of `o`: its format's result; `None` without a format. A format
/// that does not read, or nesting past the limit, gives an empty text.
pub fn value(ctx: &Context<'_>, o: &Object, slot: u16) -> Option<String> {
    let text = format_text(ctx, o, slot)?;
    let Some(_guard) = ctx.nest(MAX_DEPTH) else {
        return Some(String::new());
    };
    Some(
        BlockFormat::from_text(text)
            .map(|f| f.evaluate(ctx, o))
            .unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::derived::DT_FULL_KEY;
    use crate::object::{Document, ObjectId};
    use crate::settings::{Settings, SettingsRegistry};
    use crate::value::{DisplayFormat, MlText};

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
    const NO: &str = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_auxiliary_contact";
    const TERMINAL: &str = "electrical_engineering/terminals_and_plugs/terminal/terminals_2_connection_points/terminal_general_2_connection_points";

    /// A project with page `/1`: (doc, project, page).
    fn project() -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let page_id = page.id;
        doc.insert(page);
        (doc, root_id, page_id)
    }

    /// Function `def` with device identifier `dt` under `parent`.
    fn function(doc: &mut Document, parent: ObjectId, def: &str, dt: &str) -> ObjectId {
        let c = crate::device_tag::Completion::default();
        let tag = [(Block::Device, dt.to_string())];
        let (id, changes) = crate::function::create(doc, parent, def, &tag, &c).unwrap();
        for ch in changes {
            if let crate::command::Change::Insert(o) = ch {
                doc.insert(o);
            }
        }
        id
    }

    fn settings() -> Settings {
        Settings::new(SettingsRegistry::standard())
    }

    fn ctx<'a>(doc: &'a Document, s: &Settings) -> Context<'a> {
        Context::new(doc, s, DisplayFormat::from_settings(s, Lang::new("en")))
    }

    fn prop(path: &[Level], key: &str) -> Element {
        Element::Property(PropertyElement {
            path: path.to_vec(),
            key: key.into(),
            slot: 0,
            options: Options::default(),
        })
    }

    fn with(e: Element, f: impl FnOnce(&mut Options)) -> Element {
        match e {
            Element::Property(mut p) => {
                f(&mut p.options);
                Element::Property(p)
            }
            s => s,
        }
    }

    fn sep(text: &str) -> Element {
        Element::Separator { text: text.into() }
    }

    fn set(doc: &mut Document, id: ObjectId, key: &str, slot: u16, v: Value) {
        doc.get_mut(id).unwrap().props.insert_raw(key, slot, v);
    }

    #[test]
    fn calculated_formats_round_up_packaging_units() {
        // MD-043 acceptance: 7 items in packs of 5 make 2 packages (7/5 + 0.4999, 0 decimals).
        let (mut doc, _, page) = project();
        let s = settings();
        let num = |value: f64| Element::Number { value };
        let op = |op: Operator| Element::Operator { op };
        let packages = BlockFormat {
            elements: vec![
                prop(&[], "page_name"),
                sep(" "),
                op(Operator::Divide),
                num(5.0),
                op(Operator::Plus),
                num(0.4999),
            ],
            rounding: Rounding {
                decimals: 0,
                variable: false,
            },
            ..Default::default()
        };
        let eval =
            |doc: &Document, f: &BlockFormat| f.evaluate(&ctx(doc, &s), doc.get(page).unwrap());
        for (items, want) in [("7", "2"), ("5", "1"), ("10", "2"), ("", "0")] {
            set(&mut doc, page, "page_name", 0, Value::Text(items.into()));
            assert_eq!(eval(&doc, &packages), want, "{items} items");
        }
        // Times before plus; a value with a unit reads as its number; variable decimals.
        set(&mut doc, page, "page_name", 0, Value::Text("2,5 m".into()));
        let f = BlockFormat {
            elements: vec![
                num(1.0),
                op(Operator::Plus),
                prop(&[], "page_name"),
                op(Operator::Times),
                num(3.0),
            ],
            ..Default::default()
        };
        assert_eq!(eval(&doc, &f), "8.5");
        // What is no calculation gives nothing: a division by zero, an operator first, text.
        for elements in [
            vec![num(1.0), op(Operator::Divide), num(0.0)],
            vec![op(Operator::Minus), num(1.0)],
            vec![num(1.0), num(2.0), op(Operator::Plus)],
        ] {
            let f = BlockFormat {
                elements,
                ..Default::default()
            };
            assert_eq!(eval(&doc, &f), "");
        }
        set(&mut doc, page, "page_name", 0, Value::Text("A".into()));
        assert_eq!(eval(&doc, &packages), "");
        // The format round-trips through TOML.
        let toml = toml::to_string(&packages).unwrap();
        assert_eq!(toml::from_str::<BlockFormat>(&toml).unwrap(), packages);
    }

    fn format(doc: &mut Document, id: ObjectId, slot: u16, elements: Vec<Element>) {
        let f = BlockFormat {
            elements,
            ..BlockFormat::default()
        };
        set(doc, id, FORMAT_KEY, slot, Value::Text(f.to_text()));
    }

    fn block(doc: &Document, id: ObjectId, slot: u16) -> Option<String> {
        let s = settings();
        value(&ctx(doc, &s), doc.get(id).unwrap(), slot)
    }

    #[test]
    fn block_formats_reach_through_connections() {
        // EDT-048: objects linked by connections. A coil shows the DT of the terminal at
        // its first connection point; the connection shows its source and target.
        let (mut doc, _, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        let x1 = function(&mut doc, page, TERMINAL, "X1");
        let c = crate::unplaced::new_object(
            &doc,
            Some(crate::connection::End {
                function: k1,
                point: 1,
            }),
            Some(crate::connection::End {
                function: x1,
                point: 2,
            }),
            None,
            &Default::default(),
        )
        .unwrap();
        let c_id = c.id;
        doc.insert(c);
        let s = settings();
        let ctx = ctx(&doc, &s);
        let f = BlockFormat {
            elements: vec![prop(&[Level::Target(1)], DT_FULL_KEY)],
            ..Default::default()
        };
        assert_eq!(f.evaluate(&ctx, doc.get(k1).unwrap()), "-X1");
        let f = BlockFormat {
            elements: vec![prop(&[Level::Target(2)], DT_FULL_KEY)],
            ..Default::default()
        };
        assert_eq!(
            f.evaluate(&ctx, doc.get(k1).unwrap()),
            "",
            "nothing at point 2"
        );
        let f = BlockFormat {
            elements: vec![
                prop(&[Level::ConnectionSource], DT_FULL_KEY),
                sep(" > "),
                prop(&[Level::ConnectionTarget], DT_FULL_KEY),
            ],
            ..Default::default()
        };
        assert_eq!(f.evaluate(&ctx, doc.get(c_id).unwrap()), "-K1 > -X1");
        // The levels read back from their names.
        for l in [
            Level::Target(3),
            Level::Connection(1),
            Level::Cable,
            Level::SuperiorDevice,
            Level::SubordinateDevice(50),
            Level::SubordinatePlacement3d(7),
            Level::Representation(crate::function::Representation::SingleLine),
        ] {
            assert_eq!(Level::try_from(String::from(l)), Ok(l));
        }
        assert!(Level::from_class(crate::connection::CLASS).contains(&Level::Cable));
    }

    #[test]
    fn the_superior_device_is_the_dt_above() {
        // EDT-048: superior devices. -A1-K1 reaches -A1's main function.
        let (mut doc, _, page) = project();
        let a1 = function(&mut doc, page, COIL, "A1");
        let k1 = function(&mut doc, page, NO, "A1-K1");
        let s = settings();
        let ctx = ctx(&doc, &s);
        assert_eq!(
            Level::SuperiorDevice
                .reach(&ctx, doc.get(k1).unwrap())
                .map(|o| o.id),
            Some(a1)
        );
        assert!(
            Level::SuperiorDevice
                .reach(&ctx, doc.get(a1).unwrap())
                .is_none()
        );
    }

    #[test]
    fn a_device_groups_further_functions_are_read_together_or_one_by_one() {
        // FUN-021: the block format element "device group (further functions)".
        let (mut doc, _, page) = project();
        let ids: Vec<ObjectId> = ["K1", "K2", "K3"]
            .into_iter()
            .map(|dt| function(&mut doc, page, COIL, dt))
            .collect();
        let alone = function(&mut doc, page, COIL, "K4");
        let (_, changes) = crate::groups::device_group(&doc, page, &ids);
        crate::command::apply_raw(&mut doc, changes);
        let s = settings();
        let ctx = ctx(&doc, &s);
        let text = |n, id: ObjectId| {
            let f = BlockFormat {
                elements: vec![prop(&[Level::DeviceGroup(n)], DT_FULL_KEY)],
                ..Default::default()
            };
            f.evaluate(&ctx, doc.get(id).unwrap())
        };
        let all = text(0, ids[0]);
        assert_eq!(
            all.lines().collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from(["-K2", "-K3"])
        );
        assert_eq!(text(1, ids[0]), all.lines().next().unwrap());
        assert_eq!(text(2, ids[0]), all.lines().nth(1).unwrap());
        assert_eq!(text(3, ids[0]), "");
        assert_eq!(text(0, alone), "", "outside a group");
        for l in [Level::DeviceGroup(0), Level::DeviceGroup(50)] {
            assert_eq!(Level::try_from(String::from(l)), Ok(l));
        }
    }

    #[test]
    fn subordinate_devices_are_the_dts_below_in_order() {
        // EDT-051: main function of subordinate device, by index. -A1 reaches -A1-K2
        // before -A1-K10; -A1-K2-F1 lies two levels down and is not reached.
        let (mut doc, _, page) = project();
        let a1 = function(&mut doc, page, COIL, "A1");
        let k10 = function(&mut doc, page, COIL, "A1-K10");
        let k2 = function(&mut doc, page, COIL, "A1-K2");
        function(&mut doc, page, NO, "A1-K2");
        function(&mut doc, page, COIL, "A1-K2-F1");
        let s = settings();
        let ctx = ctx(&doc, &s);
        let reach = |n| {
            Level::SubordinateDevice(n)
                .reach(&ctx, doc.get(a1).unwrap())
                .map(|o| o.id)
        };
        assert_eq!(reach(1), Some(k2));
        assert_eq!(reach(2), Some(k10));
        assert_eq!(reach(3), None);
        assert_eq!(
            Level::SubordinateDevice(1)
                .reach(&ctx, doc.get(k2).unwrap())
                .map(|o| o.text(Block::Device.key()).to_string()),
            Some("A1-K2-F1".into())
        );
    }

    #[test]
    fn a_block_property_combines_dt_and_page_and_follows_changes() {
        // EDT-048 acceptance.
        let (mut doc, _, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        format(
            &mut doc,
            k1,
            1,
            vec![
                prop(&[], DT_FULL_KEY),
                sep(" / "),
                prop(&[Level::Page], crate::derived::PAGE_NAME_FULL_KEY),
            ],
        );
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("-K1 / /1"));
        set(
            &mut doc,
            k1,
            Block::Device.key(),
            0,
            Value::Text("K7".into()),
        );
        set(&mut doc, page, "page_name", 0, Value::Text("4".into()));
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("-K7 / /4"));
        // Without a format there is no block property.
        assert_eq!(block(&doc, k1, 2), None);
        // Placed elsewhere it reads through the same accessor.
        let s = settings();
        assert_eq!(
            crate::derived::value(&ctx(&doc, &s), doc.get(k1).unwrap(), VALUE_KEY, 1),
            Some(Value::Text("-K7 / /4".into()))
        );
        assert_eq!(
            crate::derived::slots(&ctx(&doc, &s), doc.get(k1).unwrap(), VALUE_KEY),
            [1]
        );
    }

    #[test]
    fn a_function_without_a_format_takes_the_projects_for_its_kind() {
        // EDT-049 acceptance: a terminal inherits the project's terminal format; its own
        // format wins; a coil is no terminal.
        let (mut doc, root, page) = project();
        let x1 = function(&mut doc, page, TERMINAL, "X1");
        let k1 = function(&mut doc, page, COIL, "K1");
        let terminal = BlockFormat {
            elements: vec![sep("T:"), prop(&[], DT_FULL_KEY)],
            ..BlockFormat::default()
        };
        set(
            &mut doc,
            root,
            "block_property_format_terminal",
            3,
            Value::Text(terminal.to_text()),
        );
        assert_eq!(block(&doc, x1, 3).as_deref(), Some("T:-X1"));
        assert_eq!(block(&doc, k1, 3), None);
        format(&mut doc, x1, 3, vec![sep("own")]);
        assert_eq!(block(&doc, x1, 3).as_deref(), Some("own"));
    }

    #[test]
    fn elements_are_output_in_their_order() {
        // EDT-050 acceptance: reordering elements changes the output order.
        let (mut doc, _, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        set(
            &mut doc,
            k1,
            "engraving_text",
            0,
            Value::MlText(MlText::single(Lang::new("en"), "Pump")),
        );
        let dt = prop(&[], DT_FULL_KEY);
        let text = prop(&[], "engraving_text");
        format(&mut doc, k1, 1, vec![dt.clone(), sep(" "), text.clone()]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("-K1 Pump"));
        format(&mut doc, k1, 1, vec![text, sep(" "), dt]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("Pump -K1"));
    }

    #[test]
    fn a_loops_block_property_combines_measurand_and_number() {
        // PRE-057 acceptance: measurand and number, three digits filled with 0: "T 001".
        let (mut doc, root, _) = project();
        let mut l = Object::new(crate::segments::CLASS);
        l.parent = Some(root);
        l.props.insert_raw(
            crate::segments::DEFINITION_KEY,
            0,
            Value::Text(crate::segments::Basic::PctLoop.builtin_name()),
        );
        l.props
            .insert_raw(crate::pct::MEASURAND_KEY, 0, Value::Text("T".into()));
        l.props
            .insert_raw(crate::pct::NUMBER_KEY, 0, Value::Text("1".into()));
        let id = l.id;
        doc.insert(l);
        let number = with(prop(&[], crate::pct::NUMBER_KEY), |o| {
            o.min_digits = 3;
            o.filler = '0';
            o.pad_left = true;
        });
        format(
            &mut doc,
            id,
            1,
            vec![prop(&[], crate::pct::MEASURAND_KEY), sep(" "), number],
        );
        assert_eq!(block(&doc, id, 1).as_deref(), Some("T 001"));
        // Loops take the project's PCT loop format when they have none of their own.
        assert_eq!(
            project_format_key(doc.get(id).unwrap()),
            Some("block_property_format_pct_loop")
        );
    }

    #[test]
    fn options_pad_hide_and_replace() {
        // EDT-052 acceptance: min digits 3, filler 0, padded left: 7 → 007.
        let (mut doc, root, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        set(&mut doc, k1, "level", 0, Value::Int(7));
        let level = prop(&[], "level");
        let padded = |left: bool| {
            with(level.clone(), move |o| {
                o.min_digits = 3;
                o.filler = '0';
                o.pad_left = left;
            })
        };
        format(&mut doc, k1, 1, vec![padded(true)]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("007"));
        format(&mut doc, k1, 1, vec![padded(false)]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("700"));
        // An empty property is hidden with the separator before it.
        let empty = with(prop(&[], "technical_characteristics"), |o| {
            o.hide = Hide::Empty;
            o.hide_separator_before = true;
        });
        format(
            &mut doc,
            k1,
            1,
            vec![prop(&[], DT_FULL_KEY), sep(", "), empty.clone()],
        );
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("-K1"));
        // Hidden with the separator after it.
        let first = with(prop(&[], "technical_characteristics"), |o| {
            o.hide = Hide::Empty;
            o.hide_separator_after = true;
        });
        format(
            &mut doc,
            k1,
            1,
            vec![first, sep(", "), prop(&[], DT_FULL_KEY)],
        );
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("-K1"));
        // Has and lacks a value, with placeholders; previous hidden or shown.
        let has = with(level.clone(), |o| {
            o.hide = Hide::HasValue;
            o.hide_value = "#".into();
        });
        let lacks = with(level.clone(), |o| {
            o.hide = Hide::LacksValue;
            o.hide_value = "7".into();
        });
        let after_hidden = with(prop(&[], DT_FULL_KEY), |o| o.hide = Hide::PreviousHidden);
        let after_shown = with(prop(&[], DT_FULL_KEY), |o| o.hide = Hide::PreviousShown);
        format(&mut doc, k1, 1, vec![has.clone(), after_hidden.clone()]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some(""));
        format(&mut doc, k1, 1, vec![lacks.clone(), after_shown.clone()]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("7"));
        format(&mut doc, k1, 1, vec![has, after_shown]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("-K1"));
        // Replacement texts: the local table, the project's table n.
        let table = |t: TableChoice| with(level.clone(), move |o| o.table = t);
        let f = BlockFormat {
            elements: vec![table(TableChoice::Local)],
            table: vec![Replacement {
                value: "7".into(),
                text: "seven".into(),
            }],
            comment: String::new(),
            rounding: Rounding::default(),
        };
        set(&mut doc, k1, FORMAT_KEY, 1, Value::Text(f.to_text()));
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("seven"));
        let project_table = Table {
            rows: vec![Replacement {
                value: "7".into(),
                text: "sieben".into(),
            }],
        };
        set(
            &mut doc,
            root,
            REPLACEMENT_KEY,
            2,
            Value::Text(project_table.to_text()),
        );
        format(&mut doc, k1, 1, vec![table(TableChoice::Project(2))]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("sieben"));
        format(&mut doc, k1, 1, vec![table(TableChoice::Project(3))]);
        assert_eq!(
            block(&doc, k1, 1).as_deref(),
            Some("7"),
            "no table: unchanged"
        );
    }

    #[test]
    fn yes_no_values_show_as_numbers_or_as_text() {
        let (mut doc, _, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        set(
            &mut doc,
            k1,
            crate::function::MAIN_KEY,
            0,
            Value::Bool(true),
        );
        let main = prop(&[], crate::function::MAIN_KEY);
        format(&mut doc, k1, 1, vec![main.clone()]);
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("1"));
        let as_text = with(main, |o| {
            o.as_text = true;
            o.text_language = "de".into();
        });
        format(&mut doc, k1, 1, vec![as_text]);
        assert_eq!(
            block(&doc, k1, 1).as_deref(),
            Some("Yes"),
            "no translator: English"
        );
        let s = settings();
        let t = |lang: &str, s: &str| format!("{lang}:{s}");
        let c = ctx(&doc, &s).with_translate(Box::new(t));
        assert_eq!(
            value(&c, doc.get(k1).unwrap(), 1).as_deref(),
            Some("de:Yes")
        );
    }

    #[test]
    fn line_breaks_separate_and_comments_never_show() {
        // EDT-053 acceptance: two line-break separators output a blank line.
        let (mut doc, _, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        let f = BlockFormat {
            elements: vec![sep("A"), sep("\n"), sep("\n"), sep("B")],
            table: Vec::new(),
            comment: "never output".into(),
            rounding: Rounding::default(),
        };
        set(&mut doc, k1, FORMAT_KEY, 1, Value::Text(f.to_text()));
        assert_eq!(block(&doc, k1, 1).as_deref(), Some("A\n\nB"));
    }

    #[test]
    fn a_plc_box_shows_its_single_line_bus_ports() {
        // PLC-002 acceptance: bus data entered at a single-line port shows in the box.
        let (mut doc, _, page) = project();
        let port = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_network_bus_cable/network_bus_cable_connection_general";
        let b = function(&mut doc, page, crate::plc::BOX_DEFINITION, "A1");
        let single = crate::function::Representation::SingleLine.code();
        for (plug, address) in [("X2", "192.168.0.2"), ("X1", "192.168.0.1")] {
            let p = function(&mut doc, page, port, "A1");
            set(
                &mut doc,
                p,
                crate::plc::PLUG_KEY,
                0,
                Value::Text(plug.into()),
            );
            set(
                &mut doc,
                p,
                crate::plc::BUS_ID_KEY,
                0,
                Value::Text(address.into()),
            );
            set(
                &mut doc,
                p,
                crate::function::REPRESENTATION_KEY,
                0,
                Value::Int(single),
            );
        }
        format(
            &mut doc,
            b,
            1,
            vec![
                prop(&[Level::BusPort(1)], crate::plc::BUS_ID_KEY),
                sep(" / "),
                prop(&[Level::BusPort(2)], crate::plc::BUS_ID_KEY),
                prop(&[Level::BusPort(3)], crate::plc::BUS_ID_KEY),
            ],
        );
        assert_eq!(
            block(&doc, b, 1).as_deref(),
            Some("192.168.0.1 / 192.168.0.2"),
            "by plug designation; a third port is empty"
        );
        assert_eq!(
            Level::try_from("bus_port:5".to_string()),
            Ok(Level::BusPort(5))
        );
        assert!(Level::try_from("bus_port:6".to_string()).is_err());
        assert_eq!(String::from(Level::BusPort(2)), "bus_port:2");
    }

    #[test]
    fn levels_reach_main_function_project_and_structure_identifiers() {
        let (mut doc, root, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        let contact = function(&mut doc, page, NO, "K1");
        set(
            &mut doc,
            k1,
            crate::function::MAIN_KEY,
            0,
            Value::Bool(true),
        );
        set(
            &mut doc,
            k1,
            "engraving_text",
            0,
            Value::MlText(MlText::single(Lang::new("en"), "Motor")),
        );
        set(
            &mut doc,
            root,
            "project_description",
            0,
            Value::MlText(MlText::single(Lang::new("en"), "Plant")),
        );
        // A structure identifier with a description, used by the contact and the page.
        let mut id = Object::new(crate::identifier_db::CLASS);
        id.parent = Some(root);
        id.props.insert_raw(
            crate::identifier_db::BLOCK_KEY,
            0,
            Value::Text(Block::LocationDesignation.key().into()),
        );
        id.props.insert_raw(
            crate::identifier_db::IDENTIFIER_KEY,
            0,
            Value::Text("ST1".into()),
        );
        id.props.insert_raw(
            crate::identifier_db::DESCRIPTION_KEY,
            0,
            Value::MlText(MlText::single(Lang::new("en"), "Cabinet")),
        );
        doc.insert(id);
        let location = Block::LocationDesignation.key();
        // Coil and contact form one device at ST1.
        set(&mut doc, contact, location, 0, Value::Text("ST1".into()));
        set(&mut doc, k1, location, 0, Value::Text("ST1".into()));
        format(
            &mut doc,
            contact,
            1,
            vec![
                prop(&[Level::MainFunction], "engraving_text"),
                sep("|"),
                prop(&[Level::Page, Level::Project], "project_description"),
                sep("|"),
                prop(
                    &[Level::Structure(Block::LocationDesignation)],
                    crate::identifier_db::DESCRIPTION_KEY,
                ),
            ],
        );
        assert_eq!(
            block(&doc, contact, 1).as_deref(),
            Some("Motor|Plant|Cabinet")
        );
        // Compare to the parent level: the location equal to the page's is left out.
        let loc = with(prop(&[], location), |o| o.compare_to_parent = true);
        format(&mut doc, contact, 1, vec![loc]);
        assert_eq!(block(&doc, contact, 1).as_deref(), Some("ST1"));
        set(&mut doc, page, location, 0, Value::Text("ST1".into()));
        assert_eq!(block(&doc, contact, 1).as_deref(), Some(""));
        // An unplaced function has no page: what is read there is empty.
        let unplaced = function(&mut doc, root, NO, "K2");
        format(
            &mut doc,
            unplaced,
            1,
            vec![sep("<"), prop(&[Level::Page], "page_name"), sep(">")],
        );
        assert_eq!(block(&doc, unplaced, 1).as_deref(), Some("<>"));
    }

    #[test]
    fn multilingual_values_follow_the_language_option() {
        let (mut doc, _, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        let mut m = MlText::single(Lang::new("en"), "Pump");
        m.set(Lang::new("de"), "Pumpe");
        set(&mut doc, k1, "engraving_text", 0, Value::MlText(m));
        let text = |l: Language| with(prop(&[], "engraving_text"), move |o| o.language = l);
        for (l, want) in [
            (Language::Variable, "Pump"),
            (Language::AllDisplayed, "Pump"),
            (Language::Displayed(1), "Pump"),
            (Language::Displayed(2), ""),
            (Language::Specific("de".into()), "Pumpe"),
            (Language::Specific("fr".into()), ""),
            (Language::Neutral, ""),
        ] {
            format(&mut doc, k1, 1, vec![text(l.clone())]);
            assert_eq!(block(&doc, k1, 1).as_deref(), Some(want), "{l:?}");
        }
    }

    #[test]
    fn nested_block_properties_are_evaluated_first_and_cycles_end() {
        let (mut doc, _, page) = project();
        let k1 = function(&mut doc, page, COIL, "K1");
        let nested = |slot: u16| {
            Element::Property(PropertyElement {
                path: Vec::new(),
                key: VALUE_KEY.into(),
                slot,
                options: Options::default(),
            })
        };
        format(&mut doc, k1, 1, vec![prop(&[], DT_FULL_KEY)]);
        format(&mut doc, k1, 2, vec![sep("["), nested(1), sep("]")]);
        assert_eq!(block(&doc, k1, 2).as_deref(), Some("[-K1]"));
        // A format using itself ends at the nesting limit instead of running away.
        format(&mut doc, k1, 3, vec![sep("x"), nested(3)]);
        let v = block(&doc, k1, 3).unwrap();
        assert!(v.chars().all(|c| c == 'x') && !v.is_empty(), "{v}");
    }

    #[test]
    fn formats_round_trip_through_their_text() {
        let f = BlockFormat {
            elements: vec![
                with(
                    prop(
                        &[Level::Page, Level::Structure(Block::FunctionDesignation)],
                        "structure_description",
                    ),
                    |o| {
                        o.min_digits = 2;
                        o.language = Language::Specific("de".into());
                        o.table = TableChoice::Project(4);
                        o.hide = Hide::HasValue;
                        o.hide_value = "A*".into();
                    },
                ),
                sep("\t\n "),
            ],
            table: vec![Replacement {
                value: "a".into(),
                text: "b".into(),
            }],
            comment: "note".into(),
            rounding: Rounding::default(),
        };
        assert_eq!(BlockFormat::from_text(&f.to_text()).unwrap(), f);
        assert!(BlockFormat::from_text("elements = 3").is_err());
    }

    #[test]
    fn a_rail_shows_the_part_number_of_the_terminal_on_it() {
        // NEWS-018 AC: the subordinate 3D part placement element.
        let (mut doc, root, _) = project();
        let rail = crate::placement3d::new_item(
            root,
            "Rail",
            "h",
            &seized_geom::model3d::Rigid::IDENTITY,
            COIL,
        );
        let rail_id = rail.id;
        doc.insert(rail);
        let terminal = crate::placement3d::new_item(
            rail_id,
            "X1",
            "h",
            &seized_geom::model3d::Rigid::IDENTITY,
            TERMINAL,
        );
        let t_id = terminal.id;
        doc.insert(terminal);
        for ch in crate::part_reference::new_references(
            t_id,
            &[crate::part_reference::Row::new("PXC.3209510", "")],
        )
        .unwrap()
        {
            if let crate::command::Change::Insert(o) = ch {
                doc.insert(o);
            }
        }
        let mut e = prop(
            &[Level::SubordinatePlacement3d(1)],
            crate::part_reference::FUNCTION_NUMBER_KEY,
        );
        if let Element::Property(p) = &mut e {
            p.slot = 1;
        }
        format(&mut doc, rail_id, 1, vec![e]);
        assert_eq!(block(&doc, rail_id, 1).as_deref(), Some("PXC.3209510"));
        // The second placement below the rail: none, so empty.
        format(
            &mut doc,
            rail_id,
            2,
            vec![prop(
                &[Level::SubordinatePlacement3d(2)],
                crate::part_reference::FUNCTION_NUMBER_KEY,
            )],
        );
        assert_eq!(block(&doc, rail_id, 2).unwrap_or_default(), "");
        assert!(
            Level::from_class(crate::function::CLASS).contains(&Level::SubordinatePlacement3d(50))
        );
    }
}
