//! PLC addresses (T4.24, ADR-0060; spec PLC-017…022, PLC-056…060): address formats built from
//! counters and separators, the PLC-specific settings schemes, and addressing PLC points and
//! cards with them.
//!
//! An address is an *identifier code* followed by its *format*: `I` + `[C<d,0,65535,0,G>].
//! [C<d,0,7,0,O>]` gives `I4.0`. Counters step from the rear; a counter past its end value
//! restarts at its start value and carries one into the counter before it. The first counter
//! has nothing to carry into and keeps counting.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::device_tag::Completion;
use crate::function::{self, Function};
use crate::numbering::{Scheme as Named, Schemes};
use crate::object::{Document, Object, ObjectId};
use crate::plc::{self, Kind};
use crate::value::Value;

/// The number system of a counter (PLC-056).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum System {
    Octal,
    #[default]
    Decimal,
    Hexadecimal,
}

impl System {
    fn letter(self) -> char {
        match self {
            System::Octal => 'o',
            System::Decimal => 'd',
            System::Hexadecimal => 'h',
        }
    }

    fn of(c: &str) -> Option<System> {
        match c {
            "o" => Some(System::Octal),
            "d" => Some(System::Decimal),
            "h" => Some(System::Hexadecimal),
            _ => None,
        }
    }

    pub fn radix(self) -> u32 {
        match self {
            System::Octal => 8,
            System::Decimal => 10,
            System::Hexadecimal => 16,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            System::Octal => "Octal",
            System::Decimal => "Decimal",
            System::Hexadecimal => "Hexadecimal",
        }
    }

    pub const ALL: [System; 3] = [System::Octal, System::Decimal, System::Hexadecimal];

    /// `v` written in this system, at least `digits` long.
    pub fn write(self, v: u64, digits: usize) -> String {
        let s = match self {
            System::Octal => format!("{v:o}"),
            System::Decimal => v.to_string(),
            System::Hexadecimal => format!("{v:x}"),
        };
        format!("{s:0>digits$}")
    }

    /// The number `s` written in this system.
    pub fn read(self, s: &str) -> Option<u64> {
        if s.is_empty() {
            return None;
        }
        u64::from_str_radix(s, self.radix()).ok()
    }
}

/// Where a counter takes its value for a card's first point (PLC-056, PLC-057).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Config {
    /// The dialog's start address.
    #[default]
    None,
    Station,
    Rack,
    Position,
    StartAddress,
    Channel,
    Cpu,
}

impl Config {
    pub const ALL: [Config; 7] = [
        Config::None,
        Config::Station,
        Config::Rack,
        Config::Position,
        Config::StartAddress,
        Config::Channel,
        Config::Cpu,
    ];

    fn letter(self) -> char {
        match self {
            Config::None => 'O',
            Config::Station => 'N',
            Config::Rack => 'R',
            Config::Position => 'M',
            Config::StartAddress => 'G',
            Config::Channel => 'K',
            Config::Cpu => 'C',
        }
    }

    fn of(c: &str) -> Option<Config> {
        Config::ALL
            .into_iter()
            .find(|x| x.letter().to_string() == c)
    }

    pub fn label(self) -> &'static str {
        match self {
            Config::None => "None",
            Config::Station => "PLC station ID",
            Config::Rack => "PLC card is placed on rack ID",
            Config::Position => "Position (slot / module)",
            Config::StartAddress => "Start address of PLC card",
            Config::Channel => "Channel designation (automatic)",
            Config::Cpu => "CPU name",
        }
    }

    /// The configuration value of point `o` of card `card`, as text (PLC-057).
    fn value(self, doc: &Document, o: &Object, card: Option<&Object>, c: &Completion) -> String {
        let of_card = |k: &str| card.map_or(String::new(), |b| b.text(k).to_string());
        match self {
            Config::None => String::new(),
            Config::Station => of_card(plc::STATION_KEY),
            Config::Rack => card.map_or(String::new(), |b| {
                let on = b.text(plc::ON_RACK_KEY);
                if on.is_empty() {
                    b.text(plc::RACK_KEY).to_string()
                } else {
                    on.to_string()
                }
            }),
            Config::Position => of_card(plc::POSITION_KEY),
            Config::StartAddress => {
                let output = plc::kind(o).is_some_and(|k| !k.is_input());
                // PLC-023: a point of a subdevice counts from that subdevice's start address.
                if let Some(start) = card.and_then(|b| plc::subdevice_start(b, o, output)) {
                    return start;
                }
                // Outputs of a mixed card count from its second start address (PLC-035).
                let second = card.map_or("", |b| b.text(plc::START_ADDRESS_2_KEY));
                if output && !second.is_empty() {
                    second.to_string()
                } else {
                    of_card(plc::START_ADDRESS_KEY)
                }
            }
            Config::Channel => plc::channel_designation(doc, o, c),
            Config::Cpu => plc::cpu(doc, o, c).unwrap_or_default(),
        }
    }
}

/// A counter of an address format (PLC-056).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counter {
    pub system: System,
    pub start: u64,
    pub end: u64,
    /// Written at least this long, zero-padded; 0 for no padding.
    pub digits: u8,
    pub config: Config,
}

impl Default for Counter {
    fn default() -> Self {
        Counter {
            system: System::Decimal,
            start: 0,
            end: 7,
            digits: 0,
            config: Config::None,
        }
    }
}

impl Counter {
    /// Why the counter is refused (PLC-057): its end value must lie past its start value.
    pub fn error(&self) -> Option<String> {
        (self.end <= self.start)
            .then(|| "The end value must be greater than the start value".into())
    }

    fn notation(&self) -> String {
        format!(
            "[C<{},{},{},{},{}>]",
            self.system.letter(),
            self.system.write(self.start, 0),
            self.system.write(self.end, 0),
            self.digits,
            self.config.letter()
        )
    }
}

/// An element of an address format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Element {
    Counter(Counter),
    Separator(String),
}

/// An address format: counters and separators (PLC-056), written in the notation
/// `[C<d,1,127,0,G>].[C<o,0,7,0,O>]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Format(pub Vec<Element>);

impl Serialize for Format {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_text())
    }
}

impl<'de> Deserialize<'de> for Format {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let t = String::deserialize(d)?;
        Format::parse(&t).map_err(serde::de::Error::custom)
    }
}

