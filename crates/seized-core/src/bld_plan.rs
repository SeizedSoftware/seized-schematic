//! Generation (T12.6; spec BLD-023, BLD-024; ADR-0212): the questionnaire's answers for a
//! configurator, the form it shows, and the generation plan they evaluate into: the macros to
//! insert, in order, each with its placement, structure identifiers, ladder number and macro
//! variable values. Applying a plan to a project is the application's.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bld::{Content, Typical, TypicalKind};
use crate::bld_formula::{self as f, ELEMENT_INDEX, Value};
use crate::bld_groups::instance_values;
use crate::bld_rules::{self as rules, Binding, Placement, Status};
use crate::bld_typicals::{Element, Instancing, MacroKind};
use crate::bld_vars::{self, Values, Variable};

/// What the user chose for one macro of an instance (BLD-023 "tick or untick macros",
/// "structure identifiers per macro").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MacroAnswer {
    /// Overrides the macro's status; none keeps its rule.
    pub include: Option<bool>,
    /// Structure identifier (block key) → value, over the macro's own.
    pub structure: BTreeMap<String, String>,
}

/// One instance of a configurator element: its variable values and macro choices, the macros
/// keyed by their path inside the element ("2" is macro 2 of a Macro Typical, "1/0" macro 0
/// of the group's element 1), and the instances of the instantiable elements its groups hold,
/// keyed the same way. What lies below a nested instance is keyed from there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InstanceAnswer {
    pub values: Values,
    pub macros: BTreeMap<String, MacroAnswer>,
    /// An element without an entry has one unanswered instance.
    pub nested: BTreeMap<String, Vec<InstanceAnswer>>,
}

/// Which instance of the questionnaire is meant: of the configurator's element `element`,
/// then down through the nested instantiable elements, each by its path and instance.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Spot {
    pub element: usize,
    pub instance: usize,
    pub nested: Vec<(String, usize)>,
}

impl Spot {
    pub fn of(element: usize, instance: usize) -> Spot {
        Spot {
            element,
            instance,
            nested: Vec::new(),
        }
    }

    /// Instance `instance` of the nested element at `path` inside this instance.
    pub fn inside(&self, path: &str, instance: usize) -> Spot {
        let mut s = self.clone();
        s.nested.push((path.to_string(), instance));
        s
    }
}

/// A configurator element's answers: whether it is used, and its instances (one unless it is
/// instantiable).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementAnswer {
    /// Overrides the element's status; none keeps its rule.
    pub include: Option<bool>,
    pub instances: Vec<InstanceAnswer>,
}

/// The questionnaire's answers for a configurator (BLD-023).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Configuration {
    pub configurator: String,
    /// One per configurator element, in order.
    pub elements: Vec<ElementAnswer>,
}

fn find<'a>(c: &'a Content, name: &str) -> Result<&'a Typical, String> {
    c.typicals
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))
}

fn configurator<'a>(c: &'a Content, name: &str) -> Result<&'a Typical, String> {
    let t = find(c, name)?;
    if t.kind != TypicalKind::Configurator {
        return Err(format!("{name} is no configurator"));
    }
    Ok(t)
}

/// Checks that element `e` may have `count` instances (BLD-017).
fn check_count(e: &Element, count: usize) -> Result<(), String> {
    let max = match e.instances {
        Instancing::Off => 1,
        Instancing::Unlimited => usize::MAX,
        Instancing::Max(m) => m as usize,
    };
    if count == 0 {
        return Err("An element has at least one instance; exclude it instead".into());
    }
    if count > max {
        return Err(format!("{} takes at most {max} instances", e.typical));
    }
    Ok(())
}

