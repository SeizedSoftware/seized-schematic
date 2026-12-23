//! Formula content assist (T11.26, spec ECC-035): what may follow the cursor in a formula.
//! The receiver before the last `.` is evaluated on the formula's component, without commands,
//! and the members of its value are offered: a component's parameters, children and methods,
//! a collection's, a text's or a number's methods. Without a receiver the functions, the
//! keywords and the members of the formula's own component are offered.

use crate::config_component::{self as cc, Datum};
use crate::config_formula as cf;
use crate::config_model as cm;
use crate::object::{Document, ObjectId};

/// One proposal: what the list shows and what replaces the word being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub insert: String,
}

/// The proposals for the text before the cursor, and the byte offset the word being typed
/// starts at (the insert replaces the text from there to the cursor).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Completion {
    pub start: usize,
    pub items: Vec<Item>,
}

/// Methods of every component (ECF-018 to ECF-023, ECF-027). A signature with arguments
/// inserts the name and an opening bracket.
pub const COMPONENT_METHODS: &[&str] = &[
    "absoluteName",
    "comment",
    "dc",
    "derived",
    "dos",
    "dos(typeName)",
    "droot",
    "existsRelRef(relName)",
    "freePlaces(placeholder)",
    "hasParameter(name)",
    "isAssignableTo(typeName)",
    "isExtension(placeholder)",
    "isExtensionPlaced(placeholder)",
    "isInstanceOf(typeName)",
    "isNull",
    "isPlaceholder",
    "isPlaceholderPlaced",
    "mc",
    "mo(name)",
    "mos",
    "mos(typeName)",
    "mosWithPlaceholders",
    "mroot",
    "name",
    "origin",
    "parameter(name)",
    "placeholderName",
    "placeholders",
    "project",
    "rdc",
    "rdos",
    "relRef(relName)",
    "rmc",
    "rmos",
    "rmos(typeName)",
    "superType",
    "type",
];

/// Methods of lists, sets, bags, arrays and maps (ECF-013 to ECF-017).
pub const COLLECTION_METHODS: &[&str] = &[
    "any(x | …)",
    "append(x)",
    "asBag",
    "asList",
    "asSet",
    "at(index)",
    "collect(x | …)",
    "count(x)",
    "excludes(x)",
    "excluding(x)",
    "exists(x | …)",
    "first",
    "flatten",
    "forAll(x | …)",
    "includes(x)",
    "including(x)",
    "indexOf(x)",
    "intersection(c)",
    "intoInject(x, a | …)",
    "isEmpty",
    "isUnique(x | …)",
    "last",
    "max",
    "min",
    "notEmpty",
    "one(x | …)",
    "prepend(x)",
    "reject(x | …)",
    "reverse",
    "select(x | …)",
    "size",
    "sortedBy(x | …)",
    "sortedNatural",
    "subList(from, to)",
    "sum",
    "union(c)",
];

/// Methods of maps (ECF-016).
pub const MAP_METHODS: &[&str] = &[
    "containsKey(key)",
    "get(key)",
    "isEmpty",
    "keys",
    "property(name)",
    "propertyNames",
    "size",
    "values",
];

/// Methods of texts (ECF-011).
pub const STRING_METHODS: &[&str] = &[
    "asBoolean",
    "asDouble",
    "asInteger",
    "contains(text)",
    "endsWith(text)",
    "indexOf(text)",
    "isNull",
    "lastIndexOf(text)",
    "left(n)",
    "matches(regex)",
    "replaceAll(regex, text)",
    "replaceFirst(regex, text)",
    "replaceLast(regex, text)",
    "right(n)",
    "size",
    "split(regex)",
    "startsWith(text)",
    "substring(from, to)",
    "toLower",
    "toUpper",
    "trim",
];

/// Methods of numbers (ECF-010, ECF-012).
pub const NUMBER_METHODS: &[&str] = &[
    "abs",
    "acos",
    "asDouble",
    "asInteger",
    "asString",
    "asin",
    "atan",
    "ceil",
    "cos",
    "degrees",
    "floor",
    "isInfinite",
    "isMaxValue",
    "isMinValue",
    "isNaN",
    "isNull",
    "ln",
    "lg",
    "log(base)",
    "max(n)",
    "min(n)",
    "mod(n)",
    "pow(n)",
    "radians",
    "round",
    "sin",
    "sqrt",
    "tan",
];

