//! Configuration variables of the project generator (T12.2; spec BLD-019, BLD-021): the
//! typed rule inputs of typicals, groups and configurators, their values, the visibility
//! rules of the questionnaire and the mandatory check.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bld_formula::{self as f, BUILT_IN, ELEMENT_INDEX, Value};

/// A variable's data type (BLD-019).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VarType {
    Integer,
    Float,
    #[default]
    Text,
    Boolean,
}

impl VarType {
    pub fn label(self) -> &'static str {
        match self {
            VarType::Integer => "integer",
            VarType::Float => "floating-point",
            VarType::Text => "text",
            VarType::Boolean => "boolean",
        }
    }
}

/// A configuration variable (BLD-019).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    /// The internal name formulas and exchange files use.
    pub name: String,
    /// Display names by language.
    #[serde(default)]
    pub display: BTreeMap<String, String>,
    #[serde(default)]
    pub ty: VarType,
    #[serde(default)]
    pub mandatory: bool,
    /// The values offered; free entry when empty.
    #[serde(default)]
    pub selection: Vec<String>,
    /// When it is shown in the questionnaire: a formula over earlier variables; always when
    /// empty (BLD-021).
    #[serde(default)]
    pub visibility: String,
    /// Its default: a literal, or a formula starting with `=`; none when empty. A fixed
    /// (literal) default takes the variable out of the questionnaire (BLD-019).
    #[serde(default)]
    pub default: String,
    /// The macro variable it was generated from and stays linked to (BLD-022).
    #[serde(default)]
    pub macro_variable: Option<String>,
}

impl Variable {
    /// Whether the questionnaire asks for it: not when its default is fixed.
    pub fn asked(&self) -> bool {
        self.default.trim().is_empty() || f::is_formula(&self.default)
    }

    /// Parses `text` as a value of this variable: of its type, one of its selection values
    /// when it has any (BLD-019).
    pub fn parse(&self, text: &str) -> Result<Value, String> {
        let t = text.trim();
        if !self.selection.is_empty() && !self.selection.iter().any(|s| s == t) {
            return Err(format!(
                "{}: {t} is not one of {}",
                self.name,
                self.selection.join(", ")
            ));
        }
        match self.ty {
            VarType::Integer => t
                .parse()
                .map(Value::Int)
                .map_err(|_| format!("{}: {t} is no integer", self.name)),
            VarType::Float => t
                .replace(',', ".")
                .parse()
                .map(Value::Float)
                .map_err(|_| format!("{}: {t} is no number", self.name)),
            VarType::Boolean => match t.to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" => Ok(Value::Bool(true)),
                "false" | "0" | "no" => Ok(Value::Bool(false)),
                _ => Err(format!("{}: {t} is not true or false", self.name)),
            },
            VarType::Text => Ok(Value::Text(t.to_string())),
        }
    }
}

/// Whether `name` can name a variable: a letter or `_`, then letters, digits and `_`, and not
/// a built-in name or a keyword.
pub fn valid_name(name: &str) -> Result<(), String> {
    let mut c = name.chars();
    let ok = c.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && c.all(|c| c.is_alphanumeric() || c == '_');
    let reserved = BUILT_IN.contains(&name)
        || [
            "if", "then", "else", "endif", "and", "or", "xor", "not", "true", "false",
        ]
        .iter()
        .any(|k| k.eq_ignore_ascii_case(name));
    if !ok || reserved {
        return Err(format!("{name} cannot name a variable"));
    }
    Ok(())
}

/// Adds variable `name` at the end of `vars` (BLD-019); its index.
pub fn create(vars: &mut Vec<Variable>, name: &str) -> Result<usize, String> {
    let name = name.trim();
    valid_name(name)?;
    if vars.iter().any(|v| v.name == name) {
        return Err(format!("There is a variable {name} already"));
    }
    vars.push(Variable {
        name: name.to_string(),
        ..Variable::default()
    });
    Ok(vars.len() - 1)
}

/// Replaces variable `at` with `v` (BLD-019); its name must stay unique and valid, and its
/// visibility formula must read only earlier variables (BLD-021).
pub fn edit(vars: &mut [Variable], at: usize, v: Variable) -> Result<(), String> {
    valid_name(&v.name)?;
    if vars
        .iter()
        .enumerate()
        .any(|(k, x)| k != at && x.name == v.name)
    {
        return Err(format!("There is a variable {} already", v.name));
    }
    check_visibility(&vars[..at], &v)?;
    if !v.default.trim().is_empty() && !f::is_formula(&v.default) {
        v.parse(&v.default)?;
    }
    vars[at] = v;
    Ok(())
}

/// Moves the variables at `picked` to position `to` (from 1), keeping their order (BLD-019).
pub fn move_to(vars: &mut Vec<Variable>, picked: &[usize], to: usize) -> Result<(), String> {
    if to == 0 || to > vars.len() {
        return Err(format!("Give a position from 1 to {}", vars.len()));
    }
    let mut taken = Vec::new();
    let mut rest = Vec::new();
    for (k, v) in vars.drain(..).enumerate() {
        if picked.contains(&k) {
            taken.push(v);
        } else {
            rest.push(v);
        }
    }
    let at = (to - 1).min(rest.len());
    rest.splice(at..at, taken);
    *vars = rest;
    Ok(())
}