impl Format {
    /// The format written as `text` (PLC-056 notation).
    pub fn parse(text: &str) -> Result<Format, String> {
        let mut out = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            match rest.find("[C<") {
                Some(0) => {
                    let end = rest
                        .find(">]")
                        .ok_or_else(|| format!("Unclosed counter in {text}"))?;
                    let parts: Vec<&str> = rest[3..end].split(',').map(str::trim).collect();
                    let [s, a, b, d, c] = parts[..] else {
                        return Err(format!("A counter needs five values: {}", &rest[..end + 2]));
                    };
                    let system =
                        System::of(s).ok_or_else(|| format!("Unknown number system {s}"))?;
                    let counter = Counter {
                        system,
                        start: system
                            .read(a)
                            .ok_or_else(|| format!("{a} is not a {} number", system.label()))?,
                        end: system
                            .read(b)
                            .ok_or_else(|| format!("{b} is not a {} number", system.label()))?,
                        digits: d
                            .parse()
                            .map_err(|_| format!("{d} is not a number of digits"))?,
                        config: Config::of(c)
                            .ok_or_else(|| format!("Unknown configuration value {c}"))?,
                    };
                    if let Some(e) = counter.error() {
                        return Err(e);
                    }
                    out.push(Element::Counter(counter));
                    rest = &rest[end + 2..];
                }
                Some(k) => {
                    out.push(Element::Separator(rest[..k].to_string()));
                    rest = &rest[k..];
                }
                None => {
                    out.push(Element::Separator(rest.to_string()));
                    rest = "";
                }
            }
        }
        // EDT-053: an address is one line; no line break and no tabulator in its separators.
        for e in &out {
            if let Element::Separator(t) = e {
                if t.contains(['\n', '\r']) {
                    return Err("A PLC address format cannot contain a line break".into());
                }
                if t.contains('\t') {
                    return Err("A PLC address format cannot contain a tabulator".into());
                }
            }
        }
        Ok(Format(out))
    }

    pub fn to_text(&self) -> String {
        self.0
            .iter()
            .map(|e| match e {
                Element::Counter(c) => c.notation(),
                Element::Separator(s) => s.clone(),
            })
            .collect()
    }

    pub fn counters(&self) -> Vec<&Counter> {
        self.0
            .iter()
            .filter_map(|e| match e {
                Element::Counter(c) => Some(c),
                Element::Separator(_) => None,
            })
            .collect()
    }

    /// The counters' start values.
    pub fn first(&self) -> Vec<u64> {
        self.counters().iter().map(|c| c.start).collect()
    }

    /// The address of counter values `v` with identifier `code`.
    pub fn render(&self, code: &str, v: &[u64]) -> String {
        let mut out = code.to_string();
        let mut k = 0;
        for e in &self.0 {
            match e {
                Element::Counter(c) => {
                    out.push_str(
                        &c.system
                            .write(v.get(k).copied().unwrap_or(c.start), c.digits.into()),
                    );
                    k += 1;
                }
                Element::Separator(s) => out.push_str(s),
            }
        }
        out
    }

    /// The counter values of address `text` written with identifier `code`; none when it does
    /// not follow the format.
    pub fn read(&self, code: &str, text: &str) -> Option<Vec<u64>> {
        let mut rest = text.strip_prefix(code)?;
        let mut out = Vec::new();
        let n = self.0.len();
        for (k, e) in self.0.iter().enumerate() {
            match e {
                Element::Separator(s) => rest = rest.strip_prefix(s.as_str())?,
                Element::Counter(c) => {
                    // A counter reads up to the next separator (or a fixed width).
                    let next_sep = self.0[k + 1..n].iter().find_map(|x| match x {
                        Element::Separator(s) => Some(s.as_str()),
                        Element::Counter(_) => None,
                    });
                    let take = match (next_sep, self.0.get(k + 1)) {
                        (_, Some(Element::Counter(_))) if c.digits > 0 => usize::from(c.digits),
                        (Some(s), _) => rest.find(s).unwrap_or(rest.len()),
                        (None, _) => rest.len(),
                    };
                    let (num, after) = rest.split_at(take.min(rest.len()));
                    out.push(c.system.read(num)?);
                    rest = after;
                }
            }
        }
        rest.is_empty().then_some(out)
    }

    /// `v` stepped by `increments` (one per counter, the missing leading ones 0): each counter
    /// from the rear takes its increment and the carry; one past its end restarts at its start
    /// and carries on. The first counter is not bounded.
    pub fn step(&self, v: &[u64], increments: &[u64]) -> Vec<u64> {
        let cs = self.counters();
        let n = cs.len();
        let pad = n.saturating_sub(increments.len());
        let inc = |k: usize| if k < pad { 0 } else { increments[k - pad] };
        let mut out: Vec<u64> = (0..n)
            .map(|k| v.get(k).copied().unwrap_or(cs[k].start))
            .collect();
        let mut carry = 0;
        for k in (0..n).rev() {
            out[k] += inc(k) + carry;
            carry = 0;
            if k > 0 {
                let c = cs[k];
                let span = c.end - c.start + 1;
                while out[k] > c.end {
                    out[k] -= span;
                    carry += 1;
                }
            }
        }
        out
    }

    /// `v` moved on to a new card (PLC-056, card-oriented addressing): the counter before the
    /// last one steps once and the counters after it restart; a single counter goes on.
    fn next_card(&self, v: &[u64]) -> Vec<u64> {
        let cs = self.counters();
        if cs.len() < 2 || v.iter().zip(&cs).skip(1).all(|(x, c)| *x == c.start) {
            return v.to_vec();
        }
        let mut inc = vec![0; cs.len()];
        inc[cs.len() - 2] = 1;
        let mut out = v.to_vec();
        for (k, c) in cs.iter().enumerate().skip(cs.len() - 1) {
            out[k] = c.start;
        }
        self.step(&out, &inc)
    }

    /// The position of the first counter taking its value from a configuration value.
    fn config_counter(&self) -> Option<(usize, Config)> {
        self.counters()
            .iter()
            .enumerate()
            .find(|(_, c)| c.config != Config::None)
            .map(|(k, c)| (k, c.config))
    }
}

/// The kinds of point addressing tells apart (PLC-059: type of signal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Io {
    DigitalInput,
    DigitalOutput,
    AnalogInput,
    AnalogOutput,
}

impl Io {
    pub const ALL: [Io; 4] = [
        Io::DigitalInput,
        Io::DigitalOutput,
        Io::AnalogInput,
        Io::AnalogOutput,
    ];

