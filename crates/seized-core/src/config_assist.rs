//! Formula content assist (T11.26, spec ECC-035): what may follow the cursor in a formula.
//! The receiver before the last `.` is evaluated on the formula's component, without commands,
//! and the members of its value are offered: a component's parameters, children and methods,
//! a collection's, a text's or a number's methods. Without a receiver the functions, the
//! keywords and the members of the formula's own component are offered.

use crate::config_component::{self as cc, Datum};
use crate::config_formula as cf;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};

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
    "anchor",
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
    "link",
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

/// The words of the formula language itself, for colouring a formula.
pub const KEYWORDS: &[&str] = &[
    "and", "case", "else", "endif", "false", "if", "implies", "in", "let", "mc", "mroot", "not",
    "null", "or", "switch", "then", "this", "true",
];

/// What a formula being typed is evaluated on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    /// The component `this` is: a project component, or the class whose formula it is.
    pub this: Option<ObjectId>,
    /// The classes `this` has, where no object stands for it: an installed component of a
    /// draft, or the results a validity formula checks.
    pub classes: Vec<ObjectId>,
    /// The class `mc` is, when `this` is installed in one.
    pub owner: Option<ObjectId>,
    /// Variables bound around the formula, with the formula each takes its items from: the
    /// loops around a form element.
    pub names: Vec<(String, String)>,
}

impl Place {
    /// On component or class `id`.
    pub fn of(id: ObjectId) -> Place {
        Place {
            this: Some(id),
            ..Place::default()
        }
    }
}

/// What an expression gives as far as it is known without evaluating it.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// A component of one of these classes, installed in class `owner`.
    Component {
        classes: Vec<ObjectId>,
        owner: Option<ObjectId>,
    },
    Many(Box<Kind>),
    Map,
    Pair,
    Text,
    Number,
    Truth,
    Unknown,
}

impl Kind {
    fn component(classes: Vec<ObjectId>) -> Kind {
        Kind::Component {
            classes,
            owner: None,
        }
    }

    /// The kind of value parameter type `ty` names.
    fn of_type(doc: &Document, ty: &str) -> Kind {
        match ty {
            "String" | "STRING" | "CHAR" | "Plug" | "Socket" => Kind::Text,
            "Boolean" | "BOOL" => Kind::Truth,
            "List" | "Set" | "Bag" => Kind::Many(Box::new(Kind::Unknown)),
            "Map" | "OrderedMap" | "BidiMap" => Kind::Map,
            "Pair" => Kind::Pair,
            "Integer" | "Double" | "Real" => Kind::Number,
            t if crate::config_plc_types::is_number(t) => Kind::Number,
            t => cc::class_named(doc, t).map_or(Kind::Unknown, |c| Kind::component(vec![c.id])),
        }
    }

    /// The kind of value `d` is.
    fn of(doc: &Document, d: &Datum) -> Kind {
        match d {
            Datum::Component(c) => Kind::component(
                doc.get(*c)
                    .and_then(|o| match o.class.as_str() {
                        cc::CLASS_CLASS => Some(o.id),
                        _ => cc::class_of(doc, o).map(|k| k.id),
                    })
                    .into_iter()
                    .collect(),
            ),
            Datum::Str(_) => Kind::Text,
            Datum::Int(_) | Datum::Whole(_) | Datum::Real(_) => Kind::Number,
            Datum::Bool(_) => Kind::Truth,
            Datum::Map(..) => Kind::Map,
            Datum::Pair(..) => Kind::Pair,
            Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => Kind::Many(Box::new(
                l.first().map_or(Kind::Unknown, |d| Kind::of(doc, d)),
            )),
            _ => Kind::Unknown,
        }
    }
}

/// The variables known at the cursor, the innermost last: their kinds and, where the formula
/// they come from can be evaluated, a value each may take.
#[derive(Default, Clone)]
struct Names {
    kinds: Vec<(String, Kind)>,
    values: std::collections::BTreeMap<String, Datum>,
}

/// Reads kinds off expressions in the class model (ECC-035): in a class's own formulas there
/// is no component to evaluate on.
struct Reader<'d> {
    doc: &'d Document,
    this: Kind,
}

