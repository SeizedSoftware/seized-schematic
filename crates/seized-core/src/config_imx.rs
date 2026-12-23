//! The IMX import tree and its application (T11.29, ADR-0179; spec ECF-045 to ECF-048,
//! ECT-031, ECT-032, ECU-074): projects created, replaced or updated, their libraries
//! imported, components addressed or created (on a placeholder of the parent when one takes
//! the class), extension points updated, parameters set from typed scalars, maps and lists.
//! Reading the XML (aliases, inclusions, template fragments) is `seized-io::config_imx`'s.

use crate::command::{Change, apply_raw, remove_subtree};
use crate::config_component::{self as cc, Datum, MapKind};
use crate::config_extension as ce;
use crate::config_model::{self as cm, AssemblyKind};
use crate::object::{Document, ObjectId};

/// A value's declared type (ECF-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValueType {
    #[default]
    String,
    Boolean,
    Integer,
    Double,
    /// A component, by its path from the mechatronic root (`.Feeder.Move`).
    Object,
    /// A formula: the parameter's project formula.
    Formula,
}

impl ValueType {
    pub fn of(name: &str) -> Option<ValueType> {
        Some(match name.trim() {
            "" | "String" => ValueType::String,
            "Boolean" => ValueType::Boolean,
            "Integer" => ValueType::Integer,
            "Double" => ValueType::Double,
            "Object" => ValueType::Object,
            "Formula" => ValueType::Formula,
            _ => return None,
        })
    }
}

/// A value: a typed scalar, a map (ECF-047's hashMap) or a list (arrayList).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Scalar(ValueType, String),
    Map(Vec<(Value, Value)>),
    List(Vec<Value>),
}

/// A `<parameter>`: its name and value; none stores null.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub value: Option<Value>,
}

/// How far a component's extension points are updated after the import (ECF-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Extensions {
    #[default]
    Off,
    OneLevel,
    AllLevels,
}

impl Extensions {
    pub fn of(name: &str) -> Option<Extensions> {
        Some(match name.trim() {
            "" | "off" => Extensions::Off,
            "oneLevel" => Extensions::OneLevel,
            "allLevels" => Extensions::AllLevels,
            _ => return None,
        })
    }
}

/// A `<mo>`: a component addressed by name below its parent, created of `type_class` when
/// missing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mo {
    pub name: String,
    pub type_class: String,
    pub extensions: Extensions,
    pub parameters: Vec<Parameter>,
    pub children: Vec<Mo>,
}

/// A `<project>` (ECF-046).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Project {
    pub name: String,
    /// The mechatronic root's name, checked against an existing project's root when that
    /// has a name. Roots here are unnamed, as absolute names leave them out (ADR-0179).
    pub mroot: Option<String>,
    /// Delete an existing project of the name first.
    pub delete: bool,
    pub libraries: Vec<String>,
    /// Parameters of the start object (a fragment's, when the import is started on one).
    pub parameters: Vec<Parameter>,
    pub mos: Vec<Mo>,
}

/// A read IMX file (ECF-045): aliases already replaced, inclusions and fragments merged.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imx {
    pub projects: Vec<Project>,
}

/// Where an import goes (ECU-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// The projects as the file names them.
    File,
    /// One project of this name, replaced when it exists.
    Named(&'a str),
    /// Into this project or component: the file's components go below it.
    Object(ObjectId),
}

/// What an import did.
#[derive(Debug, Default)]
pub struct Applied {
    pub changes: Vec<Change>,
    /// The projects created or changed, in the file's order.
    pub projects: Vec<ObjectId>,
    pub messages: Vec<String>,
}

struct Work {
    doc: Document,
    out: Applied,
}

impl Work {
    fn apply(&mut self, cs: Vec<Change>) {
        apply_raw(&mut self.doc, cs.clone());
        self.out.changes.extend(cs);
    }
}

