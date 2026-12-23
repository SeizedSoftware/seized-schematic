//! Formulas (ADR-0163; spec HDOC-017): a typed chain of steps — a source (a property of an
//! object the context offers, a free property of the part, a constant, "in bill of
//! materials") followed by converters (to text, prefix, suffix, equals) — stored as JSON on
//! the object that shows it, checked against the type its place needs, and evaluated where it
//! is drawn.

use serde::{Deserialize, Serialize};

use crate::object::{Document, Object};
use crate::value::{DisplayFormat, Value};

/// Property holding an object's formula, as JSON.
pub const FORMULA_KEY: &str = "formula";

/// What a step yields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Type {
    Text,
    /// A number, with its unit where the property has one.
    Number,
    Bool,
}

impl Type {
    pub fn label(self) -> &'static str {
        match self {
            Type::Text => "Text",
            Type::Number => "Number",
            Type::Bool => "Yes/no",
        }
    }

    /// The type a property value is, for a source's output.
    pub fn of(v: &Value) -> Type {
        match v {
            Value::Bool(_) => Type::Bool,
            Value::Int(_) | Value::Dec(_) | Value::Quantity(_) | Value::Coord(_) => Type::Number,
            _ => Type::Text,
        }
    }
}

/// Which object a property source reads (ADR-0163): the opener offers some of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    /// The object showing the formula.
    Object,
    Part,
    /// The 3D or 2D document the drawing is in.
    Document,
    Project,
}

impl Scope {
    pub const ALL: [Scope; 4] = [Scope::Object, Scope::Part, Scope::Document, Scope::Project];

    pub fn label(self) -> &'static str {
        match self {
            Scope::Object => "Object",
            Scope::Part => "Part",
            Scope::Document => "Document",
            Scope::Project => "Project",
        }
    }
}

/// One step of a formula.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Step {
    /// A property of a scope's object: its key, display name and type (picked from the
    /// property registry by the editor).
    Property {
        scope: Scope,
        key: String,
        name: String,
        ty: Type,
    },
    /// A free property of the part (HPRT-007), by name.
    Free(String),
    Text(String),
    Number(f64),
    Bool(bool),
    /// Whether the part goes into bills of materials (HPRT-005).
    InBom,
    ToText,
    Prefix(String),
    Suffix(String),
    /// Whether the value so far, as text, equals the string.
    Equals(String),
}

impl Step {
    /// The type the step takes; none for a source.
    pub fn input(&self) -> Option<Option<Type>> {
        match self {
            Step::Property { .. }
            | Step::Free(_)
            | Step::Text(_)
            | Step::Number(_)
            | Step::Bool(_)
            | Step::InBom => None,
            // Any type.
            Step::ToText | Step::Equals(_) => Some(None),
            Step::Prefix(_) | Step::Suffix(_) => Some(Some(Type::Text)),
        }
    }

    pub fn output(&self) -> Type {
        match self {
            Step::Property { ty, .. } => *ty,
            Step::Free(_) | Step::Text(_) | Step::ToText | Step::Prefix(_) | Step::Suffix(_) => {
                Type::Text
            }
            Step::Number(_) => Type::Number,
            Step::Bool(_) | Step::InBom | Step::Equals(_) => Type::Bool,
        }
    }

    /// The step as the editor's chain shows it.
    pub fn describe(&self) -> String {
        match self {
            Step::Property { scope, name, .. } => format!("{}: {name}", scope.label()),
            Step::Free(n) => format!("Free property: {n}"),
            Step::Text(t) => format!("\"{t}\""),
            Step::Number(n) => n.to_string(),
            Step::Bool(b) => if *b { "Yes" } else { "No" }.to_string(),
            Step::InBom => "In bill of materials".into(),
            Step::ToText => "To text".into(),
            Step::Prefix(t) => format!("\"{t}\" +"),
            Step::Suffix(t) => format!("+ \"{t}\""),
            Step::Equals(t) => format!("= \"{t}\""),
        }
    }
}

/// A formula (ADR-0163).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Formula {
    pub steps: Vec<Step>,
}

impl Formula {
    /// The formula object `o` holds, if any.
    pub fn of(o: &Object) -> Option<Formula> {
        let t = o.text(FORMULA_KEY);
        (!t.is_empty())
            .then(|| serde_json::from_str(t).ok())
            .flatten()
    }

