//! Configuration exchange (T12.7; spec BLD-026, BLD-027): a configuration as the exchange
//! files hold it, independent of XML or XLSX, read into and written from the questionnaire's
//! answers ([`Configuration`]).

use crate::bld::Content;
use crate::bld_formula::Value;
use crate::bld_plan::Configuration;
use crate::bld_typicals::Instancing;
use crate::bld_vars::Variable;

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
    /// Element → its instances' entries.
    pub instances: Vec<(String, Vec<Entries>)>,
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
            if let Err(err) = cfg.set_value(c, k, 0, name, value) {
                errors.push(format!("{name}: {err}"));
            }
        }
        if !found {
            errors.push(format!("No element asks {name}"));
        }
    }
    for (label, instances) in &x.instances {
        let name = internal_name(label);
        let Some(k) = conf
            .elements
            .iter()
            .position(|e| e.typical == name && e.instances != Instancing::Off)
        else {
            errors.push(format!(
                "{name} is no instantiable element of {}",
                conf.name
            ));
            continue;
        };
        if let Err(err) = cfg.set_instances(c, k, instances.len().max(1)) {
            errors.push(format!("{name}: {err}"));
            continue;
        }
        for (i, values) in instances.iter().enumerate() {
            for (var, value) in values {
                let var = internal_name(var);
                if let Err(err) = cfg.set_value(c, k, i, var, value) {
                    errors.push(format!("{name} {}: {var}: {err}", i + 1));
                }
            }
        }
    }
    Ok(errors)
}

/// `cfg` as an exchange file holds it (BLD-026, BLD-027): every variable asked with its value
/// (empty when unanswered), labelled with its display name in `lang` when it has one.
pub fn export(c: &Content, cfg: &Configuration, lang: &str) -> Result<Exchange, String> {
    let conf = c
        .typicals
        .iter()
        .find(|t| t.name == cfg.configurator)
        .ok_or_else(|| format!("There is no {}", cfg.configurator))?;
    let row = |v: &Variable, values: &crate::bld_vars::Values| {
        (
            labelled(&v.name, v.display.get(lang)),
            values.get(&v.name).map(text_of).unwrap_or_default(),
        )
    };
    let mut x = Exchange {
        configurator: conf.name.clone(),
        ..Exchange::default()
    };
    for (e, a) in conf.elements.iter().zip(&cfg.elements) {
        let vars = crate::bld_groups::asked_variables(c, e)?;
        if e.instances == Instancing::Off {
            for v in vars {
                if !x.values.iter().any(|(l, _)| internal_name(l) == v.name) {
                    x.values.push(row(v, &a.instances[0].values));
                }
            }
        } else {
            x.instances.push((
                e.typical.clone(),
                a.instances
                    .iter()
                    .map(|i| vars.iter().map(|v| row(v, &i.values)).collect())
                    .collect(),
            ));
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
                    pairs(&[("Name", "M1"), ("Power", "4")]),
                    pairs(&[("Name", "M2"), ("Power", "7")]),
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
            pairs(&[("Name DE {Name}", "M1"), ("Power DE {Power}", "4")])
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
        cfg.set_value(&c, 1, 0, "Power", "3").unwrap();
        let x = Exchange {
            configurator: String::new(),
            values: pairs(&[("Voltage", "110"), ("Colour", "red")]),
            instances: vec![
                ("Motor".into(), vec![pairs(&[("Name", "M1")])]),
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
}
