//! The macro of a planning object (T14.22, ADR-0277; spec PRE-015, PRE-024, MAC-022): the
//! placeholder objects its macro offers in pre-planning, the values planned for them, typed,
//! taken from a value set or read from the planning object's properties, and their transfer
//! to a placed macro.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::block_format::BlockFormat;
use crate::command::Change;
use crate::derived::Context;
use crate::object::{Document, Object, ObjectId};
use crate::placeholder::{self, Data, ValueSet};
use crate::value::Value;

/// A segment's planned placeholder values (PRE-015): [`Planned`] by placeholder name, JSON.
pub const VALUES_KEY: &str = "segment.placeholder_values";

/// What a variable gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Planned {
    Text(String),
    /// Properties of the planning object, read when the macro is placed; a format's text.
    Property {
        format: String,
    },
}

/// The values planned for one placeholder object.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Values {
    /// The value set they were taken from; empty for typed ones.
    #[serde(default)]
    pub set: String,
    pub values: BTreeMap<String, Planned>,
}

/// The planned values of segment `o`, by placeholder name.
pub fn planned(o: &Object) -> BTreeMap<String, Values> {
    serde_json::from_str(o.text(VALUES_KEY)).unwrap_or_default()
}

/// `v` as [`VALUES_KEY`] keeps it.
pub fn planned_text(v: &BTreeMap<String, Values>) -> String {
    let v: BTreeMap<&String, &Values> = v.iter().filter(|(_, x)| !x.values.is_empty()).collect();
    if v.is_empty() {
        return String::new();
    }
    serde_json::to_string(&v).expect("texts serialize")
}

/// A placeholder object as a macro offers it: several of one name count as one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Offered {
    pub name: String,
    pub variables: Vec<String>,
    pub sets: Vec<ValueSet>,
}

/// The placeholder objects among a macro's `objects` that pre-planning fills, by name.
pub fn offered<'a>(objects: impl IntoIterator<Item = &'a Object>) -> Vec<Offered> {
    let mut out: BTreeMap<String, Offered> = BTreeMap::new();
    for o in objects
        .into_iter()
        .filter(|o| placeholder::is(o) && placeholder::in_pre_planning(o))
    {
        let name = o.text(placeholder::NAME_KEY).to_string();
        let data = Data::of(o);
        let at = out.entry(name.clone()).or_insert_with(|| Offered {
            name,
            ..Offered::default()
        });
        for v in data.variables {
            if !at.variables.contains(&v.name) {
                at.variables.push(v.name);
            }
        }
        for s in data.sets {
            if !at.sets.iter().any(|x| x.name == s.name) {
                at.sets.push(s);
            }
        }
    }
    out.into_values().collect()
}

impl Values {
    /// The values of `set` of placeholder `p`, one per variable.
    pub fn of_set(p: &Offered, set: &ValueSet) -> Values {
        Values {
            set: set.name.clone(),
            values: p
                .variables
                .iter()
                .map(|v| {
                    let value = set.values.get(v).cloned().unwrap_or_default();
                    (v.clone(), Planned::Text(value))
                })
                .collect(),
        }
    }
}

