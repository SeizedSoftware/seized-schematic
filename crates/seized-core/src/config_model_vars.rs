//! Model variables (T11.59, ADR-0182; spec ECA-033, ECA-035, ECA-048): the settings a model
//! carries for everyone who uses it, stored on the model's root object. This catalogue is the
//! one list of them: the editor shows it as a tree, and the `.mdv` exchange file reads and
//! writes its values.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::config_model as cm;
use crate::object::Document;
use crate::value::Value;

/// What a model variable holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Bool,
    Int {
        min: i64,
        max: i64,
    },
    /// One of the texts given.
    Choice(&'static [&'static str]),
}

/// A model variable: its key on the model root, where the editor's tree shows it, its
/// label, kind and default, and whether it is obsolete (kept for older models, ECA-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelVariable {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub obsolete: bool,
}

/// The variable making activation formulas positive (ECA-048): true, a component is
/// enabled when its formula gives true; false (the default), it is disabled then.
pub const POSITIVE_LOGIC_KEY: &str = "config_model.positive_logic";

/// The obsolete default office version of new spreadsheet data sources (ECA-035).
pub const OFFICE_VERSION_KEY: &str = "config_model.office_version";

/// Every model variable, in the editor's order.
pub const VARIABLES: [ModelVariable; 6] = [
    ModelVariable {
        key: crate::config_job::JSON_PARAMETER_KEY,
        group: "Commands",
        label: "Job parameter from JSON",
        kind: Kind::Text,
        default: "",
        obsolete: false,
    },
    ModelVariable {
        key: OFFICE_VERSION_KEY,
        group: "Data sources",
        label: "Default office version",
        kind: Kind::Choice(&["2010", "2013", "2016", "2019", "365"]),
        default: "2016",
        obsolete: true,
    },
    ModelVariable {
        key: crate::config_layout3d::ANGLE_UNIT_KEY,
        group: "Disciplines/3D layout",
        label: "Angle unit",
        kind: Kind::Choice(&["Degrees", "Radians"]),
        default: "Degrees",
        obsolete: false,
    },
    ModelVariable {
        key: POSITIVE_LOGIC_KEY,
        group: "Disciplines/Mechatronic",
        label: "Activation formulas enable",
        kind: Kind::Bool,
        default: "false",
        obsolete: false,
    },
    ModelVariable {
        key: crate::config_extension::CLASS_LIMIT_KEY,
        group: "Placeholders",
        label: "Classes tested for a selection (0: all)",
        kind: Kind::Int {
            min: 0,
            max: 10_000,
        },
        default: "0",
        obsolete: false,
    },
    ModelVariable {
        key: crate::support::SUPPORT_ADDRESS_KEY,
        group: "Quality feedback report",
        label: "Support address",
        kind: Kind::Text,
        default: "",
        obsolete: false,
    },
];

/// The variable of key `key`.
pub fn variable(key: &str) -> Option<&'static ModelVariable> {
    VARIABLES.iter().find(|v| v.key == key)
}

impl ModelVariable {
    /// Text `text` as this variable's value, checked against its kind.
    pub fn value_of(&self, text: &str) -> Result<Value, String> {
        let t = text.trim();
        match self.kind {
            Kind::Text => Ok(Value::Text(t.to_string())),
            Kind::Bool => match t.to_lowercase().as_str() {
                "true" => Ok(Value::Bool(true)),
                "false" | "" => Ok(Value::Bool(false)),
                _ => Err(format!("{}: true or false, not {t}", self.label)),
            },
            Kind::Int { min, max } => t
                .parse::<i64>()
                .ok()
                .filter(|n| (min..=max).contains(n))
                .map(Value::Int)
                .ok_or_else(|| format!("{}: a whole number {min} to {max}", self.label)),
            Kind::Choice(choices) => choices
                .iter()
                .find(|c| c.eq_ignore_ascii_case(t))
                .map(|c| Value::Text((*c).to_string()))
                .ok_or_else(|| format!("{}: one of {}", self.label, choices.join(", "))),
        }
    }
}

/// Value `v` as text.
fn text(v: &Value) -> String {
    match v {
        Value::Text(t) => t.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        other => format!("{other:?}"),
    }
}

/// The value of variable `key` in model `doc` as text: the stored one, else the default.
pub fn get(doc: &Document, key: &str) -> String {
    let stored = cm::root(doc).and_then(|r| r.get(key)).map(text);
    stored.unwrap_or_else(|| variable(key).map_or_else(String::new, |v| v.default.to_string()))
}

/// Whether variable `key` is true in model `doc`.
pub fn flag(doc: &Document, key: &str) -> bool {
    get(doc, key) == "true"
}

