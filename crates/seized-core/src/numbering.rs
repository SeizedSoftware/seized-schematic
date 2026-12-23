//! The numbering-format engine (ADR-0038; spec NUM-021, NUM-024, NUM-028, NUM-029).
//!
//! A [`Format`] composes values such as device identifiers (`F(.4.)3`) from an identifier,
//! the page, column and row of a placement, separators and a counter, and reads them back
//! ([`Format::split`]) to find the next free counter among existing values. Online and
//! offline device numbering, connection, terminal, cable and PLC numbering all use it.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

/// One element of a format (NUM-024).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Element {
    Identifier,
    Page(Padding),
    Column(Padding),
    Row(Padding),
    Counter(Counter),
    Separator { text: String },
}

/// Minimum digits and the filler before shorter values (NUM-024: page 2 with 3 digits and
/// filler 0 is 002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Padding {
    pub digits: u8,
    pub filler: char,
}

impl Default for Padding {
    fn default() -> Self {
        Padding {
            digits: 0,
            filler: '0',
        }
    }
}

impl Padding {
    pub fn apply(&self, value: &str) -> String {
        let n = value.chars().count();
        let pad: String =
            std::iter::repeat_n(self.filler, usize::from(self.digits).saturating_sub(n)).collect();
        format!("{pad}{value}")
    }
}

/// A counter (NUM-024): its padding, start value and, alphanumeric, its alphabet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counter {
    #[serde(flatten)]
    pub padding: Padding,
    pub start: u64,
    /// Empty: decimal digits; else the counter counts in these characters (`A`…`Z`, then
    /// `AA`…).
    pub alphabet: String,
    /// Offline numbering (NUM-036): devices counted in graphical order by columns (left to
    /// right first), else by rows (top to bottom first).
    pub by_columns: bool,
    /// Offline numbering: the counter restarts at its start value on each page (a page
    /// counter).
    pub per_page: bool,
    /// Offline numbering: the counter restarts whenever the other parts change (a
    /// subcounter).
    pub subcounter: bool,
}

impl Default for Counter {
    fn default() -> Self {
        Counter {
            padding: Padding::default(),
            start: 1,
            alphabet: String::new(),
            by_columns: false,
            per_page: false,
            subcounter: false,
        }
    }
}

impl Counter {
    /// Counter value `n` as text, padded.
    pub fn text(&self, n: u64) -> String {
        let raw = if self.alphabet.is_empty() {
            n.to_string()
        } else {
            let chars: Vec<char> = self.alphabet.chars().collect();
            let k = chars.len() as u64;
            // Bijective: 1 is the first character, after the last come two (A…Z, AA, AB, …).
            let mut v = n.max(1);
            let mut s = Vec::new();
            while v > 0 {
                v -= 1;
                s.push(chars[(v % k) as usize]);
                v /= k;
            }
            s.into_iter().rev().collect()
        };
        self.padding.apply(&raw)
    }

    /// The value of counter text `t`, fillers ignored; none when `t` is no counter.
    pub fn value(&self, t: &str) -> Option<u64> {
        let t = t.trim_start_matches(self.padding.filler);
        let t = if t.is_empty() { "0" } else { t };
        if self.alphabet.is_empty() {
            return t.parse().ok();
        }
        let chars: Vec<char> = self.alphabet.chars().collect();
        let k = chars.len() as u64;
        t.chars().try_fold(0u64, |acc, c| {
            let d = chars.iter().position(|x| *x == c)? as u64 + 1;
            acc.checked_mul(k)?.checked_add(d)
        })
    }

    /// Whether `c` can be part of this counter's text.
    fn accepts(&self, c: char) -> bool {
        if self.alphabet.is_empty() {
            c.is_ascii_digit()
        } else {
            self.alphabet.contains(c) || c == self.padding.filler
        }
    }
}

/// A numbering format (NUM-021, NUM-024).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    pub elements: Vec<Element>,
    /// A prefix before the identifier is kept (NUM-024).
    #[serde(default)]
    pub keep_prefix: bool,
    /// Letters in a counter stay while its digits count (NUM-024).
    #[serde(default)]
    pub keep_letters: bool,
    /// Offline: the old counter stays whole, only the rest is renumbered (NUM-036).
    #[serde(default)]
    pub keep_counter: bool,
}

impl Default for Format {
    /// Identifier and counter: `K1`.
    fn default() -> Self {
        Format {
            elements: vec![Element::Identifier, Element::Counter(Counter::default())],
            keep_prefix: true,
            keep_letters: false,
            keep_counter: false,
        }
    }
}

/// What a value is composed of besides its counter.
#[derive(Debug, Clone, Copy, Default)]
pub struct Parts<'a> {
    pub identifier: &'a str,
    pub page: &'a str,
    pub column: &'a str,
    pub row: &'a str,
}

/// Characters that make the part between identifier and counter bracketed (NUM-021): a
/// period (a subordinate level), a minus and the structure signs.
const BRACKETING: [char; 6] = ['.', '-', '=', '+', '&', '#'];

impl Format {
    /// A designation format: a counter alone (`1`, `2`, …).
    pub fn designation() -> Format {
        Format {
            elements: vec![Element::Counter(Counter::default())],
            keep_prefix: false,
            keep_letters: false,
            keep_counter: false,
        }
    }

    /// NUM-021's rules for a designation format, which needs no identifier.
    pub fn check_designation(&self) -> Result<(), String> {
        let mut with = self.clone();
        with.elements.insert(0, Element::Identifier);
        with.check()
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("a format serialises")
    }

    pub fn from_text(text: &str) -> Result<Format, String> {
        let f: Format = toml::from_str(text).map_err(|e| e.to_string())?;
        f.check()?;
        Ok(f)
    }

