//! Configuration exchange (T12.7; spec BLD-026, BLD-027): a configuration as the exchange
//! files hold it, independent of XML or XLSX, read into and written from the questionnaire's
//! answers ([`Configuration`]).

use crate::bld::Content;
use crate::bld_formula::Value;
use crate::bld_plan::{Configuration, InstanceAnswer, Spot};
use crate::bld_typicals::{Element, Instancing};
use crate::bld_vars::Variable;

/// The instances of each instantiable element, by the element's name.
pub type Instances = Vec<(String, Vec<Block>)>;

/// Labelled values: variable (or `display {name}`) and value, as the file has them.
pub type Entries = Vec<(String, String)>;

/// A configuration in an exchange file: the configurator it names (headless generation reads
/// it, a manual import ignores it), the values of the elements that are not instantiated, and
/// per instantiable element its instances' values. Names may carry a display name as
/// `display {name}` (BLD-026).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exchange {
    pub configurator: String,
    pub values: Entries,
    /// Instantiable element → its instances.
    pub instances: Instances,
}

/// One instance in an exchange file: its values and the instances of the instantiable
/// elements inside it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block {
    pub values: Entries,
    pub instances: Instances,
}

/// The names of every instantiable element of configurator `name`, at any level: what the
/// rows of a worksheet can start a block with.
pub fn instantiable(c: &Content, name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut todo = vec![name.to_string()];
    let mut seen: Vec<String> = Vec::new();
    while let Some(n) = todo.pop() {
        if seen.contains(&n) {
            continue;
        }
        if let Some(t) = c.typicals.iter().find(|t| t.name == n) {
            for e in &t.elements {
                if e.instances != Instancing::Off && !out.contains(&e.typical) {
                    out.push(e.typical.clone());
                }
                todo.push(e.typical.clone());
            }
        }
        seen.push(n);
    }
    out
}

/// The internal name in a label: `display {name}` gives `name`, a plain label itself.
pub fn internal_name(label: &str) -> &str {
    let t = label.trim();
    match (t.rfind('{'), t.ends_with('}')) {
        (Some(open), true) => t[open + 1..t.len() - 1].trim(),
        _ => t,
    }
}

/// The label of `name` with display name `display` (none or empty: the name alone).
fn labelled(name: &str, display: Option<&String>) -> String {
    match display
        .map(|d| d.trim())
        .filter(|d| !d.is_empty() && *d != name)
    {
        Some(d) => format!("{d} {{{name}}}"),
        None => name.to_string(),
    }
}

fn text_of(v: &Value) -> String {
    match v {
        Value::Text(t) => t.clone(),
        other => other.to_string(),
    }
}

