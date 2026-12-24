//! Segment definitions (T7.24, ADR-0113; spec PRE-005, PRE-006): the types of the
//! pre-planning segments, with their names, places in the tree and exchange.

use crate::command::Change;
use crate::format::Choice;
use crate::identifier::DEVICE_BLOCKS;
use crate::object::{Document, Object, ObjectId};
use crate::segments::{CLASS, DEFINITION_KEY};
use crate::value::{Lang, MlText, Value};
use serde::{Deserialize, Serialize};

/// Segment definitions.
pub const DEFINITION_CLASS: &str = "segment_definition_pre_planning";

/// A definition's identifying name, basic kind, insertion rules, properties and flag.
pub const NAME_KEY: &str = "segdef.name";
pub const BASIC_KEY: &str = "segdef.basic";
pub const INSERT_IN_KEY: &str = "segdef.insert_in";
/// The definition's tables and choices ([`Configuration`]).
pub const CONFIGURATION_KEY: &str = "segdef.configuration";
pub const DO_NOT_USE_KEY: &str = "segdef.do_not_use";
/// The catalogue's displayed name and preceding sign of a definition.
pub const DISPLAYED_NAME_KEY: &str = "segment_definition_displayed_name";
pub const SIGN_KEY: &str = "segment_definition_preceding_sign";
pub const SIGN_AT_START_KEY: &str = "segment_definition_preceding_sign_also_at_the_beginning";

/// The navigator's display format, the blank before the number and the symbolic address's
/// separators.
pub const FORMAT_KEY: &str = "display_format_segment_name";
pub const NO_BLANK_KEY: &str = "segment_definition_no_blank_space_before_the_number";
pub const SYMBOLIC_SEPARATOR_KEY: &str = "segment_definition_separator_symbolic_address";
pub const WITHOUT_SEPARATORS_KEY: &str = "structure_identifiers_without_separators";

/// The project as a place a definition may be inserted in (`segdef.insert_in`).
pub const PROJECT: &str = "<project>";

/// The vendor's prefix, reserved for the built-in definitions (PRE-006).
pub const VENDOR: &str = crate::user_properties::VENDOR;

crate::format::choice_enum!(
    /// The basic kind of a segment definition (PRE-005, PRE-006).
    Basic {
        StructureSegment = 0 => "Structure segment",
        PlanningObject = 1 => "Planning object",
        PctLoop = 2 => "PCT loop",
        PctLoopFunction = 3 => "PCT loop function",
        Container = 4 => "Container",
        PipingPlanningObject = 5 => "Piping planning object",
        CablePlanningObject = 6 => "Cable planning object",
        PipeClass = 7 => "Pipe class",
        Substance = 8 => "Substance",
    }
);

impl Basic {
    /// The built-in definition of this kind.
    pub fn builtin_name(self) -> String {
        let name = match self {
            Basic::StructureSegment => "StructureSegment",
            Basic::PlanningObject => "PlanningObject",
            Basic::PctLoop => "PctLoop",
            Basic::PctLoopFunction => "PctLoopFunction",
            Basic::Container => "Container",
            Basic::PipingPlanningObject => "PipingPlanningObject",
            Basic::CablePlanningObject => "CablePlanningObject",
            Basic::PipeClass => "PipeClass",
            Basic::Substance => "Substance",
        };
        format!("{VENDOR}.{name}")
    }

    /// Where the built-in definition of this kind may be inserted (PRE-005's data model).
    fn builtin_insert_in(self) -> Vec<String> {
        use Basic::*;
        let kinds: &[Basic] = match self {
            StructureSegment => &[StructureSegment],
            PlanningObject => &[StructureSegment, Container, PlanningObject],
            PctLoop | PipingPlanningObject | CablePlanningObject => &[StructureSegment, Container],
            PctLoopFunction => &[PctLoop],
            Container => &[StructureSegment, Container],
            PipeClass | Substance => &[],
        };
        let top = matches!(self, StructureSegment | Container | PipeClass | Substance);
        top.then(|| PROJECT.to_string())
            .into_iter()
            .chain(kinds.iter().map(|k| k.builtin_name()))
            .collect()
    }
}

