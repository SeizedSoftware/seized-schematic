//! Typical Groups, instances and configurators of the project generator (T12.5; spec BLD-016,
//! BLD-017, BLD-018, BLD-022): what groups and configurators hold, how variables travel
//! upward, the built-in variables of instances, the variables the questionnaire asks, and the
//! configuration template.

use crate::bld::{Content, Typical, TypicalKind};
use crate::bld_formula::{
    INSTANCE_COUNT, INSTANCE_EVEN, INSTANCE_FIRST, INSTANCE_INDEX, INSTANCE_LAST, INSTANCE_ODD,
    Value,
};
use crate::bld_rules::{Binding, Status};
use crate::bld_typicals::{Element, Instancing};
use crate::bld_vars::Variable;

fn find<'a>(c: &'a Content, name: &str) -> Result<&'a Typical, String> {
    c.typicals
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))
}

fn container<'a>(c: &'a mut Content, name: &str) -> Result<&'a mut Typical, String> {
    let t = c
        .typicals
        .iter_mut()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))?;
    if !matches!(t.kind, TypicalKind::Group | TypicalKind::Configurator) {
        return Err(format!("{name} holds no elements"));
    }
    Ok(t)
}

/// Whether `inner` holds `outer`, directly or below.
fn contains(c: &Content, inner: &str, outer: &str) -> bool {
    let mut todo = vec![inner.to_string()];
    let mut seen = Vec::new();
    while let Some(n) = todo.pop() {
        if n == outer {
            return true;
        }
        if seen.contains(&n) {
            continue;
        }
        if let Ok(t) = find(c, &n) {
            todo.extend(t.elements.iter().map(|e| e.typical.clone()));
        }
        seen.push(n);
    }
    false
}

/// Adds `typical` to group or configurator `to` (BLD-016, BLD-018); its index. Configurators
/// take no Script Typicals (only through a group), nothing takes a configurator, and a group
/// cannot hold itself, directly or below.
pub fn add_element(c: &mut Content, to: &str, typical: &str) -> Result<usize, String> {
    let kind = find(c, typical)?.kind;
    let target = find(c, to)?.kind;
    if kind == TypicalKind::Configurator {
        return Err("A configurator cannot be an element".into());
    }
    if target == TypicalKind::Configurator && kind == TypicalKind::Script {
        return Err("Script Typicals join a configurator through a Typical Group".into());
    }
    if contains(c, typical, to) {
        return Err(format!("{typical} holds {to}: that would be a loop"));
    }
    let t = container(c, to)?;
    t.elements.push(Element::of(typical));
    Ok(t.elements.len() - 1)
}

/// Sets element `at` of `name` always generated or dependent on a formula (BLD-016).
pub fn set_element_status(c: &mut Content, name: &str, at: usize, s: Status) -> Result<(), String> {
    container(c, name)?
        .elements
        .get_mut(at)
        .ok_or("There is no such element")?
        .status = s;
    Ok(())
}

/// Allows instances of element `at` of `name` (BLD-017): Macro Typicals and Typical Groups
/// only, Script and Layout Space Typicals running once.
pub fn set_instances(c: &mut Content, name: &str, at: usize, i: Instancing) -> Result<(), String> {
    let typical = container(c, name)?
        .elements
        .get(at)
        .ok_or("There is no such element")?
        .typical
        .clone();
    let kind = find(c, &typical)?.kind;
    if i != Instancing::Off && !matches!(kind, TypicalKind::Macro | TypicalKind::Group) {
        return Err(format!("{typical} runs once: it cannot have instances"));
    }
    if i == Instancing::Max(0) {
        return Err("Allow at least one instance".into());
    }
    container(c, name)?.elements[at].instances = i;
    Ok(())
}

/// Binds variable `var` of element `at` of `name` to a fixed value or a formula, or clears
/// its binding (BLD-016).
pub fn set_element_value(
    c: &mut Content,
    name: &str,
    at: usize,
    var: &str,
    value: Option<Binding>,
) -> Result<(), String> {
    let typical = container(c, name)?
        .elements
        .get(at)
        .ok_or("There is no such element")?
        .typical
        .clone();
    if !find(c, &typical)?.variables.iter().any(|v| v.name == var) {
        return Err(format!("{typical} has no variable {var}"));
    }
    let e = &mut container(c, name)?.elements[at];
    match value {
        Some(b) => e.values.insert(var.to_string(), b),
        None => e.values.remove(var),
    };
    Ok(())
}

