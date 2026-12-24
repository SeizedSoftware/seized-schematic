//! What placed objects show of the electrical project beside what they are (spec HWS-046):
//! the project names the properties, Reload reads them from an electrical project for every
//! object placed from it, and formulas can show them (`formula::Scope::Platform`).

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::derived::Context;
use crate::harness_exchange as hx;
use crate::harness_hub as hh;
use crate::object::{Document, Object, ObjectId};
use crate::props::PropertyRegistry;
use crate::value::Value;
use crate::{connection, function, terminal};

/// The properties read, as their keys on the lines of a text, on the project; none: [`DEFAULT`].
pub const ROWS_KEY: &str = "project.harness_platform_rows";
/// The values an object has of them.
pub const VALUES_KEY: &str = "harness.platform_values";

/// The rows a project starts with.
pub const DEFAULT: [&str; 4] = [
    function::FUNCTION_TEXT_KEY,
    "technical_characteristics",
    crate::connection_data::COLOR_KEY,
    crate::connection_data::CROSS_SECTION_WITH_UNIT_KEY,
];

/// The values of an object by property key.
pub type Values = BTreeMap<String, String>;

/// Every property that can be a row: those of functions and of connections, by name.
pub fn offered() -> Vec<(String, String)> {
    let reg = PropertyRegistry::shared();
    let all: BTreeMap<&str, &str> = [connection::CLASS, function::CLASS]
        .iter()
        .flat_map(|c| reg.listed(c))
        .map(|d| (d.key.as_str(), d.name.as_str()))
        .collect();
    let mut out: Vec<(String, String)> = all
        .into_iter()
        .map(|(k, n)| (k.to_string(), n.to_string()))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// The name of property `key`.
pub fn name(key: &str) -> &'static str {
    let reg = PropertyRegistry::shared();
    [function::CLASS, connection::CLASS]
        .iter()
        .find_map(|c| reg.get(c, key))
        .map_or("", |d| d.name.as_str())
}

/// The properties project `doc` reads.
pub fn rows(doc: &Document) -> Vec<String> {
    let text = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .map_or("", |p| p.text(ROWS_KEY));
    if text.is_empty() {
        return DEFAULT.map(String::from).to_vec();
    }
    text.lines().map(str::to_string).collect()
}

/// The change to rows `rows`; none of them restores the default.
pub fn set_rows(doc: &Document, rows: &[String]) -> Result<Change, String> {
    let project = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?;
    Ok(Change::SetProp {
        id: project.id,
        key: ROWS_KEY.into(),
        slot: 0,
        value: (!rows.is_empty()).then(|| Value::Text(rows.join("\n"))),
    })
}

/// The values of object `o`.
pub fn values(o: &Object) -> Values {
    serde_json::from_str(o.text(VALUES_KEY)).unwrap_or_default()
}

/// Reads the properties `rows` of electrical project `ctx`: by the keys the hub's items have.
pub fn read(ctx: &Context<'_>, rows: &[String]) -> BTreeMap<String, Values> {
    let (doc, c) = (ctx.doc, &ctx.completion);
    let mut out: BTreeMap<String, Values> = BTreeMap::new();
    let mut take = |key: String, o: &Object| {
        let at = out.entry(key).or_default();
        for r in rows.iter().filter(|r| !r.is_empty()) {
            let text = crate::derived::value(ctx, o, r, 0)
                .map(|v| v.display(&ctx.display))
                .filter(|t| !t.trim().is_empty());
            // The first function of a device that says something speaks for it.
            if let Some(t) = text {
                at.entry(r.clone()).or_insert(t);
            }
        }
    };
    let mut functions: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| !o.text(crate::identifier::Block::Device.key()).is_empty())
        .collect();
    functions.sort_by_key(|o| !function::Function(o).is_main());
    for o in functions {
        let dt = hx::full_dt(o, c);
        let designation = terminal::designation(o);
        if terminal::is_terminal(o) && !designation.is_empty() {
            take(format!("{dt}:{designation}"), o);
        } else {
            take(dt, o);
        }
    }
    for k in connection::connections(doc) {
        let end = |e: Option<connection::End>| hx::exported_end(doc, e?, c);
        if let (Some(a), Some(b)) = (end(k.source()), end(k.target())) {
            take(hh::connection_key(&a, &b), k.0);
        }
    }
    out
}