/// The placeholders whose planned values were taken from a value set that the macro now
/// holds with other values or no more (PRE-015: the macro changed after it was assigned).
pub fn outdated(planned: &BTreeMap<String, Values>, macro_: &[Offered]) -> Vec<String> {
    planned
        .iter()
        .filter(|(_, v)| !v.set.is_empty())
        .filter(|(name, v)| {
            macro_
                .iter()
                .find(|p| p.name == **name)
                .and_then(|p| Some((p, p.sets.iter().find(|s| s.name == v.set)?)))
                .is_none_or(|(p, s)| Values::of_set(p, s) != **v)
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// Takes the outdated values of `planned` from the macro again (PRE-012, "update
/// placeholder data"); a value set that is gone leaves its values as typed ones.
pub fn refresh(planned: &mut BTreeMap<String, Values>, macro_: &[Offered]) -> usize {
    let names = outdated(planned, macro_);
    for name in &names {
        let Some(at) = planned.get_mut(name) else {
            continue;
        };
        let set = macro_
            .iter()
            .find(|p| p.name == *name)
            .and_then(|p| Some((p, p.sets.iter().find(|s| s.name == at.set)?)));
        match set {
            Some((p, s)) => *at = Values::of_set(p, s),
            None => at.set.clear(),
        }
    }
    names.len()
}

/// The values planned at segment `o`, as texts: property references are read now.
pub fn resolved(ctx: &Context, o: &Object) -> BTreeMap<String, HashMap<String, String>> {
    planned(o)
        .into_iter()
        .map(|(name, v)| {
            let values = v
                .values
                .into_iter()
                .map(|(variable, v)| {
                    let text = match v {
                        Planned::Text(t) => t,
                        Planned::Property { format } => BlockFormat::from_text(&format)
                            .map(|f| f.evaluate(ctx, o))
                            .unwrap_or_default(),
                    };
                    (variable, text)
                })
                .collect();
            (name, values)
        })
        .collect()
}

/// The changes giving the placeholder objects among `placed` the values planned at segment
/// `seg` (PRE-015: values are taken once, when the macro is placed).
pub fn fill(
    ctx: &Context,
    doc: &Document,
    seg: &Object,
    placed: &[ObjectId],
    reg: &crate::props::PropertyRegistry,
) -> Result<Vec<Change>, String> {
    let values = resolved(ctx, seg);
    let sets = planned(seg);
    let mut out = Vec::new();
    for p in placed
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| placeholder::is(o) && placeholder::in_pre_planning(o))
    {
        let name = p.text(placeholder::NAME_KEY);
        let Some(v) = values.get(name) else { continue };
        out.extend(placeholder::assign_values(
            doc,
            p,
            v,
            reg,
            &ctx.display.lang,
        )?);
        let set = sets.get(name).map_or("", |v| v.set.as_str());
        let set = if set.is_empty() {
            placeholder::USER_DEFINED
        } else {
            set
        };
        out.push(Change::set(
            p.id,
            placeholder::LAST_SET_KEY,
            Value::Text(set.to_string()),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::placeholder::Variable;

    fn object(name: &str, sets: &[(&str, &str)], left_out: bool) -> Object {
        let data = Data {
            variables: vec![Variable {
                name: "P".into(),
                modifiable: true,
            }],
            sets: sets
                .iter()
                .map(|(n, v)| ValueSet {
                    name: n.to_string(),
                    values: [("P".to_string(), v.to_string())].into(),
                })
                .collect(),
            ..Data::default()
        };
        let mut o = Object::new(placeholder::CLASS);
        o.props
            .insert_raw(placeholder::NAME_KEY, 0, Value::Text(name.into()));
        o.props
            .insert_raw(placeholder::DATA_KEY, 0, Value::Text(data.to_text()));
        if left_out {
            o.props
                .insert_raw(placeholder::IN_PRE_PLANNING_KEY, 0, Value::Bool(false));
        }
        o
    }

    #[test]
    fn a_changed_macro_is_noticed_and_its_values_taken_again() {
        // PRE-015: placeholders of one name count as one, the ones not considered in
        // pre-planning are left out (MAC-022); a value set changed in the macro is found.
        let macro_ = [
            object("Motor", &[("Small", "5.5"), ("Large", "11")], false),
            object("Motor", &[("Small", "5.5")], false),
            object("Internal", &[("Any", "x")], true),
        ];
        let offered_ = offered(&macro_);
        assert_eq!(offered_.len(), 1);
        assert_eq!(offered_[0].sets.len(), 2);
        let mut o = Object::new(crate::segments::CLASS);
        let mut v: BTreeMap<String, Values> = BTreeMap::new();
        v.insert(
            "Motor".into(),
            Values::of_set(&offered_[0], &offered_[0].sets[1]),
        );
        o.props
            .insert_raw(VALUES_KEY, 0, Value::Text(planned_text(&v)));
        assert_eq!(planned(&o), v);
        assert!(outdated(&v, &offered_).is_empty());
        let now = offered(&[object("Motor", &[("Large", "15")], false)]);
        assert_eq!(outdated(&v, &now), ["Motor"]);
        assert_eq!(refresh(&mut v, &now), 1);
        assert_eq!(v["Motor"].values["P"], Planned::Text("15".into()));
        // The set gone: its values stay, typed.
        assert_eq!(refresh(&mut v, &[]), 1);
        assert_eq!(v["Motor"].set, "");
        assert_eq!(v["Motor"].values["P"], Planned::Text("15".into()));
    }
}