/// The instantiable elements the groups inside `t` hold, by their path. Those below an
/// instantiable one belong to its instances and are not among them.
pub fn nested_elements<'a>(
    c: &'a Content,
    t: &'a Typical,
) -> Result<Vec<(String, &'a Element)>, String> {
    fn walk<'a>(
        c: &'a Content,
        t: &'a Typical,
        rel: &str,
        depth: usize,
        out: &mut Vec<(String, &'a Element)>,
    ) -> Result<(), String> {
        check_depth(rel, depth)?;
        for (k, e) in t.elements.iter().enumerate() {
            let at = join(rel, k);
            if e.instances == Instancing::Off {
                walk(c, find(c, &e.typical)?, &at, depth + 1, out)?;
            } else {
                out.push((at, e));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(c, t, "", 0, &mut out)?;
    Ok(out)
}

fn check_depth(path: &str, depth: usize) -> Result<(), String> {
    if depth > 64 {
        return Err(format!("{path}: the groups nest too deep"));
    }
    Ok(())
}

fn join(a: &str, k: usize) -> String {
    if a.is_empty() {
        k.to_string()
    } else {
        format!("{a}/{k}")
    }
}

/// The macro at `key` inside `t` (see [`InstanceAnswer`]).
fn macro_at<'a>(
    c: &'a Content,
    t: &'a Typical,
    key: &str,
) -> Result<&'a crate::bld_typicals::MacroElement, String> {
    let gone = || format!("{} has no macro {key}", t.name);
    let mut path: Vec<usize> = Vec::new();
    for p in key.split('/') {
        path.push(p.parse().map_err(|_| gone())?);
    }
    let last = path.pop().ok_or_else(gone)?;
    let mut here = t;
    for k in path {
        here = find(c, &here.elements.get(k).ok_or_else(gone)?.typical)?;
    }
    here.macros.get(last).ok_or_else(gone)
}

impl Configuration {
    /// Empty answers for configurator `name`: one instance per element.
    pub fn new(c: &Content, name: &str) -> Result<Configuration, String> {
        let conf = configurator(c, name)?;
        Ok(Configuration {
            configurator: name.to_string(),
            elements: conf
                .elements
                .iter()
                .map(|_| ElementAnswer {
                    include: None,
                    instances: vec![InstanceAnswer::default()],
                })
                .collect(),
        })
    }

    /// Gives element `at` `count` instances (BLD-024): kept ones keep their answers, new ones
    /// start empty. Only an instantiable element takes more than one, up to its maximum.
    pub fn set_instances(&mut self, c: &Content, at: usize, count: usize) -> Result<(), String> {
        let conf = configurator(c, &self.configurator)?;
        let e = conf.elements.get(at).ok_or("There is no such element")?;
        check_count(e, count)?;
        let a = self
            .elements
            .get_mut(at)
            .ok_or("There is no such element")?;
        a.instances.resize_with(count, InstanceAnswer::default);
        Ok(())
    }

    /// Gives the nested instantiable element at `path` inside instance `spot` `count`
    /// instances (BLD-017, BLD-024).
    pub fn set_nested(
        &mut self,
        c: &Content,
        spot: &Spot,
        path: &str,
        count: usize,
    ) -> Result<(), String> {
        check_count(self.element(c, &spot.inside(path, 0))?, count)?;
        self.instance_mut(c, spot)?
            .nested
            .entry(path.to_string())
            .or_default()
            .resize_with(count, InstanceAnswer::default);
        Ok(())
    }

    /// The library's element instance `spot` belongs to.
    fn element<'a>(&self, c: &'a Content, spot: &Spot) -> Result<&'a Element, String> {
        let conf = configurator(c, &self.configurator)?;
        let mut e = conf
            .elements
            .get(spot.element)
            .ok_or("There is no such element")?;
        for (path, _) in &spot.nested {
            e = nested_elements(c, find(c, &e.typical)?)?
                .into_iter()
                .find(|(p, _)| p == path)
                .map(|(_, e)| e)
                .ok_or_else(|| format!("{} has no instantiable element {path}", e.typical))?;
        }
        Ok(e)
    }

    /// The answers of instance `spot`.
    fn instance_mut(&mut self, c: &Content, spot: &Spot) -> Result<&mut InstanceAnswer, String> {
        let none = |name: &str, i: usize| format!("{name} has no instance {}", i + 1);
        let name = self.element(c, spot)?.typical.clone();
        let mut a = self
            .elements
            .get_mut(spot.element)
            .and_then(|a| a.instances.get_mut(spot.instance))
            .ok_or_else(|| none(&name, spot.instance))?;
        for (path, i) in &spot.nested {
            let all = a.nested.entry(path.clone()).or_default();
            if all.is_empty() {
                all.push(InstanceAnswer::default());
            }
            a = all.get_mut(*i).ok_or_else(|| none(&name, *i))?;
        }
        Ok(a)
    }

    /// Answers variable `name` of instance `spot` with `text`, checked against the
    /// variable's type and selection; an empty text clears the answer.
    pub fn set_value(
        &mut self,
        c: &Content,
        spot: &Spot,
        name: &str,
        text: &str,
    ) -> Result<(), String> {
        let e = self.element(c, spot)?;
        let v = crate::bld_groups::asked_variables(c, e)?
            .into_iter()
            .find(|v| v.name == name)
            .ok_or_else(|| format!("{} asks no {name}", e.typical))?;
        let values = &mut self.instance_mut(c, spot)?.values;
        if text.trim().is_empty() {
            values.remove(name);
            return Ok(());
        }
        if !v.selection.is_empty() && !v.selection.iter().any(|s| s == text) {
            return Err(format!("{text} is not offered for {name}"));
        }
        values.insert(name.to_string(), v.parse(text)?);
        Ok(())
    }

    /// Ticks or unticks macro `key` of instance `spot` (BLD-023); one always generated stays.
    pub fn include_macro(
        &mut self,
        c: &Content,
        spot: &Spot,
        key: &str,
        on: bool,
    ) -> Result<(), String> {
        let t = find(c, &self.element(c, spot)?.typical)?;
        if macro_at(c, t, key)?.status == Status::Always {
            return Err("The macro is always generated".into());
        }
        let a = self.instance_mut(c, spot)?;
        a.macros.entry(key.to_string()).or_default().include = Some(on);
        Ok(())
    }

    /// Gives macro `key` of instance `spot` structure identifier `block` (BLD-012, BLD-023);
    /// an empty text leaves it to the macro's rule. One the author fixed cannot be changed.
    pub fn set_macro_structure(
        &mut self,
        c: &Content,
        spot: &Spot,
        key: &str,
        block: &str,
        text: &str,
    ) -> Result<(), String> {
        let t = find(c, &self.element(c, spot)?.typical)?;
        if fixed_structure(macro_at(c, t, key)?, block) {
            return Err("The identifier is fixed in the library".into());
        }
        let a = self.instance_mut(c, spot)?;
        let own = &mut a.macros.entry(key.to_string()).or_default().structure;
        if text.trim().is_empty() {
            own.remove(block);
        } else {
            own.insert(block.to_string(), text.trim().to_string());
        }
        Ok(())
    }
}

/// Whether the author gave macro `m` a fixed value for structure identifier `block`.
fn fixed_structure(m: &crate::bld_typicals::MacroElement, block: &str) -> bool {
    matches!(&m.structure, rules::Structure::Values(v)
        if v.get(block).is_some_and(|x| !x.trim().is_empty() && !f::is_formula(x)))
}