/// The changes setting the variables of `values` (key → text) in model `doc`; a value equal
/// to the default removes the stored one.
pub fn set(doc: &Document, values: &BTreeMap<String, String>) -> Result<Vec<Change>, String> {
    let root = cm::root(doc).ok_or("The model has no root")?.id;
    values
        .iter()
        .map(|(k, t)| {
            let v = variable(k).ok_or_else(|| format!("There is no model variable {k}"))?;
            let value = v.value_of(t)?;
            Ok(if value == v.value_of(v.default)? {
                Change::SetProp {
                    id: root,
                    key: k.clone(),
                    slot: 0,
                    value: None,
                }
            } else {
                Change::set(root, k, value)
            })
        })
        .collect()
}

/// The `.mdv` file of `values` (ECA-033): a JSON document of variable keys and texts.
pub fn export(values: &BTreeMap<String, String>) -> String {
    let doc = serde_json::json!({
        "format": "seized-model-variables",
        "version": 1,
        "variables": values,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// The variables of `.mdv` file `text` (ECA-033); unknown keys are refused.
pub fn read(text: &str) -> Result<BTreeMap<String, String>, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("The model variables file: {e}"))?;
    if v["format"] != "seized-model-variables" {
        return Err("This is no model variables file".into());
    }
    let vars = v["variables"]
        .as_object()
        .ok_or("The model variables file holds no variables")?;
    vars.iter()
        .map(|(k, val)| {
            let var = variable(k).ok_or_else(|| format!("There is no model variable {k}"))?;
            let t = match val {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            var.value_of(&t)?;
            Ok((k.clone(), t))
        })
        .collect()
}

/// The values an import gives (ECA-033): `current` with those of `imported` overwritten,
/// and, with `reset_others`, every variable not in the file back to its default.
pub fn imported(
    current: &BTreeMap<String, String>,
    imported: &BTreeMap<String, String>,
    reset_others: bool,
) -> BTreeMap<String, String> {
    VARIABLES
        .iter()
        .map(|v| {
            let value = match imported.get(v.key) {
                Some(t) => t.clone(),
                None if reset_others => v.default.to_string(),
                None => current
                    .get(v.key)
                    .cloned()
                    .unwrap_or_else(|| v.default.to_string()),
            };
            (v.key.to_string(), value)
        })
        .collect()
}

/// Every variable's value in model `doc`.
pub fn all(doc: &Document) -> BTreeMap<String, String> {
    VARIABLES
        .iter()
        .map(|v| (v.key.to_string(), get(doc, v.key)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    #[test]
    fn values_exchange_and_import_modes() {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        assert_eq!(get(&doc, POSITIVE_LOGIC_KEY), "false");
        let mut v = BTreeMap::new();
        v.insert(POSITIVE_LOGIC_KEY.to_string(), "true".to_string());
        v.insert(
            crate::support::SUPPORT_ADDRESS_KEY.to_string(),
            "help@x".to_string(),
        );
        let changes = set(&doc, &v).unwrap();
        apply_raw(&mut doc, changes);
        assert!(flag(&doc, POSITIVE_LOGIC_KEY));
        // ECA-033 AC: export two, change both, import: only those two revert.
        let file = export(&v);
        let mut current = all(&doc);
        current.insert(POSITIVE_LOGIC_KEY.into(), "false".into());
        current.insert(crate::support::SUPPORT_ADDRESS_KEY.into(), "other@x".into());
        current.insert(crate::config_job::JSON_PARAMETER_KEY.into(), "Order".into());
        let back = imported(&current, &read(&file).unwrap(), false);
        assert_eq!(back[POSITIVE_LOGIC_KEY], "true");
        assert_eq!(back[crate::support::SUPPORT_ADDRESS_KEY], "help@x");
        assert_eq!(back[crate::config_job::JSON_PARAMETER_KEY], "Order", "kept");
        // With the reset option, the others go back to their defaults.
        let reset = imported(&current, &read(&file).unwrap(), true);
        assert_eq!(reset[crate::config_job::JSON_PARAMETER_KEY], "");
        // A value equal to the default is not stored.
        let mut d = BTreeMap::new();
        d.insert(POSITIVE_LOGIC_KEY.to_string(), "false".to_string());
        let changes = set(&doc, &d).unwrap();
        apply_raw(&mut doc, changes);
        assert!(cm::root(&doc).unwrap().get(POSITIVE_LOGIC_KEY).is_none());
        // Checks.
        assert!(read("{}").is_err());
        assert!(read(r#"{"format":"seized-model-variables","variables":{"nope":"1"}}"#).is_err());
        let limit = variable(crate::config_extension::CLASS_LIMIT_KEY).unwrap();
        assert!(limit.value_of("-1").is_err());
        assert_eq!(limit.value_of("12"), Ok(Value::Int(12)));
        // ECA-035 AC: the office version is flagged obsolete.
        assert!(variable(OFFICE_VERSION_KEY).unwrap().obsolete);
    }
}
