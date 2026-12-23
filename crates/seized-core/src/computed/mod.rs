//! Computed properties (T14.2, ADR-0217): the catalogue's read-only properties that nothing
//! stores, worked out from the document when they are read.
//!
//! Every rule is an entry of one table by object class and key. [`crate::derived::value`]
//! asks the table for what it does not derive itself, so a computed property reads the same in
//! property lists, placed texts, filters, block formats, reports and scripts. Rules return
//! nothing where the value does not apply (the plug designation of a motor), never an empty
//! text.

mod connection;
mod function;
mod page;
mod part;
mod project;
mod report;
mod space;
mod structure;

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::derived::Context;
use crate::object::Object;
use crate::value::Value;

pub(crate) use structure::Aspect;

type One = fn(&Context<'_>, &Object) -> Option<Value>;
type Many = fn(&Context<'_>, &Object) -> Vec<Option<Value>>;

/// The class whose rules hold for objects of every class.
const ANY: &str = "object";

/// How a property is worked out.
#[derive(Clone, Copy)]
enum Rule {
    /// A single value.
    One(One),
    /// Numbered values: the first is slot 1.
    Many(Many),
    /// One aspect of a structure identifier (single value).
    Structure(crate::identifier::Block, Aspect),
    /// The same, one value per sub-identifier level.
    Levels(crate::identifier::Block, Aspect),
    /// A property of each connection point of a 3D placement.
    Point(&'static str),
}

/// The rules of one object class, as its module lists them.
type Rules = Vec<(String, Rule)>;

fn one(key: &str, f: One) -> (String, Rule) {
    (key.to_string(), Rule::One(f))
}

fn many(key: &str, f: Many) -> (String, Rule) {
    (key.to_string(), Rule::Many(f))
}

fn table() -> &'static HashMap<&'static str, HashMap<String, Rule>> {
    static TABLE: OnceLock<HashMap<&'static str, HashMap<String, Rule>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t: HashMap<&'static str, HashMap<String, Rule>> = HashMap::new();
        for (class, rules) in function::rules()
            .into_iter()
            .chain(connection::rules())
            .chain(page::rules())
            .chain(project::rules())
            .chain(part::rules())
            .chain(report::rules())
            .chain(space::rules())
        {
            for (key, rule) in rules {
                let twice = t.entry(class).or_default().insert(key.clone(), rule);
                debug_assert!(twice.is_none(), "two rules for {class}.{key}");
            }
        }
        t
    })
}

/// Properties the catalogue lists for things that are no objects of their own (a strip in a
/// report, a 3D function): the class that carries them, the catalogue's class, the keys.
pub(crate) fn carried() -> Vec<(&'static str, &'static str, Vec<String>)> {
    fn keys(rules: Rules) -> Vec<String> {
        rules.into_iter().map(|(k, _)| k).collect()
    }
    use crate::function::CLASS as FUNCTION;
    vec![
        (
            FUNCTION,
            "terminal_strip_in_reports",
            keys(report::strip_rules()),
        ),
        (FUNCTION, "plugs_in_reports", keys(report::plug_rules())),
        (FUNCTION, "cables_in_reports", keys(report::cable_rules())),
        (FUNCTION, "3d_function", keys(space::item_rules())),
        (
            crate::drilling::CUTOUT_CLASS,
            "3d_function",
            keys(space::cutout_rules()),
        ),
        (
            FUNCTION,
            "placement_on_layer",
            keys(function::place_rules()),
        ),
        (FUNCTION, "reference", keys(function::page_rules())),
        (FUNCTION, "component", keys(function::symbol_rules())),
        (
            FUNCTION,
            "mechanical_object",
            keys(space::mechanical_rules()),
        ),
        (
            crate::placeholder::CLASS,
            "placeholder_text",
            keys(project::placeholder_rules()),
        ),
        (
            crate::segment_template::CLASS,
            "segment_template_pre_planning",
            keys(project::segment_template_rules()),
        ),
    ]
}

fn rule(class: &str, key: &str) -> Option<Rule> {
    let t = table();
    let own = t.get(class).and_then(|r| r.get(key));
    own.or_else(|| t.get(ANY)?.get(key)).copied()
}

/// Whether property `key` of `class` objects is computed here.
pub fn is_computed(class: &str, key: &str) -> bool {
    rule(class, key).is_some()
}

/// Computed property `key[slot]` of `o`; none where it has no value (or no rule). A single
/// value answers any slot: a report row hands its connection point's down.
pub fn value(ctx: &Context<'_>, o: &Object, key: &str, slot: u16) -> Option<Value> {
    match rule(&o.class, key)? {
        Rule::One(f) => f(ctx, o),
        Rule::Structure(b, a) => structure::value(ctx, o, b, a),
        many => all(ctx, o, many)
            .into_iter()
            .nth(usize::from(slot).checked_sub(1)?)
            .flatten(),
    }
}

fn all(ctx: &Context<'_>, o: &Object, rule: Rule) -> Vec<Option<Value>> {
    match rule {
        Rule::Many(f) => f(ctx, o),
        Rule::Levels(b, a) => structure::levels(ctx, o, b, a),
        Rule::Point(of) => space::points(ctx, o, of),
        Rule::One(_) | Rule::Structure(..) => Vec::new(),
    }
}

/// The slots of computed property `key` of `o` that have a value.
pub fn slots(ctx: &Context<'_>, o: &Object, key: &str) -> Vec<u16> {
    match rule(&o.class, key) {
        None => Vec::new(),
        Some(Rule::One(_) | Rule::Structure(..)) => {
            value(ctx, o, key, 0).map(|_| 0).into_iter().collect()
        }
        Some(r) => all(ctx, o, r)
            .iter()
            .zip(1u16..)
            .filter(|(v, _)| v.is_some())
            .map(|(_, n)| n)
            .collect(),
    }
}

/// `s` as a value; nothing when empty.
fn text(s: impl Into<String>) -> Option<Value> {
    let s = s.into();
    (!s.is_empty()).then_some(Value::Text(s))
}

/// How many there are, none included.
fn count(n: usize) -> Option<Value> {
    i64::try_from(n).ok().map(Value::Int)
}

/// A flag as yes or nothing, as the protection indicators read.
fn flag(b: bool) -> Option<Value> {
    b.then_some(Value::Bool(true))
}

/// The stored or derived text of `key` as shown, trimmed.
fn shown(ctx: &Context<'_>, o: &Object, key: &str) -> String {
    crate::derived::value(ctx, o, key, 0)
        .map(|v| v.display(&ctx.display).trim().to_string())
        .unwrap_or_default()
}

/// An English name of the program (a function definition's, a page type's), in the language
/// shown.
fn named(ctx: &Context<'_>, english: &str) -> Option<Value> {
    text(ctx.translate(&ctx.display.lang.0, english))
}

/// The time of day of a stored date and time, as the project writes times.
fn time_of(ctx: &Context<'_>, o: &Object, key: &str) -> Option<Value> {
    match o.get(key)? {
        Value::DateTime(t) => text(ctx.display.date_time.time(*t)),
        _ => None,
    }
}

/// The times of day of the numbered dates `o` has under `key`.
fn times_of(ctx: &Context<'_>, o: &Object, key: &str) -> Vec<Option<Value>> {
    let dates: Vec<(u16, &Value)> = o
        .props
        .iter()
        .filter(|(k, ..)| *k == key)
        .map(|(_, s, v)| (s, v))
        .collect();
    let last = dates.iter().map(|(s, _)| *s).max().unwrap_or(0);
    (1..=last)
        .map(|slot| match dates.iter().find(|(s, _)| *s == slot)?.1 {
            Value::DateTime(t) => text(ctx.display.date_time.time(*t)),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests;
