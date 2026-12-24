//! Model maintenance and checks of the configurator (T11.16; spec ECM-020, ECM-022, ECA-051):
//! the references between model objects by absolute name, carried along when an object is
//! renamed and repaired when they no longer resolve; the model validation the searches run
//! first; converting names to the name rule; the file-system name check of discipline
//! components; and the project data check.
//!
//! Model objects refer to classes, parameter definitions and libraries by absolute name
//! (ADR-0172, ADR-0173), not by id, so a model exchanged as text stays readable and a class
//! deleted and made again under its name is found again. The price is that a rename has to
//! rewrite every reference to the renamed object and to everything below it; [`retarget`]
//! does that for every property listed in [`REFERENCES`].

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum};
use crate::config_formula as cf;
use crate::config_log::Severity;
use crate::config_model as cm;
use crate::config_param_def as pd;
use crate::config_source as cs;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use std::collections::HashSet;

/// What a reference names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A class or interface, or a system type.
    Class,
    /// A class, a system type or a basic parameter type.
    Type,
    /// A parameter definition.
    Definition,
    /// A library.
    Library,
    /// An image or an image register.
    Source,
}

/// A property holding references by absolute name: on objects of `class`, in `key`, one per
/// line when `lines`.
#[derive(Debug, Clone, Copy)]
pub struct Reference {
    pub class: &'static str,
    pub key: &'static str,
    pub lines: bool,
    pub target: Target,
}

/// Every property that refers to another model object by absolute name.
pub const REFERENCES: &[Reference] = &[
    Reference {
        class: cc::CLASS_CLASS,
        key: cc::SUPER_KEY,
        lines: false,
        target: Target::Class,
    },
    Reference {
        class: cc::CLASS_CLASS,
        key: cc::INTERFACES_KEY,
        lines: true,
        target: Target::Class,
    },
    Reference {
        class: cc::INSTALLED_CLASS,
        key: cc::OF_KEY,
        lines: false,
        target: Target::Class,
    },
    Reference {
        class: cc::INSTANCE_CLASS,
        key: cc::OF_KEY,
        lines: false,
        target: Target::Class,
    },
    Reference {
        class: cc::PLACEHOLDER_CLASS,
        key: cc::TYPE_KEY,
        lines: false,
        target: Target::Class,
    },
    Reference {
        class: cc::PARAMETER_CLASS,
        key: cc::TYPE_KEY,
        lines: false,
        target: Target::Type,
    },
    Reference {
        class: pd::DEF_CLASS,
        key: cc::TYPE_KEY,
        lines: false,
        target: Target::Type,
    },
    Reference {
        class: cc::PARAMETER_CLASS,
        key: pd::DEFINITION_KEY,
        lines: false,
        target: Target::Definition,
    },
    Reference {
        class: crate::config_action::ACTION_CLASS,
        key: crate::config_action::FOR_CLASS_KEY,
        lines: false,
        target: Target::Class,
    },
    Reference {
        class: cs::ASSIGNMENT_CLASS,
        key: cs::FOR_KEY,
        lines: false,
        target: Target::Class,
    },
    Reference {
        class: cs::ASSIGNMENT_CLASS,
        key: cs::LIBRARY_IMAGE_KEY,
        lines: false,
        target: Target::Source,
    },
    Reference {
        class: cs::ASSIGNMENT_CLASS,
        key: cs::PROJECT_IMAGE_KEY,
        lines: false,
        target: Target::Source,
    },
    Reference {
        class: cs::EXTENSION_CLASS,
        key: cs::EXTENDS_KEY,
        lines: false,
        target: Target::Source,
    },
    Reference {
        class: cm::ASSEMBLY_CLASS,
        key: cm::IMPORTS_KEY,
        lines: true,
        target: Target::Library,
    },
];

/// A finding of a check, about object `id`.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub id: ObjectId,
    pub severity: Severity,
    pub text: String,
    /// Where in which of its texts: the property, and the 1-based line and column.
    pub at: Option<(&'static str, u32, u32)>,
}

fn problem(id: ObjectId, severity: Severity, text: String) -> Problem {
    Problem {
        id,
        severity,
        text,
        at: None,
    }
}

fn names(o: &Object, r: &Reference) -> Vec<String> {
    let t = o.text(r.key);
    if r.lines {
        t.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()
    } else if t.trim().is_empty() {
        Vec::new()
    } else {
        vec![t.trim().to_string()]
    }
}

/// `name` with prefix `old` (itself or something below it) moved to `new`.
fn moved(name: &str, old: &str, new: &str) -> Option<String> {
    if name == old {
        return Some(new.to_string());
    }
    name.strip_prefix(old)
        .and_then(|rest| rest.strip_prefix('.'))
        .map(|rest| format!("{new}.{rest}"))
}

