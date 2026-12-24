//! Parameter definitions (T11.12, ADR-0188; spec ECM-012, ECM-016): parameters defined once
//! per library with a type, comment, validity formula and warning, selection values and the
//! standardized flag, attached to classes by reference; validity warnings; project values
//! as formulas and moving one to the library component.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::config_component::{self as cc, Datum};
use crate::config_formula as cf;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const DEF_CLASS: &str = "config_param_def";
/// A class parameter's definition, by absolute name.
pub const DEFINITION_KEY: &str = "config_parameter.definition";
pub const VALIDITY_KEY: &str = "config_param_def.validity";
pub const WARNING_KEY: &str = "config_param_def.warning";
/// One literal per line.
pub const SELECTION_KEY: &str = "config_param_def.selection";
/// The selection values a class's resource gives one of its parameters: a macro's variants or
/// value sets. They belong to the class, not to a definition other classes share.
pub const RESOURCE_SELECTION_KEY: &str = "config_parameter.selection";
pub const STANDARDIZED_KEY: &str = "config_param_def.standardized";
/// A project component's own formula for a parameter (ADR-0190), apart from the value an
/// installed component brought (`config.formula` on the same value object).
pub const PROJECT_FORMULA_KEY: &str = "config_value.project_formula";

/// New parameter definition `name` of type `ty` in library or unit `parent` (ECM-012).
pub fn add_definition(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    ty: &str,
    comment: &str,
) -> Result<(ObjectId, Change), String> {
    doc.get(parent)
        .filter(|o| o.class == cm::ASSEMBLY_CLASS || o.class == cm::UNIT_CLASS)
        .ok_or("A parameter is defined in a library or a unit")?;
    if cm::assembly_of(doc, parent).and_then(cm::kind) != Some(cm::AssemblyKind::Library) {
        return Err("Parameters are defined in libraries".into());
    }
    let name = name.trim();
    cm::check_name(name)?;
    if doc
        .children(parent)
        .any(|o| o.class == DEF_CLASS && cm::name(o) == name)
    {
        return Err(format!("There is a parameter named {name} here already"));
    }
    if !cc::is_type(doc, ty) {
        return Err(format!("There is no type {ty}"));
    }
    let mut o = Object::new(DEF_CLASS);
    o.parent = Some(parent);
    for (k, v) in [
        (cm::NAME_KEY, name),
        (cc::TYPE_KEY, ty),
        (cm::COMMENT_KEY, comment.trim()),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    Ok((o.id, Change::Insert(o)))
}

/// The definition named `name` (absolute).
pub fn named<'d>(doc: &'d Document, name: &str) -> Option<&'d Object> {
    doc.of_class(DEF_CLASS)
        .find(|o| cm::absolute_name(doc, o.id) == name)
}

/// Class parameter `p`'s definition, if it was attached from one.
pub fn definition_of<'d>(doc: &'d Document, p: &Object) -> Option<&'d Object> {
    match p.text(DEFINITION_KEY) {
        "" => None,
        n => named(doc, n),
    }
}

/// Sets definition `id`'s validity formula and its warning (ECM-012).
pub fn set_validity(
    doc: &Document,
    id: ObjectId,
    formula: &str,
    warning: &str,
) -> Result<Vec<Change>, String> {
    doc.get(id)
        .filter(|o| o.class == DEF_CLASS)
        .ok_or("No such parameter definition")?;
    if !formula.trim().is_empty() {
        cf::parse(formula)?;
    }
    Ok(vec![
        Change::set(id, VALIDITY_KEY, Value::Text(formula.trim().into())),
        Change::set(id, WARNING_KEY, Value::Text(warning.trim().into())),
    ])
}

/// Sets definition `id`'s selection values (ECM-012), each a literal of its type.
pub fn set_selection(doc: &Document, id: ObjectId, values: &[String]) -> Result<Change, String> {
    let d = doc
        .get(id)
        .filter(|o| o.class == DEF_CLASS)
        .ok_or("No such parameter definition")?;
    for v in values {
        cc::parse_literal(doc, d.text(cc::TYPE_KEY), v)?;
    }
    Ok(Change::set(
        id,
        SELECTION_KEY,
        Value::Text(values.join("\n")),
    ))
}