impl Reader<'_> {
    /// The classes a component of `class` can stand under: those that install one or have a
    /// place for it.
    fn holders(&self, classes: &[ObjectId]) -> Vec<ObjectId> {
        let fits = |ty: &str| {
            classes
                .iter()
                .filter_map(|k| self.doc.get(*k))
                .any(|k| cc::is_a(self.doc, k, ty))
        };
        self.doc
            .iter()
            .filter(|o| o.class == cc::CLASS_CLASS)
            .filter(|c| {
                cc::installed(self.doc, c)
                    .into_iter()
                    .any(|i| fits(i.text(cc::OF_KEY)))
                    || cc::placeholders(self.doc, c)
                        .into_iter()
                        .any(|p| fits(p.text(cc::TYPE_KEY)))
            })
            .map(|c| c.id)
            .collect()
    }

    fn parent(&self, k: &Kind) -> Kind {
        match k {
            Kind::Component { owner: Some(o), .. } => Kind::component(vec![*o]),
            Kind::Component { classes, .. } => Kind::component(self.holders(classes)),
            _ => Kind::Unknown,
        }
    }

    fn class(&self, name: &str) -> Kind {
        Kind::component(
            cc::class_named(self.doc, name)
                .map(|c| c.id)
                .into_iter()
                .collect(),
        )
    }

    /// What installed components and placeholders put below components of `classes`.
    fn below(&self, classes: &[ObjectId]) -> Kind {
        let mut out = Vec::new();
        for c in classes.iter().filter_map(|k| self.doc.get(*k)) {
            let names = cc::installed(self.doc, c)
                .into_iter()
                .map(|i| i.text(cc::OF_KEY))
                .chain(
                    cc::placeholders(self.doc, c)
                        .into_iter()
                        .map(|p| p.text(cc::TYPE_KEY)),
                );
            for n in names {
                if let Some(k) = cc::class_named(self.doc, n)
                    && !out.contains(&k.id)
                {
                    out.push(k.id);
                }
            }
        }
        Kind::Many(Box::new(Kind::component(out)))
    }

    /// What `name`, a parameter, a child (`§name`) or a method without arguments, gives on `on`.
    fn member(&self, on: &Kind, name: &str, args: &[cf::Expr], names: &Names) -> Kind {
        let typed = match args.first() {
            Some(cf::Expr::Lit(Datum::Str(t))) => Some(self.class(t)),
            _ => None,
        };
        match on {
            Kind::Component { classes, .. } => {
                let found = classes
                    .iter()
                    .filter_map(|c| self.doc.get(*c))
                    .find_map(|c| {
                        let child = name.strip_prefix('§');
                        if let Some(n) = child {
                            return cc::installed(self.doc, c)
                                .into_iter()
                                .find(|i| cm::name(i) == n)
                                .and_then(|i| cc::class_named(self.doc, i.text(cc::OF_KEY)))
                                .map(|k| Kind::Component {
                                    classes: vec![k.id],
                                    owner: Some(c.id),
                                });
                        }
                        let p = name.strip_prefix('$').unwrap_or(name);
                        cc::parameters(self.doc, c)
                            .into_iter()
                            .find(|q| cm::name(q) == p)
                            .map(|q| Kind::of_type(self.doc, &cc::param_type(self.doc, q)))
                    });
                if let Some(k) = found {
                    return k;
                }
                match name {
                    "mc" | "dc" => self.parent(on),
                    "origin" | "derived" | "project" | "mroot" | "droot" | "superType" => {
                        Kind::component(Vec::new())
                    }
                    "type" => on.clone(),
                    "mos" | "dos" | "rmos" | "rdos" | "mosWithPlaceholders" | "rmc" | "rdc" => {
                        match (typed, name) {
                            (Some(k), _) => Kind::Many(Box::new(k)),
                            (None, "mos" | "mosWithPlaceholders") => self.below(classes),
                            _ => Kind::Many(Box::new(Kind::component(Vec::new()))),
                        }
                    }
                    "mo" => match args.first() {
                        Some(cf::Expr::Lit(Datum::Str(n))) => {
                            self.member(on, &format!("§{n}"), &[], names)
                        }
                        _ => Kind::component(Vec::new()),
                    },
                    "absoluteName" | "comment" | "name" | "placeholderName" => Kind::Text,
                    n if n.starts_with("is") || n.starts_with("exists") => Kind::Truth,
                    _ => Kind::Unknown,
                }
            }
            Kind::Many(item) => match name {
                "first" | "last" | "any" | "at" | "min" | "max" | "one" => (**item).clone(),
                "size" | "count" | "indexOf" | "sum" => Kind::Number,
                "collect" => match args.first() {
                    Some(cf::Expr::Block(vars, body)) => {
                        let mut inner = names.clone();
                        for v in vars {
                            inner.kinds.push((v.clone(), (**item).clone()));
                        }
                        Kind::Many(Box::new(self.kind(body, &inner)))
                    }
                    _ => Kind::Many(Box::new(Kind::Unknown)),
                },
                "exists" | "forAll" | "includes" | "excludes" | "isEmpty" | "notEmpty"
                | "isUnique" => Kind::Truth,
                "flatten" => match &**item {
                    Kind::Many(_) => (**item).clone(),
                    _ => on.clone(),
                },
                _ => on.clone(),
            },
            Kind::Map => match name {
                "keys" | "values" | "propertyNames" => Kind::Many(Box::new(Kind::Unknown)),
                "size" => Kind::Number,
                _ => Kind::Unknown,
            },
            Kind::Text => match name {
                "size" | "indexOf" | "lastIndexOf" | "asInteger" | "asDouble" => Kind::Number,
                "split" => Kind::Many(Box::new(Kind::Text)),
                "contains" | "startsWith" | "endsWith" | "matches" | "isNull" | "asBoolean" => {
                    Kind::Truth
                }
                _ => Kind::Text,
            },
            Kind::Number => match name {
                "asString" => Kind::Text,
                n if n.starts_with("is") => Kind::Truth,
                _ => Kind::Number,
            },
            Kind::Pair | Kind::Truth | Kind::Unknown => Kind::Unknown,
        }
    }

    fn kind(&self, e: &cf::Expr, names: &Names) -> Kind {
        use cf::Expr as E;
        match e {
            E::Lit(d) => Kind::of(self.doc, d),
            E::This => self.this.clone(),
            E::Mc => self.parent(&self.this),
            E::MRoot => Kind::component(Vec::new()),
            E::Param(p) => self.member(&self.this, &format!("${p}"), &[], names),
            E::Name(n) => names
                .kinds
                .iter()
                .rev()
                .find(|(v, _)| v == n)
                .map(|(_, k)| k.clone())
                .unwrap_or_else(|| self.member(&self.this, n, &[], names)),
            E::Func(f, args) => match (f.as_str(), args.first()) {
                ("type", Some(E::Lit(Datum::Str(t)))) => self.class(t),
                ("ref" | "absRef", _) => Kind::component(Vec::new()),
                _ => self.member(&self.this, f, args, names),
            },
            E::Construct(kind, items) => match Kind::of_type(self.doc, kind) {
                Kind::Many(_) => Kind::Many(Box::new(
                    items.first().map_or(Kind::Unknown, |i| self.kind(i, names)),
                )),
                k => k,
            },
            E::Member(on, name) => self.member(&self.kind(on, names), name, &[], names),
            E::Call(on, name, args) => self.member(&self.kind(on, names), name, args, names),
            E::Unary(_, a) => self.kind(a, names),
            E::Binary(_, a, b) => match (self.kind(a, names), self.kind(b, names)) {
                (Kind::Text, _) | (_, Kind::Text) => Kind::Text,
                (k, _) => k,
            },
            E::Cond(_, a, b) => match self.kind(a, names) {
                Kind::Unknown => self.kind(b, names),
                k => k,
            },
            E::Block(..) | E::Switch(..) | E::Range(..) => Kind::Unknown,
            E::Let(defs, body) => {
                let mut inner = names.clone();
                for (n, e) in defs {
                    let k = self.kind(e, &inner);
                    inner.kinds.push((n.clone(), k));
                }
                self.kind(body, &inner)
            }
        }
    }
}