/// The variables element `e` leaves to its container: its typical's variables the
/// questionnaire asks (no default) that the element does not bind.
pub fn open_variables<'a>(c: &'a Content, e: &Element) -> Result<Vec<&'a Variable>, String> {
    Ok(find(c, &e.typical)?
        .variables
        .iter()
        .filter(|v| v.default.trim().is_empty() && !e.values.contains_key(&v.name))
        .collect())
}

/// The variables the questionnaire asks where element `e` is placed: its typical's variables
/// without a fixed default (a default formula only proposes a value) that the element does
/// not bind.
pub fn asked_variables<'a>(c: &'a Content, e: &Element) -> Result<Vec<&'a Variable>, String> {
    Ok(find(c, &e.typical)?
        .variables
        .iter()
        .filter(|v| v.asked() && !e.values.contains_key(&v.name))
        .collect())
}

/// Imports element `at`'s open variables into group `name` (BLD-016, BLD-022): each becomes a
/// variable of the group, the element bound to it, so the questionnaire asks it where the
/// group is placed. A variable with a default value is not imported. The names imported.
pub fn import_variables(c: &mut Content, name: &str, at: usize) -> Result<Vec<String>, String> {
    let group = find(c, name)?;
    if group.kind != TypicalKind::Group {
        return Err("Variables are imported into Typical Groups".into());
    }
    let e = group
        .elements
        .get(at)
        .ok_or("There is no such element")?
        .clone();
    let open: Vec<Variable> = open_variables(c, &e)?.into_iter().cloned().collect();
    let mut imported = Vec::new();
    let mut renamed: Vec<(String, String)> = Vec::new();
    let g = container(c, name)?;
    for v in open {
        let mut copy = v.clone();
        copy.name = std::iter::once(v.name.clone())
            .chain((1..).map(|k| format!("{}_{k}", v.name)))
            .find(|n| g.variables.iter().all(|x| &x.name != n))
            .expect("an unbounded range has a free name");
        g.elements[at]
            .values
            .insert(v.name.clone(), Binding::Variable(copy.name.clone()));
        renamed.push((v.name.clone(), copy.name.clone()));
        // Its visibility reads the variables imported with it by their names here; without
        // one of them it is always shown.
        for r in crate::bld_formula::references_of(&copy.visibility) {
            match renamed.iter().find(|(old, _)| *old == r) {
                Some((old, new)) => {
                    copy.visibility = crate::bld_formula::rename(&copy.visibility, old, new);
                }
                None => copy.visibility.clear(),
            }
        }
        imported.push(copy.name.clone());
        g.variables.push(copy);
    }
    Ok(imported)
}

/// The built-in variables of instance `index` of `count` (BLD-017).
pub fn instance_values(index: u32, count: u32) -> Vec<(&'static str, Value)> {
    vec![
        (INSTANCE_INDEX, Value::Int(i64::from(index))),
        (INSTANCE_COUNT, Value::Int(i64::from(count))),
        (INSTANCE_FIRST, Value::Bool(index == 0)),
        (INSTANCE_LAST, Value::Bool(index + 1 == count)),
        (INSTANCE_EVEN, Value::Bool(index.is_multiple_of(2))),
        (INSTANCE_ODD, Value::Bool(!index.is_multiple_of(2))),
    ]
}

/// What the questionnaire asks for one element of a configurator.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked<'a> {
    pub element: String,
    pub instances: Instancing,
    pub variables: Vec<&'a Variable>,
    /// The instantiable elements inside it.
    pub nested: Vec<Asked<'a>>,
}

fn asked_of<'a>(c: &'a Content, e: &Element, depth: usize) -> Result<Asked<'a>, String> {
    if depth > 64 {
        return Err(format!("{}: the groups nest too deep", e.typical));
    }
    Ok(Asked {
        element: e.typical.clone(),
        instances: e.instances,
        variables: asked_variables(c, e)?,
        nested: crate::bld_plan::nested_elements(c, find(c, &e.typical)?)?
            .into_iter()
            .map(|(_, ne)| asked_of(c, ne, depth + 1))
            .collect::<Result<_, _>>()?,
    })
}