    pub fn of(k: Kind) -> Option<Io> {
        Some(match k {
            Kind::DigitalInput => Io::DigitalInput,
            Kind::DigitalOutput => Io::DigitalOutput,
            Kind::AnalogInput => Io::AnalogInput,
            Kind::AnalogOutput => Io::AnalogOutput,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Io::DigitalInput => "Digital input",
            Io::DigitalOutput => "Digital output",
            Io::AnalogInput => "Analog input",
            Io::AnalogOutput => "Analog output",
        }
    }

    pub fn is_input(self) -> bool {
        matches!(self, Io::DigitalInput | Io::AnalogInput)
    }

    pub fn is_digital(self) -> bool {
        matches!(self, Io::DigitalInput | Io::DigitalOutput)
    }
}

/// The addressing types (PLC-059).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Width {
    Bit,
    Byte,
    Word,
    DoubleWord,
    LongWord,
}

impl Width {
    pub const ALL: [Width; 5] = [
        Width::Bit,
        Width::Byte,
        Width::Word,
        Width::DoubleWord,
        Width::LongWord,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Width::Bit => "Bit",
            Width::Byte => "Byte (8 bit)",
            Width::Word => "Word (16 bit)",
            Width::DoubleWord => "Double word (32 bit)",
            Width::LongWord => "Long word (64 bit)",
        }
    }

    /// The addressing type of data type `t` (PLC-059: INT, DINT and LINT are WORD, DWORD and
    /// LWORD).
    pub fn of_data_type(t: &str) -> Option<Width> {
        Some(match t.trim().to_uppercase().as_str() {
            "BOOL" => Width::Bit,
            "BYTE" => Width::Byte,
            "WORD" | "INT" => Width::Word,
            "DWORD" | "DINT" | "REAL" => Width::DoubleWord,
            "LWORD" | "LINT" => Width::LongWord,
            _ => return None,
        })
    }
}

/// The data types offered (PLC-059).
pub const DATA_TYPES: [&str; 9] = [
    "BOOL", "BYTE", "WORD", "DWORD", "LWORD", "REAL", "INT", "DINT", "LINT",
];

/// One row of the Addresses tab (PLC-059).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressType {
    pub width: Width,
    pub io: Io,
    /// The identifier written before the address.
    pub code: String,
    pub data_type: String,
    /// One per counter of the format, the leading ones may be left out.
    pub increment: Vec<u64>,
}

/// The PLC-specific settings (PLC-058…060, PLC-062): a scheme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlcScheme {
    pub types: Vec<AddressType>,
    pub digital_input: Format,
    pub digital_output: Format,
    pub analog_input: Format,
    pub analog_output: Format,
    /// Inputs and outputs are one address space each; the identifier does not tell them apart
    /// (PLC-060).
    pub separate_ranges: bool,
    /// The Format of symbolic address tab (PLC-062).
    #[serde(default)]
    pub symbolic: crate::plc_symbolic::SymbolicFormat,
    /// The Format of assignment list tab (PLC-061).
    #[serde(default)]
    pub list: crate::plc_list_format::ListFormat,
}

/// The shipped scheme's name.
pub const DEFAULT_SCHEME: &str = "Default";
/// Project setting: the schemes (TOML).
pub const SCHEMES_SETTING: &str = "project.plc.schemes";
/// Project setting: the scheme of CPUs without their own (PLC-025).
pub const PROJECT_SCHEME_SETTING: &str = "project.plc.scheme";
/// The flag excluding a point from addressing (PLC-017).
pub const EXCLUDE_KEY: &str = "do_not_include_in_addressing";

impl Default for PlcScheme {
    /// Byte.bit addressing with I and Q, the byte starting at the card's start address; analog
    /// words by twos.
    fn default() -> Self {
        let digital = Format::parse("[C<d,0,65535,0,G>].[C<d,0,7,0,O>]").expect("valid");
        let analog = Format::parse("[C<d,0,65535,0,G>]").expect("valid");
        let row = |width, io, code: &str, data_type: &str, increment: &[u64]| AddressType {
            width,
            io,
            code: code.into(),
            data_type: data_type.into(),
            increment: increment.to_vec(),
        };
        PlcScheme {
            types: vec![
                row(Width::Bit, Io::DigitalInput, "I", "BOOL", &[0, 1]),
                row(Width::Bit, Io::DigitalOutput, "Q", "BOOL", &[0, 1]),
                row(Width::Byte, Io::DigitalInput, "IB", "BYTE", &[1]),
                row(Width::Byte, Io::DigitalOutput, "QB", "BYTE", &[1]),
                row(Width::Word, Io::AnalogInput, "IW", "WORD", &[2]),
                row(Width::Word, Io::AnalogOutput, "QW", "WORD", &[2]),
                row(Width::DoubleWord, Io::AnalogInput, "ID", "DWORD", &[4]),
                row(Width::DoubleWord, Io::AnalogOutput, "QD", "DWORD", &[4]),
            ],
            digital_input: digital.clone(),
            digital_output: digital,
            analog_input: analog.clone(),
            analog_output: analog,
            separate_ranges: false,
            symbolic: Default::default(),
            list: Default::default(),
        }
    }
}

impl PlcScheme {
    pub fn format(&self, io: Io) -> &Format {
        match io {
            Io::DigitalInput => &self.digital_input,
            Io::DigitalOutput => &self.digital_output,
            Io::AnalogInput => &self.analog_input,
            Io::AnalogOutput => &self.analog_output,
        }
    }

    pub fn format_mut(&mut self, io: Io) -> &mut Format {
        match io {
            Io::DigitalInput => &mut self.digital_input,
            Io::DigitalOutput => &mut self.digital_output,
            Io::AnalogInput => &mut self.analog_input,
            Io::AnalogOutput => &mut self.analog_output,
        }
    }

    /// Whether separate ranges may be chosen (PLC-060): the input and output formats agree.
    pub fn can_separate(&self) -> bool {
        self.digital_input == self.digital_output && self.analog_input == self.analog_output
    }

    /// The row addressing point `o` (PLC-059): its kind and the width of its data type, else
    /// bits for digital and words for analog points; the first row of its kind otherwise.
    pub fn row(&self, io: Io, data_type: &str) -> Option<&AddressType> {
        let width = Width::of_data_type(data_type).unwrap_or(if io.is_digital() {
            Width::Bit
        } else {
            Width::Word
        });
        self.types
            .iter()
            .find(|t| t.io == io && t.width == width)
            .or_else(|| self.types.iter().find(|t| t.io == io))
    }