crate::format::choice_enum!(
    /// How an identifier component follows a segment's designation when segments are made,
    /// copied or renamed (PRE-006, "Numbering / availability").
    IdentifierMode {
        None = 0 => "Do not number",
        Consecutive = 1 => "Consecutive",
        NumberOfDesignation = 2 => "Number of designation",
        FromDesignation = 3 => "From designation",
    }
);

/// The rule of one identifier component (PRE-006).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdentifierRule {
    /// The property the rule is for: a block's single component or the symbolic address's.
    pub key: String,
    #[serde(default)]
    pub protected: bool,
    pub mode: i64,
}

impl IdentifierRule {
    pub fn mode(&self) -> IdentifierMode {
        IdentifierMode::from_code(self.mode)
    }
}

/// The symbolic address component a segment contributes (PRE-006, PRE-013).
pub const SYMBOLIC_KEY: &str = "symbolic_address_single_component";

/// The components identifier rules are for: the blocks', then the symbolic address's.
pub fn rule_keys() -> Vec<&'static str> {
    DEVICE_BLOCKS
        .iter()
        .map(|b| crate::segments::component_key(*b))
        .chain([SYMBOLIC_KEY])
        .collect()
}

/// Designation numbering (PRE-006): the numbers new segments of a definition take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Counting {
    pub start: f64,
    /// Digits of the integer part at least, padded with `filler`.
    pub min_digits: u8,
    pub increment: f64,
    pub filler: char,
}

impl Default for Counting {
    fn default() -> Self {
        Counting {
            start: 1.0,
            min_digits: 1,
            increment: 1.0,
            filler: '0',
        }
    }
}

impl Counting {
    /// `n` written with these digits; `like` keeps its width when `zeros` are retained and
    /// it begins with one (PRE-040: A00001 gives A00002).
    pub fn write(&self, n: f64, like: &str, zeros: bool) -> String {
        // Four decimals at most: increments of 0.1 stay 0.1 however often they are added.
        let text = format!("{n:.4}");
        let text = text.trim_end_matches('0').trim_end_matches('.');
        let (whole, rest) = text
            .split_once('.')
            .map_or((text, None), |(w, r)| (w, Some(r)));
        let kept = if zeros && like.starts_with('0') {
            like.split('.').next().map_or(0, str::len)
        } else {
            0
        };
        let width = usize::from(self.min_digits).max(kept);
        let filler = if kept > usize::from(self.min_digits) {
            '0'
        } else {
            self.filler
        };
        let mut out: String =
            std::iter::repeat_n(filler, width.saturating_sub(whole.len())).collect();
        out.push_str(whole);
        if let Some(r) = rest {
            out.push('.');
            out.push_str(r);
        }
        out
    }

    /// Whether numbers have decimals: `A1.2` then ends in 1.2, else in 2.
    fn has_decimals(&self) -> bool {
        self.start.fract() != 0.0 || self.increment.fract() != 0.0
    }

    /// `text` before its trailing number, and the number as written.
    pub fn split<'a>(&self, text: &'a str) -> (&'a str, &'a str) {
        let digits = |t: &str| t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let mut n = digits(text);
        if n > 0 && self.has_decimals() {
            let before = &text[..text.len() - n];
            if let Some(whole) = before.strip_suffix('.').map(digits).filter(|w| *w > 0) {
                n += 1 + whole;
            }
        }
        text.split_at(text.len() - n)
    }

    /// `text` with its trailing number raised by the increment until `taken` refuses it no
    /// more; unchanged without a number.
    pub fn next(&self, text: &str, zeros: bool, taken: &dyn Fn(&str) -> bool) -> String {
        let (head, number) = self.split(text);
        // Trailing fillers other than 0 before the number belong to it.
        let head = if self.filler.is_ascii_digit() || self.filler == ' ' {
            head
        } else {
            head.trim_end_matches(self.filler)
        };
        let Ok(mut n) = number.parse::<f64>() else {
            return text.to_string();
        };
        // An increment of 0 would never leave a taken number.
        let step = if self.increment == 0.0 {
            1.0
        } else {
            self.increment
        };
        loop {
            n += step;
            let out = format!("{head}{}", self.write(n, number, zeros));
            if !taken(&out) {
                return out;
            }
        }
    }
}

