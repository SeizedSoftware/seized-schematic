//! Cleaning up a project (spec PRJ-044, PRJ-045): correction runs on terminals and plugs,
//! by the rules a clean-up scheme ticks. As compression does, each rule works on the project
//! as the rules before it left it, and the changes make one step.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Change;
use crate::compress::{Done, Rule};
use crate::function_definitions::ReportRole;
use crate::object::{Document, ObjectId};
use crate::plug::PinEnd;
use crate::value::Value;

/// The group clean-up schemes are stored under (PRJ-044).
pub const SCHEME_GROUP: &str = "cleanup.schemes";
/// The project setting remembering the scheme last used.
pub const LAST_SCHEME_SETTING: &str = "project.cleanup.scheme";

/// The corrections the core carries out (PRJ-045), in the order they run.
pub const RULES: [Rule; 3] = [
    Rule {
        key: "terminals.missing_strip_definitions",
        group: "Terminals",
        label: "Add missing terminal strip definitions",
    },
    Rule {
        key: "terminals.allow_same_designations",
        group: "Terminals",
        label: "Allow identical designations",
    },
    Rule {
        key: "plugs.missing_definitions",
        group: "Plugs",
        label: "Add missing plug definitions",
    },
];

/// The shipped clean-up schemes: the default one ticks nothing.
pub fn default_schemes() -> crate::scheme::SchemeSet {
    crate::scheme::SchemeSet::new(SCHEME_GROUP, Default::default())
}

/// The changes cleaning up `doc` (under project root `root`) by the rules `ticked`, and what
/// each did.
pub fn clean_up(
    doc: &Document,
    root: ObjectId,
    ticked: &BTreeSet<String>,
    completion: &crate::device_tag::Completion,
) -> Result<(Vec<Change>, Vec<Done>), String> {
    let mut scratch = doc.clone();
    let mut all = Vec::new();
    let mut done = Vec::new();
    for r in RULES.iter().filter(|r| ticked.contains(r.key)) {
        let (changes, count) = run(r.key, &scratch, root, completion)?;
        for c in &changes {
            crate::compress::apply_to(&mut scratch, c);
        }
        all.extend(changes);
        done.push(Done { rule: *r, count });
    }
    Ok((all, done))
}

/// A new unplaced function of definition `key` with the device tag of function `like`.
fn like(
    doc: &Document,
    root: ObjectId,
    key: &str,
    like: ObjectId,
    completion: &crate::device_tag::Completion,
) -> Result<Vec<Change>, String> {
    let o = doc.get(like).ok_or("a function is gone")?;
    let tag = crate::device_tag::blocks_of(o);
    crate::function::create(doc, root, key, &tag, completion).map(|(_, c)| c)
}

fn run(
    key: &str,
    doc: &Document,
    root: ObjectId,
    completion: &crate::device_tag::Completion,
) -> Result<(Vec<Change>, usize), String> {
    let mut out = Vec::new();
    let mut n = 0;
    match key {
        // PRJ-045: an unplaced definition for each strip with terminals but none.
        "terminals.missing_strip_definitions" => {
            let def = crate::function_definitions::library()
                .definitions
                .iter()
                .find(|d| d.report == ReportRole::TerminalStrip && !d.deprecated)
                .map(|d| d.key.clone())
                .ok_or("no terminal strip definition is known")?;
            for s in crate::terminal::strips(doc, completion) {
                if s.definition.is_none()
                    && let Some(first) = s.terminals.first()
                {
                    out.extend(like(doc, root, &def, *first, completion)?);
                    n += 1;
                }
            }
        }
        // PRJ-045: terminals sharing a designation within their strip get the flag.
        "terminals.allow_same_designations" => {
            for s in crate::terminal::strips(doc, completion) {
                let mut by: BTreeMap<&str, Vec<ObjectId>> = BTreeMap::new();
                for t in s.terminals.iter().filter_map(|t| doc.get(*t)) {
                    let d = crate::terminal::designation(t);
                    if !d.is_empty() {
                        by.entry(d).or_default().push(t.id);
                    }
                }
                for id in by.into_values().filter(|v| v.len() > 1).flatten() {
                    let set = doc
                        .get(id)
                        .and_then(|o| o.get(crate::terminal::ALLOW_SAME_KEY))
                        == Some(&Value::Bool(true));
                    if !set {
                        out.push(Change::set(
                            id,
                            crate::terminal::ALLOW_SAME_KEY,
                            Value::Bool(true),
                        ));
                        n += 1;
                    }
                }
            }
        }
        // PRJ-045: plug definitions by the pins' genders, at most two a plug.
        "plugs.missing_definitions" => {
            for p in crate::plug::plugs(doc, completion) {
                let Some(first) = p.pins.first() else {
                    continue;
                };
                let genders: BTreeSet<PinEnd> = p
                    .pins
                    .iter()
                    .filter_map(|x| doc.get(*x))
                    .map(crate::plug::gender)
                    .collect();
                let ends: Vec<PinEnd> = if genders.contains(&PinEnd::Combined) {
                    vec![PinEnd::Combined]
                } else {
                    genders.into_iter().collect()
                };
                let mut have = p.definitions.len();
                for e in ends {
                    if have >= 2 || !crate::plug::can_generate(doc, &p, e) {
                        continue;
                    }
                    let Some(def) = crate::plug::plug_definition_of(e) else {
                        continue;
                    };
                    out.extend(like(doc, root, &def, *first, completion)?);
                    have += 1;
                    n += 1;
                }
            }
        }
        _ => {}
    }
    Ok((out, n))
}