    /// Why the scheme is refused: an increment past its counter's end, a format without a
    /// counter, separate ranges with different formats.
    pub fn error(&self) -> Option<String> {
        for io in Io::ALL {
            if self.format(io).counters().is_empty() {
                return Some(format!(
                    "The {} format has no counter",
                    io.label().to_lowercase()
                ));
            }
        }
        for t in &self.types {
            let cs = self.format(t.io).counters();
            let pad = cs.len().saturating_sub(t.increment.len());
            for (k, inc) in t.increment.iter().enumerate() {
                if let Some(c) = cs.get(k + pad)
                    && *inc > c.end
                {
                    return Some(format!(
                        "The increment {inc} of {} exceeds its counter's end value {}",
                        t.code, c.end
                    ));
                }
            }
        }
        if self.separate_ranges && !self.can_separate() {
            return Some("Separate address ranges need equal input and output formats".into());
        }
        self.list.error()
    }

    /// The part of `address` that is unique in a CPU (PLC-060): with separate ranges the
    /// address without its identifier, else the address.
    pub fn range_key(&self, address: &str) -> String {
        if !self.separate_ranges {
            return address.to_string();
        }
        let mut codes: Vec<&str> = self.types.iter().map(|t| t.code.as_str()).collect();
        codes.sort_by_key(|c| std::cmp::Reverse(c.len()));
        codes
            .into_iter()
            .find_map(|c| address.strip_prefix(c))
            .unwrap_or(address)
            .to_string()
    }
}

/// The project's schemes, the default among them unless redefined (PLC-058).
pub fn schemes(s: &crate::settings::Settings) -> Schemes<PlcScheme> {
    let mut v: Schemes<PlcScheme> = crate::numbering::read_schemes(&s.text(SCHEMES_SETTING));
    v.entry(DEFAULT_SCHEME.to_string()).or_insert(Named {
        description: "Byte and bit addresses with I and Q".into(),
        value: PlcScheme::default(),
    });
    v
}

/// The scheme of CPU box `cpu` (its PLC-specific settings), else the project's (PLC-017).
pub fn scheme_for(s: &crate::settings::Settings, cpu: Option<&Object>) -> (String, PlcScheme) {
    let all = schemes(s);
    let own = cpu
        .map(|b| b.text(plc::SCHEME_KEY).to_string())
        .unwrap_or_default();
    let project = s.text(PROJECT_SCHEME_SETTING);
    for name in [own, project, DEFAULT_SCHEME.to_string()] {
        if let Some(x) = all.get(&name) {
            return (name, x.value.clone());
        }
    }
    (DEFAULT_SCHEME.into(), PlcScheme::default())
}

/// The CPU box named `name` (a CPU's full name, PLC-001).
pub fn cpu_box<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(function::CLASS)
        .find(|o| plc::cpu_of_box(o).as_deref() == Some(name))
}

/// Whether point `o` is left out of addressing (PLC-017).
pub fn excluded(o: &Object) -> bool {
    matches!(o.get(EXCLUDE_KEY), Some(Value::Bool(true)))
}

/// How the points of a card are ordered for addressing (PLC-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// By their place on the pages.
    #[default]
    Graphical,
    ByChannel,
    /// Plug, then connection point designation.
    ByDesignation,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::Graphical, Sort::ByChannel, Sort::ByDesignation];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Graphical => "By graphical placement",
            Sort::ByChannel => "By channel designation",
            Sort::ByDesignation => "By connection point designation",
        }
    }
}

/// What the Address dialog asks for (PLC-019).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Request {
    /// Start addresses typed per kind, without identifier; none leaves that kind out.
    pub starts: BTreeMap<Io, String>,
    pub sort: Sort,
}

fn designation(o: &Object) -> &str {
    o.props
        .get(crate::symbol::POINT_DESIGNATION, 1)
        .and_then(Value::as_text)
        .unwrap_or("")
}

fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b))
}

/// The new addresses of `points` (PLC-017, PLC-019, PLC-056): per kind whose start is given,
/// card by card (cards by DT), the points of a card in the requested order, each identity
/// (ADR-0040: a point and its counterparts selected with it) once. Excluded points and those
/// that are no active I/O points are left out; deactivated points of a channel take its
/// address.
pub fn address(
    doc: &Document,
    c: &Completion,
    st: &crate::page::PageStructure,
    scheme: &PlcScheme,
    points: &[ObjectId],
    r: &Request,
) -> Result<Vec<(ObjectId, String)>, String> {
    let mut by_io: BTreeMap<Io, Vec<&Object>> = BTreeMap::new();
    for o in points.iter().filter_map(|id| doc.get(*id)) {
        if excluded(o) || !plc::is_active_io(o) {
            continue;
        }
        if let Some(io) = plc::kind(o).and_then(Io::of) {
            by_io.entry(io).or_default().push(o);
        }
    }
    let mut out = Vec::new();
    for (io, mut v) in by_io {
        let Some(start) = r.starts.get(&io) else {
            continue;
        };
        let format = scheme.format(io);
        // Card by card (each subdevice a card of its own, PLC-023), the points of each in the
        // order asked for.
        let card_dt = |o: &Object| match plc::subdevice_index(o) {
            0 => Function(o).device_key(c),
            k => format!("{}\u{1f}{k:02}", Function(o).device_key(c)),
        };
        crate::xref::graphic_order(doc, st, &mut v);
        match r.sort {
            Sort::Graphical => {}
            Sort::ByChannel => v.sort_by(|a, b| {
                natural(
                    &plc::channel_designation(doc, a, c),
                    &plc::channel_designation(doc, b, c),
                )
            }),
            Sort::ByDesignation => v.sort_by(|a, b| {
                natural(
                    &plc::plug_designation(doc, a),
                    &plc::plug_designation(doc, b),
                )
                .then_with(|| natural(designation(a), designation(b)))
            }),
        }
        v.sort_by(|a, b| natural(&card_dt(a), &card_dt(b)));
        let first_row = scheme
            .row(io, v.first().map_or("", |o| o.text(plc::DATA_TYPE_KEY)))
            .ok_or_else(|| format!("The scheme has no row for {}", io.label().to_lowercase()))?;
        let mut value = if start.trim().is_empty() {
            format.first()
        } else {
            format
                .read("", start.trim())
                .or_else(|| format.read(&first_row.code, start.trim()))
                .ok_or_else(|| {
                    format!(
                        "The start address {start} does not follow the {} format {}",
                        io.label().to_lowercase(),
                        format.to_text()
                    )
                })?
        };
        // PLC-056: the configuration value of each card, numeric for all of them or for none
        // (then the dialog's start, restarted per card).
        let config = format.config_counter();
        let cards: Vec<String> = {
            let mut seen = Vec::new();
            for o in &v {
                let k = card_dt(o);
                if !seen.contains(&k) {
                    seen.push(k);
                }
            }
            seen
        };
        let config_of = |o: &Object| -> Option<u64> {
            let (k, cfg) = config?;
            let cs = format.counters();
            let text = cfg.value(doc, o, plc::card(doc, o, c), c);
            cs[k].system.read(text.trim())
        };
        let consolidate = config.is_some()
            && cards.iter().all(|k| {
                v.iter()
                    .find(|o| card_dt(o) == *k)
                    .and_then(|o| config_of(o))
                    .is_some()
            });
        let mut done: HashMap<[String; 4], String> = HashMap::new();
        let mut last_card: Option<String> = None;
        let mut started = false;
        for o in v {
            let identity = plc::identity(doc, o, c);
            if let Some(a) = identity.as_ref().and_then(|i| done.get(i)) {
                out.push((o.id, a.clone()));
                continue;
            }
            let dt = card_dt(o);
            if last_card.as_ref() != Some(&dt) {
                if consolidate {
                    let (k, _) = config.expect("consolidating");
                    let cv = config_of(o).expect("checked");
                    if !started || cv > value[k] {
                        let cs = format.counters();
                        value[k] = cv;
                        for (j, c) in cs.iter().enumerate().skip(k + 1) {
                            value[j] = c.start;
                        }
                    }
                } else if started {
                    value = format.next_card(&value);
                }
                last_card = Some(dt);
            }
            let row = scheme
                .row(io, o.text(plc::DATA_TYPE_KEY))
                .unwrap_or(first_row);
            let a = format.render(&row.code, &value);
            if let Some(i) = identity {
                done.insert(i, a.clone());
            }
            out.push((o.id, a));
            value = format.step(&value, &row.increment);
            started = true;
        }
    }
    // PLC-008: the deactivated points of a channel take its new address.
    let given: HashMap<ObjectId, String> = out.iter().cloned().collect();
    for o in points.iter().filter_map(|id| doc.get(*id)) {
        if plc::is_deactivated(o)
            && !excluded(o)
            && let Some(ch) = plc::channel(doc, o, c)
            && let Some(a) = given.get(&ch.id)
        {
            out.push((o.id, a.clone()));
        }
    }
    Ok(out)
}