crate::format::choice_enum!(
    /// The tabs of a segment's dialog a definition can hide (PRE-006, "Available data").
    DataTab {
        Plc = 0 => "PLC",
        Documents = 1 => "Documents / pages",
        Macro = 2 => "Macro",
        Parts = 3 => "Parts",
        Templates = 4 => "Function templates",
    }
);

impl DataTab {
    /// Whether segments of `basic` can hold the tab's data (PRE-002, 003, 007…009).
    pub fn applies_to(self, basic: Basic) -> bool {
        use Basic::*;
        match self {
            DataTab::Documents => !matches!(basic, PipeClass | Substance),
            DataTab::Plc => matches!(basic, PlanningObject | PctLoop | PctLoopFunction),
            DataTab::Macro => matches!(basic, PlanningObject | PctLoop | PctLoopFunction),
            DataTab::Parts => matches!(
                basic,
                PlanningObject | PctLoopFunction | PipingPlanningObject | CablePlanningObject
            ),
            DataTab::Templates => matches!(
                basic,
                PlanningObject
                    | PctLoopFunction
                    | Container
                    | PipingPlanningObject
                    | CablePlanningObject
            ),
        }
    }
}

/// A property of a definition's segments (PRE-006, "Segment properties").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropertyRow {
    pub key: String,
    /// The value new segments get.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// The value cannot be changed at the segments.
    #[serde(default)]
    pub protected: bool,
    /// The value goes with a copied project.
    #[serde(default = "yes")]
    pub copy: bool,
}

fn yes() -> bool {
    true
}

impl PropertyRow {
    pub fn new(key: &str) -> PropertyRow {
        PropertyRow {
            key: key.into(),
            default: None,
            protected: false,
            copy: true,
        }
    }
}

/// What a definition settles beyond its catalogue properties, stored together: its rows are
/// edited in tables and have no meaning one by one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Configuration {
    pub properties: Vec<PropertyRow>,
    pub counting: Counting,
    /// The identifier rules that differ from "consecutive, not protected".
    pub rules: Vec<IdentifierRule>,
    /// The tabs hidden, by [`DataTab`] code; a tab holding data shows anyway.
    pub hidden_tabs: Vec<i64>,
    /// The trade ([`crate::trade`]) functions of planning objects get.
    pub trade: Option<i64>,
    /// `ui/…` names a delivered icon, `data:` holds a PNG of the user's in base64; empty is
    /// the basic kind's own icon.
    pub icon: String,
    /// The order of a PCT loop's designation components, by property; empty is the usual
    /// order (PRE-007).
    pub pct_order: Vec<String>,
}

impl Configuration {
    /// The rule of component `key`.
    pub fn rule(&self, key: &str) -> IdentifierRule {
        self.rules
            .iter()
            .find(|r| r.key == key)
            .cloned()
            .unwrap_or_else(|| IdentifierRule {
                key: key.into(),
                protected: false,
                mode: IdentifierMode::Consecutive.code(),
            })
    }

    /// Stores `rule`, leaving out one that says what no rule does.
    pub fn set_rule(&mut self, rule: IdentifierRule) {
        self.rules.retain(|r| r.key != rule.key);
        if rule != self.rule(&rule.key) {
            self.rules.push(rule);
        }
    }
}

/// A segment definition as edited (PRE-006).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    pub name: String,
    pub basic: i64,
    #[serde(default)]
    pub displayed: MlText,
    #[serde(default)]
    pub insert_in: Vec<String>,
    #[serde(default = "default_sign")]
    pub sign: String,
    #[serde(default)]
    pub sign_at_start: bool,
    /// The navigator's display format, a block format's text; empty shows the designation
    /// and the description.
    #[serde(default)]
    pub format: String,
    /// The number follows the designation's other components without a blank (PRE-007).
    #[serde(default)]
    pub no_blank_before_number: bool,
    /// The separator of symbolic address components, and whether identifiers go into
    /// symbolic addresses without theirs (PRE-013).
    #[serde(default)]
    pub symbolic_separator: String,
    #[serde(default)]
    pub without_separators: bool,
    #[serde(default)]
    pub do_not_use: bool,
    #[serde(default)]
    pub config: Configuration,
}

fn default_sign() -> String {
    " ".into()
}

impl Definition {
    pub fn basic(&self) -> Basic {
        Basic::from_code(self.basic)
    }