/// What may follow `before` (the formula's text up to the cursor) in a formula standing at
/// `at` (ECC-035).
pub fn complete(doc: &Document, at: &Place, before: &str) -> Completion {
    let start = word_start(before);
    let prefix = &before[start..];
    let receiver = before[..start].strip_suffix('.').map(receiver_text);
    let this = match at.this.and_then(|t| doc.get(t)) {
        Some(o) if at.classes.is_empty() => Kind::of(doc, &Datum::Component(o.id)),
        _ => Kind::component(at.classes.clone()),
    };
    let this = match this {
        Kind::Component { classes, .. } => Kind::Component {
            classes,
            owner: at.owner,
        },
        k => k,
    };
    let reader = Reader { doc, this };
    let names = names_at(&reader, at, &before[..start]);
    let mut items: Vec<Item> = Vec::new();
    match receiver {
        Some(r) => match value_of(doc, at.this, r, &names) {
            Some(d) => members(doc, &d, &mut items),
            None => {
                let kind =
                    cf::parse(&format!("={r}")).map_or(Kind::Unknown, |e| reader.kind(&e, &names));
                kind_members(doc, &kind, &mut items);
            }
        },
        None => {
            methods(FUNCTIONS, &mut items);
            for (n, _) in names.kinds.iter().rev() {
                items.push(Item {
                    label: n.clone(),
                    insert: n.clone(),
                });
            }
            match at.this {
                Some(t) => members(doc, &Datum::Component(t), &mut items),
                None => kind_members(doc, &reader.this, &mut items),
            }
        }
    }
    let p = prefix.to_lowercase();
    items.retain(|i| i.label.to_lowercase().starts_with(&p));
    items.sort_by_key(|i| i.label.to_lowercase());
    items.dedup();
    Completion { start, items }
}

