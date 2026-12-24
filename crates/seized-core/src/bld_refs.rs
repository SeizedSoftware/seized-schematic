//! Where a configuration variable of the project generator is read, and what follows when it is
//! renamed (spec BLD-019, BLD-020, BLD-022): in the rules of its own typical and in the
//! elements of the groups and configurators holding that typical.

use crate::bld::{Content, Typical};
use crate::bld_formula as f;
use crate::bld_rules::{Binding, Position, Status, Structure};
use crate::bld_vars;

/// What of a typical reads a variable. Positions count from 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Another variable's default or visibility.
    Variable(String),
    Macro(usize),
    Element(usize),
    Layout,
    /// The script's status or a parameter.
    Script,
}

/// One use of a variable: typical `typical` reads it at `place`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub typical: String,
    pub place: Place,
}

fn status<'a>(s: &'a mut Status, out: &mut Vec<&'a mut String>) {
    if let Status::Dependent(t) = s {
        out.push(t);
    }
}

/// A binding reads a variable by its bare name or in a formula.
fn binding<'a>(b: &'a mut Binding, out: &mut Vec<&'a mut String>) {
    match b {
        Binding::Variable(n) | Binding::Formula(n) => out.push(n),
        Binding::Fixed(_) => {}
    }
}

fn when_formula<'a>(t: &'a mut String, out: &mut Vec<&'a mut String>) {
    if f::is_formula(t) {
        out.push(t);
    }
}

/// Every rule text of `t` that reads its variables, by place. The texts are formulas or bare
/// variable names.
fn rules(t: &mut Typical) -> Vec<(Place, Vec<&mut String>)> {
    let mut out = Vec::new();
    for v in &mut t.variables {
        let mut r = vec![&mut v.visibility];
        when_formula(&mut v.default, &mut r);
        out.push((Place::Variable(v.name.clone()), r));
    }
    for (k, m) in t.macros.iter_mut().enumerate() {
        let mut r = Vec::new();
        status(&mut m.status, &mut r);
        match &mut m.position {
            Position::FromMacro => {}
            Position::Absolute { x, y } => {
                when_formula(x, &mut r);
                when_formula(y, &mut r);
            }
            Position::Sequential { spacing, .. } => when_formula(spacing, &mut r),
        }
        if let Structure::Values(values) = &mut m.structure {
            for v in values.values_mut() {
                when_formula(v, &mut r);
            }
        }
        when_formula(&mut m.ladder, &mut r);
        for b in m.bindings.values_mut() {
            binding(b, &mut r);
        }
        out.push((Place::Macro(k), r));
    }
    for (k, e) in t.elements.iter_mut().enumerate() {
        let mut r = Vec::new();
        status(&mut e.status, &mut r);
        for b in e.values.values_mut() {
            binding(b, &mut r);
        }
        out.push((Place::Element(k), r));
    }
    if let Some(l) = &mut t.layout {
        let mut r = Vec::new();
        status(&mut l.status, &mut r);
        for x in [
            &mut l.name,
            &mut l.description,
            &mut l.x_offset,
            &mut l.y_offset,
            &mut l.spacing,
        ] {
            when_formula(x, &mut r);
        }
        out.push((Place::Layout, r));
    }
    if let Some(s) = &mut t.script {
        let mut r = Vec::new();
        status(&mut s.status, &mut r);
        for p in &mut s.parameters {
            binding(&mut p.value, &mut r);
        }
        out.push((Place::Script, r));
    }
    out
}

fn reads(text: &str, name: &str) -> bool {
    f::rename(text, name, "") != text
}

/// Where variable `name` of typical `typical` is read: in the typical's own rules, and as a
/// value given by the elements that hold the typical.
pub fn usage(c: &Content, typical: &str, name: &str) -> Vec<Use> {
    let mut out = Vec::new();
    for t in &c.typicals {
        let mut add = |place| {
            let u = Use {
                typical: t.name.clone(),
                place,
            };
            if !out.contains(&u) {
                out.push(u);
            }
        };
        if t.name == typical {
            for (place, texts) in rules(&mut t.clone()) {
                if texts.iter().any(|x| reads(x, name)) {
                    add(place);
                }
            }
        }
        for (k, e) in t.elements.iter().enumerate() {
            if e.typical == typical && e.values.contains_key(name) {
                add(Place::Element(k));
            }
        }
    }
    out
}