    /// The definition stored in `o`.
    pub fn of(o: &Object) -> Definition {
        let text = |k: &str| o.text(k).to_string();
        let on = |k: &str| matches!(o.get(k), Some(Value::Bool(true)));
        Definition {
            name: text(NAME_KEY),
            basic: o.get(BASIC_KEY).and_then(Value::as_int).unwrap_or(0),
            displayed: match o.get(DISPLAYED_NAME_KEY) {
                Some(Value::MlText(m)) => m.clone(),
                _ => MlText::new(),
            },
            insert_in: o
                .text(INSERT_IN_KEY)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect(),
            sign: o
                .get(SIGN_KEY)
                .and_then(Value::as_text)
                .map_or_else(default_sign, str::to_string),
            sign_at_start: on(SIGN_AT_START_KEY),
            format: text(FORMAT_KEY),
            no_blank_before_number: on(NO_BLANK_KEY),
            symbolic_separator: text(SYMBOLIC_SEPARATOR_KEY),
            without_separators: on(WITHOUT_SEPARATORS_KEY),
            do_not_use: on(DO_NOT_USE_KEY),
            config: serde_json::from_str(o.text(CONFIGURATION_KEY)).unwrap_or_default(),
        }
    }

    /// The values stored for it. A displayed name is stored only when given: the built-in
    /// definitions show their kind's name, which the program translates, so they add no
    /// texts to the project's translation. What says nothing is not stored either.
    fn values(&self) -> Vec<(&'static str, Option<Value>)> {
        let some = |t: &str| (!t.is_empty()).then(|| Value::Text(t.to_string()));
        let on = |b: bool| b.then_some(Value::Bool(true));
        vec![
            (NAME_KEY, Some(Value::Text(self.name.clone()))),
            (BASIC_KEY, Some(Value::Int(self.basic))),
            (
                DISPLAYED_NAME_KEY,
                (!self.displayed.is_empty()).then(|| Value::MlText(self.displayed.clone())),
            ),
            (INSERT_IN_KEY, some(&self.insert_in.join("\n"))),
            (SIGN_KEY, Some(Value::Text(self.sign.clone()))),
            (SIGN_AT_START_KEY, on(self.sign_at_start)),
            (FORMAT_KEY, some(&self.format)),
            (NO_BLANK_KEY, on(self.no_blank_before_number)),
            (SYMBOLIC_SEPARATOR_KEY, some(&self.symbolic_separator)),
            (WITHOUT_SEPARATORS_KEY, on(self.without_separators)),
            (DO_NOT_USE_KEY, on(self.do_not_use)),
            (
                CONFIGURATION_KEY,
                (self.config != Configuration::default()).then(|| {
                    Value::Text(serde_json::to_string(&self.config).expect("it serializes"))
                }),
            ),
        ]
    }

    /// The built-in definition of `basic` (PRE-005).
    pub fn builtin(basic: Basic) -> Definition {
        Definition {
            name: basic.builtin_name(),
            basic: basic.code(),
            displayed: MlText::new(),
            insert_in: basic.builtin_insert_in(),
            sign: default_sign(),
            sign_at_start: false,
            format: String::new(),
            no_blank_before_number: false,
            symbolic_separator: String::new(),
            without_separators: false,
            do_not_use: false,
            config: Configuration::default(),
        }
    }

    /// Whether the definition is one of the program's own.
    pub fn is_builtin(&self) -> bool {
        is_builtin_name(&self.name)
    }

    /// The name people see: the displayed one; a built-in definition's kind; the
    /// identifying one.
    pub fn title(&self, lang: &Lang) -> String {
        match self.displayed.get(lang, lang) {
            Some(d) => d.to_string(),
            None if self.is_builtin() => self.basic().name().to_string(),
            None => self.name.clone(),
        }
    }

    /// Gives `o` the default values of properties it has none of (PRE-006).
    pub fn give_defaults(&self, o: &mut Object) {
        for r in &self.config.properties {
            if let Some(v) = &r.default
                && o.get(&r.key).is_none()
            {
                o.props.insert_raw(&r.key, 0, v.clone());
            }
        }
    }