/// Applies `imx` to `doc` (ECU-074): the changes, the projects and the messages of what
/// could not be done but did not stop the rest.
pub fn apply(doc: &Document, imx: &Imx, target: Target<'_>) -> Result<Applied, String> {
    let mut w = Work {
        doc: doc.clone(),
        out: Applied::default(),
    };
    if imx.projects.is_empty() {
        return Err("The file holds no project".into());
    }
    for p in &imx.projects {
        let start = match target {
            Target::Object(o) => start_object(&w.doc, o)?,
            Target::File | Target::Named(_) => {
                let name = match target {
                    Target::Named(n) => n.trim(),
                    _ => p.name.trim(),
                };
                // ECU-074: a project named at the import is replaced; the file's `delete`
                // asks the same.
                project_root(
                    &mut w,
                    p,
                    name,
                    p.delete || matches!(target, Target::Named(_)),
                )?
            }
        };
        let project = cm::assembly_of(&w.doc, start)
            .map(|a| a.id)
            .ok_or("The start object lies in no project")?;
        add_libraries(&mut w, project, &p.libraries)?;
        let root = cm::mechatronic_root_of(&w.doc, project).ok_or("The project has no root")?;
        set_parameters(&mut w, start, root, &p.parameters);
        for mo in &p.mos {
            import_mo(&mut w, start, root, mo)?;
        }
        if !w.out.projects.contains(&project) {
            w.out.projects.push(project);
        }
    }
    Ok(w.out)
}

/// The object an import into `o` starts at: a component, or a project's mechatronic root.
fn start_object(doc: &Document, o: ObjectId) -> Result<ObjectId, String> {
    let x = doc.get(o).ok_or("The start object is gone")?;
    if x.class == cc::INSTANCE_CLASS {
        return Ok(o);
    }
    if x.class == cm::ASSEMBLY_CLASS && cm::kind(x) == Some(AssemblyKind::Project) {
        return cm::mechatronic_root_of(doc, o).ok_or_else(|| "The project has no root".into());
    }
    Err("An import starts at a project or a component".into())
}

/// The mechatronic root of project `name`: created (after deleting an existing one when
/// `replace`), else the existing one, whose root must have the file's name.
fn project_root(w: &mut Work, p: &Project, name: &str, replace: bool) -> Result<ObjectId, String> {
    cm::check_name(name)?;
    let existing = cm::assemblies(&w.doc, AssemblyKind::Project)
        .into_iter()
        .find(|a| cm::name(a) == name)
        .map(|a| a.id);
    if let Some(e) = existing {
        if !replace {
            let root = cm::mechatronic_root_of(&w.doc, e).ok_or("The project has no root")?;
            let named = w.doc.get(root).map(cm::name).filter(|n| !n.is_empty());
            if let (Some(m), Some(n)) = (p.mroot.as_deref().map(str::trim), named)
                && !m.is_empty()
                && n != m
            {
                return Err(format!(
                    "{name}'s mechatronic root is {n}, not {m}; the file is for another project"
                ));
            }
            return Ok(root);
        }
        let cs = remove_subtree(&w.doc, e);
        w.apply(cs);
    }
    if p.libraries.is_empty() {
        return Err(format!(
            "{name}: a project needs its libraries (<libraries>)"
        ));
    }
    let (project, cs) = cm::add_assembly(&w.doc, AssemblyKind::Project, name, &p.libraries)?;
    w.apply(cs);
    cm::mechatronic_root_of(&w.doc, project).ok_or_else(|| "The project has no root".into())
}

/// The libraries `project` must import, added to its imports.
fn add_libraries(w: &mut Work, project: ObjectId, libraries: &[String]) -> Result<(), String> {
    let Some(p) = w.doc.get(project) else {
        return Ok(());
    };
    let mut imports = cm::imports(p);
    let before = imports.len();
    for l in libraries {
        if !imports.contains(l) {
            imports.push(l.clone());
        }
    }
    if imports.len() > before {
        let c = cm::set_imports(&w.doc, project, &imports)?;
        w.apply(vec![c]);
    }
    Ok(())
}

/// Component `mo` below `parent`: addressed when it exists, else created on a placeholder of
/// the parent that takes its class or as a child; then its parameters, its children and its
/// extension points.
fn import_mo(w: &mut Work, parent: ObjectId, root: ObjectId, mo: &Mo) -> Result<(), String> {
    let name = mo.name.trim();
    let here = cm::absolute_name(&w.doc, parent);
    let existing = w
        .doc
        .children(parent)
        .find(|o| o.class == cc::INSTANCE_CLASS && cm::name(o) == name)
        .map(|o| o.id);
    let id = match existing {
        Some(id) => id,
        None => {
            let class = cc::class_named(&w.doc, &mo.type_class)
                .ok_or_else(|| format!("{here}.{name}: there is no class {}", mo.type_class))?;
            // ECT-032: a placeholder of the parent that takes the class receives it.
            let placeholder = w
                .doc
                .get(parent)
                .filter(|o| o.class == cc::INSTANCE_CLASS)
                .and_then(|o| cc::class_named(&w.doc, o.text(cc::OF_KEY)))
                .and_then(|pc| {
                    cc::placeholders(&w.doc, pc)
                        .into_iter()
                        .find(|ph| cc::is_a(&w.doc, class, ph.text(cc::TYPE_KEY)))
                        .map(|ph| cm::name(ph).to_string())
                });
            let (id, cs) =
                cc::instantiate(&w.doc, parent, &mo.type_class, name, placeholder.as_deref())
                    .map_err(|e| format!("{here}.{name}: {e}"))?;
            w.apply(cs);
            id
        }
    };
    set_parameters(w, id, root, &mo.parameters);
    for c in &mo.children {
        import_mo(w, id, root, c)?;
    }
    let levels = match mo.extensions {
        Extensions::Off => None,
        Extensions::OneLevel => Some(ce::Levels::One),
        Extensions::AllLevels => Some(ce::Levels::All),
    };
    if let Some(l) = levels {
        let u = ce::update(&w.doc, id, None, l, false)?;
        w.out.messages.extend(u.messages);
        w.apply(u.changes);
    }
    Ok(())
}

