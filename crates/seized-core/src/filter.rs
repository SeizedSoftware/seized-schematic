//! Field-based filters (T1.21; spec UI-023, UI-024, PAGE-010).
//!
//! A filter is a list of rows. Criterion rows compare one property with a value; rows are
//! AND-combined, an `Or` row starts an alternative, and a `Bracket` row makes everything after
//! it one term, so `A, (…), B, OR, C` means `A AND (B OR C)`. Values match the whole field,
//! ignoring case, with `*` and `?` wildcards; `;` separates values of which any may match.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::object::Object;
use crate::page::NaturalKey;
use crate::value::{DisplayFormat, Lang, Value};

/// How a criterion compares the property with the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    /// The field matches one of the values (wildcards allowed).
    #[default]
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl Operator {
    pub const ALL: [Operator; 6] = [
        Operator::Equal,
        Operator::NotEqual,
        Operator::Less,
        Operator::LessEqual,
        Operator::Greater,
        Operator::GreaterEqual,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            Operator::Equal => "=",
            Operator::NotEqual => "<>",
            Operator::Less => "<",
            Operator::LessEqual => "<=",
            Operator::Greater => ">",
            Operator::GreaterEqual => ">=",
        }
    }
}

/// One criterion row (UI-024 columns).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Criterion {
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    pub negated: bool,
    /// Property key.
    pub key: String,
    #[serde(default)]
    pub op: Operator,
    #[serde(default)]
    pub value: String,
    /// Language of multilingual texts; `None`: all languages.
    #[serde(default)]
    pub lang: Option<String>,
    /// Shown as a quick-input field below the filter selector (UI-023).
    #[serde(default)]
    pub quick_input: bool,
    /// Criteria with the same non-empty combine text share one quick-input field.
    #[serde(default)]
    pub combine: String,
}

fn yes() -> bool {
    true
}

impl Criterion {
    pub fn new(key: &str, op: Operator, value: &str) -> Self {
        Self {
            active: true,
            negated: false,
            key: key.into(),
            op,
            value: value.into(),
            lang: None,
            quick_input: false,
            combine: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "row", rename_all = "snake_case")]
pub enum Row {
    Criterion(Criterion),
    /// Starts an OR alternative.
    Or,
    /// Groups all following rows into one term.
    Bracket,
}

/// A filter: rows as in the filter dialog.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Filter {
    #[serde(default)]
    pub rows: Vec<Row>,
}

/// Scheme value key that holds a filter.
pub const SCHEME_KEY: &str = "rows";

impl Filter {
    /// The filter as scheme values (UI-023: filters are schemes).
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        let text = toml::to_string(self).expect("filters serialize");
        BTreeMap::from([(SCHEME_KEY.to_string(), Value::Text(text))])
    }

    pub fn from_values(values: &BTreeMap<String, Value>) -> Result<Self, String> {
        match values.get(SCHEME_KEY).and_then(Value::as_text) {
            None | Some("") => Ok(Self::default()),
            Some(text) => toml::from_str(text).map_err(|e| e.to_string()),
        }
    }

    /// Whether `obj` passes. Inactive criteria are skipped; a filter without active criteria
    /// passes everything.
    pub fn matches(&self, obj: &Object, fmt: &DisplayFormat) -> bool {
        eval(&self.rows, obj, fmt)
    }

    /// Whether an active criterion tests a property `key` passes.
    /// The property keys its criteria test.
    pub fn keys(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for r in &self.rows {
            if let Row::Criterion(c) = r
                && !out.contains(&c.key.as_str())
            {
                out.push(&c.key);
            }
        }
        out
    }

    pub fn tests(&self, key: impl Fn(&str) -> bool) -> bool {
        self.rows
            .iter()
            .any(|r| matches!(r, Row::Criterion(c) if c.active && key(&c.key)))
    }

    /// Whether it tests what only [`page_object`] provides.
    pub fn tests_placed(&self) -> bool {
        self.tests(|k| k.starts_with(PLACED_PREFIX) || k == IN_RESULTS_KEY)
    }

    /// The quick-input fields (UI-023): one per combine group or per ungrouped criterion,
    /// each with the indices of the criteria it sets, ordered by combine text (numbers by
    /// value) and then by row.
    pub fn quick_inputs(&self) -> Vec<Vec<usize>> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (n, row) in self.rows.iter().enumerate() {
            let Row::Criterion(c) = row else { continue };
            if !c.quick_input {
                continue;
            }
            let key = c.combine.trim();
            match groups.iter_mut().find(|(k, _)| !key.is_empty() && k == key) {
                Some((_, members)) => members.push(n),
                None => groups.push((key.to_string(), vec![n])),
            }
        }
        groups.sort_by(|(a, an), (b, bn)| {
            let combine = match (a.parse::<i64>(), b.parse::<i64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                _ if a.is_empty() || b.is_empty() => Ordering::Equal,
                _ => NaturalKey::new(a).cmp(&NaturalKey::new(b)),
            };
            combine.then(an[0].cmp(&bn[0]))
        });
        groups.into_iter().map(|(_, m)| m).collect()
    }

    /// Sets the value of the criteria at `rows` (a quick-input field).
    pub fn set_values(&mut self, rows: &[usize], value: &str) {
        for &n in rows {
            if let Some(Row::Criterion(c)) = self.rows.get_mut(n) {
                c.value = value.to_string();
            }
        }
    }
}