/// The changes moving every reference to `old` (an absolute name) and to what lies below it
/// over to `new` (ECC-026: a renamed class, unit or library is found under its new name
/// everywhere). Library imports name libraries only, so they move only when `old` is one.
pub fn retarget(doc: &Document, old: &str, new: &str) -> Vec<Change> {
    let mut out = Vec::new();
    for r in REFERENCES {
        for o in doc.of_class(r.class) {
            let before = names(o, r);
            let after: Vec<String> = before
                .iter()
                .map(|n| {
                    if r.target == Target::Library {
                        if n == old { new.to_string() } else { n.clone() }
                    } else {
                        moved(n, old, new).unwrap_or_else(|| n.clone())
                    }
                })
                .collect();
            if after != before {
                out.push(Change::set(o.id, r.key, Value::Text(after.join("\n"))));
            }
        }
    }
    // The names formulas give to `type`, `ref` and the like.
    for (o, key, f) in formula_texts(doc) {
        if let Some(t) = cf::rewrite_names(f, |_, n| moved(n, old, new)) {
            out.push(Change::set(o.id, key, Value::Text(t)));
        }
    }
    out
}

/// Every formula of the model: its object, the property and the text.
pub fn formula_texts(doc: &Document) -> impl Iterator<Item = (&Object, &'static str, &str)> {
    FORMULAS.iter().flat_map(move |(class, key)| {
        doc.of_class(class).filter_map(move |o| {
            let f = o.text(key);
            (!f.trim().is_empty() && (always_formula(class, key) || cf::is_formula(f)))
                .then_some((o, *key, f))
        })
    })
}

/// The changes renaming level component `id` from `old` in the permitted child levels of
/// level components (ECC-008), which name levels by their simple name; left alone when
/// another class has that simple name too, since the lists cannot tell them apart.
fn retarget_levels(doc: &Document, id: ObjectId, old: &str, new: &str) -> Vec<Change> {
    if doc
        .of_class(cc::CLASS_CLASS)
        .any(|c| c.id != id && cm::name(c) == old)
    {
        return Vec::new();
    }
    doc.of_class(cc::CLASS_CLASS)
        .filter_map(|c| {
            let lines: Vec<&str> = c.text(cc::PERMITTED_KEY).lines().collect();
            lines.contains(&old).then(|| {
                let v: Vec<&str> = lines
                    .iter()
                    .map(|l| if *l == old { new } else { l })
                    .collect();
                Change::set(c.id, cc::PERMITTED_KEY, Value::Text(v.join("\n")))
            })
        })
        .collect()
}

/// The changes renaming the values installed components and project components hold for
/// parameter `id` (ECT-017, ECF-001): they are named after the parameter.
fn retarget_values(doc: &Document, id: ObjectId, new: &str) -> Vec<Change> {
    crate::config_search::values_of(doc, id)
        .into_iter()
        .map(|v| Change::set(v, cm::NAME_KEY, Value::Text(new.into())))
        .collect()
}

/// The changes that follow renaming object `id` to `new` besides its own name: the
/// references to it and to what lies below it (classes, units, libraries, parameter
/// definitions), level lists naming it, and the values held for it (parameters).
pub fn rename_follow_ups(doc: &Document, id: ObjectId, new: &str) -> Vec<Change> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    let old = cm::name(o).to_string();
    match o.class.as_str() {
        cc::CLASS_CLASS
        | cm::UNIT_CLASS
        | cm::ASSEMBLY_CLASS
        | pd::DEF_CLASS
        | cs::SOURCE_CLASS
        | cs::IMAGE_CLASS
        | cs::REGISTER_CLASS => {
            let abs = cm::absolute_name(doc, id);
            let new_abs = match abs.rsplit_once('.') {
                Some((head, _)) => format!("{head}.{new}"),
                None => new.to_string(),
            };
            let mut out = retarget(doc, &abs, &new_abs);
            if o.class == cc::CLASS_CLASS {
                out.extend(retarget_levels(doc, id, &old, new));
            }
            out
        }
        cc::PARAMETER_CLASS => retarget_values(doc, id, new),
        // Formulas name project components too: `ref('P.Line1')`.
        cc::INSTANCE_CLASS => {
            let abs = cm::absolute_name(doc, id);
            let head = &abs[..abs.len() - old.len()];
            retarget(doc, &abs, &format!("{head}{new}"))
        }
        _ => Vec::new(),
    }
}

/// The absolute names the model defines, by what they are.
struct Names {
    classes: HashSet<String>,
    definitions: HashSet<String>,
    libraries: HashSet<String>,
    sources: HashSet<String>,
}