/// A variable as the questionnaire shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    pub name: String,
    /// In the language asked for, else the internal name.
    pub label: String,
    pub mandatory: bool,
    pub selection: Vec<String>,
    /// To a page it goes as its text: a script has no whole numbers of that length.
    #[serde(serialize_with = "as_text")]
    pub value: Option<Value>,
}

fn as_text<S: serde::Serializer>(v: &Option<Value>, s: S) -> Result<S::Ok, S::Error> {
    v.as_ref().map(ToString::to_string).serialize(s)
}

/// A macro as the questionnaire offers it (BLD-023).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormMacro {
    /// Its key in [`InstanceAnswer::macros`].
    pub key: String,
    pub file: String,
    /// Whether it can be ticked or unticked.
    pub toggle: bool,
    /// Whether it will be generated; none while the answers do not decide it yet.
    pub included: Option<bool>,
    /// The structure identifiers the user gave it.
    pub structure: BTreeMap<String, String>,
    /// The identifiers the author fixed.
    pub fixed: Vec<String>,
}

/// One instance's sub-form (BLD-024).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormInstance {
    pub spot: Spot,
    pub fields: Vec<Field>,
    pub macros: Vec<FormMacro>,
    /// The instantiable elements inside it.
    pub nested: Vec<FormNested>,
}

impl FormInstance {
    /// Whether it asks nothing.
    fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.nested.is_empty() && !self.macros.iter().any(|m| m.toggle)
    }
}

/// An instantiable element inside an instance.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormNested {
    pub path: String,
    pub element: String,
    pub instances: Vec<FormInstance>,
}

/// One configurator element in the questionnaire.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormElement {
    pub index: usize,
    pub element: String,
    /// Whether it can be ticked or unticked: its use was not fixed by the author.
    pub toggle: bool,
    pub included: bool,
    pub instantiable: bool,
    /// One sub-form per instance (BLD-024).
    pub instances: Vec<FormInstance>,
}

fn label(v: &Variable, lang: &str) -> String {
    v.display
        .get(lang)
        .filter(|d| !d.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| v.name.clone())
}

/// The questionnaire of `cfg` (BLD-023, BLD-024): per element its include tick-box when its
/// use is not fixed, and a sub-form per instance with the variables shown (visibility rules
/// applied; only mandatory ones with `mandatory_only`). An element with nothing to ask or
/// tick is not shown.
pub fn form(
    c: &Content,
    cfg: &Configuration,
    lang: &str,
    mandatory_only: bool,
) -> Result<Vec<FormElement>, String> {
    let conf = configurator(c, &cfg.configurator)?;
    let scope = Scope::of_configurator(conf)?;
    let mut out = Vec::new();
    for (k, (e, a)) in conf.elements.iter().zip(&cfg.elements).enumerate() {
        let here = scope.with_index(k);
        let instances = (0..a.instances.len())
            .map(|i| {
                sub_form(
                    c,
                    e,
                    &here,
                    &a.instances,
                    Spot::of(k, i),
                    i,
                    lang,
                    mandatory_only,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let toggle = matches!(e.status, Status::Dependent(_));
        let instantiable = e.instances != Instancing::Off;
        if !toggle && !instantiable && instances.iter().all(FormInstance::is_empty) {
            continue;
        }
        out.push(FormElement {
            index: k,
            element: e.typical.clone(),
            toggle,
            included: included(e, a.include, &here)?,
            instantiable,
            instances,
        });
    }
    Ok(out)
}

/// The sub-form of instance `i` of `all` of element `e`, whose container has `scope`.
#[allow(clippy::too_many_arguments)] // one recursive step of `form`; its state in parts
fn sub_form(
    c: &Content,
    e: &Element,
    scope: &Scope,
    all: &[InstanceAnswer],
    spot: Spot,
    i: usize,
    lang: &str,
    mandatory_only: bool,
) -> Result<FormInstance, String> {
    check_depth(&e.typical, spot.nested.len())?;
    let a = &all[i];
    let t = find(c, &e.typical)?;
    let vars: Vec<Variable> = crate::bld_groups::asked_variables(c, e)?
        .into_iter()
        .cloned()
        .collect();
    let fields = bld_vars::shown(&vars, &a.values)
        .into_iter()
        .zip(&vars)
        .filter(|(s, v)| *s && (v.mandatory || !mandatory_only))
        .map(|(_, v)| Field {
            name: v.name.clone(),
            label: label(v, lang),
            mandatory: v.mandatory,
            selection: v.offered(),
            value: a.values.get(&v.name).cloned(),
        })
        .collect();
    let here = scope.with_instance(i, all.len());
    // While answers are missing, what depends on them is undecided, not an error.
    let inner = values_of(t, e, &here, &a.values, "")
        .ok()
        .map(|v| here.inner(v));
    let mut macros = Vec::new();
    form_macros(c, t, inner.as_ref(), "", a, 0, &mut macros)?;
    if mandatory_only {
        macros.clear();
    }
    let one = [InstanceAnswer::default()];
    let mut nested = Vec::new();
    for (path, ne) in nested_elements(c, t)? {
        let below = match a.nested.get(&path) {
            Some(n) if !n.is_empty() => n.as_slice(),
            _ => &one,
        };
        // The container's own values matter to the macros' tick marks only.
        let container = inner.clone().unwrap_or_else(|| here.clone());
        nested.push(FormNested {
            instances: (0..below.len())
                .map(|k| {
                    let at = spot.inside(&path, k);
                    sub_form(c, ne, &container, below, at, k, lang, mandatory_only)
                })
                .collect::<Result<_, _>>()?,
            path,
            element: ne.typical.clone(),
        });
    }
    Ok(FormInstance {
        spot,
        fields,
        macros,
        nested,
    })
}

/// Lists the macros inside `t` that belong to the instance answered by `a`.
fn form_macros(
    c: &Content,
    t: &Typical,
    scope: Option<&Scope>,
    rel: &str,
    a: &InstanceAnswer,
    depth: usize,
    out: &mut Vec<FormMacro>,
) -> Result<(), String> {
    check_depth(rel, depth)?;
    for (k, m) in t.macros.iter().enumerate() {
        let key = join(rel, k);
        let answer = a.macros.get(&key);
        let rule = || {
            let here = scope?.with_index(k);
            m.status.on(&|n| here.get(n)).ok()
        };
        out.push(FormMacro {
            file: m.source.file.clone(),
            toggle: m.status != Status::Always,
            included: match &m.status {
                Status::Always => Some(true),
                _ => answer.and_then(|a| a.include).or_else(rule),
            },
            structure: answer.map(|a| a.structure.clone()).unwrap_or_default(),
            fixed: match &m.structure {
                rules::Structure::Values(v) => v
                    .keys()
                    .filter(|b| fixed_structure(m, b))
                    .cloned()
                    .collect(),
                rules::Structure::FromMacro => Vec::new(),
            },
            key,
        });
    }
    for (k, e) in t.elements.iter().enumerate() {
        if e.instances != Instancing::Off {
            continue;
        }
        let inner_t = find(c, &e.typical)?;
        let inner = scope.and_then(|s| {
            let here = s.with_index(k);
            let v = values_of(inner_t, e, &here, &Values::new(), "").ok()?;
            Some(here.inner(v))
        });
        form_macros(c, inner_t, inner.as_ref(), &join(rel, k), a, depth + 1, out)?;
    }
    Ok(())
}

/// A macro to insert, as the plan gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroStep {
    /// Where it comes from: element, instance and the path inside it, e.g. `Motors#2/1/0`.
    pub path: String,
    pub file: String,
    pub kind: MacroKind,
    pub variant: char,
    /// Page macros have none.
    pub placement: Placement,
    /// Structure identifier values; none keeps the macro's own.
    pub structure: Option<BTreeMap<String, String>>,
    /// Its ladder number (libraries with ladder logic).
    pub ladder: Option<String>,
    /// Macro variable → value (BLD-013).
    pub values: BTreeMap<String, String>,
}

/// What a configuration generates (ADR-0212).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub steps: Vec<MacroStep>,
    /// The layout spaces to make after the macros (BLD-014).
    pub layouts: Vec<LayoutStep>,
    /// The scripts to run last (BLD-015).
    pub scripts: Vec<ScriptStep>,
    /// What was left out and why, for the messages of the run.
    pub messages: Vec<String>,
}

/// A layout space to make (BLD-014): from a 3D layout macro, its devices placed on its
/// rails.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutStep {
    pub path: String,
    pub file: String,
    pub variant: char,
    pub name: String,
    pub description: String,
    pub x_offset: f64,
    pub y_offset: f64,
    pub spacing: f64,
    pub clearance: bool,
    pub rails: Vec<crate::bld_layout::RailAssignment>,
}