/// Marks definition `id` standardized: its meaning is the same on every component.
pub fn set_standardized(id: ObjectId, on: bool) -> Change {
    Change::set(id, STANDARDIZED_KEY, Value::Bool(on))
}

/// Attaches definition `def` (absolute name) to class `class` with default `default` (a
/// literal or a formula with `=`): the class's parameter of the definition's name.
pub fn attach(
    doc: &Document,
    class: ObjectId,
    def: &str,
    default: &str,
) -> Result<(ObjectId, Change), String> {
    let d = named(doc, def).ok_or_else(|| format!("There is no parameter definition {def}"))?;
    if !cm::visible(doc, class, d.id) {
        return Err(format!("{def} lies in a library this one does not import"));
    }
    let (id, c) = cc::add_parameter(doc, class, cm::name(d), d.text(cc::TYPE_KEY), "", default)?;
    let Change::Insert(mut o) = c else {
        unreachable!("add_parameter inserts")
    };
    // The type, comment, validity and selection come through the reference (ADR-0188).
    o.props
        .insert_raw(DEFINITION_KEY, 0, Value::Text(def.into()));
    o.props
        .insert_raw(cc::TYPE_KEY, 0, Value::Text(String::new()));
    Ok((id, Change::Insert(o)))
}

/// The selection values parameter `p` may take (ECM-012), empty when any value goes: those
/// its class's resource gives it (ECM-043), else its definition's.
pub fn selection(doc: &Document, p: &Object) -> Vec<Datum> {
    let own = p.text(RESOURCE_SELECTION_KEY);
    let values = if own.is_empty() {
        definition_of(doc, p).map_or("", |d| d.text(SELECTION_KEY))
    } else {
        own
    };
    let ty = cc::param_type(doc, p);
    values
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| cc::parse_literal(doc, &ty, l).ok())
        .collect()
}

/// The validity warning of instance `instance`'s parameter `name` (ECM-012): the
/// definition's warning when its validity formula, with `value` the result, is false; the
/// error when it fails; none when it holds or there is none.
pub fn validity_warning(doc: &Document, instance: ObjectId, name: &str) -> Option<String> {
    let i = doc.get(instance)?;
    let class = cc::class_named(doc, i.text(cc::OF_KEY))?;
    let p = cc::parameters(doc, class)
        .into_iter()
        .find(|p| cm::name(p) == name)?;
    let d = definition_of(doc, p)?;
    let f = d.text(VALIDITY_KEY);
    if f.trim().is_empty() {
        return None;
    }
    let value = cc::value(doc, instance, name).ok()?;
    let vars = BTreeMap::from([("value".to_string(), value)]);
    let r = cf::parse(f).and_then(|e| cf::Context::new(doc).with_vars(vars).eval(&e, instance));
    match r {
        Ok(Datum::Bool(false)) => Some(match d.text(WARNING_KEY) {
            "" => format!("{name}: the value is not valid"),
            w => format!("{name}: {w}"),
        }),
        Ok(_) => None,
        Err(e) => Some(format!("{name}: {e}")),
    }
}

/// The changes setting instance `instance`'s parameter `name` from `text` (ECM-016, ECS-010):
/// a formula when it starts with `=`, else a literal of the parameter's type.
pub fn set_text(
    doc: &Document,
    instance: ObjectId,
    name: &str,
    text: &str,
) -> Result<Vec<Change>, String> {
    if crate::config_formula::is_formula(text) {
        return set_project_formula(doc, instance, name, text);
    }
    let d = literal(doc, instance, name, text)?;
    Ok(vec![cc::set_value(doc, instance, name, &d)?])
}

/// `text` as a value of the type of `instance`'s parameter `name`, never as a formula.
pub fn literal(
    doc: &Document,
    instance: ObjectId,
    name: &str,
    text: &str,
) -> Result<cc::Datum, String> {
    let (ty, _) = cc::formula_of(doc, instance, name)?;
    cc::parse_literal(doc, &ty, text)
        .map_err(|e| format!("{e}; collections and components are set by formulas"))
}