/// Sets `parameters` on component `id`; one that cannot be set is a message.
fn set_parameters(w: &mut Work, id: ObjectId, root: ObjectId, parameters: &[Parameter]) {
    for p in parameters {
        let label = format!("{}.{}", cm::absolute_name(&w.doc, id), p.name);
        let r = parameter_changes(&w.doc, id, root, p);
        match r {
            Ok(cs) => w.apply(cs),
            Err(e) => w.out.messages.push(format!("{label}: {e}")),
        }
    }
}

fn parameter_changes(
    doc: &Document,
    id: ObjectId,
    root: ObjectId,
    p: &Parameter,
) -> Result<Vec<Change>, String> {
    if !cc::has_parameter(doc, id, &p.name) {
        return Err("no such parameter".into());
    }
    if let Some(Value::Scalar(ValueType::Formula, f)) = &p.value {
        let f = if crate::config_formula::is_formula(f) {
            f.clone()
        } else {
            format!("={f}")
        };
        return crate::config_param_def::set_project_formula(doc, id, &p.name, &f);
    }
    let ty = cc::formula_of(doc, id, &p.name).map(|(ty, _)| ty)?;
    let d = match &p.value {
        None => Datum::Null,
        // ECF-046: an untyped value is text; for a parameter of another basic type it is
        // read as that type's literal.
        Some(Value::Scalar(ValueType::String, t)) if ty != "String" => {
            cc::parse_literal(doc, &ty, t).unwrap_or_else(|_| Datum::Str(t.clone()))
        }
        // A component for a parameter that takes none stores null (ECF-046).
        Some(Value::Scalar(ValueType::Object, _)) if !takes_component(doc, &ty) => Datum::Null,
        Some(v) => datum(doc, root, v)?,
    };
    Ok(vec![cc::set_value(doc, id, &p.name, &d)?])
}

/// Whether parameter type `ty` holds components: a class or the Component type.
fn takes_component(doc: &Document, ty: &str) -> bool {
    ty == "Component" || cc::class_named(doc, ty).is_some()
}

/// Value `v` as a datum; components by their path from mechatronic root `root`.
fn datum(doc: &Document, root: ObjectId, v: &Value) -> Result<Datum, String> {
    Ok(match v {
        Value::Scalar(ty, t) => match ty {
            ValueType::String | ValueType::Formula => Datum::Str(t.clone()),
            ValueType::Boolean => match t.trim() {
                "true" => Datum::Bool(true),
                "false" => Datum::Bool(false),
                other => return Err(format!("{other} is no Boolean")),
            },
            ValueType::Integer => {
                Datum::Int(t.trim().parse().map_err(|_| format!("{t} is no Integer"))?)
            }
            ValueType::Double => {
                Datum::Real(t.trim().parse().map_err(|_| format!("{t} is no Double"))?)
            }
            ValueType::Object => {
                let mut cur = root;
                for part in t.trim().trim_start_matches('.').split('.') {
                    cur = doc
                        .children(cur)
                        .find(|o| o.class == cc::INSTANCE_CLASS && cm::name(o) == part)
                        .map(|o| o.id)
                        .ok_or_else(|| format!("There is no component {t}"))?;
                }
                Datum::Component(cur)
            }
        },
        Value::Map(pairs) => Datum::Map(
            MapKind::Map,
            pairs
                .iter()
                .map(|(k, v)| Ok((datum(doc, root, k)?, datum(doc, root, v)?)))
                .collect::<Result<_, String>>()?,
        ),
        Value::List(items) => Datum::List(
            items
                .iter()
                .map(|x| datum(doc, root, x))
                .collect::<Result<_, String>>()?,
        ),
    })
}