impl Names {
    fn of(doc: &Document) -> Self {
        let abs = |class: &str| -> HashSet<String> {
            doc.of_class(class)
                .map(|o| cm::absolute_name(doc, o.id))
                .collect()
        };
        Names {
            classes: abs(cc::CLASS_CLASS),
            definitions: abs(pd::DEF_CLASS),
            sources: &abs(cs::IMAGE_CLASS) | &abs(cs::REGISTER_CLASS),
            libraries: cm::assemblies(doc, cm::AssemblyKind::Library)
                .into_iter()
                .map(|a| cm::name(a).to_string())
                .collect(),
        }
    }

    fn resolves(&self, target: Target, name: &str) -> bool {
        match target {
            Target::Class => self.classes.contains(name) || cc::is_system_type(name),
            Target::Type => {
                self.classes.contains(name)
                    || cc::is_system_type(name)
                    || cc::BASIC_TYPES.contains(&name)
                    || crate::config_plc_types::is(name)
            }
            Target::Definition => self.definitions.contains(name),
            Target::Source => self.sources.contains(name),
            Target::Library => self.libraries.contains(name) || cm::system_library(name).is_some(),
        }
    }
}

/// The references that name nothing in the model: (object, reference, the name).
fn dangling(doc: &Document) -> Vec<(ObjectId, &'static Reference, String)> {
    let known = Names::of(doc);
    let mut out = Vec::new();
    for r in REFERENCES {
        for o in doc.of_class(r.class) {
            // A parameter attached from a definition takes its type through it (ADR-0188).
            if r.class == cc::PARAMETER_CLASS && r.key == cc::TYPE_KEY && o.text(r.key).is_empty() {
                continue;
            }
            for n in names(o, r) {
                if !known.resolves(r.target, &n) {
                    out.push((o.id, r, n));
                }
            }
        }
    }
    out
}

/// Where formulas are kept: (object class, property).
pub const FORMULAS: &[(&str, &str)] = &[
    (cc::PARAMETER_CLASS, cc::FORMULA_KEY),
    (cc::VALUE_CLASS, cc::FORMULA_KEY),
    (cc::VALUE_CLASS, pd::PROJECT_FORMULA_KEY),
    (cc::INSTALLED_CLASS, cc::DISABLER_KEY),
    (cc::INSTANCE_CLASS, cc::DISABLER_KEY),
    (cc::PLACEHOLDER_CLASS, cc::SELECTION_KEY),
    (pd::DEF_CLASS, pd::VALIDITY_KEY),
];

/// Whether property `key` of an object of `class` holds a formula even without the leading
/// `=` (disablers, selection and validity formulas are formulas by where they stand).
pub fn always_formula(class: &str, key: &str) -> bool {
    !matches!(
        (class, key),
        (cc::PARAMETER_CLASS | cc::VALUE_CLASS, cc::FORMULA_KEY)
    )
}

/// The model validation (ECM-019: run before the unused-objects search, which it stops when
/// it finds an error): references naming nothing, formulas that do not parse and, as
/// warnings, placeholders not filled as their number asks (ECM-024).
pub fn validate(doc: &Document) -> Vec<Problem> {
    let mut out: Vec<Problem> = dangling(doc)
        .into_iter()
        .map(|(id, r, n)| {
            problem(
                id,
                Severity::Error,
                format!(
                    "{}: {} names {n}, which is not in the model",
                    cm::absolute_name(doc, id),
                    r.key
                ),
            )
        })
        .collect();
    for (o, key, f) in formula_texts(doc) {
        if let Err(e) = cf::parse_at(f) {
            out.push(Problem {
                at: Some((key, e.line, e.column)),
                ..problem(
                    o.id,
                    Severity::Error,
                    format!("{}: {}", cm::absolute_name(doc, o.id), e.message),
                )
            });
        }
    }
    // A warning: a project not finished says nothing against the libraries.
    out.extend(
        crate::config_extension::multiplicity_problems(doc)
            .into_iter()
            .map(|(id, text)| problem(id, Severity::Warning, text)),
    );
    // ECC-009: the reuse tiers are a rule of the method, not of the model.
    out.extend(
        cm::tier_problems(doc)
            .into_iter()
            .map(|(id, text)| problem(id, Severity::Warning, text)),
    );
    // ECM-028: a reader tells an interface from a class by its name; the model works with any.
    out.extend(
        doc.of_class(cc::CLASS_CLASS)
            .filter(|c| cc::is_interface(c))
            .filter(|c| !named_as_interface(cm::name(c)))
            .map(|c| {
                problem(
                    c.id,
                    Severity::Warning,
                    format!(
                        "{} is an interface: its name starts with I and a capital letter by convention",
                        cm::absolute_name(doc, c.id)
                    ),
                )
            }),
    );
    out.sort_by(|a, b| a.text.cmp(&b.text));
    out
}

/// Whether `name` is an interface's by convention: `IMotor`, not `Inverter`.
fn named_as_interface(name: &str) -> bool {
    let mut c = name.chars();
    c.next() == Some('I') && c.next().is_some_and(char::is_uppercase)
}