/// Functions and keywords offered where no receiver precedes the cursor (ECF-009, ECF-019 to
/// ECF-021, ECF-025, ECF-026).
pub const FUNCTIONS: &[&str] = &[
    "E()",
    "PI()",
    "absRef(absName)",
    "and",
    "date(format)",
    "else",
    "endif",
    "error(text)",
    "existsRef(absName)",
    "false",
    "if",
    "let",
    "not",
    "notNULL(x)",
    "null",
    "or",
    "ref(absName)",
    "switch",
    "then",
    "this",
    "true",
    "type(absName)",
];

/// What may follow `before` (the formula's text up to the cursor) in a formula of component
/// `this` (ECC-035).
pub fn complete(doc: &Document, this: Option<ObjectId>, before: &str) -> Completion {
    let start = word_start(before);
    let prefix = &before[start..];
    let receiver = before[..start].strip_suffix('.').map(receiver_text);
    let mut items: Vec<Item> = Vec::new();
    match receiver {
        Some(r) => {
            let value = this.and_then(|t| {
                let e = cf::parse(&format!("={r}")).ok()?;
                cf::Context::new(doc).eval(&e, t).ok()
            });
            match value {
                Some(d) => members(doc, &d, &mut items),
                // A receiver that cannot be evaluated here (a class's formula, a
                // block variable): most formulas navigate components.
                None => methods(COMPONENT_METHODS, &mut items),
            }
        }
        None => {
            methods(FUNCTIONS, &mut items);
            if let Some(t) = this {
                members(doc, &Datum::Component(t), &mut items);
            }
        }
    }
    let p = prefix.to_lowercase();
    items.retain(|i| i.label.to_lowercase().starts_with(&p));
    items.sort_by_key(|i| i.label.to_lowercase());
    items.dedup();
    Completion { start, items }
}

/// The members of value `d`.
fn members(doc: &Document, d: &Datum, items: &mut Vec<Item>) {
    match d {
        Datum::Component(c) => {
            if let Some(o) = doc.get(*c) {
                // An instance's parameters are its class's; a class lists its own.
                let class = if o.class == cc::INSTANCE_CLASS {
                    cc::class_named(doc, o.text(cc::OF_KEY))
                } else if o.class == cc::CLASS_CLASS {
                    Some(o)
                } else {
                    None
                };
                for p in class.map(|k| cc::parameters(doc, k)).unwrap_or_default() {
                    let n = format!("${}", cm::name(p));
                    items.push(Item {
                        label: format!("{n} – {}", cc::param_type(doc, p)),
                        insert: n,
                    });
                }
                for ch in doc.children(*c) {
                    let n = cm::name(ch);
                    if (ch.class == cc::INSTANCE_CLASS || ch.class == cm::MECHATRONIC_CLASS)
                        && !n.is_empty()
                    {
                        items.push(Item {
                            label: format!("§{n}"),
                            insert: format!("§{n}"),
                        });
                    }
                }
            }
            methods(COMPONENT_METHODS, items);
        }
        Datum::Map(..) => methods(MAP_METHODS, items),
        Datum::Pair(..) => methods(&["key", "value"], items),
        Datum::Str(_) => methods(STRING_METHODS, items),
        Datum::Int(_) | Datum::Real(_) => methods(NUMBER_METHODS, items),
        Datum::Null | Datum::Bool(_) => {}
        _ => methods(COLLECTION_METHODS, items),
    }
}