/// Deletes the variables at `picked` (BLD-019).
pub fn delete(vars: &mut Vec<Variable>, picked: &[usize]) {
    let mut k = 0;
    vars.retain(|_| {
        let keep = !picked.contains(&k);
        k += 1;
        keep
    });
}

/// Refuses a visibility formula that reads anything but the variables before it, or the
/// element index (BLD-021).
pub fn check_visibility(earlier: &[Variable], v: &Variable) -> Result<(), String> {
    if v.visibility.trim().is_empty() {
        return Ok(());
    }
    let text = if f::is_formula(&v.visibility) {
        v.visibility.clone()
    } else {
        // A bare variable name is a formula too (BLD-021: "the formula can be just the name").
        format!("={}", v.visibility)
    };
    for r in f::references(&f::parse(&text)?) {
        if r == ELEMENT_INDEX {
            return Err(format!(
                "{}: the element index cannot decide visibility",
                v.name
            ));
        }
        if !earlier.iter().any(|e| e.name == r) {
            return Err(format!(
                "{}: its visibility can read only the variables before it, not {r}",
                v.name
            ));
        }
    }
    Ok(())
}

/// What the questionnaire knows: the values entered so far, by variable name.
pub type Values = BTreeMap<String, Value>;

/// The value of variable `v`: entered, else its default (a formula evaluated over `values`).
pub fn value_of(v: &Variable, values: &Values) -> Result<Option<Value>, String> {
    if let Some(x) = values.get(&v.name) {
        return Ok(Some(x.clone()));
    }
    let d = v.default.trim();
    if d.is_empty() {
        return Ok(None);
    }
    if f::is_formula(d) {
        let r = f::evaluate(d, &|n| values.get(n).cloned());
        return r.map(Some);
    }
    v.parse(d).map(Some)
}

/// Whether each variable is shown, in order (BLD-021): its visibility formula over the
/// values of the variables before it; a variable not asked (fixed default) is not shown.
pub fn shown(vars: &[Variable], values: &Values) -> Vec<bool> {
    vars.iter()
        .map(|v| {
            if !v.asked() {
                return false;
            }
            let vis = v.visibility.trim();
            if vis.is_empty() {
                return true;
            }
            let text = if f::is_formula(vis) {
                vis.to_string()
            } else {
                format!("={vis}")
            };
            // An unanswered controlling variable hides what depends on it.
            f::evaluate(&text, &|n| values.get(n).cloned())
                .and_then(|x| x.truth())
                .unwrap_or(false)
        })
        .collect()
}

/// The mandatory variables shown but without a value (BLD-019): generation is refused while
/// any is left.
pub fn missing(vars: &[Variable], values: &Values) -> Vec<String> {
    vars.iter()
        .zip(shown(vars, values))
        .filter(|(v, s)| v.mandatory && *s)
        .filter(|(v, _)| !values.contains_key(&v.name))
        .map(|(v, _)| v.name.clone())
        .collect()
}

/// Refuses generation while mandatory variables are unanswered (BLD-019).
pub fn require_complete(vars: &[Variable], values: &Values) -> Result<(), String> {
    let m = missing(vars, values);
    if m.is_empty() {
        Ok(())
    } else {
        Err(format!("Answer the mandatory variables: {}", m.join(", ")))
    }
}

/// Where variable `name` is read among `vars` (BLD-019 "show usage"): the variables whose
/// default or visibility formula names it.
pub fn usage(vars: &[Variable], name: &str) -> Vec<String> {
    let reads = |text: &str| {
        let t = text.trim();
        if t.is_empty() {
            return false;
        }
        let t = if f::is_formula(t) {
            t.to_string()
        } else {
            format!("={t}")
        };
        f::parse(&t).is_ok_and(|e| f::references(&e).iter().any(|r| r == name))
    };
    vars.iter()
        .filter(|v| reads(&v.visibility) || (f::is_formula(&v.default) && reads(&v.default)))
        .map(|v| v.name.clone())
        .collect()
}