/// Page-filter criteria on the functions placed on a page (PAGE-010): `PLACED_PREFIX` and a
/// function property; a page passes when one function on it matches.
pub const PLACED_PREFIX: &str = "placed.";

/// The function properties a page filter tests, as (key, name): the structure identifiers
/// of the DT, the representation type and the function definition ("function on page").
pub fn placed_criteria() -> Vec<(&'static str, &'static str)> {
    crate::identifier::DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != crate::identifier::Block::Device)
        .map(|b| (b.key(), b.label()))
        .chain([
            (crate::function::REPRESENTATION_KEY, "Representation type"),
            (crate::function::DEFINITION_KEY, "Function on page"),
        ])
        .collect()
}

/// The page property a page filter tests for "in the search results" (PAGE-010: page
/// filters only): the page or an object on it is an entry of the result list. It is not
/// stored; [`page_object`] fills it in.
pub const IN_RESULTS_KEY: &str = "contains_results_in_the_search_results_list";

/// Page `page` as a page filter tests it (PAGE-010): its own properties, whether it is in
/// the search results, and per function placed on it one slot of each placed criterion.
pub fn page_object(doc: &crate::object::Document, page: &Object, in_results: bool) -> Object {
    let mut out = page.clone();
    out.props
        .insert_raw(IN_RESULTS_KEY, 0, Value::Bool(in_results));
    let functions = doc
        .children(page.id)
        .filter(|o| o.class == crate::function::CLASS);
    for (slot, o) in (0u16..).zip(functions) {
        let f = function_object(o);
        for (key, _) in placed_criteria() {
            let text = Value::Text(f.text(key).to_string());
            out.props
                .insert_raw(&format!("{PLACED_PREFIX}{key}"), slot, text);
        }
    }
    out
}

/// The properties a function or connection is filtered and sorted by name on, not by code
/// (FLU-016, FLU-031, FLU-032, FLU-038).
pub const NAMED: [&str; 3] = [
    crate::trade::KEY,
    crate::fluid_line::PORT_KEY,
    crate::cable::ASSOCIATION_KEY,
];

/// The name `o` shows for property `key` of [`NAMED`]: its trade, derived when it stores
/// none, its line's port and association.
pub fn shown_name(o: &Object, key: &str) -> Option<&'static str> {
    use crate::format::Choice;
    let function = o.class == crate::function::CLASS;
    if !function && o.class != crate::connection::CLASS {
        return None;
    }
    if key == crate::trade::KEY {
        let trade = if function {
            crate::trade::of(o)
        } else {
            crate::fluid_line::trade_of(o)
        };
        Some(trade.name())
    } else if key == crate::fluid_line::PORT_KEY {
        crate::fluid_line::port_in(o.get(key)).map(Choice::name)
    } else if key == crate::cable::ASSOCIATION_KEY {
        let code = o.get(key).and_then(Value::as_int)?;
        Some(crate::cable::Association::from_code(code).name())
    } else {
        None
    }
}

/// `o` with the properties of [`NAMED`] by name.
pub fn named_object(o: &Object) -> Object {
    let mut out = o.clone();
    for key in NAMED {
        if let Some(name) = shown_name(o, key) {
            out.props.insert_raw(key, 0, Value::Text(name.to_string()));
        }
    }
    out
}