    /// Whether the dialog of a segment of this definition offers `tab` (PRE-006).
    pub fn shows(&self, tab: DataTab) -> bool {
        tab.applies_to(self.basic()) && !self.config.hidden_tabs.contains(&tab.code())
    }
}

fn is_builtin_name(name: &str) -> bool {
    name.strip_prefix(VENDOR)
        .is_some_and(|r| r.starts_with('.'))
}

/// Why `name` cannot name a new user definition (PRE-006), if it cannot.
pub fn name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("A segment definition needs an identifying name");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '&'))
    {
        return Some("An identifying name uses letters, digits and . - _ & only");
    }
    let dot = name.find('.');
    if dot.is_none() || name.starts_with('.') || name.ends_with('.') {
        return Some("An identifying name contains a dot that is neither first nor last");
    }
    if name
        .to_ascii_lowercase()
        .starts_with(&VENDOR.to_ascii_lowercase())
    {
        return Some("Identifying names starting with the vendor's name are reserved");
    }
    None
}

/// The project's segment definitions, by identifying name.
pub fn definitions(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.of_class(DEFINITION_CLASS).collect();
    v.sort_by(|a, b| a.text(NAME_KEY).cmp(b.text(NAME_KEY)));
    v
}

/// The definition named `name`.
pub fn definition<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(DEFINITION_CLASS)
        .find(|o| o.text(NAME_KEY) == name)
}

/// The change inserting definition `d` under `root`.
pub fn new_definition(root: ObjectId, d: &Definition) -> (ObjectId, Change) {
    let mut o = Object::new(DEFINITION_CLASS);
    o.parent = Some(root);
    for (k, v) in d.values() {
        if let Some(v) = v {
            o.props.insert_raw(k, 0, v);
        }
    }
    let id = o.id;
    (id, Change::Insert(o))
}

/// The changes storing `d` on definition object `id`, its name kept (PRE-006: immutable).
pub fn set_definition(doc: &Document, id: ObjectId, d: &Definition) -> Vec<Change> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    d.values()
        .into_iter()
        .filter(|(k, _)| *k != NAME_KEY && *k != BASIC_KEY)
        .filter(|(k, v)| o.get(k) != v.as_ref())
        .map(|(k, value)| Change::SetProp {
            id,
            key: k.into(),
            slot: 0,
            value,
        })
        .collect()
}

/// The changes creating a user definition `d` under `root` (PRE-006): refused for a bad
/// or taken name.
pub fn create_definition(
    doc: &Document,
    root: ObjectId,
    d: &Definition,
) -> Result<(ObjectId, Change), String> {
    if let Some(p) = name_problem(&d.name) {
        return Err(p.into());
    }
    if definition(doc, &d.name).is_some() {
        return Err(format!("The segment definition {} exists already", d.name));
    }
    Ok(new_definition(root, d))
}

/// The changes giving project `root` the built-in definitions it lacks (PRE-005).
pub fn ensure_builtin(doc: &Document, root: ObjectId) -> Vec<Change> {
    Basic::ALL
        .iter()
        .map(|b| Definition::builtin(*b))
        .filter(|d| definition(doc, &d.name).is_none())
        .map(|d| new_definition(root, &d).1)
        .collect()
}

/// Whether definition `name` is used by a segment (PRE-006: only unused ones are deleted).
pub fn is_used(doc: &Document, name: &str) -> bool {
    doc.of_class(CLASS).any(|s| s.text(DEFINITION_KEY) == name)
}