/// The changes giving every object placed from the electrical project its values of `read`
/// (Reload); one the project has no more keeps none.
pub fn fill(doc: &Document, read: &BTreeMap<String, Values>) -> Vec<Change> {
    placed(doc)
        .filter_map(|o| {
            let new = read
                .get(hh::source_key(o))
                .filter(|v| !v.is_empty())
                .map(|v| serde_json::to_string(v).expect("texts serialize"));
            let same = new.as_deref().unwrap_or_default() == o.text(VALUES_KEY);
            (!same).then(|| set(o.id, new))
        })
        .collect()
}

/// The changes taking the properties away everywhere (Disconnect).
pub fn disconnect(doc: &Document) -> Vec<Change> {
    let rows = doc
        .of_class(crate::props::class::PROJECT)
        .filter(|p| !p.text(ROWS_KEY).is_empty())
        .map(|p| Change::SetProp {
            id: p.id,
            key: ROWS_KEY.into(),
            slot: 0,
            value: None,
        });
    let held = with_values(doc).map(|o| set(o.id, None));
    rows.chain(held).collect()
}

fn set(id: ObjectId, value: Option<String>) -> Change {
    Change::SetProp {
        id,
        key: VALUES_KEY.into(),
        slot: 0,
        value: value.map(Value::Text),
    }
}

/// The classes of what is placed from the electrical project.
const CLASSES: [&str; 2] = [
    crate::harness_doc::PLACEMENT_CLASS,
    crate::harness_doc::PATH_CLASS,
];

fn placed(doc: &Document) -> impl Iterator<Item = &Object> {
    CLASSES
        .iter()
        .flat_map(|c| doc.of_class(c))
        .filter(|o| !hh::source_key(o).is_empty() || !o.text(VALUES_KEY).is_empty())
}

fn with_values(doc: &Document) -> impl Iterator<Item = &Object> {
    placed(doc).filter(|o| !o.text(VALUES_KEY).is_empty())
}

/// The rows as `rows` with `key` added at the end, or without it.
pub fn toggled(rows: &[String], key: &str, on: bool) -> Vec<String> {
    let mut seen = BTreeSet::new();
    rows.iter()
        .map(String::as_str)
        .filter(|r| *r != key)
        .chain(on.then_some(key))
        .filter(|r| seen.insert(r.to_string()))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::formula::{Env, Formula, Scope, Step, Type, show};
    use crate::harness_hub::tests as hub;

    #[test]
    fn values_are_filled_shown_by_a_formula_and_taken_away() {
        let (mut doc, ws) = hub::project();
        let (id, c) = crate::harness_doc::new_placement(
            ws,
            "P",
            "",
            crate::harness_library::ItemType::Connector,
            "=A-X1",
            [0.0; 3],
        );
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(id, hh::PLACEMENT_SOURCE_KEY, Value::Text("=A-X1".into())),
            ],
        );
        assert_eq!(rows(&doc), DEFAULT);
        let key = function::FUNCTION_TEXT_KEY;
        let read = BTreeMap::from([(
            "=A-X1".to_string(),
            Values::from([(key.to_string(), "Head lamp".to_string())]),
        )]);
        let cs = fill(&doc, &read);
        apply_raw(&mut doc, cs);
        assert!(fill(&doc, &read).is_empty(), "nothing new");
        let en = crate::value::Lang::new("en");
        let format = crate::value::DisplayFormat::new(en.clone(), en);
        let f = Formula {
            steps: vec![Step::Property {
                scope: Scope::Platform,
                key: key.into(),
                name: "Function text".into(),
                ty: Type::Text,
            }],
        };
        let shown = |doc: &Document| {
            let env = Env {
                doc,
                object: doc.get(id),
                part: None,
                document: None,
                project: None,
                format: &format,
            };
            show(&f, &env)
        };
        assert_eq!(shown(&doc), "Head lamp");
        let cs = vec![set_rows(&doc, &toggled(&rows(&doc), key, false)).unwrap()];
        apply_raw(&mut doc, cs);
        assert_eq!(rows(&doc).len(), DEFAULT.len() - 1);
        let cs = disconnect(&doc);
        apply_raw(&mut doc, cs);
        assert_eq!(rows(&doc), DEFAULT);
        assert_eq!(shown(&doc), "");
    }
}