/// Reads `x` into `cfg` (BLD-026, BLD-027): a value goes to every element not instantiated
/// that asks the variable, an instance block gives its element as many instances as it holds
/// (kept ones keep their other values). Values not in the file stay. Every mismatch (an
/// unknown element or variable, a wrong type, a value outside the selection) is reported and
/// the rest is imported.
pub fn import(c: &Content, cfg: &mut Configuration, x: &Exchange) -> Result<Vec<String>, String> {
    let conf = c
        .typicals
        .iter()
        .find(|t| t.name == cfg.configurator)
        .ok_or_else(|| format!("There is no {}", cfg.configurator))?;
    let mut errors = Vec::new();
    for (label, value) in &x.values {
        let name = internal_name(label);
        let mut found = false;
        for (k, e) in conf.elements.iter().enumerate() {
            if e.instances != Instancing::Off {
                continue;
            }
            let asks = crate::bld_groups::asked_variables(c, e)?
                .iter()
                .any(|v| v.name == name);
            if !asks {
                continue;
            }
            found = true;
            if let Err(err) = cfg.set_value(c, &Spot::of(k, 0), name, value) {
                errors.push(format!("{name}: {err}"));
            }
        }
        if !found {
            errors.push(format!("No element asks {name}"));
        }
    }
    // The configurator's instantiable elements, and those inside its other elements: these
    // with the spot of the outer element and the path within it.
    type Inside = Option<(Spot, String)>;
    let mut places: Vec<(Inside, usize, &Element)> = Vec::new();
    for (k, e) in conf.elements.iter().enumerate() {
        if e.instances != Instancing::Off {
            places.push((None, k, e));
        } else if let Some(t) = c.typicals.iter().find(|t| t.name == e.typical) {
            for (path, ne) in crate::bld_plan::nested_elements(c, t)? {
                places.push((Some((Spot::of(k, 0), path)), k, ne));
            }
        }
    }
    for (label, instances) in &x.instances {
        let name = internal_name(label);
        // Several elements of one typical are told apart by their order.
        let Some(at) = places.iter().position(|(_, _, e)| e.typical == name) else {
            errors.push(format!(
                "{name} is no instantiable element of {}",
                conf.name
            ));
            continue;
        };
        let (inside, k, _) = places.remove(at);
        let count = instances.len().max(1);
        let made = match &inside {
            None => cfg.set_instances(c, k, count),
            Some((spot, path)) => cfg.set_nested(c, spot, path, count),
        };
        if let Err(err) = made {
            errors.push(format!("{name}: {err}"));
            continue;
        }
        for (i, block) in instances.iter().enumerate() {
            let spot = match &inside {
                None => Spot::of(k, i),
                Some((spot, path)) => spot.inside(path, i),
            };
            let at = format!("{name} {}", i + 1);
            import_block(c, cfg, &spot, name, block, &at, &mut errors)?;
        }
    }
    Ok(errors)
}

/// Reads `block` into instance `spot` of an element `typical`; `at` names it in the errors.
fn import_block(
    c: &Content,
    cfg: &mut Configuration,
    spot: &Spot,
    typical: &str,
    block: &Block,
    at: &str,
    errors: &mut Vec<String>,
) -> Result<(), String> {
    for (var, value) in &block.values {
        let var = internal_name(var);
        if let Err(err) = cfg.set_value(c, spot, var, value) {
            errors.push(format!("{at}: {var}: {err}"));
        }
    }
    let inside = match c.typicals.iter().find(|t| t.name == typical) {
        Some(t) => crate::bld_plan::nested_elements(c, t)?,
        None => Vec::new(),
    };
    let mut taken: Vec<&str> = Vec::new();
    for (label, instances) in &block.instances {
        let name = internal_name(label);
        // Several elements of one typical are told apart by their order.
        let Some((path, _)) = inside
            .iter()
            .find(|(p, e)| e.typical == name && !taken.contains(&p.as_str()))
        else {
            errors.push(format!("{at}: {name} is no instantiable element here"));
            continue;
        };
        taken.push(path);
        if let Err(err) = cfg.set_nested(c, spot, path, instances.len().max(1)) {
            errors.push(format!("{at}: {name}: {err}"));
            continue;
        }
        for (i, b) in instances.iter().enumerate() {
            let below = format!("{at}: {name} {}", i + 1);
            import_block(c, cfg, &spot.inside(path, i), name, b, &below, errors)?;
        }
    }
    Ok(())
}

fn row(v: &Variable, values: &crate::bld_vars::Values, lang: &str) -> (String, String) {
    (
        labelled(&v.name, v.display.get(lang)),
        values.get(&v.name).map(text_of).unwrap_or_default(),
    )
}

/// The instances of the instantiable elements nested in instance `a` of element `e`.
fn export_nested(
    c: &Content,
    e: &Element,
    a: &InstanceAnswer,
    lang: &str,
) -> Result<Instances, String> {
    let one = [InstanceAnswer::default()];
    let mut instances = Vec::new();
    if let Some(t) = c.typicals.iter().find(|t| t.name == e.typical) {
        for (path, ne) in crate::bld_plan::nested_elements(c, t)? {
            let below = match a.nested.get(&path) {
                Some(n) if !n.is_empty() => n.as_slice(),
                _ => &one,
            };
            let blocks = below.iter().map(|i| export_block(c, ne, i, lang));
            instances.push((ne.typical.clone(), blocks.collect::<Result<_, _>>()?));
        }
    }
    Ok(instances)
}