    fn position(&self, pred: impl Fn(&Element) -> bool) -> Option<usize> {
        self.elements.iter().position(pred)
    }

    pub fn counter(&self) -> Option<&Counter> {
        self.elements.iter().find_map(|e| match e {
            Element::Counter(c) => Some(c),
            _ => None,
        })
    }

    /// The rules of NUM-021: an identifier; exactly one counter, last; separators only
    /// between identifier and counter; page, column and row there with minimum digits; no
    /// period inside an element's own text other than a separator.
    pub fn check(&self) -> Result<(), String> {
        let identifier = self
            .position(|e| matches!(e, Element::Identifier))
            .ok_or("A format needs an identifier")?;
        let counters = self
            .elements
            .iter()
            .filter(|e| matches!(e, Element::Counter(_)))
            .count();
        if counters > 1 {
            return Err("A format has one counter".into());
        }
        if counters == 1 && !matches!(self.elements.last(), Some(Element::Counter(_))) {
            return Err("The counter must be the last element".into());
        }
        let end = self.elements.len() - counters;
        for (k, e) in self.elements.iter().enumerate() {
            let between = k > identifier && k < end;
            match e {
                Element::Separator { text } if !between => {
                    return Err("Separators go between the identifier and the counter".into());
                }
                Element::Page(p) | Element::Column(p) | Element::Row(p)
                    if between && counters == 1 && p.digits == 0 =>
                {
                    return Err(
                        "Between the identifier and the counter page, column and row need a minimum number of digits"
                            .into(),
                    );
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The value for `parts` and counter `n` (NUM-021): the part between identifier and
    /// counter bracketed when a separator there is a period, a minus or a structure sign.
    /// Displayed DTs leave the brackets out when the project hides them (DEV-059).
    pub fn compose(&self, parts: &Parts<'_>, n: u64) -> String {
        let counter = self.counter().map(|c| c.text(n)).unwrap_or_default();
        format!("{}{counter}", self.fixed(parts))
    }

    /// The value for `parts` without its counter: what values of one series share.
    pub fn fixed(&self, parts: &Parts<'_>) -> String {
        let identifier = self
            .position(|e| matches!(e, Element::Identifier))
            .unwrap_or(0);
        let counter = self
            .position(|e| matches!(e, Element::Counter(_)))
            .unwrap_or(self.elements.len());
        let text = |e: &Element| match e {
            Element::Identifier => parts.identifier.to_string(),
            Element::Page(p) => p.apply(parts.page),
            Element::Column(p) => p.apply(parts.column),
            Element::Row(p) => p.apply(parts.row),
            Element::Counter(_) => String::new(),
            Element::Separator { text } => text.clone(),
        };
        let mut out = String::new();
        for e in &self.elements[..=identifier.min(self.elements.len().saturating_sub(1))] {
            out.push_str(&text(e));
        }
        let middle: String = self.elements[(identifier + 1).min(counter)..counter]
            .iter()
            .map(text)
            .collect();
        let bracketed = self.elements[(identifier + 1).min(counter)..counter]
            .iter()
            .any(|e| matches!(e, Element::Separator { text } if text.contains(BRACKETING)));
        if bracketed && !middle.is_empty() {
            out.push('(');
            out.push_str(&middle);
            out.push(')');
        } else {
            out.push_str(&middle);
        }
        out
    }

    /// `value` split into its fixed part and its counter: the trailing counter characters
    /// read back (NUM-021: the counter is last so it can be recognised). None without a
    /// counter in the format or the value. A value whose fixed part ends in digits (a page
    /// before a decimal counter) is ambiguous here; [`Format::next_counter`] knows the fixed
    /// part instead.
    pub fn split<'a>(&self, value: &'a str) -> Option<(&'a str, u64)> {
        let c = self.counter()?;
        let start = value
            .char_indices()
            .rev()
            .take_while(|(_, ch)| c.accepts(*ch))
            .last()
            .map(|(i, _)| i)?;
        // Leading fillers of a fixed-width counter belong to it.
        Some((&value[..start], c.value(&value[start..])?))
    }

    /// The counter for a new value with fixed part `fixed` among `existing` values (NUM-020,
    /// NUM-028, NUM-029): the highest counter of the same fixed part plus one, else the
    /// start value; not advanced, the highest itself.
    pub fn next_counter<'a>(
        &self,
        fixed: &str,
        existing: impl IntoIterator<Item = &'a str>,
        advance: bool,
    ) -> u64 {
        let Some(c) = self.counter() else {
            return 1;
        };
        let highest = existing
            .into_iter()
            .filter_map(|v| v.strip_prefix(fixed))
            .filter(|rest| !rest.is_empty() && rest.chars().all(|ch| c.accepts(ch)))
            .filter_map(|rest| c.value(rest))
            .max();
        let start = c.start;
        match (highest, advance) {
            (Some(h), true) => (h + 1).max(start),
            (Some(h), false) => h,
            (None, _) => start,
        }
    }

    /// The next free value for `parts` among `existing` (NUM-020).
    pub fn next_free<'a>(
        &self,
        parts: &Parts<'_>,
        existing: impl IntoIterator<Item = &'a str>,
        advance: bool,
    ) -> String {
        let fixed = self.fixed(parts);
        let n = self.next_counter(&fixed, existing, advance);
        self.compose(parts, n)
    }
}

/// A named numbering format scheme (NUM-023, NUM-036): a description and its content (the
/// device groups' formats online, one format offline).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scheme<T> {
    #[serde(default)]
    pub description: String,
    pub value: T,
}