/// The changes deleting definitions `ids`, refused while one is used.
pub fn delete_definitions(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Change>, String> {
    for id in ids {
        let name = doc
            .get(*id)
            .ok_or("No such segment definition")?
            .text(NAME_KEY);
        if is_used(doc, name) {
            return Err(format!(
                "The segment definition {name} is used: it cannot be deleted"
            ));
        }
        if is_builtin_name(name) {
            return Err("A built-in segment definition cannot be deleted".into());
        }
    }
    Ok(ids.iter().map(|id| Change::Remove(*id)).collect())
}

/// The changes bringing definitions `list` into the project under `root` (PRE-006): the
/// ones it lacks, as they are when `keep_flag`, else flagged "do not use anymore" (PRE-006:
/// "a definition imported or copied into another project with an unknown name").
pub fn import(
    doc: &Document,
    root: ObjectId,
    list: Vec<Definition>,
    keep_flag: bool,
) -> Vec<Change> {
    list.into_iter()
        .filter(|d| definition(doc, &d.name).is_none())
        .map(|mut d| {
            let refused = name_problem(&d.name).is_some() && !d.is_builtin();
            d.do_not_use |= !keep_flag || refused;
            new_definition(root, &d).1
        })
        .collect()
}

/// The changes taking the values out of the segments that a copy of the project leaves
/// behind (PRE-006, the "copy" column of the segment properties): back to the default.
pub fn uncopied(doc: &Document) -> Vec<Change> {
    let left: Vec<(String, Vec<PropertyRow>)> = definitions(doc)
        .into_iter()
        .map(Definition::of)
        .map(|d| {
            let rows = d
                .config
                .properties
                .into_iter()
                .filter(|r| !r.copy)
                .collect();
            (d.name, rows)
        })
        .collect();
    doc.of_class(CLASS)
        .flat_map(|s| {
            let name = s.text(DEFINITION_KEY);
            left.iter()
                .filter(move |(n, _)| n == name)
                .flat_map(|(_, rows)| rows)
                .filter(|r| s.get(&r.key) != r.default.as_ref())
                .map(|r| Change::SetProp {
                    id: s.id,
                    key: r.key.clone(),
                    slot: 0,
                    value: r.default.clone(),
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting_keeps_digits_fillers_and_leading_zeros() {
        // PRE-040's examples: A00001 to A00002 and B02 to B003 with zeros retained, A00001
        // to A002 without.
        let free = |_: &str| false;
        let c = Counting {
            min_digits: 3,
            ..Default::default()
        };
        assert_eq!(c.next("A00001", true, &free), "A00002");
        assert_eq!(c.next("B02", true, &free), "B003");
        assert_eq!(c.next("A00001", false, &free), "A002");
        assert_eq!(c.next("B02", false, &free), "B003");
        let plain = Counting::default();
        assert_eq!(plain.next("A09", true, &free), "A10");
        assert_eq!(plain.next("Pump", true, &free), "Pump");
        assert_eq!(plain.next("M1", true, &|t| t == "M2"), "M3", "taken");
        // The increment, a filler of one's own, and decimals.
        let tens = Counting {
            increment: 10.0,
            min_digits: 4,
            filler: '_',
            ..Default::default()
        };
        assert_eq!(tens.next("M__20", true, &free), "M__30");
        let tenths = Counting {
            increment: 0.1,
            ..Default::default()
        };
        assert_eq!(tenths.next("P1.9", true, &free), "P2");
        assert_eq!(tenths.next("P1.1", true, &free), "P1.2");
        assert_eq!(plain.next("P1.9", true, &free), "P1.10");
    }

    #[test]
    fn a_definition_is_stored_and_read_whole() {
        let mut d = Definition::builtin(Basic::PlanningObject);
        d.name = "ACME.Pump".into();
        d.displayed = MlText::single(Lang::new("de"), "Pumpe");
        d.format = "x".into();
        d.config.properties.push(PropertyRow {
            default: Some(Value::Int(3)),
            protected: true,
            copy: false,
            ..PropertyRow::new("implementation")
        });
        d.config.hidden_tabs.push(DataTab::Plc.code());
        let key = crate::segments::component_key(crate::identifier::Block::Device);
        let mut rule = d.config.rule(key);
        assert_eq!(rule.mode(), IdentifierMode::Consecutive);
        d.config.set_rule(rule.clone());
        assert!(d.config.rules.is_empty(), "the usual rule is not stored");
        rule.mode = IdentifierMode::FromDesignation.code();
        d.config.set_rule(rule);
        let (_, change) = new_definition(ObjectId::new(), &d);
        let Change::Insert(o) = change else { panic!() };
        assert_eq!(Definition::of(&o), d);
        assert!(!d.shows(DataTab::Plc) && d.shows(DataTab::Macro));
        assert!(!Definition::builtin(Basic::Container).shows(DataTab::Macro));
        assert_eq!(d.title(&Lang::new("de")), "Pumpe");
        assert_eq!(
            Definition::builtin(Basic::Container).title(&Lang::new("de")),
            "Container"
        );
    }
}