/// The changes giving instance `instance`'s parameter `name` formula `formula` (ECM-016): a
/// project-level formula, below a fixed value.
pub fn set_project_formula(
    doc: &Document,
    instance: ObjectId,
    name: &str,
    formula: &str,
) -> Result<Vec<Change>, String> {
    doc.get(instance)
        .filter(|o| o.class == cc::INSTANCE_CLASS)
        .ok_or("Values are set on components of a project")?;
    if !cc::has_parameter(doc, instance, name) {
        return Err(format!("There is no parameter {name}"));
    }
    cf::parse(formula)?;
    let text = Value::Text(formula.trim().into());
    Ok(match value_object(doc, instance, name) {
        Some(v) => vec![
            Change::set(v.id, PROJECT_FORMULA_KEY, text),
            unset(v.id, cc::DATUM_KEY),
        ],
        None => {
            let mut v = Object::new(cc::VALUE_CLASS);
            v.parent = Some(instance);
            v.props
                .insert_raw(cm::NAME_KEY, 0, Value::Text(name.into()));
            v.props.insert_raw(PROJECT_FORMULA_KEY, 0, text);
            vec![Change::Insert(v)]
        }
    })
}

fn unset(id: ObjectId, key: &str) -> Change {
    Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: None,
    }
}

/// Instance `instance`'s own formula for parameter `name` (ADR-0190), if any.
pub fn project_formula<'d>(doc: &'d Document, instance: ObjectId, name: &str) -> Option<&'d str> {
    value_object(doc, instance, name)
        .map(|v| v.text(PROJECT_FORMULA_KEY))
        .filter(|f| !f.is_empty())
}

/// Whether instance `instance` has a project value or formula for `name` (ECM-016).
pub fn has_project_value(doc: &Document, instance: ObjectId, name: &str) -> bool {
    cc::stored_value(doc, instance, name).is_some()
        || project_formula(doc, instance, name).is_some()
}

/// The changes removing the project's own value and formula of `name` from instance
/// `instance`, keeping what its installed component brought (ADR-0190).
fn clear_project_value(doc: &Document, instance: ObjectId, name: &str) -> Vec<Change> {
    let Some(v) = value_object(doc, instance, name) else {
        return Vec::new();
    };
    if v.text(cc::FORMULA_KEY).is_empty() {
        vec![Change::Remove(v.id)]
    } else {
        vec![unset(v.id, cc::DATUM_KEY), unset(v.id, PROJECT_FORMULA_KEY)]
    }
}