/// The addresses of `proposals` used more than once in their CPU (PLC-021): among the
/// proposals themselves and against the CPU's other active points (a point and its
/// counterparts count once).
pub fn duplicates(
    doc: &Document,
    c: &Completion,
    scheme: &PlcScheme,
    proposals: &[(ObjectId, String)],
) -> Vec<ObjectId> {
    let ids: Vec<ObjectId> = proposals.iter().map(|(id, _)| *id).collect();
    let mut used: HashMap<(String, String), Vec<Option<[String; 4]>>> = HashMap::new();
    let mut note = |o: &Object, a: &str| {
        let cpu = plc::cpu(doc, o, c).unwrap_or_default();
        let ident = plc::identity(doc, o, c);
        let e = used.entry((cpu, scheme.range_key(a))).or_default();
        if ident.is_none() || !e.contains(&ident) {
            e.push(ident);
        }
    };
    for o in doc.of_class(function::CLASS) {
        if ids.contains(&o.id) || !plc::is_active_io(o) || excluded(o) {
            continue;
        }
        let a = o.text(plc::ADDRESS_KEY);
        if !a.is_empty() {
            note(o, a);
        }
    }
    for (id, a) in proposals {
        if let Some(o) = doc.get(*id).filter(|o| plc::is_active_io(o)) {
            note(o, a);
        }
    }
    proposals
        .iter()
        .filter(|(id, a)| {
            doc.get(*id).is_some_and(|o| {
                plc::is_active_io(o)
                    && used
                        .get(&(plc::cpu(doc, o, c).unwrap_or_default(), scheme.range_key(a)))
                        .is_some_and(|v| v.len() > 1)
            })
        })
        .map(|(id, _)| *id)
        .collect()
}

/// The changes writing `proposals` as the points' addresses (PLC-019).
pub fn apply(doc: &Document, proposals: &[(ObjectId, String)]) -> Vec<crate::command::Change> {
    proposals
        .iter()
        .filter_map(|(id, a)| {
            let key = crate::plc_list::address_key(doc.get(*id)?);
            (doc.get(*id)?.text(key) != a).then(|| crate::command::Change::SetProp {
                id: *id,
                key: key.into(),
                slot: 0,
                value: (!a.is_empty()).then(|| Value::Text(a.clone())),
            })
        })
        .collect()
}

/// A card with its new start addresses for inputs and outputs (PLC-022).
pub type CardStart = (ObjectId, Option<u64>, Option<u64>);

/// The data length of card `o` in `key` in bits; 0 when it has none.
fn bits(o: &Object, key: &str) -> u64 {
    o.text(key).trim().parse().unwrap_or(0)
}

/// The start addresses of `cards` from their data lengths (PLC-022): in rack-oriented order,
/// the inputs counting from `inputs` and the outputs from `outputs`, in bytes; each card's
/// start is the previous card's start plus its length rounded up to whole bytes. A card with
/// both gets its outputs as its second start address. Cards without data length keep theirs.
pub fn card_starts(
    doc: &Document,
    c: &Completion,
    cards: &[ObjectId],
    inputs: u64,
    outputs: u64,
) -> Vec<CardStart> {
    let order: Vec<ObjectId> = plc::structure(doc, c)
        .into_iter()
        .flat_map(|s| s.racks)
        .flat_map(|r| r.cards)
        .filter(|id| cards.contains(id))
        .collect();
    let (mut i, mut q) = (inputs, outputs);
    let mut out = Vec::new();
    for id in order {
        let Some(o) = doc.get(id) else {
            continue;
        };
        let (li, lq) = (
            bits(o, plc::LENGTH_INPUTS_KEY),
            bits(o, plc::LENGTH_OUTPUTS_KEY),
        );
        let si = (li > 0).then(|| {
            let s = i;
            i += li.div_ceil(8);
            s
        });
        let sq = (lq > 0).then(|| {
            let s = q;
            q += lq.div_ceil(8);
            s
        });
        out.push((id, si, sq));
    }
    out
}