/// Maintain absolute type names (ECM-020): every reference that names nothing is pointed at
/// the one object of the right kind with the same simple name, when there is exactly one;
/// the others are reported. Recommended before a model export.
pub fn repair_type_names(doc: &Document) -> (Vec<Change>, Vec<Problem>) {
    let mut changes = Vec::new();
    let mut problems = Vec::new();
    for (id, r, name) in dangling(doc) {
        let simple = name.rsplit('.').next().unwrap_or(&name);
        let class = match r.target {
            Target::Class | Target::Type => cc::CLASS_CLASS,
            Target::Definition => pd::DEF_CLASS,
            Target::Source if r.class == cs::EXTENSION_CLASS => cs::REGISTER_CLASS,
            Target::Source => cs::IMAGE_CLASS,
            Target::Library => cm::ASSEMBLY_CLASS,
        };
        let found: Vec<String> = doc
            .of_class(class)
            .filter(|o| cm::name(o) == simple)
            .map(|o| cm::absolute_name(doc, o.id))
            .collect();
        match found.as_slice() {
            [one] => {
                // Each reference is repaired on its own; several in one property add up.
                let o = doc.get(id).expect("found by dangling");
                let current = changes
                    .iter()
                    .rev()
                    .find_map(|c| match c {
                        Change::SetProp {
                            id: cid,
                            key,
                            value: Some(Value::Text(t)),
                            ..
                        } if *cid == id && key == r.key => Some(t.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| o.text(r.key).to_string());
                let v: Vec<String> = current
                    .lines()
                    .map(|l| {
                        if l.trim() == name {
                            one.clone()
                        } else {
                            l.to_string()
                        }
                    })
                    .collect();
                changes.push(Change::set(id, r.key, Value::Text(v.join("\n"))));
            }
            [] => problems.push(problem(
                id,
                Severity::Error,
                format!(
                    "{}: nothing is named {simple} any more",
                    cm::absolute_name(doc, id)
                ),
            )),
            several => problems.push(problem(
                id,
                Severity::Warning,
                format!(
                    "{}: {name} could be any of {}",
                    cm::absolute_name(doc, id),
                    several.join(", ")
                ),
            )),
        }
    }
    // `type('L.Old')` in a formula. The functions that ask whether there is such an object
    // may name one that is not there; a component `ref` names may come with the project.
    let known = Names::of(doc);
    for (o, key, f) in formula_texts(doc) {
        let new = cf::rewrite_names(f, |function, name| {
            if !["type", "mos", "rmos", "isKindOf", "isTypeOf"].contains(&function)
                || !name.contains('.')
                || known.resolves(Target::Type, name)
                || crate::config_action::named(doc, name).is_some()
                || crate::config_action::is_command(name)
            {
                return None;
            }
            let simple = name.rsplit('.').next().unwrap_or(name);
            let found: Vec<String> = doc
                .of_class(cc::CLASS_CLASS)
                .filter(|o| cm::name(o) == simple)
                .map(|o| cm::absolute_name(doc, o.id))
                .collect();
            if let [one] = found.as_slice() {
                return Some(one.clone());
            }
            problems.push(problem(
                o.id,
                Severity::Warning,
                format!(
                    "{}: a formula names {name}, which is not in the model",
                    cm::absolute_name(doc, o.id)
                ),
            ));
            None
        });
        if let Some(t) = new {
            changes.push(Change::set(o.id, key, Value::Text(t)));
        }
    }
    (changes, problems)
}

/// The objects whose names the user gives (and the name rule governs).
const NAMED: &[&str] = &[
    cm::ASSEMBLY_CLASS,
    cm::UNIT_CLASS,
    cc::CLASS_CLASS,
    cc::PARAMETER_CLASS,
    cc::PLACEHOLDER_CLASS,
    cc::INSTALLED_CLASS,
    cc::INSTANCE_CLASS,
    pd::DEF_CLASS,
    crate::config_finder::NOTE_CLASS,
    crate::config_action::ACTION_CLASS,
];

/// `name` changed to follow the name rule (a letter, then letters, digits or `_`): every other
/// character becomes `_`, and a name not starting with a letter gets an `N` before it.
pub fn compliant_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !s.chars().next().is_some_and(char::is_alphabetic) {
        s.insert(0, 'N');
    }
    s
}

/// Convert object names (ECM-020): every name breaking the name rule made compliant, unique
/// among its siblings of the same kind, with references, level lists and values following.
pub fn convert_names(doc: &Document) -> Vec<Change> {
    let mut work = doc.clone();
    let mut out = Vec::new();
    let mut todo: Vec<ObjectId> = NAMED
        .iter()
        .flat_map(|c| doc.of_class(c))
        .filter(|o| cm::check_name(cm::name(o)).is_err())
        .map(|o| o.id)
        .collect();
    // Outermost first, so absolute names below a renamed object are already moved.
    todo.sort_by_key(|id| std::iter::successors(Some(*id), |x| doc.get(*x)?.parent).count());
    for id in todo {
        let Some(o) = work.get(id) else { continue };
        let base = compliant_name(cm::name(o));
        let taken = |n: &str| {
            o.parent.is_some_and(|p| {
                work.children(p)
                    .any(|s| s.id != id && s.class == o.class && cm::name(s) == n)
            })
        };
        let name = std::iter::once(base.clone())
            .chain((1..).map(|k| format!("{base}_{k}")))
            .find(|n| !taken(n))
            .expect("a free name");
        let mut cs = rename_follow_ups(&work, id, &name);
        cs.insert(0, Change::set(id, cm::NAME_KEY, Value::Text(name)));
        apply_raw(&mut work, cs.clone());
        out.extend(cs);
    }
    out
}

/// What the file-system name check does with a name that is too long (ECA-051).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCheck {
    Ignore,
    Warning,
    Error,
}