    pub fn to_value(&self) -> Value {
        Value::Text(serde_json::to_string(self).expect("a formula serializes"))
    }

    /// The type the chain yields; an error naming the step whose input does not match.
    pub fn output(&self) -> Result<Option<Type>, String> {
        let mut at: Option<Type> = None;
        for (k, s) in self.steps.iter().enumerate() {
            match (s.input(), at) {
                (None, None) => {}
                (None, Some(_)) => {
                    return Err(format!("Step {}: a value comes only first", k + 1));
                }
                (Some(_), None) => return Err(format!("Step {}: it needs a value first", k + 1)),
                (Some(Some(want)), Some(have)) if want != have => {
                    return Err(format!(
                        "Step {}: it takes {} but gets {}",
                        k + 1,
                        want.label(),
                        have.label()
                    ));
                }
                _ => {}
            }
            at = Some(s.output());
        }
        Ok(at)
    }

    /// Whether the chain is valid and ends in the type `need` (HDOC-017).
    pub fn complete(&self, need: Type) -> bool {
        self.output() == Ok(Some(need))
    }

    /// Adds `step` when it takes what the chain yields.
    pub fn push(&mut self, step: Step) -> Result<(), String> {
        self.steps.push(step);
        if let Err(e) = self.output() {
            self.steps.pop();
            return Err(e);
        }
        Ok(())
    }

    /// Clicking step `k` in the editor keeps it and drops everything after it.
    pub fn truncate(&mut self, k: usize) {
        self.steps.truncate(k + 1);
    }

    pub fn describe(&self) -> String {
        self.steps
            .iter()
            .map(Step::describe)
            .collect::<Vec<_>>()
            .join(" → ")
    }

    /// The scopes the formula reads.
    pub fn scopes(&self) -> Vec<Scope> {
        let mut v: Vec<Scope> = self
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Property { scope, .. } => Some(*scope),
                Step::Free(_) | Step::InBom => Some(Scope::Part),
                _ => None,
            })
            .collect();
        v.dedup();
        v
    }
}

/// What a formula is evaluated against: the scopes' objects (absent ones `None`) and the
/// display format numbers are shown in.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub doc: &'a Document,
    pub object: Option<&'a Object>,
    pub part: Option<&'a Object>,
    pub document: Option<&'a Object>,
    pub project: Option<&'a Object>,
    pub format: &'a DisplayFormat,
}

impl Env<'_> {
    fn scope(&self, s: Scope) -> Option<&Object> {
        match s {
            Scope::Object => self.object,
            Scope::Part => self.part,
            Scope::Document => self.document,
            Scope::Project => self.project,
        }
    }
}

/// A formula's value: nothing when a source had none.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Nothing,
    Text(String),
    Value(Value),
    Bool(bool),
}

impl Val {
    fn text(&self, f: &DisplayFormat) -> Option<String> {
        match self {
            Val::Nothing => None,
            Val::Text(t) => Some(t.clone()),
            Val::Value(v) => Some(v.display(f)),
            Val::Bool(b) => Some(if *b { "yes" } else { "no" }.to_string()),
        }
    }
}

/// Evaluates `f` (ADR-0163); steps after a source without a value pass nothing on.
pub fn evaluate(f: &Formula, env: &Env) -> Val {
    let mut v = Val::Nothing;
    for s in &f.steps {
        v = match s {
            Step::Property { scope, key, .. } => match env.scope(*scope).and_then(|o| o.get(key)) {
                Some(Value::Bool(b)) => Val::Bool(*b),
                Some(Value::Text(t)) if t.is_empty() => Val::Nothing,
                Some(Value::Text(t)) => Val::Text(t.clone()),
                Some(x) => Val::Value(x.clone()),
                None => Val::Nothing,
            },
            Step::Free(name) => env
                .part
                .and_then(|p| {
                    crate::harness_part_extras::free_properties(p)
                        .into_iter()
                        .find(|x| x.name == *name)
                })
                .map_or(Val::Nothing, |x| Val::Text(x.value)),
            Step::Text(t) => Val::Text(t.clone()),
            Step::Number(n) => Val::Value(Value::Dec(*n)),
            Step::Bool(b) => Val::Bool(*b),
            Step::InBom => env.part.map_or(Val::Nothing, |p| {
                Val::Bool(crate::harness_part::in_bill_of_materials(p))
            }),
            Step::ToText => v.text(env.format).map_or(Val::Nothing, Val::Text),
            Step::Prefix(t) => match &v {
                Val::Text(x) => Val::Text(format!("{t}{x}")),
                _ => Val::Nothing,
            },
            Step::Suffix(t) => match &v {
                Val::Text(x) => Val::Text(format!("{x}{t}")),
                _ => Val::Nothing,
            },
            Step::Equals(t) => match v.text(env.format) {
                Some(x) => Val::Bool(x == *t),
                None => Val::Bool(false),
            },
        };
    }
    v
}