/// A script to run (BLD-015) with its parameters' values.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptStep {
    pub path: String,
    pub file: String,
    pub parameters: Vec<(String, String)>,
}

impl Plan {
    /// One line per step, the plan's golden summary.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        for s in &self.steps {
            out.push_str(&format!("{} {}:{}", s.path, s.file, s.variant));
            match s.placement {
                Placement::FromMacro => {}
                Placement::Absolute(p) => out.push_str(&format!(" at {},{}", p.x, p.y)),
                Placement::Sequential { direction, spacing } => {
                    out.push_str(&format!(" {direction:?} {spacing}"))
                }
            }
            if let Some(st) = &s.structure {
                let st: Vec<String> = st.iter().map(|(k, v)| format!("{k}={v}")).collect();
                out.push_str(&format!(" [{}]", st.join(" ")));
            }
            if let Some(l) = &s.ladder {
                out.push_str(&format!(" ladder {l}"));
            }
            let vals: Vec<String> = s.values.iter().map(|(k, v)| format!("{k}={v}")).collect();
            if !vals.is_empty() {
                out.push_str(&format!(" {{{}}}", vals.join(" ")));
            }
            out.push('\n');
        }
        out
    }
}

/// The values a formula reads at one point of the walk: the variables of the typical being
/// expanded and the built-ins (instance built-ins carry down; `ElementIndex` is per level).
#[derive(Debug, Clone, Default)]
struct Scope(BTreeMap<String, Value>);

impl Scope {
    fn get(&self, n: &str) -> Option<Value> {
        self.0.get(n).cloned()
    }

    fn with_index(&self, k: usize) -> Scope {
        let mut s = self.clone();
        s.0.insert(ELEMENT_INDEX.into(), Value::Int(k as i64));
        s
    }

    /// The scope of instance `i` of `count` of an instantiated element (BLD-017).
    fn with_instance(&self, i: usize, count: usize) -> Scope {
        let mut s = self.clone();
        s.0.extend(
            instance_values(i as u32, count as u32)
                .into_iter()
                .map(|(k, v)| (k.to_string(), v)),
        );
        s
    }

    /// A configurator's scope: its own variables at their defaults (nothing asks them).
    fn of_configurator(t: &Typical) -> Result<Scope, String> {
        let mut s = Scope::default();
        fill_defaults(&t.variables, &mut s.0)?;
        Ok(s)
    }