/// Instance `a` of element `e` with what is nested in it.
fn export_block(c: &Content, e: &Element, a: &InstanceAnswer, lang: &str) -> Result<Block, String> {
    Ok(Block {
        values: crate::bld_groups::asked_variables(c, e)?
            .into_iter()
            .map(|v| row(v, &a.values, lang))
            .collect(),
        instances: export_nested(c, e, a, lang)?,
    })
}

/// `cfg` as an exchange file holds it (BLD-026, BLD-027): every variable asked with its value
/// (empty when unanswered), labelled with its display name in `lang` when it has one.
pub fn export(c: &Content, cfg: &Configuration, lang: &str) -> Result<Exchange, String> {
    let conf = c
        .typicals
        .iter()
        .find(|t| t.name == cfg.configurator)
        .ok_or_else(|| format!("There is no {}", cfg.configurator))?;
    let mut x = Exchange {
        configurator: conf.name.clone(),
        ..Exchange::default()
    };
    for (e, a) in conf.elements.iter().zip(&cfg.elements) {
        if e.instances == Instancing::Off {
            for v in crate::bld_groups::asked_variables(c, e)? {
                if !x.values.iter().any(|(l, _)| internal_name(l) == v.name) {
                    x.values.push(row(v, &a.instances[0].values, lang));
                }
            }
            x.instances
                .extend(export_nested(c, e, &a.instances[0], lang)?);
        } else {
            let blocks = a.instances.iter().map(|i| export_block(c, e, i, lang));
            x.instances
                .push((e.typical.clone(), blocks.collect::<Result<_, _>>()?));
        }
    }
    Ok(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld::TypicalKind;
    use crate::bld_groups::{add_element, set_instances};
    use crate::bld_typicals::create;
    use crate::bld_vars::VarType;
    use std::collections::BTreeMap;

    fn var(name: &str, ty: VarType, selection: &[&str]) -> Variable {
        Variable {
            name: name.into(),
            display: BTreeMap::from([("de".into(), format!("{name} DE"))]),
            ty,
            mandatory: false,
            selection: selection.iter().map(|s| s.to_string()).collect(),
            visibility: String::new(),
            default: String::new(),
            macro_variable: None,
        }
    }

    /// Configurator Line: a supply asking Voltage (230 or 400), and Motor instantiable
    /// asking Name and Power (an integer).
    fn line() -> Content {
        let mut c = Content::default();
        create(&mut c, TypicalKind::Macro, "Supply").unwrap();
        create(&mut c, TypicalKind::Macro, "Motor").unwrap();
        create(&mut c, TypicalKind::Configurator, "Line").unwrap();
        c.typicals[0].variables = vec![var("Voltage", VarType::Text, &["230", "400"])];
        c.typicals[1].variables = vec![
            var("Name", VarType::Text, &[]),
            var("Power", VarType::Integer, &[]),
        ];
        add_element(&mut c, "Line", "Supply").unwrap();
        add_element(&mut c, "Line", "Motor").unwrap();
        set_instances(&mut c, "Line", 1, Instancing::Unlimited).unwrap();
        c
    }

    fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    fn block(p: &[(&str, &str)]) -> Block {
        Block {
            values: pairs(p),
            instances: Vec::new(),
        }
    }

    #[test]
    fn a_two_instance_block_creates_two_instances() {
        // BLD-027 AC.
        let c = line();
        let mut cfg = Configuration::new(&c, "Line").unwrap();
        let x = Exchange {
            configurator: "Line".into(),
            values: pairs(&[("Voltage DE {Voltage}", "400")]),
            instances: vec![(
                "Motor".into(),
                vec![
                    block(&[("Name", "M1"), ("Power", "4")]),
                    block(&[("Name", "M2"), ("Power", "7")]),
                ],
            )],
        };
        assert!(import(&c, &mut cfg, &x).unwrap().is_empty());
        let m = &cfg.elements[1].instances;
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].values["Name"], Value::Text("M2".into()));
        assert_eq!(m[1].values["Power"], Value::Int(7));
        assert_eq!(
            cfg.elements[0].instances[0].values["Voltage"],
            Value::Text("400".into())
        );
        // Exported with display names, and read back alike.
        let out = export(&c, &cfg, "de").unwrap();
        assert_eq!(out.values, pairs(&[("Voltage DE {Voltage}", "400")]));
        assert_eq!(
            out.instances[0].1[0],
            block(&[("Name DE {Name}", "M1"), ("Power DE {Power}", "4")])
        );
        let mut again = Configuration::new(&c, "Line").unwrap();
        assert!(import(&c, &mut again, &out).unwrap().is_empty());
        assert_eq!(again, cfg);
    }

    #[test]
    fn mismatches_are_reported_while_the_rest_imports() {
        // BLD-026 AC: a value outside the selection is reported, the others import; values
        // not in the file stay.
        let c = line();
        let mut cfg = Configuration::new(&c, "Line").unwrap();
        cfg.set_value(&c, &Spot::of(1, 0), "Power", "3").unwrap();
        let x = Exchange {
            configurator: String::new(),
            values: pairs(&[("Voltage", "110"), ("Colour", "red")]),
            instances: vec![
                ("Motor".into(), vec![block(&[("Name", "M1")])]),
                ("Pump".into(), vec![]),
            ],
        };
        let errors = import(&c, &mut cfg, &x).unwrap();
        assert_eq!(errors.len(), 3, "{errors:?}");
        assert!(errors[0].contains("110"));
        assert!(errors[1].contains("Colour"));
        assert!(errors[2].contains("Pump"));
        let m = &cfg.elements[1].instances[0].values;
        assert_eq!(m["Name"], Value::Text("M1".into()));
        assert_eq!(m["Power"], Value::Int(3), "kept");
        assert!(cfg.elements[0].instances[0].values.is_empty());
        assert_eq!(internal_name("plain"), "plain");
    }

    #[test]
    fn instances_inside_instances_go_through_a_file() {
        // BLD-017's rack: a group with up to seven modules, itself instantiated.
        let mut c = line();
        create(&mut c, TypicalKind::Group, "Rack").unwrap();
        add_element(&mut c, "Rack", "Motor").unwrap();
        set_instances(&mut c, "Rack", 0, Instancing::Max(7)).unwrap();
        create(&mut c, TypicalKind::Configurator, "PLC").unwrap();
        add_element(&mut c, "PLC", "Rack").unwrap();
        add_element(&mut c, "PLC", "Rack").unwrap();
        set_instances(&mut c, "PLC", 1, Instancing::Unlimited).unwrap();
        assert_eq!(instantiable(&c, "PLC"), ["Rack", "Motor"]);
        let mut cfg = Configuration::new(&c, "PLC").unwrap();
        // The first rack stands once, its motors three times; of the second there are two.
        cfg.set_nested(&c, &Spot::of(0, 0), "0", 3).unwrap();
        assert!(cfg.set_nested(&c, &Spot::of(0, 0), "0", 8).is_err());
        assert!(cfg.set_nested(&c, &Spot::of(0, 0), "1", 2).is_err());
        cfg.set_instances(&c, 1, 2).unwrap();
        let at = Spot::of(0, 0).inside("0", 2);
        cfg.set_value(&c, &at, "Name", "M3").unwrap();
        let at = Spot::of(1, 1).inside("0", 0);
        cfg.set_value(&c, &at, "Power", "5").unwrap();
        assert!(cfg.set_value(&c, &at, "Power", "much").is_err());
        let x = export(&c, &cfg, "en").unwrap();
        assert_eq!(x.instances[0].0, "Motor");
        assert_eq!(x.instances[1].1[1].instances[0].0, "Motor");
        let mut again = Configuration::new(&c, "PLC").unwrap();
        assert_eq!(import(&c, &mut again, &x).unwrap(), Vec::<String>::new());
        assert_eq!(export(&c, &again, "en").unwrap(), x);
        let p = crate::bld_plan::plan(&c, &again, false);
        assert!(p.is_ok(), "{p:?}");
    }
}