/// Function `o` as a filter tests it (FUN-013, PAGE-010): its definition and trade by name and
/// its representation type by label, the way they are shown, not by key and code.
pub fn function_object(o: &Object) -> Object {
    let f = crate::function::Function(o);
    let mut out = named_object(o);
    let name = f
        .definition()
        .map(|d| d.name().to_string())
        .unwrap_or_default();
    out.props
        .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(name));
    out.props.insert_raw(
        crate::function::REPRESENTATION_KEY,
        0,
        Value::Text(f.representation().label().to_string()),
    );
    out
}

/// AND within an alternative, OR between alternatives; a bracket takes the rest as one term.
/// Alternatives without active criteria are ignored; with none at all, everything passes.
fn eval(rows: &[Row], obj: &Object, fmt: &DisplayFormat) -> bool {
    // Per alternative: `None` until it has an active term, then the AND of its terms.
    let mut alternatives: Vec<Option<bool>> = vec![None];
    let and = |slot: &mut Option<bool>, v: bool| *slot = Some(slot.unwrap_or(true) && v);
    for (n, row) in rows.iter().enumerate() {
        let current = alternatives.last_mut().expect("starts with one");
        match row {
            Row::Or => alternatives.push(None),
            Row::Bracket => {
                let inner = &rows[n + 1..];
                if has_active(inner) {
                    and(current, eval(inner, obj, fmt));
                }
                break;
            }
            Row::Criterion(c) if c.active => and(current, criterion(c, obj, fmt)),
            Row::Criterion(_) => {}
        }
    }
    let terms: Vec<bool> = alternatives.into_iter().flatten().collect();
    terms.is_empty() || terms.contains(&true)
}

fn has_active(rows: &[Row]) -> bool {
    rows.iter()
        .any(|r| matches!(r, Row::Criterion(c) if c.active))
}

/// A criterion tests every slot of its property: one matching slot is enough (a page's
/// placed functions are slots of one field, see [`page_object`]).
fn criterion(c: &Criterion, obj: &Object, fmt: &DisplayFormat) -> bool {
    let mut fields: Vec<String> = Vec::new();
    // Quantities compared as quantities: (any compared, any hit).
    let (mut quantities, mut quantity_hit) = (false, false);
    for (_, _, value) in obj.props.iter().filter(|(k, _, _)| *k == c.key) {
        // NEWS-023: a quantity matches equal quantities in other units (1 kV is 1000 V).
        if let Value::Quantity(q) = value
            && let Some(hit) = compare_quantity(c.op, q, &c.value)
        {
            quantities = true;
            quantity_hit |= hit;
            continue;
        }
        match value {
            Value::MlText(m) => match &c.lang {
                Some(l) => {
                    fields.push(m.get_exact(&Lang::new(l.clone())).unwrap_or("").to_string())
                }
                None if m.is_empty() => fields.push(String::new()),
                None => fields.extend(m.0.values().cloned()),
            },
            v => fields.push(v.display(fmt)),
        }
    }
    if fields.is_empty() && !quantities {
        fields.push(String::new());
    }
    let hit = quantity_hit || fields.iter().any(|f| compare(c.op, f, &c.value));
    hit != c.negated
}

/// How quantity `q` compares with the criterion's values, each read as a quantity of its
/// group (a bare number in the base unit, NEWS-023); `None` when none reads as one, so the
/// text comparison applies.
fn compare_quantity(op: Operator, q: &crate::units::Quantity, value: &str) -> Option<bool> {
    let values: Vec<crate::units::Quantity> = value
        .split(';')
        .filter_map(|v| crate::units::Quantity::parse(q.group, v, None).ok())
        .collect();
    if values.is_empty() {
        return None;
    }
    // Equal within the rounding of a unit conversion.
    let eq = |b: f64| (q.base - b).abs() <= 1e-9 * q.base.abs().max(b.abs()).max(1.0);
    let hit = |v: &crate::units::Quantity| match op {
        Operator::Equal => eq(v.base),
        Operator::NotEqual => !eq(v.base),
        Operator::Less => q.base < v.base && !eq(v.base),
        Operator::LessEqual => q.base <= v.base || eq(v.base),
        Operator::Greater => q.base > v.base && !eq(v.base),
        _ => q.base >= v.base || eq(v.base),
    };
    Some(match op {
        Operator::NotEqual => values.iter().all(hit),
        _ => values.iter().any(hit),
    })
}