    /// The scope inside a typical: the built-ins carried down, its variables as `values`.
    fn inner(&self, values: Values) -> Scope {
        let mut s: BTreeMap<String, Value> = self
            .0
            .iter()
            .filter(|(k, _)| f::BUILT_IN.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        s.extend(values);
        Scope(s)
    }
}

/// Adds the defaults of the variables without a value, in order (a default formula reads the
/// variables before it).
fn fill_defaults(vars: &[Variable], values: &mut Values) -> Result<(), String> {
    for v in vars {
        if !values.contains_key(&v.name)
            && let Some(x) = bld_vars::value_of(v, values)?
        {
            values.insert(v.name.clone(), x);
        }
    }
    Ok(())
}

fn included(e: &Element, answer: Option<bool>, scope: &Scope) -> Result<bool, String> {
    match (answer, &e.status) {
        // A fixed element cannot be unticked (BLD-023).
        (_, Status::Always) => Ok(true),
        (Some(a), _) => Ok(a),
        (None, s) => s.on(&|n| scope.get(n)),
    }
}

/// The values of `t`'s variables for element `e`: its bindings evaluated in the container's
/// scope, then the answers given, then the defaults; mandatory ones shown must have one.
fn values_of(
    t: &Typical,
    e: &Element,
    container: &Scope,
    answers: &Values,
    at: &str,
) -> Result<Values, String> {
    let mut values = Values::new();
    for v in &t.variables {
        let Some(b) = e.values.get(&v.name) else {
            continue;
        };
        let x = match b {
            Binding::Variable(n) => container
                .get(n)
                .ok_or_else(|| format!("{at}: {n} has no value"))?,
            Binding::Formula(text) => {
                f::evaluate(text, &|n| container.get(n)).map_err(|err| format!("{at}: {err}"))?
            }
            Binding::Fixed(text) => v.parse(text).map_err(|err| format!("{at}: {err}"))?,
        };
        values.insert(v.name.clone(), x);
    }
    for (k, x) in answers {
        if t.variables.iter().any(|v| &v.name == k) {
            values.entry(k.clone()).or_insert_with(|| x.clone());
        }
    }
    fill_defaults(&t.variables, &mut values).map_err(|err| format!("{at}: {err}"))?;
    bld_vars::require_complete(&t.variables, &values).map_err(|err| format!("{at}: {err}"))?;
    Ok(values)
}

struct Walk<'a> {
    c: &'a Content,
    ladder: bool,
    plan: Plan,
    /// The Layout Space and Script Typicals planned: each runs once, even in instances.
    once: std::collections::BTreeSet<String>,
}

