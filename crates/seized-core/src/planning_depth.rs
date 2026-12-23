//! Pre-planning depth (T7.33, ADR-0113; spec PRE-041): segments checked against
//! user-defined sets of mandatory properties, and segments of definitions no longer to be
//! used.

use serde::{Deserialize, Serialize};

use crate::format::Choice;
use crate::object::{Document, Object};
use crate::props::{Editor, PropertyRegistry};
use crate::segments::{self as sg, Basic};
use crate::value::Value;

/// The depth rules, a project setting holding JSON rows.
pub const SETTING: &str = "project.pre_planning.depth_checks";
/// A segment exempt from depth checks (catalog property).
pub const EXEMPT_KEY: &str = "do_not_check_for_pre_planning_depth";
/// At most this many mandatory properties per rule.
pub const MAX_PROPERTIES: usize = 10;

/// A row of the depth settings table (PRE-041).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// Shown as the message text.
    pub name: String,
    /// A segment definition name, a basic kind's name, or empty for all segments.
    #[serde(default)]
    pub definition: String,
    /// The mandatory property keys.
    #[serde(default)]
    pub properties: Vec<String>,
}

/// The rules of the setting's text; unreadable text holds none.
pub fn rules(text: &str) -> Vec<Rule> {
    serde_json::from_str(text).unwrap_or_default()
}

/// The setting's text for `rules`, refused beyond ten properties per rule.
pub fn to_text(rules: &[Rule]) -> Result<String, String> {
    if let Some(r) = rules.iter().find(|r| r.properties.len() > MAX_PROPERTIES) {
        return Err(format!(
            "{}: at most {MAX_PROPERTIES} mandatory properties",
            r.name
        ));
    }
    Ok(serde_json::to_string(rules).expect("rules serialize"))
}

/// Whether `rule` applies to segment `o`: its definition, its basic kind, or all.
fn applies(doc: &Document, rule: &Rule, o: &Object) -> bool {
    let d = rule.definition.trim();
    if d.is_empty() || o.text(sg::DEFINITION_KEY) == d {
        return true;
    }
    Basic::ALL
        .iter()
        .find(|b| b.name() == d || b.builtin_name() == d)
        .is_some_and(|b| sg::basic_of(doc, o) == Some(*b))
}

/// Whether value `v` of property `key` leaves it unfilled (PRE-041): empty, not enabled, or
/// "undefined" (code 0) in a list.
fn unfilled(key: &str, v: Option<Value>) -> bool {
    match v {
        None => true,
        Some(Value::Text(t)) => t.trim().is_empty(),
        Some(Value::MlText(m)) => m.is_empty(),
        Some(Value::Bool(b)) => !b,
        Some(Value::Int(0)) => PropertyRegistry::shared()
            .get(sg::CLASS, key)
            .is_some_and(|d| matches!(d.editor, Editor::Choice(_))),
        Some(_) => false,
    }
}

/// The failures of `rules` (PRE-041): each segment, rule and mandatory property it lacks.
/// Derived values count, so a total can be mandatory.
pub fn failures<'a>(
    doc: &'a Document,
    ctx: &crate::derived::Context<'_>,
    rules: &'a [Rule],
) -> Vec<(&'a Object, &'a Rule, &'a str)> {
    let mut out = Vec::new();
    for o in doc.of_class(sg::CLASS) {
        if matches!(o.get(EXEMPT_KEY), Some(Value::Bool(true))) {
            continue;
        }
        for r in rules.iter().filter(|r| applies(doc, r, o)) {
            for key in &r.properties {
                if unfilled(key, crate::derived::value(ctx, o, key, 0)) {
                    out.push((o, r, key.as_str()));
                }
            }
        }
    }
    out.sort_by_key(|(o, _, _)| o.id);
    out
}

/// Segments of definitions marked "do not use anymore" (PRE-041, PRE-006).
pub fn deprecated(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .of_class(sg::CLASS)
        .filter(|o| {
            sg::definition_of(doc, o)
                .is_some_and(|d| matches!(d.get(sg::DO_NOT_USE_KEY), Some(Value::Bool(true))))
        })
        .collect();
    v.sort_by_key(|o| o.id);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::object::ObjectId;
    use crate::props::class;
    use crate::value::Lang;

    #[test]
    fn objects_without_a_required_technical_description_are_reported() {
        // PRE-041 acceptance.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        let (area, ch) = sg::new_segment(
            &s.doc,
            root_id,
            &Basic::StructureSegment.builtin_name(),
            "A1",
        )
        .unwrap();
        s.commit("area", vec![ch]).unwrap();
        let mut objects: Vec<ObjectId> = Vec::new();
        for d in ["M1", "M2", "M3"] {
            let (id, ch) =
                sg::new_segment(&s.doc, area, &Basic::PlanningObject.builtin_name(), d).unwrap();
            s.commit("po", vec![ch]).unwrap();
            objects.push(id);
        }
        s.commit(
            "described",
            vec![Change::set(
                objects[0],
                sg::TECHNICAL_KEY,
                Value::MlText(crate::value::MlText::single(Lang::new("en"), "Pump")),
            )],
        )
        .unwrap();
        // M3 is exempt.
        s.commit(
            "exempt",
            vec![Change::set(objects[2], EXEMPT_KEY, Value::Bool(true))],
        )
        .unwrap();
        let text = to_text(&[Rule {
            name: "Technical description".into(),
            definition: Basic::PlanningObject.name().into(),
            properties: vec![sg::TECHNICAL_KEY.into()],
        }])
        .unwrap();
        let rules = rules(&text);
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        settings.set(SETTING, Value::Text(text.clone())).unwrap();
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let failed: Vec<ObjectId> = failures(&s.doc, &ctx, &rules)
            .into_iter()
            .map(|(o, _, _)| o.id)
            .collect();
        assert_eq!(
            failed,
            [objects[1]],
            "only M2: M1 has it, M3 is exempt, A1 is no object"
        );
        // Through a check run, as a message.
        let c = crate::device_tag::Completion::default();
        let check = crate::check::CheckContext {
            doc: &s.doc,
            completion: &c,
            settings: &settings,
            pages: None,
            objects: None,
        };
        let issues = crate::check::rules()
            .iter()
            .filter(|r| r.number() == crate::check::numbers::PRE_PLANNING_DEPTH)
            .flat_map(|r| r.check(&check))
            .collect::<Vec<_>>();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].object, Some(objects[1]));
        // Ten properties at most.
        let many = Rule {
            properties: vec!["x".into(); MAX_PROPERTIES + 1],
            ..Default::default()
        };
        assert!(to_text(&[many]).is_err());
    }
}