fn methods(list: &[&str], items: &mut Vec<Item>) {
    for s in list {
        let insert = match s.split_once('(') {
            Some((n, ")")) => format!("{n}()"),
            Some((n, _)) => format!("{n}("),
            None => (*s).to_string(),
        };
        items.push(Item {
            label: (*s).to_string(),
            insert,
        });
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$' || c == '§'
}

/// Where the word ending at the end of `s` starts.
fn word_start(s: &str) -> usize {
    s.char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(s.len(), |(k, _)| k)
}

/// The receiver ending at the end of `s`: a chain of words, calls, indexes and strings,
/// back to an operator, a blank or an opening bracket at its own level.
fn receiver_text(s: &str) -> &str {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut depth = 0i32;
    let mut quoted = false;
    let mut start = s.len();
    for &(k, c) in chars.iter().rev() {
        if quoted {
            if c == '\'' {
                quoted = false;
            }
            start = k;
            continue;
        }
        match c {
            '\'' => quoted = true,
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            c if is_word(c) || c == '.' => {}
            _ => break,
        }
        start = k;
    }
    s[start..].trim_start_matches('=')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::config_model::AssemblyKind;

    /// Library L with Station (parameter Speed) and Motor (parameter Power); project P with
    /// a station S1 holding motor M1.
    fn model() -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        for (n, p) in [("Station", "Speed"), ("Motor", "Power")] {
            let (c, ch) = cc::add_class(&doc, lib, n, cc::MECHATRONIC, &[]).unwrap();
            apply_raw(&mut doc, vec![ch]);
            let (_, ch) = cc::add_parameter(&doc, c, p, "Integer", "", "1").unwrap();
            apply_raw(&mut doc, vec![ch]);
            // A station may hold motors.
            let permitted: Vec<String> = if n == "Station" {
                vec!["Motor".into()]
            } else {
                Vec::new()
            };
            apply_raw(&mut doc, cc::set_levels(c, &permitted, n == "Station"));
        }
        let st = cc::class_named(&doc, "L.Station").unwrap().id;
        let (_, ch) = cc::add_placeholder(&doc, st, "Extras", "L.Motor", "0..2").unwrap();
        apply_raw(&mut doc, vec![ch]);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (s1, cs) =
            crate::config_project::create_instance(&doc, "L.Station", root, "S1", None, false)
                .unwrap();
        apply_raw(&mut doc, cs);
        let (m1, cs) =
            crate::config_project::create_instance(&doc, "L.Motor", s1, "M1", None, false).unwrap();
        apply_raw(&mut doc, cs);
        (doc, s1, m1)
    }

    fn labels(c: &Completion) -> Vec<&str> {
        c.items.iter().map(|i| i.insert.as_str()).collect()
    }

    #[test]
    fn after_mc_the_parents_members_are_offered() {
        // ECC-035 AC: after `mc.` the list shows parent-level members.
        let (doc, _, m1) = model();
        let c = complete(&doc, Some(m1), "=mc.");
        let l = labels(&c);
        assert!(l.contains(&"$Speed"), "{l:?}");
        assert!(
            !l.contains(&"$Power"),
            "the motor's own parameter is not the parent's"
        );
        assert!(l.contains(&"§M1") && l.contains(&"mos") && l.contains(&"absoluteName"));
        assert_eq!(c.start, 4);
        // A prefix narrows the list and the start marks the word replaced.
        let c = complete(&doc, Some(m1), "=mc.$Sp");
        assert_eq!(labels(&c), ["$Speed"]);
        assert_eq!(c.start, 4);
        let c = complete(&doc, Some(m1), "=1 + mc.ab");
        assert_eq!(labels(&c), ["absoluteName"]);
    }

    #[test]
    fn the_receivers_type_decides_the_list() {
        let (doc, s1, m1) = model();
        let has = |text: &str, x: &str| labels(&complete(&doc, Some(m1), text)).contains(&x);
        assert!(has("=mos.", "select("), "a list");
        assert!(
            has("=mc.mos('L.Motor').first.", "$Power"),
            "brackets and strings"
        );
        assert!(has("=name.", "toUpper"), "a text");
        assert!(has("=mc.§M1.mc.", "$Speed"), "`mc` with a receiver");
        assert!(has("=$Power.", "sqrt"), "a number");
        // No receiver: the functions, keywords and this component's members.
        let l = complete(&doc, Some(s1), "=");
        let l = labels(&l);
        assert!(l.contains(&"ref(") && l.contains(&"if") && l.contains(&"$Speed"));
        // A receiver that cannot be evaluated offers the component methods.
        assert!(labels(&complete(&doc, None, "=x.")).contains(&"rmos"));
    }

    #[test]
    fn every_listed_method_without_arguments_is_known() {
        // The lists stay true to the language: each method offered without arguments is
        // dispatched on a value of its kind (a wrong argument is fine, an unknown name not).
        let (doc, _, m1) = model();
        // Some component methods belong to classes only.
        let cases: [(&[&str], &[&str]); 5] = [
            (&["this", "type('L.Motor')"], COMPONENT_METHODS),
            (&["List{1, 2}"], COLLECTION_METHODS),
            (&["'abc'"], STRING_METHODS),
            (&["2.5", "2"], NUMBER_METHODS),
            (&["Map{Pair{'a', 1}}"], MAP_METHODS),
        ];
        for (receivers, list) in cases {
            for m in list.iter().filter(|m| !m.contains('(')) {
                let errors: Vec<String> = receivers
                    .iter()
                    .filter_map(|r| cf::evaluate(&doc, m1, &format!("={r}.{m}")).err())
                    .collect();
                let unknown = |e: &String| e.contains("has no method") || e.contains("no function");
                assert!(
                    errors.len() < receivers.len() || !errors.iter().all(unknown),
                    "{m}: {errors:?}"
                );
            }
        }
    }
}