/// Clear values (ECU-063): every project value and formula below `root` (a mechatronic
/// root, a component, or the root of a discipline structure with what that structure puts
/// below it) removed, so library defaults and formulas apply again.
pub fn clear_values(doc: &Document, root: ObjectId) -> Vec<Change> {
    let mut out = Vec::new();
    let mut todo = vec![root];
    let top = cm::assembly_of(doc, root).and_then(|a| cm::mechatronic_root_of(doc, a.id));
    if let Some(top) = top.filter(|t| *t != root) {
        for s in crate::config_discipline::structures(doc, top) {
            if s.contains(root) {
                todo.extend(s.all().into_iter().filter(|c| s.is_below(*c, root)));
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    while let Some(id) = todo.pop() {
        if !seen.insert(id) {
            continue;
        }
        for o in doc.children(id) {
            match o.class.as_str() {
                cc::INSTANCE_CLASS => todo.push(o.id),
                cc::VALUE_CLASS if has_project_value(doc, id, cm::name(o)) => {
                    out.extend(clear_project_value(doc, id, cm::name(o)));
                }
                _ => {}
            }
        }
    }
    out
}

fn value_object<'d>(doc: &'d Document, instance: ObjectId, name: &str) -> Option<&'d Object> {
    doc.children(instance)
        .find(|o| o.class == cc::VALUE_CLASS && cm::name(o) == name)
}

/// Move formula to library component (ECM-016): the project component's formula, or its
/// fixed value as a literal, becomes its class's parameter formula (a redefinition when
/// the parameter is inherited), and the project value is cleared, so the result derives
/// from the default again.
pub fn move_to_library(
    doc: &Document,
    instance: ObjectId,
    name: &str,
) -> Result<Vec<Change>, String> {
    let i = doc
        .get(instance)
        .filter(|o| o.class == cc::INSTANCE_CLASS)
        .ok_or("No such component")?;
    let text = match (
        cc::stored_value(doc, instance, name),
        project_formula(doc, instance, name),
    ) {
        (Some(d), _) => literal_of(&d?)?,
        (None, Some(f)) => f.to_string(),
        (None, None) => return Err(format!("{name} has no project value to move")),
    };
    let class = cc::class_named(doc, i.text(cc::OF_KEY)).ok_or("The component's class is gone")?;
    let p = cc::parameters(doc, class)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .ok_or_else(|| format!("There is no parameter {name}"))?;
    let mut out = Vec::new();
    if p.parent == Some(class.id) {
        out.push(Change::set(p.id, cc::FORMULA_KEY, Value::Text(text)));
    } else {
        let (_, c) = cc::add_parameter(doc, class.id, name, &cc::param_type(doc, p), "", &text)?;
        let Change::Insert(mut o) = c else {
            unreachable!("add_parameter inserts")
        };
        if let Some(d) = definition_of(doc, p) {
            o.props
                .insert_raw(DEFINITION_KEY, 0, Value::Text(cm::absolute_name(doc, d.id)));
            o.props
                .insert_raw(cc::TYPE_KEY, 0, Value::Text(String::new()));
        }
        out.push(Change::Insert(o));
    }
    out.extend(clear_project_value(doc, instance, name));
    Ok(out)
}

/// The installed component project component `instance` was made from (ECM-016): the one of
/// its name and class in the class of the component around it.
pub fn installed_source(doc: &Document, instance: ObjectId) -> Option<&Object> {
    let i = doc
        .get(instance)
        .filter(|o| o.class == cc::INSTANCE_CLASS)?;
    let around = doc
        .get(i.parent?)
        .filter(|o| o.class == cc::INSTANCE_CLASS)?;
    let class = cc::class_named(doc, around.text(cc::OF_KEY))?;
    cc::installed(doc, class)
        .into_iter()
        .find(|x| cm::name(x) == cm::name(i) && x.text(cc::OF_KEY) == i.text(cc::OF_KEY))
}

/// Move formula to the installed library component (ECM-016): the project value or formula
/// of a component a class brought becomes that class's setting on its installed component;
/// this component keeps it as what it was installed with, and its project value is cleared.
pub fn move_to_installed(
    doc: &Document,
    instance: ObjectId,
    name: &str,
) -> Result<Vec<Change>, String> {
    let source = installed_source(doc, instance).ok_or("No class brought this component")?;
    let text = match (
        cc::stored_value(doc, instance, name),
        project_formula(doc, instance, name),
    ) {
        (Some(d), _) => literal_of(&d?)?,
        (None, Some(f)) => f.to_string(),
        (None, None) => return Err(format!("{name} has no project value to move")),
    };
    if text.is_empty() {
        return Err(format!("{name} is null: there is nothing to move"));
    }
    let v = value_object(doc, instance, name).ok_or("The value is gone")?;
    Ok(vec![
        cc::set_installed_value(doc, source.id, name, &text)?,
        Change::set(v.id, cc::FORMULA_KEY, Value::Text(text)),
        unset(v.id, cc::DATUM_KEY),
        unset(v.id, PROJECT_FORMULA_KEY),
    ])
}

/// Move formula to the superordinate component (ECM-016): what installed component
/// `installed` sets for `name` becomes a parameter of the class it is installed in, named
/// `as_name`, and `=mc.$as_name` stays behind as the interface. A formula is rewritten for
/// its new place ([`cf::seen_from_outside`]); a parameter the class has already is refused.
pub fn move_to_superordinate(
    doc: &Document,
    installed: ObjectId,
    name: &str,
    as_name: &str,
) -> Result<Vec<Change>, String> {
    let i = doc
        .get(installed)
        .filter(|o| o.class == cc::INSTALLED_CLASS)
        .ok_or("No such installed component")?;
    let class = i
        .parent
        .and_then(|p| doc.get(p))
        .ok_or("The component around it is gone")?;
    let v = value_object(doc, installed, name)
        .map(|v| v.text(cc::FORMULA_KEY))
        .filter(|t| !t.is_empty())
        .ok_or_else(|| format!("{name} has no formula here to move"))?;
    if cc::parameters(doc, class)
        .iter()
        .any(|p| cm::name(p) == as_name)
    {
        return Err(format!(
            "{} has a parameter {as_name} already",
            cm::name(class)
        ));
    }
    let of = cc::class_named(doc, i.text(cc::OF_KEY)).ok_or("The component's class is gone")?;
    let known = cc::parameters(doc, of);
    let p = known
        .iter()
        .find(|p| cm::name(p) == name)
        .ok_or_else(|| format!("There is no parameter {name}"))?;
    let text = if cf::is_formula(v) {
        let is_parameter = |n: &str| known.iter().any(|p| cm::name(p) == n);
        format!(
            "={}",
            cf::seen_from_outside(&cf::parse(v)?, cm::name(i), &is_parameter)
        )
    } else {
        v.to_string()
    };
    let (_, c) = cc::add_parameter(
        doc,
        class.id,
        as_name,
        &cc::param_type(doc, p),
        p.text(cm::COMMENT_KEY),
        &text,
    )?;
    let mut after = doc.clone();
    crate::command::apply_raw(&mut after, vec![c.clone()]);
    let interface = cc::set_installed_value(&after, installed, name, &format!("=mc.${as_name}"))?;
    Ok(vec![c, interface])
}

/// A fixed value as the literal a class formula holds.
fn literal_of(d: &Datum) -> Result<String, String> {
    Ok(match d {
        Datum::Null => String::new(),
        Datum::Bool(b) => b.to_string(),
        Datum::Int(i) => i.to_string(),
        Datum::Whole(i) => i.to_string(),
        Datum::Real(r) => r.to_string(),
        Datum::Str(s) if !cf::is_formula(s) => s.clone(),
        other => {
            return Err(format!(
                "A {} value moves as a formula; enter it as one first",
                cf::type_name(other)
            ));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::config_model::AssemblyKind;

    struct M {
        doc: Document,
        lib: ObjectId,
        class: ObjectId,
        m1: ObjectId,
    }

    fn model() -> M {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let (class, c) = cc::add_class(&doc, lib, "Motor", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut doc, vec![c]);
        apply_raw(&mut doc, cc::set_levels(class, &[], true));
        let (def, c) = add_definition(&doc, lib, "Speed", "Integer", "Rated speed").unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = set_validity(
            &doc,
            def,
            "value > 50 and value < 100",
            "between 50 and 100",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let (_, c) = attach(&doc, class, "L.Speed", "60").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (m1, cs) = cc::instantiate(&doc, root, "L.Motor", "M1", None).unwrap();
        apply_raw(&mut doc, cs);
        M {
            doc,
            lib,
            class,
            m1,
        }
    }

    fn set(m: &mut M, d: Datum) -> Result<(), String> {
        let c = cc::set_value(&m.doc, m.m1, "Speed", &d)?;
        apply_raw(&mut m.doc, vec![c]);
        Ok(())
    }

    #[test]
    fn definitions_carry_type_validity_and_selection() {
        // ECM-012 AC: 120 fails `value > 50 and value < 100` with the warning.
        let mut m = model();
        let p = cc::parameters(&m.doc, m.doc.get(m.class).unwrap())[0];
        assert_eq!(
            cc::param_type(&m.doc, p),
            "Integer",
            "through the definition"
        );
        assert_eq!(cc::value(&m.doc, m.m1, "Speed"), Ok(Datum::Int(60)));
        assert_eq!(validity_warning(&m.doc, m.m1, "Speed"), None);
        set(&mut m, Datum::Int(120)).unwrap();
        assert_eq!(
            cc::value(&m.doc, m.m1, "Speed"),
            Ok(Datum::Int(120)),
            "the value stands"
        );
        assert_eq!(
            validity_warning(&m.doc, m.m1, "Speed").as_deref(),
            Some("Speed: between 50 and 100")
        );
        assert!(
            set(&mut m, Datum::Str("x".into())).is_err(),
            "the definition's type"
        );
        // Selection values refuse other values.
        let def = named(&m.doc, "L.Speed").unwrap().id;
        let c = set_selection(&m.doc, def, &["60".into(), "75".into()]).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        assert!(set(&mut m, Datum::Int(70)).is_err());
        set(&mut m, Datum::Int(75)).unwrap();
        assert!(set_selection(&m.doc, def, &["x".into()]).is_err());
        // A definition is visible only through imports, and names are unique.
        assert!(add_definition(&m.doc, m.lib, "Speed", "Integer", "").is_err());
        assert!(add_definition(&m.doc, m.lib, "Bad", "Nope", "").is_err());
        let (other, cs) =
            cm::add_assembly(&m.doc, AssemblyKind::Library, "O", &["Base".into()]).unwrap();
        apply_raw(&mut m.doc, cs);
        let (oc, c) = cc::add_class(&m.doc, other, "Pump", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        assert!(attach(&m.doc, oc, "L.Speed", "").is_err());
        apply_raw(&mut m.doc, vec![set_standardized(def, true)]);
    }

    #[test]
    fn a_project_formula_moves_to_the_library() {
        // ECM-016 AC: the project value becomes empty and default-derived.
        let mut m = model();
        let cs = set_project_formula(&m.doc, m.m1, "Speed", "=40 + 30").unwrap();
        apply_raw(&mut m.doc, cs);
        assert_eq!(cc::value(&m.doc, m.m1, "Speed"), Ok(Datum::Int(70)));
        let cs = move_to_library(&m.doc, m.m1, "Speed").unwrap();
        apply_raw(&mut m.doc, cs);
        assert!(
            value_object(&m.doc, m.m1, "Speed").is_none(),
            "the project value is empty"
        );
        assert_eq!(
            cc::value(&m.doc, m.m1, "Speed"),
            Ok(Datum::Int(70)),
            "from the default"
        );
        let p = cc::parameters(&m.doc, m.doc.get(m.class).unwrap())[0];
        assert_eq!(p.text(cc::FORMULA_KEY), "=40 + 30");
        // A fixed value moves as its literal; with nothing set there is nothing to move.
        set(&mut m, Datum::Int(80)).unwrap();
        let cs = move_to_library(&m.doc, m.m1, "Speed").unwrap();
        apply_raw(&mut m.doc, cs);
        let p = cc::parameters(&m.doc, m.doc.get(m.class).unwrap())[0];
        assert_eq!(p.text(cc::FORMULA_KEY), "80");
        assert!(move_to_library(&m.doc, m.m1, "Speed").is_err());
    }

    #[test]
    fn a_formula_moves_to_the_component_around_and_to_the_installed_one() {
        // ECM-016: from a pre-installed library component to its superordinate one, an
        // interface formula staying; from a pre-installed project component to the installed
        // library component.
        let mut m = model();
        let (cell, c) = cc::add_class(&m.doc, m.lib, "Cell", cc::MECHATRONIC, &[]).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        apply_raw(&mut m.doc, cc::set_levels(cell, &["Motor".into()], true));
        let (_, c) = cc::add_parameter(&m.doc, cell, "Base", "Integer", "", "40").unwrap();
        apply_raw(&mut m.doc, vec![c]);
        let (_, c) = cc::add_parameter(&m.doc, m.class, "Extra", "Integer", "", "5").unwrap();
        apply_raw(&mut m.doc, vec![c]);
        let (inst, c) = cc::add_installed(&m.doc, cell, "M", "L.Motor").unwrap();
        apply_raw(&mut m.doc, vec![c]);
        let formula = "=let x = $Extra in mc.$Base + x + Extra + List{1, 2}.select(y | y > 1).size";
        let c = cc::set_installed_value(&m.doc, inst, "Speed", formula).unwrap();
        apply_raw(&mut m.doc, vec![c]);
        let root = m.doc.get(m.m1).unwrap().parent.unwrap();
        let place = |doc: &mut Document, n: &str| {
            let (id, cs) = cc::instantiate(doc, root, "L.Cell", n, None).unwrap();
            apply_raw(doc, cs);
            let motor = doc
                .children(id)
                .find(|o| o.class == cc::INSTANCE_CLASS)
                .unwrap()
                .id;
            (id, motor)
        };
        let (_, before) = place(&mut m.doc, "C1");
        assert_eq!(cc::value(&m.doc, before, "Speed"), Ok(Datum::Int(51)));
        assert!(move_to_superordinate(&m.doc, inst, "Speed", "Base").is_err());
        let cs = move_to_superordinate(&m.doc, inst, "Speed", "MotorSpeed").unwrap();
        apply_raw(&mut m.doc, cs);
        assert_eq!(
            cc::installed_values(&m.doc, inst),
            [("Speed".to_string(), "=mc.$MotorSpeed".to_string())]
        );
        let (cell2, motor) = place(&mut m.doc, "C2");
        assert_eq!(cc::value(&m.doc, cell2, "MotorSpeed"), Ok(Datum::Int(51)));
        assert_eq!(cc::value(&m.doc, motor, "Speed"), Ok(Datum::Int(51)));

        assert!(move_to_installed(&m.doc, motor, "Speed").is_err());
        let cs = set_project_formula(&m.doc, motor, "Speed", "=60 + 1").unwrap();
        apply_raw(&mut m.doc, cs);
        let cs = move_to_installed(&m.doc, motor, "Speed").unwrap();
        apply_raw(&mut m.doc, cs);
        assert!(!has_project_value(&m.doc, motor, "Speed"));
        assert_eq!(cc::value(&m.doc, motor, "Speed"), Ok(Datum::Int(61)));
        let (_, third) = place(&mut m.doc, "C3");
        assert_eq!(cc::value(&m.doc, third, "Speed"), Ok(Datum::Int(61)));
        assert!(
            move_to_installed(&m.doc, m.m1, "Speed").is_err(),
            "no class brought it"
        );
    }

    #[test]
    fn collections_and_plc_types() {
        // ECM-013 AC, ECM-015 AC.
        let doc = Document::new();
        let e = |t: &str| cf::evaluate(&doc, ObjectId::new(), t);
        assert_eq!(
            e("=Set{1, 1, 2}"),
            Ok(Datum::Set(vec![Datum::Int(1), Datum::Int(2)]))
        );
        assert_eq!(
            e("=List{1, 1}"),
            Ok(Datum::List(vec![Datum::Int(1), Datum::Int(1)]))
        );
        assert_eq!(e("=Bag{1, 1}.size"), Ok(Datum::Int(2)));
        assert_eq!(
            e("=Map{Pair{'a', 1}, Pair{'a', 2}}.get('a')"),
            Ok(Datum::Int(2))
        );
        assert_eq!(e("=Pair{1, 'x'}.value"), Ok(Datum::Str("x".into())));
        assert!(e("=BidiMap{Pair{'a', 1}, Pair{'b', 1}}").is_err());
        assert!(e("=Map{1}").is_err());
        assert_eq!(e("=List{}.size"), Ok(Datum::Int(0)));
        assert!(cc::parse_literal(&doc, "USINT", "300").is_err());
        assert_eq!(
            cc::parse_literal(&doc, "USINT", "16#FF"),
            Ok(Datum::Int(255))
        );
        assert_eq!(
            cc::parse_literal(&doc, "SINT", "-128"),
            Ok(Datum::Int(-128))
        );
        assert!(cc::parse_literal(&doc, "SINT", "-129").is_err());
        assert_eq!(
            cc::parse_literal(&doc, "UDINT", "4294967295"),
            Ok(Datum::Whole(4_294_967_295))
        );
        assert_eq!(
            cc::parse_literal(&doc, "WORD", "2#1010"),
            Ok(Datum::Int(10))
        );
        assert!(cc::parse_literal(&doc, "STRING", &"x".repeat(255)).is_err());
        assert_eq!(
            cc::parse_literal(&doc, "BOOL", "TRUE"),
            Ok(Datum::Bool(true))
        );
        assert!(cc::accepts(&doc, "USINT", &Datum::Int(255)));
        assert!(!cc::accepts(&doc, "USINT", &Datum::Int(256)));
        assert!(cc::accepts(&doc, "Set", &Datum::Set(vec![])));
        assert!(!cc::accepts(&doc, "List", &Datum::Set(vec![])));
    }
}