/// A project's schemes of one kind, by name.
pub type Schemes<T> = std::collections::BTreeMap<String, Scheme<T>>;

/// The schemes stored as `text` (TOML); none when it does not read.
pub fn read_schemes<T: serde::de::DeserializeOwned>(text: &str) -> Schemes<T> {
    toml::from_str(text).unwrap_or_default()
}

pub fn write_schemes<T: Serialize>(schemes: &Schemes<T>) -> String {
    toml::to_string(schemes).expect("schemes serialise")
}

/// One scheme in an exchange file: its name with it.
#[derive(Serialize, Deserialize)]
struct Exported<T> {
    name: String,
    #[serde(default)]
    description: String,
    value: T,
}

/// Scheme `name` as an exchange file (NUM-023: export).
pub fn export_scheme<T: Serialize + Clone>(name: &str, s: &Scheme<T>) -> String {
    toml::to_string(&Exported {
        name: name.to_string(),
        description: s.description.clone(),
        value: s.value.clone(),
    })
    .expect("a scheme serialises")
}

/// A scheme read from an exchange file (NUM-023: import), with its name.
pub fn import_scheme<T: serde::de::DeserializeOwned>(
    text: &str,
) -> Result<(String, Scheme<T>), String> {
    let e: Exported<T> = toml::from_str(text).map_err(|e| e.to_string())?;
    if e.name.trim().is_empty() {
        return Err("The scheme has no name".into());
    }
    Ok((
        e.name,
        Scheme {
            description: e.description,
            value: e.value,
        },
    ))
}

/// The project's named online format schemes (TOML: name → description and the device
/// groups' formats).
pub const ONLINE_SCHEMES_SETTING: &str = "project.numbering.online.schemes";

/// An identifier set (NUM-031): function definition key → identifiers separated by ";", the
/// first the default. A definition without an entry takes its symbol's letters.
pub type IdentifierSet = std::collections::BTreeMap<String, String>;

/// The shipped set leaving every identifier to the symbols' letters: what projects use until
/// they choose another set.
pub const LEGACY_IDENTIFIER_SET: &str = "Legacy";

/// The shipped identifier sets per standard (NUM-031), read-only: per function definition
/// category the class letters the standard gives. Categories a standard has no letters for
/// keep their symbols' letters. Built once: completing a device tag reads them.
pub fn shipped_identifier_sets() -> &'static Schemes<IdentifierSet> {
    static SETS: LazyLock<Schemes<IdentifierSet>> = LazyLock::new(build_shipped_identifier_sets);
    &SETS
}

fn build_shipped_identifier_sets() -> Schemes<IdentifierSet> {
    // IEC 81346-2:2019 classes, NFPA 79 Annex D device designations and the two-letter codes
    // of GOST 2.710-81 for the categories of
    // the delivered library whose letters the standards settle unambiguously.
    const IEC: &[(&str, &str)] = &[
        ("Motor", "MA"),
        ("Generator", "GA"),
        ("Coil", "KF"),
        ("Circuit breaker", "QA"),
        ("Safety fuse", "FA"),
        ("Overload", "FC"),
        ("Motor overload switch", "QA"),
        ("Transformer", "TA"),
        ("Signal lamp", "PF"),
        ("Light", "EA"),
        ("Heater", "EB"),
        ("Switch / pushbutton", "SF"),
        ("Limit switch, mechanical", "BG"),
        ("Proximity switch", "BG"),
        ("Light barrier", "BG"),
        ("Measuring instrument", "PG"),
        ("Resistor", "RA"),
        ("Capacitor", "CA"),
        ("Valve", "QM"),
        ("Terminal strip definition", "XD"),
        ("Terminal", "XD"),
        ("Plug definition", "XD"),
    ];
    const NFPA: &[(&str, &str)] = &[
        ("Motor", "MTR"),
        ("Generator", "GEN"),
        ("Coil", "CR"),
        ("Circuit breaker", "CB"),
        ("Safety fuse", "FU"),
        ("Overload", "OL"),
        ("Motor overload switch", "MCP"),
        ("Transformer", "T"),
        ("Signal lamp", "LT"),
        ("Switch / pushbutton", "PB"),
        ("Limit switch, mechanical", "LS"),
        ("Proximity switch", "PRS"),
        ("Resistor", "RES"),
        ("Capacitor", "CAP"),
        ("Valve", "SOL"),
        ("Terminal strip definition", "TB"),
        ("Terminal", "TB"),
    ];
    const GOST: &[(&str, &str)] = &[
        ("Motor", "M"),
        ("Generator", "G"),
        ("Coil", "KM"),
        ("Circuit breaker", "QF"),
        ("Safety fuse", "FU"),
        ("Overload", "KK"),
        ("Motor overload switch", "QF"),
        ("Transformer", "TV"),
        ("Signal lamp", "HL"),
        ("Signal device, acoustic", "HA"),
        ("Light", "EL"),
        ("Heater", "EK"),
        ("Switch / pushbutton", "SB"),
        ("Limit switch, mechanical", "SQ"),
        ("Proximity switch", "SQ"),
        ("Measuring instrument", "P"),
        ("Resistor", "R"),
        ("Capacitor", "C"),
        ("Inductivity", "L"),
        ("Diode", "VD"),
        ("Valve", "YA"),
        ("Terminal strip definition", "XT"),
        ("Terminal", "XT"),
        ("Plug definition", "XP"),
    ];
    fn by_category(letters: &[(&str, &str)]) -> IdentifierSet {
        let lib = crate::function_definitions::library();
        lib.definitions
            .iter()
            .filter(|d| !d.deprecated)
            .filter_map(|d| {
                let category = d.path.get(2)?;
                let (_, l) = letters.iter().find(|(c, _)| c == category)?;
                Some((d.key.clone(), (*l).to_string()))
            })
            .collect()
    }
    Schemes::from([
        (
            LEGACY_IDENTIFIER_SET.to_string(),
            Scheme {
                description: "The symbols' letters".into(),
                value: IdentifierSet::new(),
            },
        ),
        (
            "IEC 81346-2".to_string(),
            Scheme {
                description: "Class letters of IEC 81346-2".into(),
                value: by_category(IEC),
            },
        ),
        (
            "NFPA 79".to_string(),
            Scheme {
                description: "Device designations of NFPA 79".into(),
                value: by_category(NFPA),
            },
        ),
        (
            "GOST 2.710".to_string(),
            Scheme {
                description: "Letter codes of GOST 2.710".into(),
                value: by_category(GOST),
            },
        ),
    ])
}