/// The variables the questionnaire asks for configurator `name` (BLD-018, BLD-022): per
/// element, its asked variables (a group's are its own, imported or created).
pub fn asked<'a>(c: &'a Content, name: &str) -> Result<Vec<Asked<'a>>, String> {
    let conf = find(c, name)?;
    if conf.kind != TypicalKind::Configurator {
        return Err(format!("{name} is no configurator"));
    }
    conf.elements.iter().map(|e| asked_of(c, e, 0)).collect()
}

fn escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn comment(v: &Variable) -> String {
    let mut c = format!("{}, {}", v.name, v.ty.label());
    if !v.selection.is_empty() {
        c.push_str(&format!(": {}", v.selection.join(" | ")));
    }
    // A comment cannot hold "--".
    format!("<!-- {} -->", c.replace("--", "- -"))
}

/// The configuration template of configurator `name`'s elements `picked` (all when empty)
/// (BLD-018): every variable the questionnaire asks as an empty entry with a comment naming
/// its type and selection values, instantiable elements as an instance block, in the XML of
/// BLD-027.
pub fn template(c: &Content, name: &str, picked: &[String]) -> Result<String, String> {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Configuration typical=\"{}\">\n",
        escape(name)
    );
    let entries = |vars: &[&Variable], indent: &str| -> String {
        vars.iter()
            .map(|v| {
                format!(
                    "{indent}{}\n{indent}<ConfigurationVariable name=\"{}\"></ConfigurationVariable>\n",
                    comment(v),
                    escape(&v.name)
                )
            })
            .collect()
    };
    let asked = asked(c, name)?;
    let plain: Vec<&Variable> = asked
        .iter()
        .filter(|a| a.instances == Instancing::Off)
        .filter(|a| picked.is_empty() || picked.contains(&a.element))
        .flat_map(|a| a.variables.iter().copied())
        .collect();
    out.push_str("  <ConfigurationVariables>\n");
    out.push_str(&entries(&plain, "    "));
    out.push_str("  </ConfigurationVariables>\n");
    fn block(a: &Asked<'_>, entries: &dyn Fn(&[&Variable], &str) -> String, pad: &str) -> String {
        let mut out = format!(
            "{pad}<TypicalInstance name=\"{}\">\n{pad}  <Instance>\n{pad}    <ConfigurationVariables>\n",
            escape(&a.element)
        );
        out.push_str(&entries(&a.variables, &format!("{pad}      ")));
        out.push_str(&format!("{pad}    </ConfigurationVariables>\n"));
        for n in &a.nested {
            out.push_str(&block(n, entries, &format!("{pad}    ")));
        }
        out.push_str(&format!("{pad}  </Instance>\n{pad}</TypicalInstance>\n"));
        out
    }
    for a in &asked {
        if !picked.is_empty() && !picked.contains(&a.element) {
            continue;
        }
        if a.instances != Instancing::Off {
            out.push_str(&block(a, &entries, "  "));
        } else {
            for n in &a.nested {
                out.push_str(&block(n, &entries, "  "));
            }
        }
    }
    out.push_str("</Configuration>\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld::{delete_rows, duplicate_rows, move_rows};
    use crate::bld_formula as f;
    use crate::bld_rules::{Position, place};
    use crate::bld_typicals::create;
    use crate::bld_vars::{self as vars, VarType};

    fn var(t: &mut Typical, name: &str, ty: VarType, selection: &[&str]) {
        vars::create(&mut t.variables, name).unwrap();
        let v = t.variables.last_mut().unwrap();
        v.ty = ty;
        v.selection = selection.iter().map(|s| (*s).to_string()).collect();
    }

    fn get<'a>(c: &'a mut Content, n: &str) -> &'a mut Typical {
        c.typicals.iter_mut().find(|t| t.name == n).unwrap()
    }

    /// The PLC rack of BLD-017: an interface module always generated, a module typical whose
    /// supply, input and output macros depend on its module type, up to 7 module instances.
    fn rack() -> Content {
        let mut c = Content::default();
        create(&mut c, TypicalKind::Macro, "Interface").unwrap();
        create(&mut c, TypicalKind::Macro, "Module").unwrap();
        create(&mut c, TypicalKind::Group, "Rack").unwrap();
        create(&mut c, TypicalKind::Configurator, "PLC").unwrap();
        var(
            get(&mut c, "Module"),
            "sModuleType",
            VarType::Text,
            &["Supply", "DI", "DO"],
        );
        var(get(&mut c, "Module"), "iSlot", VarType::Integer, &[]);
        add_element(&mut c, "Rack", "Interface").unwrap();
        let m = add_element(&mut c, "Rack", "Module").unwrap();
        set_instances(&mut c, "Rack", m, Instancing::Max(7)).unwrap();
        set_element_value(
            &mut c,
            "Rack",
            m,
            "iSlot",
            Some(Binding::Formula(format!("={}", f::INSTANCE_INDEX))),
        )
        .unwrap();
        add_element(&mut c, "PLC", "Rack").unwrap();
        c
    }

    #[test]
    fn instances_carry_their_index_and_count() {
        // BLD-017 AC: three instances give index 0, 1, 2 and count 3.
        let got: Vec<(i64, i64, bool, bool)> = (0..3)
            .map(|k| {
                let v = instance_values(k, 3);
                let get = |n: &str| v.iter().find(|(k, _)| *k == n).unwrap().1.clone();
                let int = |x: Value| match x {
                    Value::Int(i) => i,
                    _ => panic!(),
                };
                (
                    int(get(INSTANCE_INDEX)),
                    int(get(INSTANCE_COUNT)),
                    get(INSTANCE_FIRST) == Value::Bool(true),
                    get(INSTANCE_LAST) == Value::Bool(true),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (0, 3, true, false),
                (1, 3, false, false),
                (2, 3, false, true)
            ]
        );
        // The PLC rack: the slot bound to the instance index puts instance 4 at X = 120.
        let c = rack();
        let group = c.typicals.iter().find(|t| t.name == "Rack").unwrap();
        let Some(Binding::Formula(slot)) = group.elements[1].values.get("iSlot") else {
            panic!()
        };
        let inst = instance_values(4, 7);
        let lookup = |n: &str| inst.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone());
        let slot_value = f::evaluate(slot, &lookup).unwrap();
        let x = Position::Absolute {
            x: "=60 + (iSlot * 15)".into(),
            y: "0".into(),
        };
        let with_slot = |n: &str| (n == "iSlot").then(|| slot_value.clone());
        let fp = crate::bld_rules::Footprint {
            at: seized_geom::Point::new(0.0, 0.0),
            bounds: seized_geom::Rect::from_corners(
                seized_geom::Point::new(0.0, 0.0),
                seized_geom::Point::new(10.0, 10.0),
            ),
        };
        let at = x.resolve(&with_slot).unwrap();
        assert_eq!(place(&[(at, fp)]).unwrap()[0].at.x, 120.0);
        // Script and Layout Space Typicals run once.
        let mut c = rack();
        create(&mut c, TypicalKind::Script, "Finish").unwrap();
        let k = add_element(&mut c, "Rack", "Finish").unwrap();
        assert!(set_instances(&mut c, "Rack", k, Instancing::Unlimited).is_err());
    }

    #[test]
    fn imported_variables_reach_the_questionnaire() {
        // BLD-022 AC: Var01 and Var02 generated and imported appear with their selection values.
        let mut c = Content::default();
        create(&mut c, TypicalKind::Macro, "Motor").unwrap();
        create(&mut c, TypicalKind::Group, "Drives").unwrap();
        create(&mut c, TypicalKind::Configurator, "Line").unwrap();
        var(
            get(&mut c, "Motor"),
            "Var01",
            VarType::Text,
            &["1.5", "7.5"],
        );
        var(get(&mut c, "Motor"), "Var02", VarType::Text, &["S", "L"]);
        var(get(&mut c, "Motor"), "Fixed", VarType::Integer, &[]);
        get(&mut c, "Motor").variables[2].default = "24".into();
        let e = add_element(&mut c, "Drives", "Motor").unwrap();
        add_element(&mut c, "Line", "Drives").unwrap();
        // Not imported yet: the group asks nothing.
        assert!(asked(&c, "Line").unwrap()[0].variables.is_empty());
        let imported = import_variables(&mut c, "Drives", e).unwrap();
        assert_eq!(
            imported,
            ["Var01", "Var02"],
            "a variable with a default is not imported"
        );
        let a = asked(&c, "Line").unwrap();
        let names: Vec<&str> = a[0].variables.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Var01", "Var02"]);
        assert_eq!(a[0].variables[0].selection, ["1.5", "7.5"]);
        // Importing again finds nothing open.
        assert!(import_variables(&mut c, "Drives", e).unwrap().is_empty());
        // A Macro Typical placed directly in the configurator needs no import.
        add_element(&mut c, "Line", "Motor").unwrap();
        assert_eq!(asked(&c, "Line").unwrap()[1].variables.len(), 2);
    }

    #[test]
    fn configurators_and_groups_hold_what_they_may() {
        // BLD-016, BLD-018.
        let mut c = rack();
        create(&mut c, TypicalKind::Script, "Finish").unwrap();
        assert!(
            add_element(&mut c, "PLC", "Finish").is_err(),
            "scripts only through a group"
        );
        assert!(
            add_element(&mut c, "Rack", "PLC").is_err(),
            "configurators are no elements"
        );
        create(&mut c, TypicalKind::Group, "Outer").unwrap();
        add_element(&mut c, "Outer", "Rack").unwrap();
        assert!(add_element(&mut c, "Rack", "Outer").is_err(), "a loop");
        assert!(add_element(&mut c, "Rack", "Rack").is_err());
        duplicate_rows(&mut container(&mut c, "Rack").unwrap().elements, &[0]);
        move_rows(&mut container(&mut c, "Rack").unwrap().elements, &[2], 1).unwrap();
        let rack = c.typicals.iter().find(|t| t.name == "Rack").unwrap();
        let names: Vec<&str> = rack.elements.iter().map(|e| e.typical.as_str()).collect();
        assert_eq!(names, ["Interface", "Interface", "Module"]);
        delete_rows(&mut container(&mut c, "Rack").unwrap().elements, &[0]);
        set_element_status(&mut c, "Rack", 0, Status::Dependent("=bWith".into())).unwrap();
        assert!(set_element_value(&mut c, "Rack", 1, "nope", None).is_err());
    }

    #[test]
    fn the_template_names_every_asked_variable_with_its_type() {
        // BLD-018 AC: a boolean variable's entry comments its type.
        let mut c = rack();
        create(&mut c, TypicalKind::Macro, "Lamp").unwrap();
        var(get(&mut c, "Lamp"), "bWithLamp", VarType::Boolean, &[]);
        add_element(&mut c, "PLC", "Lamp").unwrap();
        let m = c.typicals.iter().position(|t| t.name == "Rack").unwrap();
        let module = c.typicals[m]
            .elements
            .iter()
            .position(|e| e.typical == "Module")
            .unwrap();
        import_variables(&mut c, "Rack", module).unwrap();
        // The group is instantiable in the configurator.
        let k = c
            .typicals
            .iter()
            .find(|t| t.name == "PLC")
            .unwrap()
            .elements
            .iter()
            .position(|e| e.typical == "Rack")
            .unwrap();
        set_instances(&mut c, "PLC", k, Instancing::Unlimited).unwrap();
        let x = template(&c, "PLC", &[]).unwrap();
        assert!(x.contains("<Configuration typical=\"PLC\">"), "{x}");
        assert!(x.contains("<!-- bWithLamp, boolean -->"), "{x}");
        assert!(x.contains("<ConfigurationVariable name=\"bWithLamp\"></ConfigurationVariable>"));
        assert!(x.contains("<TypicalInstance name=\"Rack\">"), "{x}");
        assert!(
            x.contains("<!-- sModuleType, text: Supply | DI | DO -->"),
            "{x}"
        );
        assert!(!x.contains("iSlot"), "bound by the group: not asked");
        let only = template(&c, "PLC", &["Lamp".into()]).unwrap();
        assert!(!only.contains("TypicalInstance"));
    }
}