impl Walk<'_> {
    /// Expands every instance of element `e`, typical `t`, in container scope `here`.
    fn instances(
        &mut self,
        t: &Typical,
        e: &Element,
        here: &Scope,
        path: &str,
        all: &[InstanceAnswer],
        depth: usize,
    ) -> Result<(), String> {
        for (i, a) in all.iter().enumerate() {
            let path = if e.instances == Instancing::Off {
                path.to_string()
            } else {
                format!("{path}#{}", i + 1)
            };
            // The bindings read the instance built-ins too: a group gives its modules their
            // slot from the instance index (BLD-017).
            let here = here.with_instance(i, all.len());
            let values = values_of(t, e, &here, &a.values, &path)?;
            self.typical(t, &here.inner(values), &path, "", a, depth)?;
        }
        Ok(())
    }

    /// Expands typical `t` with `scope` (its variables and the built-ins), its macros keyed
    /// `path/…`, `rel` their path inside the configurator element's instance.
    fn typical(
        &mut self,
        t: &Typical,
        scope: &Scope,
        path: &str,
        rel: &str,
        answers: &InstanceAnswer,
        depth: usize,
    ) -> Result<(), String> {
        check_depth(path, depth)?;
        match t.kind {
            TypicalKind::Macro => {
                let rows: Vec<&rules::Structure> = t.macros.iter().map(|m| &m.structure).collect();
                let structures = rules::structures(&rows, &|n| scope.get(n))
                    .map_err(|err| format!("{path}: {err}"))?;
                for (k, (m, st)) in t.macros.iter().zip(structures).enumerate() {
                    let here = scope.with_index(k);
                    let vars = |n: &str| here.get(n);
                    let key = join(rel, k);
                    let at = format!("{path}/{k}");
                    let answer = answers.macros.get(&key);
                    let on = match answer.and_then(|a| a.include) {
                        Some(a) => a,
                        None => m.status.on(&vars).map_err(|err| format!("{at}: {err}"))?,
                    };
                    if !on {
                        self.plan
                            .messages
                            .push(format!("{at} ({}) is not generated", m.source.file));
                        continue;
                    }
                    let mut structure = st;
                    if let Some(a) = answer
                        && !a.structure.is_empty()
                    {
                        structure
                            .get_or_insert_with(BTreeMap::new)
                            .extend(a.structure.clone());
                    }
                    let placement = if m.source.kind == MacroKind::Page {
                        Placement::FromMacro
                    } else {
                        m.position
                            .resolve(&vars)
                            .map_err(|err| format!("{at}: {err}"))?
                    };
                    let ladder = if self.ladder && !m.ladder.trim().is_empty() {
                        Some(rules::text(&m.ladder, &vars).map_err(|err| format!("{at}: {err}"))?)
                    } else {
                        None
                    };
                    self.plan.steps.push(MacroStep {
                        path: at.clone(),
                        file: m.source.file.clone(),
                        kind: m.source.kind,
                        variant: m.source.variant,
                        placement,
                        structure,
                        ladder,
                        values: rules::bound_values(m, &vars)
                            .map_err(|err| format!("{at}: {err}"))?,
                    });
                }
            }
            TypicalKind::Group => {
                for (k, e) in t.elements.iter().enumerate() {
                    let at = format!("{path}/{k}");
                    let here = scope.with_index(k);
                    if !included(e, None, &here)? {
                        self.plan
                            .messages
                            .push(format!("{at} ({}) is not generated", e.typical));
                        continue;
                    }
                    let inner_t = find(self.c, &e.typical)?;
                    let key = join(rel, k);
                    if e.instances != Instancing::Off {
                        let one = [InstanceAnswer::default()];
                        let all = match answers.nested.get(&key) {
                            Some(n) if !n.is_empty() => n.as_slice(),
                            _ => &one,
                        };
                        self.instances(inner_t, e, &here, &at, all, depth + 1)?;
                        continue;
                    }
                    // An element without instances reads the built-ins of the instance it
                    // is in.
                    let values = values_of(inner_t, e, &here, &Values::new(), &at)?;
                    let inner = here.inner(values);
                    self.typical(inner_t, &inner, &at, &key, answers, depth + 1)?;
                }
            }
            TypicalKind::Script | TypicalKind::LayoutSpace => {
                if !self.once.insert(t.name.clone()) {
                    return Ok(());
                }
                let vars = |n: &str| scope.get(n);
                let err = |e: String| format!("{path}: {e}");
                if let Some(s) = &t.script {
                    if !s.status.on(&vars).map_err(err)? {
                        self.plan
                            .messages
                            .push(format!("{path}: the script is not run"));
                        return Ok(());
                    }
                    let mut parameters = Vec::new();
                    for p in &s.parameters {
                        let v = match &p.value {
                            Binding::Fixed(x) => x.clone(),
                            Binding::Formula(x) => rules::text(x, &vars).map_err(err)?,
                            Binding::Variable(n) => vars(n)
                                .ok_or_else(|| err(format!("{n} has no value")))?
                                .to_string(),
                        };
                        parameters.push((p.name.clone(), v));
                    }
                    self.plan.scripts.push(ScriptStep {
                        path: path.to_string(),
                        file: s.file.clone(),
                        parameters,
                    });
                } else if let Some(l) = &t.layout {
                    if !l.status.on(&vars).map_err(err)? {
                        self.plan
                            .messages
                            .push(format!("{path}: the layout space is not made"));
                        return Ok(());
                    }
                    let num = |x: &str| {
                        if x.trim().is_empty() {
                            Ok(0.0)
                        } else {
                            rules::number(x, &vars).map_err(err)
                        }
                    };
                    self.plan.layouts.push(LayoutStep {
                        path: path.to_string(),
                        file: l.source.file.clone(),
                        variant: l.source.variant,
                        name: rules::text(&l.name, &vars).map_err(err)?,
                        description: rules::text(&l.description, &vars).map_err(err)?,
                        x_offset: num(&l.x_offset)?,
                        y_offset: num(&l.y_offset)?,
                        spacing: num(&l.spacing)?,
                        clearance: l.clearance,
                        rails: l.rails.clone(),
                    });
                } else {
                    self.plan
                        .messages
                        .push(format!("{path}: {} has nothing to run", t.name));
                }
            }
            TypicalKind::Configurator => return Err("A configurator cannot be an element".into()),
        }
        Ok(())
    }
}