/// The changes writing card start addresses (PLC-022): inputs (or outputs of an output-only
/// card) as the start address, outputs of a mixed card as the second.
pub fn apply_starts(starts: &[CardStart]) -> Vec<crate::command::Change> {
    use crate::command::Change;
    let mut out = Vec::new();
    for (id, i, q) in starts {
        match (i, q) {
            (Some(i), Some(q)) => {
                out.push(Change::set(
                    *id,
                    plc::START_ADDRESS_KEY,
                    Value::Text(i.to_string()),
                ));
                out.push(Change::set(
                    *id,
                    plc::START_ADDRESS_2_KEY,
                    Value::Text(q.to_string()),
                ));
            }
            (Some(v), None) | (None, Some(v)) => {
                out.push(Change::set(
                    *id,
                    plc::START_ADDRESS_KEY,
                    Value::Text(v.to_string()),
                ));
            }
            (None, None) => {}
        }
    }
    out
}

/// The next free address for new point `o` (PLC-018: automatic addressing on insertion): the
/// address after the highest one its CPU (else the project) uses for its kind, else the
/// format's first; none for points that are no active I/O points.
pub fn next_free(doc: &Document, c: &Completion, scheme: &PlcScheme, o: &Object) -> Option<String> {
    let io = plc::kind(o).and_then(Io::of)?;
    if !plc::is_active_io(o) || excluded(o) {
        return None;
    }
    // The same point on another representation has its address already (ADR-0040).
    if let Some(a) = plc::counterparts(doc, o, c)
        .into_iter()
        .map(|x| x.text(plc::ADDRESS_KEY))
        .find(|a| !a.is_empty())
    {
        return Some(a.to_string());
    }
    let format = scheme.format(io);
    let row = scheme.row(io, o.text(plc::DATA_TYPE_KEY))?;
    let cpu = plc::cpu(doc, o, c);
    let mut best: Option<Vec<u64>> = None;
    for x in doc.of_class(function::CLASS) {
        if x.id == o.id || plc::kind(x).and_then(Io::of) != Some(io) {
            continue;
        }
        if plc::cpu(doc, x, c) != cpu {
            continue;
        }
        let Some(r) = scheme.row(io, x.text(plc::DATA_TYPE_KEY)) else {
            continue;
        };
        if let Some(v) = format.read(&r.code, x.text(plc::ADDRESS_KEY)) {
            let next = format.step(&v, &r.increment);
            if best.as_ref().is_none_or(|b| next > *b) {
                best = Some(next);
            }
        }
    }
    let v = best.unwrap_or_else(|| {
        // A card's start address as its first value.
        let mut v = format.first();
        if let Some((k, cfg)) = format.config_counter()
            && let Some(n) = format.counters()[k]
                .system
                .read(cfg.value(doc, o, plc::card(doc, o, c), c).trim())
        {
            v[k] = n;
        }
        v
    });
    Some(format.render(&row.code, &v))
}