/// Every identifier set of a project (NUM-031): the shipped ones and the project's schemes.
pub fn identifier_sets(s: &crate::settings::Settings) -> Schemes<IdentifierSet> {
    let mut sets = shipped_identifier_sets().clone();
    for (k, v) in read_schemes::<IdentifierSet>(&s.text(IDENTIFIER_SCHEMES_SETTING)) {
        sets.entry(k).or_insert(v);
    }
    sets
}

/// The identifier set a project's new devices use (NUM-031): the one chosen, else the legacy
/// set.
pub fn active_identifier_set(s: &crate::settings::Settings) -> (String, IdentifierSet) {
    let chosen = s.text(IDENTIFIER_SET_SETTING);
    // A shipped set wins over a project's scheme of its name, as in `identifier_sets`.
    let set = match shipped_identifier_sets().get(&chosen) {
        Some(shipped) => Some(shipped.value.clone()),
        None => read_schemes::<IdentifierSet>(&s.text(IDENTIFIER_SCHEMES_SETTING))
            .remove(&chosen)
            .map(|own| own.value),
    };
    match set {
        Some(set) => (chosen, set),
        // The legacy set has no entries: every identifier is the symbols' letters.
        None => (LEGACY_IDENTIFIER_SET.to_string(), IdentifierSet::new()),
    }
}

/// How new devices are numbered (NUM-022, NUM-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewMode {
    /// No DT: neither displayed nor full.
    Empty,
    #[default]
    Number,
    /// Numbered, with "?" before the identifier: renumbered later on its own.
    Flag,
}

/// How devices of copies and macros are numbered (NUM-022, NUM-027, NUM-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CopyMode {
    /// Their DTs as they are.
    Keep,
    #[default]
    Number,
    Flag,
    /// The insertion mode dialog asks each time.
    Prompt,
}

pub const NEW_MODE_SETTING: &str = "project.numbering.online.new_mode";
pub const COPY_MODE_SETTING: &str = "project.numbering.online.copy_mode";
pub const NUMBER_PREFIX_SETTING: &str = "project.numbering.online.number_prefix";
pub const NESTED_SETTING: &str = "project.numbering.online.nested";
/// The device groups' formats (TOML: group key → enabled and format).
pub const GROUPS_SETTING: &str = "project.numbering.online.groups";
/// The identifier set new devices take their identifiers from (NUM-031): a shipped set's or
/// one of the project's identifier set schemes' name.
pub const IDENTIFIER_SET_SETTING: &str = "project.numbering.online.identifier_set";
/// The project's identifier set schemes (NUM-031; TOML schemes of [`IdentifierSet`]).
pub const IDENTIFIER_SCHEMES_SETTING: &str = "project.numbering.online.identifier_schemes";
/// The project's connection point designation sets (NUM-030; TOML: function definition key →
/// up to ten sets, each its designations separated by ";").
pub const DESIGNATIONS_SETTING: &str = "project.numbering.designation_sets";
pub const NEW_MODES: &[&str] = &["empty", "number", "flag"];
pub const COPY_MODES: &[&str] = &["keep", "number", "flag", "prompt"];

/// The point groups of the Designations tab (NUM-023): key and name.
pub const DESIGNATION_GROUPS: [(&str, &str); 4] = [
    ("terminals", "Terminals"),
    ("pins", "Pins"),
    ("device_points", "Device connection points"),
    ("busbar_points", "Busbar connection points"),
];
/// The point groups' formats (TOML: group key → enabled and format).
pub const DESIGNATION_FORMATS_SETTING: &str = "project.numbering.online.designation_formats";
pub const SORT_CODES_SETTING: &str = "project.numbering.online.terminal_sort_codes";
/// New PLC points take the next free address (NUM-023, PLC-018).
pub const PLC_ADDRESSES_SETTING: &str = "project.numbering.online.plc_addresses";
/// DEV-036 (compatibility): a component adopting a DT in the search direction takes the
/// device's next free connection point designations; with online numbering only.
pub const ADOPT_DESIGNATIONS_SETTING: &str = "project.numbering.online.adopt_designations";
pub const PROTECT_TERMINALS_SETTING: &str = "project.numbering.online.protect_terminals";
pub const PROTECT_PINS_SETTING: &str = "project.numbering.online.protect_pins";

/// The point group of a function definition's role, if it has one (NUM-023).
pub fn designation_group_of(r: crate::function_definitions::ReportRole) -> Option<&'static str> {
    use crate::function_definitions::ReportRole as R;
    match r {
        R::Terminal => Some("terminals"),
        R::Pin => Some("pins"),
        R::DeviceConnectionPoint => Some("device_points"),
        R::BusbarConnectionPoint => Some("busbar_points"),
        _ => None,
    }
}