/// Renames variable `old` of typical `typical` to `new`: in every rule that reads it and in
/// the elements that give it a value.
pub fn rename_variable(c: &mut Content, typical: &str, old: &str, new: &str) -> Result<(), String> {
    let new = new.trim();
    if new == old {
        return Ok(());
    }
    bld_vars::valid_name(new)?;
    let t = c
        .typicals
        .iter_mut()
        .find(|t| t.name == typical)
        .ok_or_else(|| format!("There is no {typical}"))?;
    if t.variables.iter().any(|v| v.name == new) {
        return Err(format!("There is a variable {new} already"));
    }
    let v = t
        .variables
        .iter_mut()
        .find(|v| v.name == old)
        .ok_or_else(|| format!("{typical} has no variable {old}"))?;
    v.name = new.to_string();
    for (_, texts) in rules(t) {
        for x in texts {
            *x = f::rename(x, old, new);
        }
    }
    for e in c.typicals.iter_mut().flat_map(|t| &mut t.elements) {
        if e.typical == typical
            && let Some(b) = e.values.remove(old)
        {
            e.values.insert(new.to_string(), b);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld::TypicalKind;
    use crate::bld_typicals::{MacroElement, MacroKind, MacroRef, create};

    #[test]
    fn a_variable_is_found_and_renamed_across_its_containers() {
        let mut c = Content::default();
        create(&mut c, TypicalKind::Macro, "Feeder").unwrap();
        create(&mut c, TypicalKind::Group, "Drive").unwrap();
        let t = &mut c.typicals[0];
        for n in ["Motor", "Label", "Free"] {
            bld_vars::create(&mut t.variables, n).unwrap();
        }
        t.variables[1].default = "=Motor + '1'".into();
        t.variables[2].visibility = "Motor".into();
        let mut m = MacroElement::new(MacroRef {
            file: "k.sschwm".into(),
            kind: MacroKind::Window,
            variant: 'A',
            placeholders: Vec::new(),
        });
        m.bindings
            .insert("Tag".into(), Binding::Variable("Motor".into()));
        m.status = Status::Dependent("='Motor' == Label".into());
        t.macros.push(m);
        crate::bld_groups::add_element(&mut c, "Drive", "Feeder").unwrap();
        crate::bld_groups::import_variables(&mut c, "Drive", 0).unwrap();
        let of = |c: &Content, t: &str, v: &str| -> Vec<(String, Place)> {
            usage(c, t, v)
                .into_iter()
                .map(|u| (u.typical, u.place))
                .collect()
        };
        let used = of(&c, "Feeder", "Motor");
        assert_eq!(
            used,
            [
                ("Feeder".into(), Place::Variable("Label".into())),
                ("Feeder".into(), Place::Variable("Free".into())),
                ("Feeder".into(), Place::Macro(0)),
                ("Drive".into(), Place::Element(0)),
            ]
        );
        // The group's own variable of the same name is another one.
        assert_eq!(
            of(&c, "Drive", "Motor"),
            [
                ("Drive".into(), Place::Variable("Free".into())),
                ("Drive".into(), Place::Element(0)),
            ]
        );
        rename_variable(&mut c, "Feeder", "Motor", "Drive").unwrap();
        assert!(rename_variable(&mut c, "Feeder", "Drive", "Free").is_err());
        assert!(rename_variable(&mut c, "Feeder", "Drive", "if").is_err());
        assert_eq!(of(&c, "Feeder", "Drive"), used);
        let t = &c.typicals[0];
        assert_eq!(t.variables[1].default, "=Drive + '1'");
        assert_eq!(
            t.macros[0].status,
            Status::Dependent("='Motor' == Label".into())
        );
        assert_eq!(
            c.typicals[1].elements[0].values["Drive"],
            Binding::Variable("Motor".into())
        );
    }
}