impl NameCheck {
    pub const KEYS: &'static [&'static str] = &["Ignore", "Warning", "Error"];

    /// The model variable's value; anything else is the default, Warning.
    pub fn of(key: &str) -> NameCheck {
        match key {
            "Ignore" => NameCheck::Ignore,
            "Error" => NameCheck::Error,
            _ => NameCheck::Warning,
        }
    }
}

/// The longest file name NTFS takes (ECA-051).
pub const MAX_FILE_NAME: usize = 255;
/// What a generated file's dot and extension take of it.
pub const EXTENSION_ALLOWANCE: usize = 4;

/// The file-system name check (ECA-051): project components that generate documents
/// (discipline components) whose absolute name, the generated file's name, would not fit
/// the file-system limit, reported at `level`.
pub fn name_check(doc: &Document, level: NameCheck) -> Vec<Problem> {
    let severity = match level {
        NameCheck::Ignore => return Vec::new(),
        NameCheck::Warning => Severity::Warning,
        NameCheck::Error => Severity::Error,
    };
    let limit = MAX_FILE_NAME - EXTENSION_ALLOWANCE;
    doc.of_class(cc::INSTANCE_CLASS)
        .filter(|o| crate::config_discipline::kind_of(doc, o.id).is_some())
        .filter_map(|o| {
            let n = cm::absolute_name(doc, o.id);
            let len = n.chars().count();
            (len > limit).then(|| {
                problem(
                    o.id,
                    severity,
                    format!(
                        "{n}: the generated name has {len} characters; a file name takes at most {limit} with its extension"
                    ),
                )
            })
        })
        .collect()
}

/// What a check or a search looks at (ECM-019, ECM-022): parameters, disablers, extension
/// points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Targets {
    pub parameters: bool,
    pub disablers: bool,
    pub extension_points: bool,
}

impl Default for Targets {
    fn default() -> Self {
        Targets {
            parameters: true,
            disablers: true,
            extension_points: true,
        }
    }
}

/// Whether `id` is `scope` or lies below it.
pub fn within(doc: &Document, id: ObjectId, scope: ObjectId) -> bool {
    std::iter::successors(Some(id), |x| doc.get(*x).and_then(|o| o.parent)).any(|a| a == scope)
}

/// The enabled project components in `scope` (any object; none: every project), outermost
/// first; a disabled component is skipped with everything below it.
pub fn enabled_instances(
    doc: &Document,
    scope: Option<ObjectId>,
    stop: &dyn Fn() -> bool,
) -> Vec<ObjectId> {
    let roots: Vec<ObjectId> = match scope {
        Some(s) => vec![s],
        None => cm::assemblies(doc, cm::AssemblyKind::Project)
            .into_iter()
            .map(|a| a.id)
            .collect(),
    };
    let mut out = Vec::new();
    let mut todo = roots;
    while let Some(id) = todo.pop() {
        if stop() {
            break;
        }
        let Some(o) = doc.get(id) else { continue };
        if o.class == cc::INSTANCE_CLASS {
            if !cc::is_enabled(doc, id).0 {
                continue;
            }
            out.push(id);
        }
        todo.extend(doc.children(id).map(|c| c.id));
    }
    out
}

/// Check project data (ECM-022): in `scope` (none: every project), the enabled components'
/// set values that are not among their parameter's selection values, disablers that fail,
/// and extension points holding components of a wrong type or a wrong number of them; with
/// `constraints`, values breaking their definition's validity formula too. Formulas are cached
/// while it runs. Once `stop` says so it ends early, with what it has.
pub fn check_project_data(
    doc: &Document,
    scope: Option<ObjectId>,
    targets: Targets,
    constraints: bool,
    stop: &dyn Fn() -> bool,
) -> Vec<Problem> {
    cf::with_shared_cache(|| project_data_problems(doc, scope, targets, constraints, stop))
}