fn compare(op: Operator, field: &str, value: &str) -> bool {
    let values = value.split(';').map(str::trim);
    match op {
        Operator::Equal => values.into_iter().any(|v| wildcard(v, field)),
        Operator::NotEqual => !value.split(';').map(str::trim).any(|v| wildcard(v, field)),
        _ => values.into_iter().any(|v| {
            let ord = match (number(field), number(v)) {
                (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
                _ => NaturalKey::new(field).cmp(&NaturalKey::new(v)),
            };
            match op {
                Operator::Less => ord == Ordering::Less,
                Operator::LessEqual => ord != Ordering::Greater,
                Operator::Greater => ord == Ordering::Greater,
                _ => ord != Ordering::Less,
            }
        }),
    }
}

/// The leading number of a field ("4 mm" is 4), if any.
fn number(text: &str) -> Option<f64> {
    text.split_whitespace()
        .next()?
        .replace(',', ".")
        .parse()
        .ok()
}

/// Whole-field, case-insensitive match with `*` (any run) and `?` (one character).
pub fn wildcard(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::MlText;

    fn obj(props: &[(&str, &str)]) -> Object {
        let mut o = Object::new("page");
        for (k, v) in props {
            o.props.insert_raw(k, 0, Value::Text(v.to_string()));
        }
        o
    }

    fn fmt() -> DisplayFormat {
        DisplayFormat::new(Lang::new("en"), Lang::new("en"))
    }

    fn c(key: &str, value: &str) -> Row {
        Row::Criterion(Criterion::new(key, Operator::Equal, value))
    }

    #[test]
    fn wildcards_semicolons_and_whole_fields() {
        assert!(wildcard("A*", "a12"));
        assert!(wildcard("?1", "B1"));
        assert!(!wildcard("A", "A1"), "whole field");
        assert!(wildcard("*", ""));
        assert!(wildcard("", ""));
        assert!(!wildcard("", "x"));
        let f = Filter {
            rows: vec![c("location_designation", "K1;K3")],
        };
        assert!(f.matches(&obj(&[("location_designation", "k3")]), &fmt()));
        assert!(!f.matches(&obj(&[("location_designation", "K2")]), &fmt()));
        assert!(Filter::default().matches(&obj(&[]), &fmt()), "no criteria");
    }

    #[test]
    fn and_or_and_brackets() {
        // UI-024 acceptance shape: main AND ( A OR B ).
        let f = Filter {
            rows: vec![
                c("main", "true"),
                Row::Bracket,
                c("definition", "terminal strip"),
                Row::Or,
                c("definition", "plug"),
            ],
        };
        let m =
            |main: &str, def: &str| f.matches(&obj(&[("main", main), ("definition", def)]), &fmt());
        assert!(m("true", "terminal strip"));
        assert!(m("true", "plug"));
        assert!(!m("true", "motor"));
        assert!(!m("false", "plug"), "the bracket is ANDed");
        let or = Filter {
            rows: vec![c("a", "1"), c("b", "1"), Row::Or, c("c", "1")],
        };
        let m =
            |a: &str, b: &str, cc: &str| or.matches(&obj(&[("a", a), ("b", b), ("c", cc)]), &fmt());
        assert!(m("1", "1", "0"));
        assert!(m("0", "0", "1"));
        assert!(!m("1", "0", "0"));
    }

    #[test]
    fn negation_inactive_rows_operators_and_languages() {
        let mut crit = Criterion::new("page_name", Operator::Greater, "9");
        let f = |c: &Criterion| Filter {
            rows: vec![Row::Criterion(c.clone())],
        };
        assert!(
            f(&crit).matches(&obj(&[("page_name", "10")]), &fmt()),
            "numeric"
        );
        assert!(!f(&crit).matches(&obj(&[("page_name", "2")]), &fmt()));
        crit.negated = true;
        assert!(f(&crit).matches(&obj(&[("page_name", "2")]), &fmt()));
        crit.active = false;
        assert!(
            f(&crit).matches(&obj(&[("page_name", "2")]), &fmt()),
            "inactive: ignored"
        );
        let mut o = Object::new("page");
        let mut m = MlText::new();
        m.set(Lang::new("de"), "Motor");
        m.set(Lang::new("en"), "Engine");
        o.props.insert_raw("page_description", 0, Value::MlText(m));
        let mut crit = Criterion::new("page_description", Operator::Equal, "motor");
        assert!(f(&crit).matches(&o, &fmt()), "all languages");
        crit.lang = Some("en".into());
        assert!(!f(&crit).matches(&o, &fmt()));
        let ne = Criterion::new("page_description", Operator::NotEqual, "x;y");
        assert!(f(&ne).matches(&o, &fmt()));
    }

    #[test]
    fn page_filters_test_the_functions_placed_on_the_page() {
        // PAGE-010: a page passes when one function on it matches; the search results are
        // a criterion of their own.
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let mut doc = crate::object::Document::new();
        let page = Object::new(crate::props::class::PAGE);
        for location in ["K1", "K2"] {
            let mut f = Object::new(crate::function::CLASS);
            f.parent = Some(page.id);
            f.props
                .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(COIL.into()));
            f.props
                .insert_raw("location_designation", 0, Value::Text(location.into()));
            doc.insert(f);
        }
        doc.insert(page.clone());
        let filter = |key: &str, value: &str| Filter {
            rows: vec![c(&format!("{PLACED_PREFIX}{key}"), value)],
        };
        let o = page_object(&doc, &page, false);
        assert!(filter("location_designation", "K2").matches(&o, &fmt()));
        assert!(!filter("location_designation", "K3").matches(&o, &fmt()));
        assert!(filter(crate::function::DEFINITION_KEY, "coil*").matches(&o, &fmt()));
        assert!(filter(crate::function::REPRESENTATION_KEY, "multi-line").matches(&o, &fmt()));
        let results = Filter {
            rows: vec![c(IN_RESULTS_KEY, "Yes")],
        };
        assert!(results.tests_placed());
        assert!(!results.matches(&o, &fmt()));
        assert!(results.matches(&page_object(&doc, &page, true), &fmt()));
        assert!(
            !Filter {
                rows: vec![c("page_name", "1")]
            }
            .tests_placed()
        );
    }

    #[test]
    fn quick_inputs_combine_and_write_back() {
        // UI-023: criteria with the same combine value share one field; values go back into
        // the filter.
        let mut a = Criterion::new("location_designation", Operator::Equal, "A1");
        a.quick_input = true;
        a.combine = "1".into();
        let mut b = Criterion::new("function_location", Operator::Equal, "A1");
        b.quick_input = true;
        b.combine = "1".into();
        let mut d = Criterion::new("page_type", Operator::Equal, "");
        d.quick_input = true;
        let mut f = Filter {
            rows: vec![
                Row::Criterion(d),
                Row::Criterion(a),
                Row::Or,
                Row::Criterion(b),
            ],
        };
        let q = f.quick_inputs();
        assert_eq!(q, [vec![0], vec![1, 3]]);
        f.set_values(&q[1], "A2");
        assert!(f.matches(&obj(&[("location_designation", "A2")]), &fmt()));
        assert!(f.matches(&obj(&[("function_location", "A2")]), &fmt()));
        assert!(!f.matches(&obj(&[("location_designation", "A1")]), &fmt()));
        let back = Filter::from_values(&f.to_values()).unwrap();
        assert_eq!(back, f, "round trip through scheme values");
    }

    #[test]
    fn a_quantity_filter_matches_equal_quantities_in_other_units() {
        // NEWS-023 AC: a filter for 1 kV finds a part stored as 1000 V.
        use crate::units::{Quantity, UnitGroup};
        let mut part = Object::new("part");
        part.props.insert_raw(
            "part.voltage",
            0,
            Value::Quantity(Quantity::in_base(UnitGroup::Voltage, 1000.0)),
        );
        let fmt = DisplayFormat {
            lang: Lang::new("en"),
            source: Lang::new("en"),
            date_time: Default::default(),
            unit_blank: true,
            units: Default::default(),
        };
        let filter = |op, value: &str| Filter {
            rows: vec![Row::Criterion(Criterion {
                active: true,
                negated: false,
                key: "part.voltage".into(),
                op,
                value: value.into(),
                lang: None,
                quick_input: false,
                combine: String::new(),
            })],
        };
        assert!(filter(Operator::Equal, "1 kV").matches(&part, &fmt));
        assert!(
            filter(Operator::Equal, "1000").matches(&part, &fmt),
            "base unit"
        );
        assert!(!filter(Operator::Equal, "2 kV").matches(&part, &fmt));
        assert!(filter(Operator::Less, "2 kV").matches(&part, &fmt));
        assert!(filter(Operator::GreaterEqual, "999 V").matches(&part, &fmt));
        assert!(!filter(Operator::NotEqual, "1 kV").matches(&part, &fmt));
    }
}