/// The value of formula text `text` on `this`; nothing where it has none or is null, as a
/// class's `mc` is.
fn value_of(doc: &Document, this: Option<ObjectId>, text: &str, names: &Names) -> Option<Datum> {
    let e = cf::parse(&format!("={text}")).ok()?;
    cf::Context::new(doc)
        .with_vars(names.values.clone())
        .eval(&e, this?)
        .ok()
        .filter(|d| *d != Datum::Null)
}

/// The variables known at the end of `before`: those bound around the formula, and those of
/// the blocks the cursor is in (`mos.select(x | …`).
fn names_at(reader: &Reader, at: &Place, before: &str) -> Names {
    let mut names = Names::default();
    let bind = |names: &mut Names, vars: &[&str], from: &str| {
        let item = value_of(reader.doc, at.this, from, names).and_then(|d| match d {
            Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => l.into_iter().next(),
            _ => None,
        });
        let kind = match cf::parse(&format!("={from}")).map(|e| reader.kind(&e, names)) {
            Ok(Kind::Many(k)) => *k,
            _ => Kind::Unknown,
        };
        for (n, v) in vars.iter().enumerate() {
            // Only the first is an item; `intoInject` has the result so far as its second.
            let (kind, item) = if n == 0 {
                (kind.clone(), item.clone())
            } else {
                (Kind::Unknown, None)
            };
            names.kinds.push((v.to_string(), kind));
            match item {
                Some(d) => names.values.insert(v.to_string(), d),
                None => names.values.remove(*v),
            };
        }
    };
    for (n, from) in &at.names {
        bind(&mut names, &[n], from.trim().trim_start_matches('='));
    }
    let mut quoted = false;
    let mut open = Vec::new();
    for (k, c) in before.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            _ if quoted => {}
            '(' => open.push(k),
            ')' => {
                open.pop();
            }
            _ => {}
        }
    }
    for k in open {
        let Some((vars, _)) = before[k + 1..].split_once('|') else {
            continue;
        };
        let vars: Vec<&str> = vars.split(',').map(str::trim).collect();
        if vars.iter().any(|v| v.is_empty() || !v.chars().all(is_word)) {
            continue;
        }
        let call = &before[..k];
        if let Some(on) = call[..word_start(call)].strip_suffix('.') {
            bind(&mut names, &vars, receiver_text(on));
        }
    }
    names
}

/// The members of the values of `kind`. What is not known is offered as a component: most
/// formulas navigate them.
fn kind_members(doc: &Document, kind: &Kind, items: &mut Vec<Item>) {
    match kind {
        Kind::Component { classes, .. } => {
            for c in classes.iter().filter_map(|c| doc.get(*c)) {
                class_members(doc, c, items);
            }
            methods(COMPONENT_METHODS, items);
        }
        Kind::Unknown => methods(COMPONENT_METHODS, items),
        Kind::Many(_) => methods(COLLECTION_METHODS, items),
        Kind::Map => methods(MAP_METHODS, items),
        Kind::Pair => methods(&["key", "value"], items),
        Kind::Text => methods(STRING_METHODS, items),
        Kind::Number => methods(NUMBER_METHODS, items),
        Kind::Truth => {}
    }
}

/// The parameters of class `c` and the components installed in it.
fn class_members(doc: &Document, c: &Object, items: &mut Vec<Item>) {
    for p in cc::parameters(doc, c) {
        let n = format!("${}", cm::name(p));
        items.push(Item {
            label: format!("{n} – {}", cc::param_type(doc, p)),
            insert: n,
        });
    }
    for i in cc::installed(doc, c) {
        let n = format!("§{}", cm::name(i));
        items.push(Item {
            label: n.clone(),
            insert: n,
        });
    }
}