/// The range checks of PLC-017: cards with a start address and a data length occupy
/// `start .. start + length` bytes, per direction; a point whose address byte (the counter
/// taking the card's start address) lies outside its card's range is reported, and so are two
/// cards of one CPU whose ranges overlap.
pub fn range_issues(
    doc: &Document,
    c: &Completion,
    s: &crate::settings::Settings,
) -> Vec<crate::check::Issue> {
    use crate::check::{Issue, numbers as n};
    let mut out = Vec::new();
    let cards: Vec<(&Object, Option<String>, Vec<plc::AddressRange>)> = plc::cards(doc, c)
        .into_values()
        .map(|b| (b, plc::cpu(doc, b, c), plc::address_ranges(b)))
        .collect();
    let name = |b: &Object| crate::device_tag::shown(doc, b, c);
    for (k, (a, cpu_a, ranges_a)) in cards.iter().enumerate() {
        for (b, cpu_b, ranges_b) in &cards[k..] {
            if cpu_a != cpu_b {
                continue;
            }
            // Within one card only its subdevices can be in each other's way (PLC-023): the
            // card's own range may well span theirs.
            let apart = |x: &plc::AddressRange, y: &plc::AddressRange| {
                a.id != b.id || (x.subdevice > 0 && y.subdevice > x.subdevice)
            };
            for input in [true, false] {
                let overlap = ranges_a.iter().any(|x| {
                    ranges_b.iter().any(|y| {
                        x.input == input
                            && y.input == input
                            && apart(x, y)
                            && x.start < y.end
                            && y.start < x.end
                    })
                });
                if overlap {
                    out.push(
                        Issue::new(
                            b.id,
                            if input {
                                n::PLC_INPUT_RANGES_OVERLAP
                            } else {
                                n::PLC_OUTPUT_RANGES_OVERLAP
                            },
                            [name(a), name(b)],
                        )
                        .with([a.id]),
                    );
                }
            }
        }
    }
    for o in doc.of_class(function::CLASS) {
        let Some(io) = plc::kind(o).and_then(Io::of) else {
            continue;
        };
        let a = o.text(plc::ADDRESS_KEY);
        let Some(card) = plc::card(doc, o, c) else {
            continue;
        };
        if a.is_empty() || excluded(o) {
            continue;
        }
        // PLC-023: a point of a subdevice with a start address of its own counts from there.
        let subdevice =
            plc::subdevice_start(card, o, !io.is_input()).map_or(0, |_| plc::subdevice_index(o));
        let ranges = plc::address_ranges(card);
        let Some(range) = ranges
            .iter()
            .find(|r| r.input == io.is_input() && r.subdevice == subdevice)
        else {
            continue;
        };
        let cpu = plc::cpu(doc, o, c).and_then(|n| cpu_box(doc, &n));
        let (_, scheme) = scheme_for(s, cpu);
        let format = scheme.format(io);
        let Some((k, Config::StartAddress)) = format.config_counter() else {
            continue;
        };
        let Some(row) = scheme.row(io, o.text(plc::DATA_TYPE_KEY)) else {
            continue;
        };
        if let Some(v) = format.read(&row.code, a)
            && !(range.start..range.end).contains(&v[k])
        {
            out.push(Issue::new(
                o.id,
                n::PLC_ADDRESS_OUTSIDE_CARD,
                [crate::device_tag::shown(doc, o, c), a.to_string()],
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, c, t};
    use seized_geom::pt;

    #[test]
    fn address_formats_take_no_line_break_or_tabulator() {
        // EDT-053: PLC formats have no line break, and no tabulator in address formats.
        assert!(Format::parse("[C<d,0,7,0,O>].[C<d,0,7,0,O>]").is_ok());
        let e = Format::parse("[C<d,0,7,0,O>]\n[C<d,0,7,0,O>]").unwrap_err();
        assert!(e.contains("line break"), "{e}");
        let e = Format::parse("[C<d,0,7,0,O>]\t[C<d,0,7,0,O>]").unwrap_err();
        assert!(e.contains("tabulator"), "{e}");
    }

    #[test]
    fn counters_step_from_the_rear_and_carry() {
        // PLC-056 acceptance.
        let f = Format::parse("[C<d,0,100,0,O>]//[C<h,1,f,3,O>].[C<d,1,8,2,O>]").unwrap();
        assert_eq!(
            f.to_text(),
            "[C<d,0,100,0,O>]//[C<h,1,f,3,O>].[C<d,1,8,2,O>]"
        );
        let mut v = f.first();
        let mut seen = Vec::new();
        for _ in 0..(8 * 15 * 102) {
            seen.push(f.render("E", &v));
            v = f.step(&v, &[1]);
        }
        assert_eq!(seen[0], "E0//001.01");
        assert_eq!(seen[7], "E0//001.08");
        assert_eq!(seen[8], "E0//002.01");
        assert_eq!(seen[8 * 15 - 1], "E0//00f.08");
        assert_eq!(seen[8 * 15], "E1//001.01");
        assert!(seen.contains(&"E100//00f.08".to_string()));
        let k = seen.iter().position(|s| s == "E100//00f.08").unwrap();
        assert_eq!(
            seen[k + 1],
            "E101//001.01",
            "the first counter is not bounded"
        );
        assert_eq!(f.read("E", "E100//00f.08"), Some(vec![100, 15, 8]));
        assert_eq!(f.read("E", "A1//001.01"), None);
    }

    #[test]
    fn a_counter_ending_before_it_starts_is_refused() {
        // PLC-057 acceptance.
        assert!(Format::parse("[C<d,8,1,0,O>]").is_err());
        assert!(
            Counter {
                start: 3,
                end: 3,
                ..Counter::default()
            }
            .error()
            .is_some()
        );
        assert!(
            Format::parse("[C<o,0,8,0,O>]").is_err(),
            "8 is no octal digit"
        );
    }

    fn card(p: &mut P, dt: &str, start: &str) -> ObjectId {
        p.add(
            plc::BOX_DEFINITION,
            dt,
            None,
            &[
                (function::MAIN_KEY, Value::Bool(true)),
                (plc::START_ADDRESS_KEY, t(start)),
            ],
        )
    }

    fn addresses(p: &P, points: &[ObjectId], start: &str, sort: Sort) -> Vec<String> {
        let r = Request {
            starts: [(Io::DigitalInput, start.to_string())].into(),
            sort,
        };
        let a = address(
            &p.s.doc,
            &c(),
            &crate::page::PageStructure::default(),
            &PlcScheme::default(),
            points,
            &r,
        )
        .unwrap();
        points
            .iter()
            .map(|id| {
                a.iter()
                    .find(|(x, _)| x == id)
                    .map(|(_, s)| s.clone())
                    .unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn cards_with_one_start_address_continue_each_other() {
        // PLC-056: three cards starting at 25 with four points each give 25.0–25.3, 25.4–25.7
        // and 26.0–26.3.
        let mut p = P::new(PageType::SchematicMultiLine);
        let mut points = Vec::new();
        for (k, dt) in ["A1", "A2", "A3"].iter().enumerate() {
            card(&mut p, dt, "25");
            for n in 0..4 {
                points.push(p.point(
                    DI,
                    dt,
                    pt(40.0 * k as f64, -20.0 * n as f64),
                    &(n + 1).to_string(),
                    &[],
                ));
            }
        }
        let a = addresses(&p, &points, "", Sort::ByDesignation);
        assert_eq!(
            a,
            [
                "I25.0", "I25.1", "I25.2", "I25.3", "I25.4", "I25.5", "I25.6", "I25.7", "I26.0",
                "I26.1", "I26.2", "I26.3"
            ]
        );
    }

    #[test]
    fn subdevices_address_their_points_from_their_own_start_addresses() {
        // PLC-023 AC: a card with two subdevices addresses each point from its own start
        // address by the point's subdevice index.
        let mut p = P::new(PageType::SchematicMultiLine);
        let a1 = card(&mut p, "A1", "0");
        let set = |id, key: &str, slot, v: &str| Change::SetProp {
            id,
            key: key.into(),
            slot,
            value: Some(t(v)),
        };
        p.s.commit(
            "sub",
            vec![
                set(a1, plc::SUBDEVICE_START_INPUTS_KEY, 1, "10"),
                set(a1, plc::SUBDEVICE_START_INPUTS_KEY, 2, "20"),
            ],
        )
        .unwrap();
        let mut points = Vec::new();
        for (n, sub) in [(1, 1), (2, 1), (3, 2), (4, 2)] {
            points.push(p.point(
                DI,
                "A1",
                pt(0.0, -20.0 * n as f64),
                &n.to_string(),
                &[(plc::SUBDEVICE_INDEX_KEY, Value::Int(sub))],
            ));
        }
        let a = addresses(&p, &points, "", Sort::ByDesignation);
        assert_eq!(a, ["I10.0", "I10.1", "I20.0", "I20.1"]);
    }

    #[test]
    fn without_configuration_values_each_card_restarts() {
        // PLC-056: the dialog's start, each card on the next byte.
        let mut p = P::new(PageType::SchematicMultiLine);
        let mut points = Vec::new();
        for (k, dt) in ["A1", "A2"].iter().enumerate() {
            for n in 0..2 {
                points.push(p.point(
                    DI,
                    dt,
                    pt(40.0 * k as f64, -20.0 * n as f64),
                    &(n + 1).to_string(),
                    &[],
                ));
            }
        }
        let a = addresses(&p, &points, "25.0", Sort::ByDesignation);
        assert_eq!(a, ["I25.0", "I25.1", "I26.0", "I26.1"]);
        // A start that does not follow the format is refused.
        let r = Request {
            starts: [(Io::DigitalInput, "x".to_string())].into(),
            sort: Sort::Graphical,
        };
        assert!(
            address(
                &p.s.doc,
                &c(),
                &crate::page::PageStructure::default(),
                &PlcScheme::default(),
                &points,
                &r
            )
            .is_err()
        );
    }

    #[test]
    fn addressing_by_channel_and_leaving_out_excluded_points() {
        // PLC-019 acceptance: by channel, ascending in channel order; PLC-017 acceptance: an
        // excluded point keeps its address.
        let mut p = P::new(PageType::SchematicMultiLine);
        let ch = |s: &str| (plc::CHANNEL_KEY, t(s));
        let b = p.point(DI, "A1", pt(0.0, 0.0), "1", &[ch("2")]);
        let a = p.point(DI, "A1", pt(40.0, 0.0), "2", &[ch("1")]);
        let kept = p.point(
            DI,
            "A1",
            pt(80.0, 0.0),
            "3",
            &[
                ch("0"),
                (plc::ADDRESS_KEY, t("I9.9")),
                (EXCLUDE_KEY, Value::Bool(true)),
            ],
        );
        let got = addresses(&p, &[a, b, kept], "0.0", Sort::ByChannel);
        assert_eq!(got, ["I0.0", "I0.1", ""]);
        assert_eq!(p.o(kept).text(plc::ADDRESS_KEY), "I9.9");
    }

    #[test]
    fn duplicates_and_separate_ranges() {
        // PLC-021 acceptance: a proposal already used elsewhere is marked; PLC-060 acceptance:
        // with separate ranges E001.0 is taken when A001.0 is.
        let mut p = P::new(PageType::SchematicMultiLine);
        let out = p.point(
            "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_do",
            "A1",
            pt(0.0, 0.0),
            "1",
            &[(plc::ADDRESS_KEY, t("A001.0"))],
        );
        let input = p.point(DI, "A1", pt(40.0, 0.0), "2", &[]);
        let mut s = PlcScheme::default();
        for row in &mut s.types {
            row.code = if row.io.is_input() {
                "E".into()
            } else {
                "A".into()
            };
        }
        let prop = vec![(input, "E001.0".to_string())];
        assert!(duplicates(&p.s.doc, &c(), &s, &prop).is_empty());
        s.separate_ranges = true;
        assert!(s.can_separate());
        assert_eq!(duplicates(&p.s.doc, &c(), &s, &prop), vec![input]);
        let _ = out;
    }

    #[test]
    fn card_start_addresses_follow_their_data_lengths() {
        // PLC-022 acceptance: three cards with 16-bit inputs from 0 start at 0, 2 and 4.
        let mut p = P::new(PageType::SchematicMultiLine);
        let cards: Vec<ObjectId> = ["A1", "A2", "A3"]
            .iter()
            .enumerate()
            .map(|(k, dt)| {
                p.add(
                    plc::BOX_DEFINITION,
                    dt,
                    None,
                    &[
                        (function::MAIN_KEY, Value::Bool(true)),
                        (plc::ON_RACK_KEY, t("0")),
                        (plc::POSITION_KEY, t(&(k + 1).to_string())),
                        (plc::LENGTH_INPUTS_KEY, t("16")),
                    ],
                )
            })
            .collect();
        let s = card_starts(&p.s.doc, &c(), &cards, 0, 0);
        let starts: Vec<Option<u64>> = s.iter().map(|(_, i, _)| *i).collect();
        assert_eq!(starts, [Some(0), Some(2), Some(4)]);
        p.s.commit("starts", apply_starts(&s)).unwrap();
        assert_eq!(p.o(cards[2]).text(plc::START_ADDRESS_KEY), "4");
        // New points of the last card continue there.
        let x = p.point(DI, "A3", pt(0.0, 0.0), "1", &[]);
        assert_eq!(
            next_free(&p.s.doc, &c(), &PlcScheme::default(), p.o(x)).as_deref(),
            Some("I4.0")
        );
        p.s.commit("a", vec![Change::set(x, plc::ADDRESS_KEY, t("I4.0"))])
            .unwrap();
        let y = p.point(DI, "A3", pt(0.0, 20.0), "2", &[]);
        assert_eq!(
            next_free(&p.s.doc, &c(), &PlcScheme::default(), p.o(y)).as_deref(),
            Some("I4.1")
        );
    }

    #[test]
    fn addresses_outside_their_card_and_overlapping_cards_are_reported() {
        // PLC-017: ranges from start address and data length.
        let mut p = P::new(PageType::SchematicMultiLine);
        let len = |n: &str| (plc::LENGTH_INPUTS_KEY, t(n));
        let main = (function::MAIN_KEY, Value::Bool(true));
        p.add(
            plc::BOX_DEFINITION,
            "A1",
            None,
            &[main.clone(), (plc::START_ADDRESS_KEY, t("0")), len("16")],
        );
        p.add(
            plc::BOX_DEFINITION,
            "A2",
            None,
            &[main.clone(), (plc::START_ADDRESS_KEY, t("2")), len("8")],
        );
        let s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        p.point(
            DI,
            "A1",
            pt(0.0, 0.0),
            "1",
            &[(plc::ADDRESS_KEY, t("I1.7"))],
        );
        assert!(range_issues(&p.s.doc, &c(), &s).is_empty());
        p.point(
            DI,
            "A1",
            pt(0.0, 20.0),
            "2",
            &[(plc::ADDRESS_KEY, t("I2.0"))],
        );
        let m = range_issues(&p.s.doc, &c(), &s);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].number, crate::check::numbers::PLC_ADDRESS_OUTSIDE_CARD);
        p.add(
            plc::BOX_DEFINITION,
            "A3",
            None,
            &[main, (plc::START_ADDRESS_KEY, t("1")), len("8")],
        );
        let m = range_issues(&p.s.doc, &c(), &s);
        assert!(
            m.iter()
                .any(|m| m.number == crate::check::numbers::PLC_INPUT_RANGES_OVERLAP),
            "{m:?}"
        );
    }

    #[test]
    fn schemes_check_increments_and_ranges() {
        let mut s = PlcScheme::default();
        assert!(s.error().is_none());
        s.types[0].increment = vec![0, 9];
        assert!(s.error().unwrap().contains("exceeds"));
        let s = PlcScheme {
            digital_output: Format::parse("[C<d,0,99,0,O>]").unwrap(),
            separate_ranges: true,
            ..PlcScheme::default()
        };
        assert!(!s.can_separate() && s.error().is_some());
        // Schemes round-trip through their stored text.
        let mut all: Schemes<PlcScheme> = Schemes::new();
        all.insert(
            "Mine".into(),
            Named {
                description: String::new(),
                value: PlcScheme::default(),
            },
        );
        let text = crate::numbering::write_schemes(&all);
        let back: Schemes<PlcScheme> = crate::numbering::read_schemes(&text);
        assert_eq!(back, all);
    }
}