/// What the formula editor offers at the end of `before` (BLD-020): after `==` or `!=`
/// following a variable, its selection values in quotes; otherwise the variables whose names
/// start with the word being typed, as `name: display name` in `lang` where it has one.
pub fn suggest(before: &str, vars: &[Variable], lang: &str) -> Vec<String> {
    let t = before.trim_end();
    for op in ["==", "!="] {
        if let Some(left) = t.strip_suffix(op) {
            let name: String = left
                .trim_end()
                .chars()
                .rev()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            return vars
                .iter()
                .find(|v| v.name == name)
                .map(|v| v.selection.iter().map(|s| format!("'{s}'")).collect())
                .unwrap_or_default();
        }
    }
    let word: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    vars.iter()
        .filter(|v| v.name.to_lowercase().starts_with(&word.to_lowercase()))
        .map(|v| match v.display.get(lang) {
            Some(d) if !d.is_empty() => format!("{}: {d}", v.name),
            _ => v.name.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str, ty: VarType) -> Variable {
        Variable {
            name: name.into(),
            ty,
            ..Variable::default()
        }
    }

    #[test]
    fn mandatory_variables_block_and_values_are_typed() {
        // BLD-019 AC.
        let mut vars = Vec::new();
        create(&mut vars, "Power").unwrap();
        assert!(create(&mut vars, "Power").is_err());
        assert!(create(&mut vars, "if").is_err());
        assert!(create(&mut vars, ELEMENT_INDEX).is_err());
        assert!(create(&mut vars, "2x").is_err());
        let mut p = vars[0].clone();
        p.ty = VarType::Float;
        p.mandatory = true;
        edit(&mut vars, 0, p).unwrap();
        let mut values = Values::new();
        assert!(
            require_complete(&vars, &values)
                .unwrap_err()
                .contains("Power")
        );
        values.insert("Power".into(), vars[0].parse("1,5").unwrap());
        assert!(require_complete(&vars, &values).is_ok());
        let mut sel = var("Mode", VarType::Text);
        sel.selection = vec!["Generate".into(), "Do not generate".into()];
        assert!(sel.parse("Maybe").is_err());
        assert_eq!(sel.parse("Generate"), Ok(Value::Text("Generate".into())));
        assert!(var("N", VarType::Integer).parse("x").is_err());
        assert_eq!(
            var("B", VarType::Boolean).parse("yes"),
            Ok(Value::Bool(true))
        );
        // A fixed default takes the variable out of the questionnaire.
        let mut fixed = var("Volts", VarType::Integer);
        fixed.default = "24".into();
        assert!(!fixed.asked());
        assert_eq!(value_of(&fixed, &values), Ok(Some(Value::Int(24))));
        fixed.default = "=Power * 2".into();
        assert!(fixed.asked());
        assert_eq!(value_of(&fixed, &values), Ok(Some(Value::Float(3.0))));
    }

    #[test]
    fn a_controlling_value_shows_and_hides_its_dependent() {
        // BLD-021 AC: the light option visible only when the 24 V supply is generated.
        let mut vars = Vec::new();
        create(&mut vars, "s24V").unwrap();
        create(&mut vars, "bLight").unwrap();
        let mut light = vars[1].clone();
        light.ty = VarType::Boolean;
        light.mandatory = true;
        light.visibility = "=s24V=='Generate'".into();
        edit(&mut vars, 1, light).unwrap();
        let mut values = Values::new();
        values.insert("s24V".into(), Value::Text("Generate".into()));
        assert_eq!(shown(&vars, &values), [true, true]);
        assert_eq!(missing(&vars, &values), ["bLight"]);
        values.insert("s24V".into(), Value::Text("Do not generate".into()));
        assert_eq!(shown(&vars, &values), [true, false]);
        assert!(missing(&vars, &values).is_empty(), "hidden: not asked for");
        // A boolean controller may be named alone.
        let mut b = vars[1].clone();
        b.name = "bLamp".into();
        b.visibility = "bLight".into();
        create(&mut vars, "x").unwrap();
        edit(&mut vars, 2, b).unwrap();
        values.insert("bLight".into(), Value::Bool(true));
        assert!(shown(&vars, &values)[2]);
        // The element index, or a later variable, cannot decide visibility.
        let mut bad = vars[0].clone();
        bad.visibility = format!("={ELEMENT_INDEX} > 0");
        assert!(
            edit(&mut vars, 0, bad.clone())
                .unwrap_err()
                .contains("element index")
        );
        bad.visibility = "=bLight".into();
        assert!(edit(&mut vars, 0, bad).unwrap_err().contains("before it"));
        assert_eq!(usage(&vars, "s24V"), ["bLight"]);
    }

    #[test]
    fn the_editor_offers_variables_and_their_selection_values() {
        // BLD-020: after `=` the variables, after `==` the variable's selection values.
        let mut a = var("sMacroStatus", VarType::Text);
        a.selection = vec!["Generate".into(), "Do not generate".into()];
        a.display.insert("en".into(), "Macro".into());
        let vars = vec![a, var("Slot", VarType::Integer)];
        assert_eq!(suggest("=", &vars, "en"), ["sMacroStatus: Macro", "Slot"]);
        assert_eq!(suggest("=sl", &vars, "en"), ["Slot"]);
        assert_eq!(
            suggest("=sMacroStatus == ", &vars, "en"),
            ["'Generate'", "'Do not generate'"]
        );
        assert!(suggest("=Slot!=", &vars, "en").is_empty());
    }

    #[test]
    fn variables_move_and_go_together() {
        let mut vars = Vec::new();
        for n in ["A", "B", "C", "D"] {
            create(&mut vars, n).unwrap();
        }
        move_to(&mut vars, &[0, 2], 3).unwrap();
        let names: Vec<&str> = vars.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["B", "D", "A", "C"]);
        assert!(move_to(&mut vars, &[0], 0).is_err());
        delete(&mut vars, &[1, 3]);
        let names: Vec<&str> = vars.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["B", "A"]);
    }
}