/// The members of value `d`.
fn members(doc: &Document, d: &Datum, items: &mut Vec<Item>) {
    let Datum::Component(c) = d else {
        return match d {
            Datum::Null => {}
            _ => kind_members(doc, &Kind::of(doc, d), items),
        };
    };
    if let Some(o) = doc.get(*c) {
        // An instance's parameters are its class's, its children its own; a class lists what
        // its components will have.
        if o.class == cc::CLASS_CLASS {
            class_members(doc, o, items);
        } else {
            let class = (o.class == cc::INSTANCE_CLASS)
                .then(|| cc::class_named(doc, o.text(cc::OF_KEY)))
                .flatten();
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
    }
    methods(COMPONENT_METHODS, items);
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
        let c = complete(&doc, &Place::of(m1), "=mc.");
        let l = labels(&c);
        assert!(l.contains(&"$Speed"), "{l:?}");
        assert!(
            !l.contains(&"$Power"),
            "the motor's own parameter is not the parent's"
        );
        assert!(l.contains(&"§M1") && l.contains(&"mos") && l.contains(&"absoluteName"));
        assert_eq!(c.start, 4);
        // A prefix narrows the list and the start marks the word replaced.
        let c = complete(&doc, &Place::of(m1), "=mc.$Sp");
        assert_eq!(labels(&c), ["$Speed"]);
        assert_eq!(c.start, 4);
        let c = complete(&doc, &Place::of(m1), "=1 + mc.ab");
        assert_eq!(labels(&c), ["absoluteName"]);
    }

    #[test]
    fn the_receivers_type_decides_the_list() {
        let (doc, s1, m1) = model();
        let has = |text: &str, x: &str| labels(&complete(&doc, &Place::of(m1), text)).contains(&x);
        assert!(has("=mos.", "select("), "a list");
        assert!(
            has("=mc.mos('L.Motor').first.", "$Power"),
            "brackets and strings"
        );
        assert!(has("=name.", "toUpper"), "a text");
        assert!(has("=mc.§M1.mc.", "$Speed"), "`mc` with a receiver");
        assert!(has("=$Power.", "sqrt"), "a number");
        // No receiver: the functions, keywords and this component's members.
        let l = complete(&doc, &Place::of(s1), "=");
        let l = labels(&l);
        assert!(l.contains(&"ref(") && l.contains(&"if") && l.contains(&"$Speed"));
        // A receiver that cannot be evaluated offers the component methods.
        assert!(labels(&complete(&doc, &Place::default(), "=x.")).contains(&"rmos"));
    }

    #[test]
    fn a_classes_formula_is_read_in_the_class_model() {
        // ECC-035: nothing to evaluate on. Installed motor D of a station: `mc` is the station.
        let (mut doc, ..) = model();
        let class = |doc: &Document, n: &str| cc::class_named(doc, n).unwrap().id;
        let (station, motor) = (class(&doc, "L.Station"), class(&doc, "L.Motor"));
        let (_, ch) = cc::add_installed(&doc, station, "D", "L.Motor").unwrap();
        apply_raw(&mut doc, vec![ch]);
        let has = |at: &Place, text: &str, x: &str| labels(&complete(&doc, at, text)).contains(&x);
        let inside = Place {
            classes: vec![motor],
            owner: Some(station),
            ..Place::default()
        };
        assert!(has(&inside, "=mc.", "$Speed") && !has(&inside, "=mc.", "$Power"));
        assert!(has(&inside, "=", "$Power") && has(&inside, "=mc.§D.", "$Power"));
        // The motor's own formulas: what can hold a motor is what `mc` may be.
        assert!(has(&Place::of(motor), "=mc.", "$Speed"));
        let at = Place::of(station);
        assert!(has(&at, "=mos.", "select("));
        assert!(has(&at, "=mos('L.Motor').first.", "$Power"));
        assert!(has(&at, "=mos.collect(x | x.name).first.", "toUpper"));
    }

    #[test]
    fn a_blocks_variable_is_an_item_of_its_list() {
        let (doc, s1, _) = model();
        let has = |at: &Place, text: &str, x: &str| labels(&complete(&doc, at, text)).contains(&x);
        let on = Place::of(s1);
        assert!(has(&on, "=mos.select(x | x.", "$Power"));
        assert!(
            has(&on, "=mos.select(mo | m", "mo") && has(&on, "=mos.exists(x | x.name.", "toUpper")
        );
        let class = Place::of(cc::class_named(&doc, "L.Station").unwrap().id);
        assert!(has(&class, "=mos.select(x | x.", "$Power"));
        // A variable bound around the formula, as by a form's loop.
        let looped = Place {
            names: vec![("m".into(), "mos".into())],
            ..Place::of(s1)
        };
        assert!(has(&looped, "=m.", "$Power") && has(&looped, "=", "m"));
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