fn project_data_problems(
    doc: &Document,
    scope: Option<ObjectId>,
    targets: Targets,
    constraints: bool,
    stop: &dyn Fn() -> bool,
) -> Vec<Problem> {
    let mut out = Vec::new();
    for id in enabled_instances(doc, scope, stop) {
        if stop() {
            break;
        }
        let o = doc.get(id).expect("listed");
        let label = cm::absolute_name(doc, id);
        let Some(class) = cc::class_named(doc, o.text(cc::OF_KEY)) else {
            continue;
        };
        if targets.parameters {
            for p in cc::parameters(doc, class) {
                let name = cm::name(p);
                let allowed = pd::selection(doc, p);
                if !allowed.is_empty()
                    && let Some(Ok(v)) = cc::stored_value(doc, id, name)
                    && v != Datum::Null
                    && !allowed.contains(&v)
                {
                    out.push(problem(
                        id,
                        Severity::Error,
                        format!(
                            "{label}: {name} = {} is none of its selection values",
                            crate::config_discipline::text_of(doc, &v)
                        ),
                    ));
                }
                if constraints && let Some(w) = pd::validity_warning(doc, id, name) {
                    out.push(problem(id, Severity::Warning, format!("{label}: {w}")));
                }
            }
        }
        if targets.disablers
            && let (_, Some(e)) = cc::disabler_result(doc, id)
        {
            out.push(problem(
                id,
                Severity::Error,
                format!("{label}: the disabler fails: {e}"),
            ));
        }
        if targets.extension_points {
            for ph in cc::placeholders(doc, class) {
                let name = cm::name(ph);
                let held = cc::held(doc, id, name);
                let ty = ph.text(cc::TYPE_KEY);
                for h in &held {
                    let fits = cc::class_named(doc, h.text(cc::OF_KEY))
                        .is_some_and(|c| cc::is_a(doc, c, ty));
                    if !fits {
                        out.push(problem(
                            h.id,
                            Severity::Error,
                            format!("{label}: {} in {name} is no {ty}", cm::name(h)),
                        ));
                    }
                }
                if let Some((lo, hi)) = cc::bounds(ph.text(cc::MULTIPLICITY_KEY))
                    && (held.len() < lo || hi.is_some_and(|h| held.len() > h))
                {
                    out.push(problem(
                        id,
                        Severity::Error,
                        format!(
                            "{label}: {name} holds {} component(s), its multiplicity is {}",
                            held.len(),
                            ph.text(cc::MULTIPLICITY_KEY)
                        ),
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_model::AssemblyKind;

    fn model() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        (doc, lib)
    }

    fn class(doc: &mut Document, parent: ObjectId, name: &str, sup: &str) -> ObjectId {
        let (id, c) = cc::add_class(doc, parent, name, sup, &[]).unwrap();
        apply_raw(doc, vec![c]);
        id
    }

    #[test]
    fn an_interface_is_told_by_its_name() {
        // ECM-028.
        let (mut doc, lib) = model();
        for name in ["IMotor", "Inverter", "Driven"] {
            let id = class(&mut doc, lib, name, cc::MECHATRONIC);
            apply_raw(&mut doc, vec![cc::set_interface(id, true)]);
        }
        class(&mut doc, lib, "Motor", cc::MECHATRONIC);
        let told: Vec<String> = validate(&doc)
            .into_iter()
            .filter(|p| p.text.contains("is an interface"))
            .map(|p| p.text.split(' ').next().unwrap().to_string())
            .collect();
        assert_eq!(told, ["L.Driven", "L.Inverter"]);
    }

    #[test]
    fn a_rename_carries_every_reference_along() {
        // ECC-026: classes and units are found under their new names everywhere.
        let (mut doc, lib) = model();
        let (u, cs) = cm::add_unit(&doc, lib, "Drives", "").unwrap();
        apply_raw(&mut doc, cs);
        let motor = class(&mut doc, u, "Motor", cc::MECHATRONIC);
        apply_raw(&mut doc, cc::set_levels(motor, &[], true));
        let ac = class(&mut doc, u, "AcMotor", "L.Drives.Motor");
        let (_, c) = cc::add_parameter(&doc, ac, "Speed", "Integer", "", "1").unwrap();
        apply_raw(&mut doc, vec![c]);
        let line = class(&mut doc, lib, "Line", cc::MECHATRONIC);
        apply_raw(&mut doc, cc::set_levels(line, &["Motor".into()], true));
        let (_, c) = cc::add_placeholder(&doc, line, "Drive", "L.Drives.Motor", "0..n").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (m1, cs) = cc::instantiate(&doc, root, "L.Drives.AcMotor", "M1", None).unwrap();
        apply_raw(&mut doc, cs);
        let cs = vec![cc::set_value(&doc, m1, "Speed", &Datum::Int(7)).unwrap()];
        apply_raw(&mut doc, cs);
        // The unit, then the class, then a parameter and the library.
        let cs = cc::rename(&doc, u, "Motors").unwrap();
        apply_raw(&mut doc, cs);
        let cs = cc::rename(&doc, motor, "Drive").unwrap();
        apply_raw(&mut doc, cs);
        let speed = cc::parameters(&doc, doc.get(ac).unwrap())[0].id;
        let cs = cc::rename(&doc, speed, "Rpm").unwrap();
        apply_raw(&mut doc, cs);
        let cs = cc::rename(&doc, lib, "Lib").unwrap();
        apply_raw(&mut doc, cs);
        assert!(validate(&doc).is_empty(), "{:?}", validate(&doc));
        assert_eq!(doc.get(ac).unwrap().text(cc::SUPER_KEY), "Lib.Motors.Drive");
        assert_eq!(doc.get(line).unwrap().text(cc::PERMITTED_KEY), "Drive");
        assert_eq!(doc.get(m1).unwrap().text(cc::OF_KEY), "Lib.Motors.AcMotor");
        assert_eq!(cm::imports(doc.get(p).unwrap()), ["Lib", "Base"]);
        assert_eq!(cc::value(&doc, m1, "Rpm").unwrap(), Datum::Int(7));
    }

    #[test]
    fn convert_names_makes_a_b_compliant() {
        // ECM-020 AC: `a:b` follows the name rule afterwards.
        let (mut doc, lib) = model();
        let c = class(&mut doc, lib, "Motor", cc::MECHATRONIC);
        let sub = class(&mut doc, lib, "Sub", "L.Motor");
        // Names that break the rule come from outside (an import, an older model).
        apply_raw(
            &mut doc,
            vec![Change::set(c, cm::NAME_KEY, Value::Text("a:b".into()))],
        );
        apply_raw(
            &mut doc,
            vec![Change::set(sub, cc::SUPER_KEY, Value::Text("L.a:b".into()))],
        );
        let cs = convert_names(&doc);
        apply_raw(&mut doc, cs);
        let n = cm::name(doc.get(c).unwrap()).to_string();
        assert_eq!(n, "a_b");
        assert!(cm::check_name(&n).is_ok());
        assert_eq!(doc.get(sub).unwrap().text(cc::SUPER_KEY), "L.a_b");
        assert_eq!(compliant_name("1st"), "N1st");
        // Unique among its siblings.
        apply_raw(
            &mut doc,
            vec![Change::set(sub, cm::NAME_KEY, Value::Text("a b".into()))],
        );
        let cs = convert_names(&doc);
        apply_raw(&mut doc, cs);
        assert_eq!(cm::name(doc.get(sub).unwrap()), "a_b_1");
    }

    #[test]
    fn dangling_references_are_reported_and_repaired() {
        // ECM-020: maintain absolute type names.
        let (mut doc, lib) = model();
        let (u, cs) = cm::add_unit(&doc, lib, "U", "").unwrap();
        apply_raw(&mut doc, cs);
        class(&mut doc, u, "Motor", cc::MECHATRONIC);
        let sub = class(&mut doc, lib, "Sub", "L.U.Motor");
        apply_raw(
            &mut doc,
            vec![Change::set(
                sub,
                cc::SUPER_KEY,
                Value::Text("Old.Motor".into()),
            )],
        );
        let v = validate(&doc);
        assert_eq!(v.len(), 1);
        assert!(v[0].text.contains("Old.Motor"), "{}", v[0].text);
        let (cs, left) = repair_type_names(&doc);
        assert!(left.is_empty());
        apply_raw(&mut doc, cs);
        assert_eq!(doc.get(sub).unwrap().text(cc::SUPER_KEY), "L.U.Motor");
        assert!(validate(&doc).is_empty());
    }

    #[test]
    fn a_260_character_generated_name_is_reported_at_the_chosen_severity() {
        // ECA-051 AC.
        let (mut doc, lib) = model();
        let c = cm::set_imports(&doc, lib, &["Base".into(), "Schematic".into()]).unwrap();
        apply_raw(&mut doc, vec![c]);
        class(&mut doc, lib, "Page", crate::config_discipline::PAGE);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        // "P." plus 258 characters: 260.
        let long = format!("A{}", "b".repeat(257));
        let (i, cs) = cc::instantiate(&doc, root, "L.Page", &long, None).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(cm::absolute_name(&doc, i).chars().count(), 260);
        let w = name_check(&doc, NameCheck::Warning);
        assert_eq!(w.len(), 1);
        assert_eq!((w[0].id, w[0].severity), (i, Severity::Warning));
        assert_eq!(
            name_check(&doc, NameCheck::Error)[0].severity,
            Severity::Error
        );
        assert!(name_check(&doc, NameCheck::Ignore).is_empty());
        let (short, cs) = cc::instantiate(&doc, root, "L.Page", "Short", None).unwrap();
        apply_raw(&mut doc, cs);
        assert!(
            name_check(&doc, NameCheck::Error)
                .iter()
                .all(|x| x.id != short)
        );
    }

    #[test]
    fn the_project_data_check_finds_impossible_values() {
        // ECM-022: selection values, constraints, extension points; disabled ones skipped.
        let (mut doc, lib) = model();
        let (def, c) = pd::add_definition(&doc, lib, "Voltage", "Integer", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = vec![pd::set_selection(&doc, def, &["230".into(), "400".into()]).unwrap()];
        apply_raw(&mut doc, cs);
        let cs = pd::set_validity(&doc, def, "=value < 300", "too high").unwrap();
        apply_raw(&mut doc, cs);
        let m = class(&mut doc, lib, "M", cc::MECHATRONIC);
        apply_raw(&mut doc, cc::set_levels(m, &[], true));
        let (_, c) = pd::attach(&doc, m, "L.Voltage", "230").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (_, c) = cc::add_placeholder(&doc, m, "Slot", "L.M", "1..1").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (a, cs) = cc::instantiate(&doc, root, "L.M", "A", None).unwrap();
        apply_raw(&mut doc, cs);
        // 400 is a selection value but breaks the constraint; the slot is empty.
        let cs = vec![cc::set_value(&doc, a, "Voltage", &Datum::Int(400)).unwrap()];
        apply_raw(&mut doc, cs);
        let plain = check_project_data(&doc, None, Targets::default(), false, &|| false);
        assert_eq!(plain.len(), 1, "{plain:?}");
        assert!(plain[0].text.contains("Slot holds 0"));
        let with = check_project_data(&doc, Some(p), Targets::default(), true, &|| false);
        assert!(with.iter().any(|x| x.text.contains("too high")), "{with:?}");
        // A value that is no selection value (written past set_value's check).
        let v = doc
            .children(a)
            .find(|o| o.class == cc::VALUE_CLASS)
            .unwrap()
            .id;
        apply_raw(
            &mut doc,
            vec![Change::set(
                v,
                cc::DATUM_KEY,
                Value::Text(Datum::Int(110).to_json()),
            )],
        );
        let only_params = Targets {
            disablers: false,
            extension_points: false,
            ..Targets::default()
        };
        let r = check_project_data(&doc, None, only_params, false, &|| false);
        assert_eq!(r.len(), 1);
        assert!(
            r[0].text.contains("110 is none of its selection values"),
            "{}",
            r[0].text
        );
        // Disabled: skipped.
        let cs = vec![cc::set_disabler(&doc, a, "=true").unwrap()];
        apply_raw(&mut doc, cs);
        assert!(check_project_data(&doc, None, Targets::default(), true, &|| false).is_empty());
    }

    #[test]
    fn a_rename_reaches_the_names_in_formulas_and_a_repair_the_lost_ones() {
        // ECM-020: absolute names in formulas.
        let (mut doc, lib) = model();
        let motor = class(&mut doc, lib, "Motor", cc::MECHATRONIC);
        let line = class(&mut doc, lib, "Line", cc::MECHATRONIC);
        let f =
            "=mos( 'L.Motor' ).size() /* 'L.Motor' */ + 'L.Motor'.size() + mos('L.Motor2').size()";
        let (n, c) = cc::add_parameter(&doc, line, "N", "Integer", "", f).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = rename_follow_ups(&doc, motor, "Drive");
        apply_raw(&mut doc, cs);
        let text = |doc: &Document| doc.get(n).unwrap().text(cc::FORMULA_KEY).to_string();
        assert_eq!(
            text(&doc),
            f.replacen("L.Motor", "L.Drive", 1),
            "only the name given to a function, the rest as it was written"
        );
        // The class is not renamed yet, so the name leads nowhere: there is no Drive, and
        // `L.Motor2` never was one.
        let (cs, left) = repair_type_names(&doc);
        assert!(cs.is_empty());
        assert_eq!(left.len(), 2, "{left:?}");
        let sub = {
            let (u, c) = cm::add_unit(&doc, lib, "Sub", "").unwrap();
            apply_raw(&mut doc, c);
            u
        };
        class(&mut doc, sub, "Drive", cc::MECHATRONIC);
        let (cs, left) = repair_type_names(&doc);
        apply_raw(&mut doc, cs);
        assert!(text(&doc).starts_with("=mos( 'L.Sub.Drive' )"));
        assert_eq!(left.len(), 1);
    }
}