/// What a text with formula `f` shows (ADR-0163): its value, or the description in angle
/// brackets where a scope it reads is absent.
pub fn show(f: &Formula, env: &Env) -> String {
    if f.scopes().into_iter().any(|s| env.scope(s).is_none()) {
        return format!("‹{}›", f.describe());
    }
    evaluate(f, env).text(env.format).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::{Quantity, UnitGroup};
    use crate::value::Lang;

    fn obj(props: &[(&str, Value)]) -> Object {
        let mut o = Object::new("x");
        for (k, v) in props {
            o.props.insert_raw(k, 0, v.clone());
        }
        o
    }

    #[test]
    fn a_chain_is_typed_and_ends_in_what_its_place_needs() {
        let mut f = Formula::default();
        assert!(f.push(Step::Prefix("x".into())).is_err());
        f.push(Step::Property {
            scope: Scope::Part,
            key: "part.quantity".into(),
            name: "Quantity".into(),
            ty: Type::Number,
        })
        .unwrap();
        // A number does not take a prefix; it is turned into text first.
        assert!(f.push(Step::Prefix("Quantity: ".into())).is_err());
        f.push(Step::ToText).unwrap();
        f.push(Step::Prefix("Quantity: ".into())).unwrap();
        assert!(f.complete(Type::Text));
        assert!(!f.complete(Type::Bool));
        assert!(f.push(Step::Text("again".into())).is_err());
        f.push(Step::Equals("Quantity: 1".into())).unwrap();
        assert!(f.complete(Type::Bool));
        // Clicking the second step drops the rest.
        f.truncate(1);
        assert_eq!(f.steps.len(), 2);
        let back: Formula = serde_json::from_str(f.to_value().as_text().unwrap()).unwrap();
        assert_eq!(back, f);
    }

    #[test]
    fn quantity_text_and_a_document_property() {
        let doc = Document::new();
        let fmt = DisplayFormat::new(Lang::new("en"), Lang::new("en"));
        let part = obj(&[(
            "part.quantity",
            Value::Quantity(Quantity::in_base(UnitGroup::Length, 100.0)),
        )]);
        let document = obj(&[("harness.name", Value::Text("Main harness".into()))]);
        // T10.24 AC: "Quantity: " + the packaging quantity shows formatted in a symbol.
        let q = Formula {
            steps: vec![
                Step::Property {
                    scope: Scope::Part,
                    key: "part.quantity".into(),
                    name: "Quantity".into(),
                    ty: Type::Number,
                },
                Step::ToText,
                Step::Prefix("Quantity: ".into()),
            ],
        };
        let env = Env {
            doc: &doc,
            object: None,
            part: Some(&part),
            document: Some(&document),
            project: None,
            format: &fmt,
        };
        let shown = show(&q, &env);
        assert_eq!(
            shown,
            format!(
                "Quantity: {}",
                part.get("part.quantity").unwrap().display(&fmt)
            )
        );
        // T10.24 AC: a text bound to a document property shows its value; without a document
        // (in the library) it shows its description.
        let d = Formula {
            steps: vec![Step::Property {
                scope: Scope::Document,
                key: "harness.name".into(),
                name: "Name".into(),
                ty: Type::Text,
            }],
        };
        assert_eq!(show(&d, &env), "Main harness");
        let library = Env {
            document: None,
            ..env
        };
        assert_eq!(show(&d, &library), "‹Document: Name›");
        // A missing property gives nothing, and equals gives false.
        let missing = Formula {
            steps: vec![
                Step::Property {
                    scope: Scope::Part,
                    key: "part.none".into(),
                    name: "None".into(),
                    ty: Type::Text,
                },
                Step::Equals("x".into()),
            ],
        };
        assert_eq!(evaluate(&missing, &library), Val::Bool(false));
    }
}