/// The device groups of online numbering formats (NUM-023): key and name.
pub const GROUPS: [(&str, &str); 7] = [
    ("general", "General devices"),
    ("mechanical", "Mechanical devices"),
    ("cables", "Cables"),
    ("plc", "PLCs"),
    ("plugs", "Plugs"),
    ("device_boxes", "Device boxes"),
    ("terminal_strips", "Terminal strips"),
];

/// The device group of a function definition's category.
pub fn group_of(c: crate::device_structure::DeviceCategory) -> &'static str {
    use crate::device_structure::DeviceCategory as D;
    match c {
        D::Mechanical => "mechanical",
        D::Cables => "cables",
        D::Plc => "plc",
        D::Plugs => "plugs",
        D::BlackBoxes => "device_boxes",
        D::TerminalStrips => "terminal_strips",
        D::General | D::InterruptionPoints | D::Busbars => "general",
    }
}

/// One device group's online numbering (NUM-023, NUM-029): numbered (its counter advanced)
/// and its format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub enabled: bool,
    pub format: Format,
}

impl Default for Group {
    fn default() -> Self {
        Group {
            enabled: true,
            format: Format::default(),
        }
    }
}

/// A project's online numbering (NUM-022…026, NUM-029, NUM-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Online {
    pub new_mode: NewMode,
    pub copy_mode: CopyMode,
    pub number_prefix: bool,
    pub nested: bool,
    /// Groups without an entry: numbered with the default format.
    pub groups: std::collections::BTreeMap<String, Group>,
    pub identifiers: std::collections::BTreeMap<String, Vec<String>>,
    /// The project's designation sets, beating the function definitions' (NUM-030).
    pub designation_sets: std::collections::BTreeMap<String, Vec<Vec<String>>>,
    /// The Designations tab (NUM-023): per point group whether it is numbered and its format.
    pub designation_groups: std::collections::BTreeMap<String, Group>,
    /// New terminals of a strip with sort codes take the next one (NUM-023).
    pub sort_codes: bool,
    /// PE, N and SH terminals, and pins, keep their designations (NUM-023).
    pub protect_terminals: bool,
    pub protect_pins: bool,
    /// New PLC points are addressed (NUM-023, PLC-018).
    pub plc_addresses: bool,
    /// Components adopting a DT take the device's next free designations (DEV-036).
    pub adopt_designations: bool,
    /// FLU-019: fluid devices are numbered after ISO 1219-2 (ADR-0108).
    pub fluid_media_code: bool,
    /// FLU-019: copies of fluid devices take the next free circuits, not items.
    pub fluid_number_circuit: bool,
    /// The fluid trade of what is being inserted, where its part has just one (FLU-016).
    pub trade: Option<crate::trade::Trade>,
}

impl Default for Online {
    /// The settings' defaults: number new devices and copies, nested components too.
    fn default() -> Self {
        Online {
            new_mode: NewMode::Number,
            copy_mode: CopyMode::Number,
            number_prefix: false,
            nested: true,
            groups: Default::default(),
            identifiers: Default::default(),
            designation_sets: Default::default(),
            designation_groups: Default::default(),
            sort_codes: true,
            protect_terminals: true,
            protect_pins: true,
            plc_addresses: true,
            adopt_designations: false,
            fluid_media_code: false,
            trade: None,
            fluid_number_circuit: false,
        }
    }
}

impl Online {
    pub fn from_settings(s: &crate::settings::Settings) -> Online {
        let new_mode = match s.text(NEW_MODE_SETTING).as_str() {
            "empty" => NewMode::Empty,
            "flag" => NewMode::Flag,
            _ => NewMode::Number,
        };
        let copy_mode = match s.text(COPY_MODE_SETTING).as_str() {
            "keep" => CopyMode::Keep,
            "flag" => CopyMode::Flag,
            "prompt" => CopyMode::Prompt,
            _ => CopyMode::Number,
        };
        let (_, identifiers) = active_identifier_set(s);
        Online {
            new_mode,
            copy_mode,
            number_prefix: s.bool(NUMBER_PREFIX_SETTING),
            nested: s.bool(NESTED_SETTING),
            groups: toml::from_str(&s.text(GROUPS_SETTING)).unwrap_or_default(),
            designation_groups: toml::from_str(&s.text(DESIGNATION_FORMATS_SETTING))
                .unwrap_or_default(),
            sort_codes: s.bool(SORT_CODES_SETTING),
            plc_addresses: s.bool(PLC_ADDRESSES_SETTING),
            adopt_designations: s.bool(ADOPT_DESIGNATIONS_SETTING),
            fluid_media_code: s.bool(crate::fluid_tag::MEDIA_CODE_SETTING),
            trade: None,
            fluid_number_circuit: s.bool(crate::fluid_tag::NUMBER_CIRCUIT_SETTING),
            protect_terminals: s.bool(PROTECT_TERMINALS_SETTING),
            protect_pins: s.bool(PROTECT_PINS_SETTING),
            designation_sets: toml::from_str::<std::collections::BTreeMap<String, Vec<String>>>(
                &s.text(DESIGNATIONS_SETTING),
            )
            .unwrap_or_default()
            .into_iter()
            .map(|(k, sets)| {
                let sets = sets
                    .iter()
                    .map(|set| set.split(';').map(|d| d.trim().to_string()).collect())
                    .collect();
                (k, sets)
            })
            .collect(),
            identifiers: identifiers
                .into_iter()
                .map(|(k, v)| {
                    let ids = v
                        .split(';')
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(str::to_string)
                        .collect();
                    (k, ids)
                })
                .collect(),
        }
    }