/// Evaluates `cfg` into a generation plan (BLD-023, ADR-0212): every included element, per
/// instance, in order, down through groups to the macros generated. Refused while a mandatory
/// variable shown has no value.
pub fn plan(c: &Content, cfg: &Configuration, ladder_logic: bool) -> Result<Plan, String> {
    let conf = configurator(c, &cfg.configurator)?;
    if cfg.elements.len() != conf.elements.len() {
        return Err(format!(
            "The configuration does not match {}: it has {} elements, not {}",
            conf.name,
            cfg.elements.len(),
            conf.elements.len()
        ));
    }
    let scope = Scope::of_configurator(conf)?;
    let mut walk = Walk {
        c,
        ladder: ladder_logic,
        plan: Plan::default(),
        once: Default::default(),
    };
    for (k, (e, a)) in conf.elements.iter().zip(&cfg.elements).enumerate() {
        let here = scope.with_index(k);
        if !included(e, a.include, &here)? {
            walk.plan
                .messages
                .push(format!("{} is not generated", e.typical));
            continue;
        }
        let t = find(c, &e.typical)?;
        walk.instances(t, e, &here, &e.typical, &a.instances, 0)?;
    }
    Ok(walk.plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld_groups::{add_element, import_variables, set_element_status, set_instances};
    use crate::bld_rules::{Direction, Position, Structure};
    use crate::bld_typicals::{MacroElement, MacroRef, create};
    use crate::bld_vars::VarType;

    fn mref(file: &str, kind: MacroKind) -> MacroRef {
        MacroRef {
            file: file.into(),
            kind,
            variant: 'A',
            placeholders: Vec::new(),
        }
    }

    fn var(name: &str, mandatory: bool, default: &str) -> Variable {
        Variable {
            name: name.into(),
            display: BTreeMap::from([("de".into(), format!("{name} (de)"))]),
            ty: VarType::Text,
            mandatory,
            selection: Vec::new(),
            visibility: String::new(),
            default: default.into(),
            macro_variable: None,
        }
    }

    fn typical<'a>(c: &'a mut Content, name: &str) -> &'a mut Typical {
        c.typicals.iter_mut().find(|t| t.name == name).unwrap()
    }

    /// A motor feeder (a page macro titled by the motor's name, a contactor symbol beside the
    /// one before it, and an optional brake), grouped as a drive and offered by a
    /// configurator together with a fixed supply.
    fn library() -> Content {
        let mut c = Content::default();
        create(&mut c, TypicalKind::Macro, "Supply").unwrap();
        typical(&mut c, "Supply")
            .macros
            .push(MacroElement::new(mref("supply.ema", MacroKind::Page)));

        create(&mut c, TypicalKind::Macro, "Feeder").unwrap();
        let t = typical(&mut c, "Feeder");
        t.variables = vec![
            var("Motor", true, ""),
            var("Brake", false, "no"),
            var("Power", false, "=Motor + ' 4kW'"),
        ];
        let mut page = MacroElement::new(mref("feeder.ema", MacroKind::Page));
        page.structure = Structure::Values(BTreeMap::from([(
            "page".into(),
            "=Motor + '-' + InstanceIndex".into(),
        )]));
        page.bindings
            .insert("Title".into(), Binding::Variable("Power".into()));
        let mut k1 = MacroElement::new(mref("contactor.ems", MacroKind::Symbol));
        k1.position = Position::Absolute {
            x: "=40 + (ElementIndex * 10)".into(),
            y: "100".into(),
        };
        k1.structure = Structure::Values(BTreeMap::from([("page".into(), String::new())]));
        k1.ladder = "=200 + InstanceIndex".into();
        k1.bindings.insert(
            "Tag".into(),
            Binding::Formula("='K' + InstanceIndex".into()),
        );
        let mut brake = MacroElement::new(mref("brake.ems", MacroKind::Symbol));
        brake.status = Status::Dependent("=Brake == 'yes'".into());
        brake.position = Position::Sequential {
            direction: Direction::Right,
            spacing: "20".into(),
        };
        t.macros = vec![page, k1, brake];

        create(&mut c, TypicalKind::Group, "Drive").unwrap();
        add_element(&mut c, "Drive", "Feeder").unwrap();
        import_variables(&mut c, "Drive", 0).unwrap();
        typical(&mut c, "Drive")
            .variables
            .push(var("Brake", false, "='no'"));
        typical(&mut c, "Drive").elements[0]
            .values
            .insert("Brake".into(), Binding::Variable("Brake".into()));

        create(&mut c, TypicalKind::Configurator, "Machine").unwrap();
        add_element(&mut c, "Machine", "Supply").unwrap();
        add_element(&mut c, "Machine", "Drive").unwrap();
        set_instances(&mut c, "Machine", 1, Instancing::Unlimited).unwrap();
        add_element(&mut c, "Machine", "Feeder").unwrap();
        set_element_status(&mut c, "Machine", 2, Status::Dependent("=false".into())).unwrap();
        c
    }

    fn text(s: &str) -> Value {
        Value::Text(s.into())
    }

    #[test]
    fn four_instances_show_four_sub_forms() {
        // BLD-024 AC.
        let c = library();
        let mut cfg = Configuration::new(&c, "Machine").unwrap();
        cfg.set_instances(&c, 1, 4).unwrap();
        let form = form(&c, &cfg, "de", false).unwrap();
        // The fixed supply asks nothing and is not shown (BLD-023).
        assert_eq!(
            form.iter().map(|e| e.element.as_str()).collect::<Vec<_>>(),
            ["Drive", "Feeder"]
        );
        let drive = &form[0];
        assert!(drive.instantiable && !drive.toggle && drive.included);
        assert_eq!(drive.instances.len(), 4);
        assert_eq!(
            drive.instances[0]
                .fields
                .iter()
                .map(|f| f.label.as_str())
                .collect::<Vec<_>>(),
            ["Motor (de)", "Brake (de)"]
        );
        // The mandatory-only filter.
        let only = super::form(&c, &cfg, "en", true).unwrap();
        assert_eq!(only[0].instances[0].fields[0].label, "Motor");
        assert_eq!(only[0].instances[0].fields.len(), 1);
        // An element the author left open can be unticked; it starts as its rule says.
        assert!(form[1].toggle && !form[1].included);
        // Not instantiable: one instance only; at least one always.
        assert!(cfg.set_instances(&c, 0, 2).is_err());
        assert!(cfg.set_instances(&c, 1, 0).is_err());
        cfg.set_instances(&c, 1, 2).unwrap();
        assert_eq!(cfg.elements[1].instances.len(), 2);
        // Answers are checked against the variables asked.
        cfg.set_value(&c, &Spot::of(1, 1), "Motor", "M7").unwrap();
        assert_eq!(cfg.elements[1].instances[1].values["Motor"], text("M7"));
        assert!(
            cfg.set_value(&c, &Spot::of(1, 1), "Power", "1").is_err(),
            "not asked"
        );
        assert!(
            cfg.set_value(&c, &Spot::of(1, 2), "Motor", "M8").is_err(),
            "no third instance"
        );
        cfg.set_value(&c, &Spot::of(1, 1), "Motor", "").unwrap();
        assert!(cfg.elements[1].instances[1].values.is_empty());
    }

    #[test]
    fn an_unset_mandatory_variable_refuses_generation() {
        let c = library();
        let mut cfg = Configuration::new(&c, "Machine").unwrap();
        cfg.set_instances(&c, 1, 2).unwrap();
        cfg.elements[1].instances[0]
            .values
            .insert("Motor".into(), text("M1"));
        let err = plan(&c, &cfg, false).unwrap_err();
        assert!(err.contains("Drive#2") && err.contains("Motor"), "{err}");
    }

    #[test]
    fn a_configured_library_generates_the_expected_plan() {
        // BLD-023 AC, as a golden summary of the plan.
        let c = library();
        let mut cfg = Configuration::new(&c, "Machine").unwrap();
        cfg.set_instances(&c, 1, 2).unwrap();
        let i = &mut cfg.elements[1].instances;
        i[0].values.insert("Motor".into(), text("M1"));
        i[1].values.insert("Motor".into(), text("M2"));
        i[1].values.insert("Brake".into(), text("yes"));
        // The user's own structure identifier for M2's contactor.
        i[1].macros.insert(
            "0/1".into(),
            MacroAnswer {
                include: None,
                structure: BTreeMap::from([("location".into(), "+A2".into())]),
            },
        );
        let p = plan(&c, &cfg, true).unwrap();
        assert_eq!(
            p.summary(),
            "Supply/0 supply.ema:A\n\
             Drive#1/0/0 feeder.ema:A [page=M1-0] {Title=M1 4kW}\n\
             Drive#1/0/1 contactor.ems:A at 50,100 [page=M1-0] ladder 200 {Tag=K0}\n\
             Drive#2/0/0 feeder.ema:A [page=M2-1] {Title=M2 4kW}\n\
             Drive#2/0/1 contactor.ems:A at 50,100 [location=+A2 page=M2-1] ladder 201 {Tag=K1}\n\
             Drive#2/0/2 brake.ems:A Right 20\n"
        );
        assert_eq!(
            p.messages,
            [
                "Drive#1/0/2 (brake.ems) is not generated",
                "Feeder is not generated"
            ]
        );
        // Ladder numbers only with ladder logic; an unticked macro is left out; the open
        // element ticked in is generated.
        cfg.elements[1].instances[1].macros.insert(
            "0/2".into(),
            MacroAnswer {
                include: Some(false),
                structure: BTreeMap::new(),
            },
        );
        cfg.elements[2].include = Some(true);
        cfg.elements[2].instances[0]
            .values
            .insert("Motor".into(), text("M9"));
        let p = plan(&c, &cfg, false).unwrap();
        assert!(p.steps.iter().all(|s| s.ladder.is_none()));
        assert!(!p.steps.iter().any(|s| s.path == "Drive#2/0/2"));
        assert!(p.steps.iter().any(|s| s.path == "Feeder/0"));
    }

    #[test]
    fn a_fixed_element_cannot_be_unticked_and_answers_must_match() {
        let c = library();
        let mut cfg = Configuration::new(&c, "Machine").unwrap();
        cfg.elements[0].include = Some(false);
        cfg.elements[1].instances[0]
            .values
            .insert("Motor".into(), text("M1"));
        let p = plan(&c, &cfg, false).unwrap();
        assert_eq!(p.steps[0].path, "Supply/0");
        cfg.elements.pop();
        assert!(plan(&c, &cfg, false).is_err());
        assert!(Configuration::new(&c, "Drive").is_err());
    }

    #[test]
    fn scripts_and_layout_spaces_are_planned_once() {
        // BLD-014, BLD-015: once, even inside an instantiated group.
        let mut c = library();
        create(&mut c, TypicalKind::Script, "Finish").unwrap();
        crate::bld_layout::set_script(&mut c, "Finish", "finish.rhai").unwrap();
        typical(&mut c, "Finish").variables = vec![var("Mode", false, "fast")];
        crate::bld_layout::add_parameter(
            &mut c,
            "Finish",
            "Mode",
            Binding::Variable("Mode".into()),
        )
        .unwrap();
        crate::bld_layout::add_parameter(
            &mut c,
            "Finish",
            "Count",
            Binding::Formula("=InstanceCount".into()),
        )
        .unwrap();
        add_element(&mut c, "Drive", "Finish").unwrap();
        create(&mut c, TypicalKind::LayoutSpace, "Cabinet").unwrap();
        crate::bld_layout::set_layout_macro(
            &mut c,
            "Cabinet",
            MacroRef {
                file: "cabinet.ema3".into(),
                kind: MacroKind::Layout3d,
                variant: 'B',
                placeholders: Vec::new(),
            },
            &crate::bld_layout::LayoutContent {
                enclosures: 1,
                panels: 0,
                rails: vec!["R1".into()],
            },
        )
        .unwrap();
        crate::bld_layout::layout_mut(&mut c, "Cabinet")
            .unwrap()
            .x_offset = "=10 * 2".into();
        add_element(&mut c, "Drive", "Cabinet").unwrap();
        let mut cfg = Configuration::new(&c, "Machine").unwrap();
        cfg.set_instances(&c, 1, 3).unwrap();
        for i in 0..3 {
            cfg.set_value(&c, &Spot::of(1, i), "Motor", &format!("M{i}"))
                .unwrap();
        }
        let p = plan(&c, &cfg, false).unwrap();
        assert_eq!(
            p.scripts,
            [ScriptStep {
                path: "Drive#1/1".into(),
                file: "finish.rhai".into(),
                parameters: vec![("Mode".into(), "fast".into()), ("Count".into(), "3".into())],
            }]
        );
        assert_eq!(p.layouts.len(), 1);
        assert_eq!(p.layouts[0].x_offset, 20.0);
        assert_eq!(p.layouts[0].name, "Cabinet");
        assert_eq!(p.layouts[0].variant, 'B');
    }
}