    /// The numbering of device group `key`.
    pub fn group(&self, key: &str) -> Group {
        self.groups.get(key).cloned().unwrap_or_default()
    }

    /// The numbering of point group `key` (NUM-023): terminals and pins are numbered with a
    /// counter unless the project says otherwise; device and busbar connection points take
    /// their designation sets.
    pub fn designation_group(&self, key: &str) -> Group {
        self.designation_groups.get(key).cloned().unwrap_or(Group {
            enabled: matches!(key, "terminals" | "pins"),
            format: Format::designation(),
        })
    }

    /// The designation sets offered for functions of `d` (NUM-030): the project's, else its
    /// own; the first is a new function's.
    pub fn designations<'a>(
        &'a self,
        d: &'a crate::function_definitions::Definition,
    ) -> &'a [Vec<String>] {
        self.designation_sets
            .get(&d.key)
            .filter(|sets| !sets.is_empty())
            .map_or(&d.designations[..], |sets| &sets[..])
    }

    /// The identifier a new function of `definition` gets (NUM-031): the first of the
    /// identifier set's, else `fallback` (its symbol's letters).
    pub fn identifier<'a>(&'a self, definition: &str, fallback: &'a str) -> &'a str {
        use crate::own_definitions as own;
        let of = |k: &str| self.identifiers.get(k).and_then(|ids| ids.first());
        // A user's own definition without an entry takes what its group has (ADR-0254).
        let of_group = || {
            let (group, _) = definition.rsplit_once('/')?;
            let library = crate::function_definitions::library();
            let mut keys = library.definitions.iter().map(|d| &d.key);
            of(keys.find(|k| k.rsplit_once('/').is_some_and(|(g, _)| g == group))?)
        };
        of(own::settings_key(definition))
            .or_else(|| own::is_own(definition).then(of_group).flatten())
            .map_or(fallback, String::as_str)
    }
}

/// Where a new device goes, for its identifier (NUM-021): its structure, its page and the
/// plot frame position of its insertion point.
pub struct Placement<'a> {
    pub blocks: &'a [(crate::identifier::Block, String)],
    pub page: Option<&'a crate::object::Object>,
    pub at: Option<seized_geom::Point>,
}

/// The device identifier of a new function of `definition` with `identifier` (NUM-020…026,
/// NUM-029): the next free value of its device group's format among the functions of the
/// same structure, placed or not; "?" before it with the flag mode; none in the empty-field
/// mode unless `forced` (an explicit request for a new DT).
pub fn device_identifier(
    doc: &crate::object::Document,
    place: &Placement<'_>,
    definition: &str,
    identifier: &str,
    online: &Online,
    forced: bool,
) -> Option<String> {
    use crate::identifier::Block;
    if online.new_mode == NewMode::Empty && !forced {
        return None;
    }
    // FLU-019: a fluid device of a trade with a media code, after ISO 1219-2.
    if online.fluid_media_code
        && let Some(id) =
            crate::trade::for_new(doc, definition, place.page.map(|p| p.id), online.trade)
                .and_then(|t| crate::fluid_tag::propose(doc, t))
    {
        return Some(if online.new_mode == NewMode::Flag && !forced {
            format!("?{id}")
        } else {
            id
        });
    }
    let category = crate::function_definitions::library()
        .get(definition)
        .map_or(crate::device_structure::DeviceCategory::General, |d| {
            crate::device_structure::DeviceCategory::of(d)
        });
    let group = online.group(group_of(category));
    let (page_name, column, row) = match (place.page, place.at) {
        (Some(p), Some(at)) => (
            crate::page::PageRef(p).name().to_string(),
            crate::plot_frame::column_at(doc, p, at.x),
            crate::plot_frame::row_at(doc, p, at.y),
        ),
        (Some(p), None) => (
            crate::page::PageRef(p).name().to_string(),
            String::new(),
            String::new(),
        ),
        _ => Default::default(),
    };
    let parts = Parts {
        identifier,
        page: &page_name,
        column: &column,
        row: &row,
    };
    let same_structure = |o: &crate::object::Object| {
        place
            .blocks
            .iter()
            .filter(|(b, _)| *b != Block::Device)
            .all(|(b, v)| o.text(b.key()) == v)
    };
    let existing: Vec<&str> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| same_structure(o))
        .map(|o| o.text(Block::Device.key()).trim_start_matches('?'))
        .collect();
    let id = group
        .format
        .next_free(&parts, existing.iter().copied(), group.enabled);
    Some(if online.new_mode == NewMode::Flag && !forced {
        format!("?{id}")
    } else {
        id
    })
}

/// The changes renumbering the devices of copied functions `copies`, inserted already, in
/// the structure `pending` changes (the refresh after pasting, ADR-0022) give them (NUM-027,
/// NUM-028): with `mode` Number or Flag each device (one structure and device identifier)
/// gets the next free identifier of its group's format, its identifier letters kept; with
/// *number prefix* and a format that keeps prefixes, the next free prefix instead (M1
/// becomes 1M1, 2M1, …; 3M1 becomes 4M1). None with `Keep` (and `Prompt`, which the caller
/// resolves first).
pub fn renumber_copies(
    doc: &crate::object::Document,
    copies: &[crate::object::ObjectId],
    pending: &[crate::command::Change],
    online: &Online,
    mode: CopyMode,
) -> Vec<crate::command::Change> {
    use crate::command::Change;
    use crate::device_tag::DeviceIdentifier;
    use crate::identifier::{Block, DEVICE_BLOCKS};
    // A structure (the blocks but the device identifier) and a device identifier.
    type Series = (Vec<(Block, String)>, String);
    // ADR-0108: fluid devices under ISO 1219-2 are numbered by `fluid_tag::number_copies`.
    let fluid: Vec<crate::object::ObjectId>;
    let copies = if online.fluid_media_code {
        fluid = copies
            .iter()
            .copied()
            .filter(|id| !doc.get(*id).is_some_and(crate::fluid_tag::is_fluid))
            .collect();
        &fluid[..]
    } else {
        copies
    };
    if !matches!(mode, CopyMode::Number | CopyMode::Flag) {
        return Vec::new();
    }
    // A copy's blocks as the pending changes leave them.
    let blocks = |o: &crate::object::Object| -> Vec<(Block, String)> {
        DEVICE_BLOCKS
            .iter()
            .map(|b| {
                let pending_value = pending.iter().rev().find_map(|c| match c {
                    Change::SetProp {
                        id,
                        key,
                        slot: 0,
                        value,
                    } if *id == o.id && key == b.key() => Some(
                        value
                            .as_ref()
                            .and_then(crate::value::Value::as_text)
                            .unwrap_or("")
                            .to_string(),
                    ),
                    _ => None,
                });
                (
                    *b,
                    pending_value.unwrap_or_else(|| o.text(b.key()).to_string()),
                )
            })
            .collect()
    };
    let split = |b: Vec<(Block, String)>| -> Series {
        let device = b
            .iter()
            .find(|(k, _)| *k == Block::Device)
            .map(|(_, v)| v.trim_start_matches('?').to_string())
            .unwrap_or_default();
        (
            b.into_iter().filter(|(k, _)| *k != Block::Device).collect(),
            device,
        )
    };
    // What exists already besides the copies, and what this run has given out.
    let mut taken: Vec<Series> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| !copies.contains(&o.id))
        .map(|o| split(blocks(o)))
        .collect();
    let mut renamed: Vec<(Series, String)> = Vec::new();
    let mut out = Vec::new();
    for o in copies.iter().filter_map(|id| doc.get(*id)) {
        if o.class != crate::function::CLASS {
            continue;
        }
        let key = split(blocks(o));
        if key.1.is_empty() {
            continue;
        }
        let new = if let Some((_, new)) = renamed.iter().find(|(k, _)| *k == key) {
            new.clone()
        } else {
            let category = crate::device_structure::DeviceCategory::of_function(o);
            let group = online.group(group_of(category));
            let id = DeviceIdentifier::parse(&key.1);
            let here: Vec<&str> = taken
                .iter()
                .filter(|(s, _)| *s == key.0)
                .map(|(_, v)| v.as_str())
                .collect();
            let fresh = if online.number_prefix && group.format.keep_prefix {
                // The next prefix of this identifier and counter.
                let highest = here
                    .iter()
                    .map(|v| DeviceIdentifier::parse(v))
                    .filter(|d| d.letters == id.letters && d.counter == id.counter)
                    .filter_map(|d| {
                        if d.prefix.is_empty() {
                            Some(0)
                        } else {
                            d.prefix.parse::<u64>().ok()
                        }
                    })
                    .max()
                    .unwrap_or(0);
                format!("{}{}{}", highest + 1, id.letters, id.counter)
            } else {
                let page = o
                    .parent
                    .and_then(|p| doc.get(p))
                    .filter(|p| p.class == crate::props::class::PAGE);
                let at = crate::component::insertion_point(o);
                let (page_name, column, row) = match (page, at) {
                    (Some(p), Some(at)) => (
                        crate::page::PageRef(p).name().to_string(),
                        crate::plot_frame::column_at(doc, p, at.x),
                        crate::plot_frame::row_at(doc, p, at.y),
                    ),
                    _ => Default::default(),
                };
                let parts = Parts {
                    identifier: &id.letters,
                    page: &page_name,
                    column: &column,
                    row: &row,
                };
                group
                    .format
                    .next_free(&parts, here.iter().copied(), group.enabled)
            };
            taken.push((key.0.clone(), fresh.clone()));
            let shown = if mode == CopyMode::Flag {
                format!("?{fresh}")
            } else {
                fresh
            };
            renamed.push((key, shown.clone()));
            shown
        };
        if o.text(Block::Device.key()) != new {
            out.push(Change::set(
                o.id,
                Block::Device.key(),
                crate::value::Value::Text(new),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(digits: u8) -> Padding {
        Padding {
            digits,
            filler: '0',
        }
    }

    #[test]
    fn page_identifier_column_and_counter_with_brackets() {
        // NUM-021 acceptance: page, identifier, ".", column, ".", counter gives 2F(.4.)3.
        let f = Format {
            elements: vec![
                Element::Page(Padding::default()),
                Element::Identifier,
                Element::Separator { text: ".".into() },
                Element::Column(pad(1)),
                Element::Separator { text: ".".into() },
                Element::Counter(Counter::default()),
            ],
            ..Format::default()
        };
        f.check().unwrap();
        let parts = Parts {
            identifier: "F",
            page: "2",
            column: "4",
            row: "",
        };
        assert_eq!(f.compose(&parts, 3), "2F(.4.)3");
        assert_eq!(f.split("2F(.4.)3"), Some(("2F(.4.)", 3)));
        // The text form reads back.
        assert_eq!(Format::from_text(&f.to_text()).unwrap(), f);
    }

    #[test]
    fn a_counter_from_10_with_3_digits_starts_at_010() {
        // NUM-024 acceptance; and the next free counter after the highest (NUM-020: K1, K2,
        // K3); not advanced, the same counter (NUM-029 acceptance: three plugs alike).
        let mut f = Format::default();
        f.elements[1] = Element::Counter(Counter {
            padding: pad(3),
            start: 10,
            ..Counter::default()
        });
        let parts = Parts {
            identifier: "K",
            ..Parts::default()
        };
        assert_eq!(f.next_free(&parts, [], true), "K010");
        assert_eq!(f.next_free(&parts, ["K010", "K011", "M012"], true), "K012");
        let plain = Format::default();
        let mut existing: Vec<String> = Vec::new();
        for _ in 0..3 {
            let v = plain.next_free(&parts, existing.iter().map(String::as_str), true);
            existing.push(v);
        }
        assert_eq!(existing, ["K1", "K2", "K3"]);
        let x = Parts {
            identifier: "X",
            ..Parts::default()
        };
        let mut plugs: Vec<String> = Vec::new();
        for _ in 0..3 {
            let v = plain.next_free(&x, plugs.iter().map(String::as_str), false);
            plugs.push(v);
        }
        assert_eq!(plugs, ["X1", "X1", "X1"]);
    }

    #[test]
    fn alphanumeric_counters_and_format_rules() {
        let c = Counter {
            alphabet: "ABCDEFGHIJKLMNOPQRSTUVWXYZ".into(),
            ..Counter::default()
        };
        assert_eq!(c.text(1), "A");
        assert_eq!(c.text(27), "AA");
        assert_eq!(c.value("AA"), Some(27));
        // NUM-021: an identifier is needed, the counter is last, separators lie between.
        let bad = |elements: Vec<Element>| {
            Format {
                elements,
                ..Format::default()
            }
            .check()
            .is_err()
        };
        assert!(bad(vec![Element::Counter(Counter::default())]));
        assert!(bad(vec![
            Element::Counter(Counter::default()),
            Element::Identifier
        ]));
        assert!(bad(vec![
            Element::Separator { text: "-".into() },
            Element::Identifier,
            Element::Counter(Counter::default()),
        ]));
        assert!(bad(vec![
            Element::Identifier,
            Element::Page(Padding::default()),
            Element::Counter(Counter::default()),
        ]));
        // Page 2 with three digits between identifier and counter: M0023 (NUM-021).
        let f = Format {
            elements: vec![
                Element::Identifier,
                Element::Page(pad(3)),
                Element::Counter(Counter::default()),
            ],
            ..Format::default()
        };
        f.check().unwrap();
        let parts = Parts {
            identifier: "M",
            page: "2",
            ..Parts::default()
        };
        assert_eq!(f.compose(&parts, 3), "M0023");
        assert_eq!(f.next_free(&parts, ["M0023", "M0034"], true), "M0024");
    }

    #[test]
    fn copies_are_renumbered_or_their_prefix_counted_up() {
        // NUM-027 acceptance: copying K1 and pasting with "number" gives K2; NUM-022: with
        // prefix numbering M1 copied gives the next prefix (3M1 exists: 4M1). A device's
        // functions keep one DT; the structure the refresh gives a copy counts (K1 in A2 is
        // free).
        use crate::command::Change;
        use crate::identifier::Block;
        use crate::object::{Document, Object, ObjectId};
        use crate::value::Value;
        let mut doc = Document::new();
        let mut add = |dt: &str| -> ObjectId {
            let mut o = Object::new(crate::function::CLASS);
            o.props.insert_raw(
                Block::FunctionDesignation.key(),
                0,
                Value::Text("A1".into()),
            );
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            let id = o.id;
            doc.insert(o);
            id
        };
        for dt in ["K1", "M1", "3M1"] {
            add(dt);
        }
        let copies = vec![add("K1"), add("K1"), add("M1")];
        let elsewhere = add("K1");
        let dts = |changes: &[Change]| -> Vec<String> {
            changes
                .iter()
                .filter_map(|c| match c {
                    Change::SetProp { value: Some(v), .. } => v.as_text().map(str::to_string),
                    _ => None,
                })
                .collect()
        };
        let online = Online::default();
        let c = renumber_copies(&doc, &copies, &[], &online, CopyMode::Number);
        assert_eq!(dts(&c), ["K2", "K2", "M2"]);
        let prefix = Online {
            number_prefix: true,
            ..Online::default()
        };
        let c = renumber_copies(&doc, &copies[2..], &[], &prefix, CopyMode::Flag);
        assert_eq!(dts(&c), ["?4M1"]);
        assert!(renumber_copies(&doc, &copies, &[], &online, CopyMode::Keep).is_empty());
        // Moved to =A2 by the refresh, K1 is free there: it stays.
        let moved = [Change::set(
            elsewhere,
            Block::FunctionDesignation.key(),
            Value::Text("A2".into()),
        )];
        assert!(renumber_copies(&doc, &[elsewhere], &moved, &online, CopyMode::Number).is_empty());
    }

    #[test]
    fn schemes_round_trip_and_exchange() {
        // NUM-023: named schemes with a description; export and import keep them.
        let mut schemes: Schemes<std::collections::BTreeMap<String, Group>> = Schemes::new();
        let mut g = Group::default();
        g.format
            .elements
            .insert(1, Element::Separator { text: ".".into() });
        schemes.insert(
            "Plant".into(),
            Scheme {
                description: "Dotted".into(),
                value: [("general".to_string(), g.clone())].into(),
            },
        );
        let text = write_schemes(&schemes);
        assert_eq!(
            read_schemes::<std::collections::BTreeMap<String, Group>>(&text),
            schemes
        );
        let file = export_scheme("Plant", &schemes["Plant"]);
        let (name, back) = import_scheme(&file).unwrap();
        assert_eq!((name.as_str(), &back), ("Plant", &schemes["Plant"]));
        assert!(import_scheme::<Format>("value = 1").is_err());
    }
}
