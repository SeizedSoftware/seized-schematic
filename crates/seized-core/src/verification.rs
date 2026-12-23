//! Project verification (spec PRJ-066…068): an incoming project checked against a
//! comparison project. Its settings, properties, project structure and layers are compared,
//! and a check run is made. The outcome is one row per part with a status, and the details
//! go to message management (`check::numbers::VERIFY_*`).

use std::collections::{BTreeMap, BTreeSet};

use crate::format::Choice;
use crate::layers::Layers;
use crate::object::Document;
use crate::scheme::SchemeSet;
use crate::settings::{Layer, LayerValues, SettingDef};
use crate::value::Value;

crate::format::choice_enum!(
    /// A part of the verification, in the order the results list them (PRJ-068).
    Part {
        Settings = 0 => "Comparison of settings",
        Properties = 1 => "Comparison of properties",
        Structures = 2 => "Comparison of project structures",
        Layers = 3 => "Comparison of layers",
        Checks = 4 => "Project checks",
    }
);

crate::format::choice_enum!(
    /// A part's or the whole verification's outcome (PRJ-068).
    Status {
        Correct = 0 => "All correct",
        Warning = 1 => "Warning",
        NotCompleted = 2 => "Warning: not completed",
    }
);

/// One row of the results (PRJ-068): the part, its status and what it found.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub part: Part,
    pub status: Status,
    pub description: String,
}

/// The overall status: a warning when any part found something, else not completed when a
/// part did not run, else all correct.
pub fn overall(rows: &[Row]) -> Status {
    if rows.iter().any(|r| r.status == Status::Warning) {
        Status::Warning
    } else if rows.iter().any(|r| r.status == Status::NotCompleted) {
        Status::NotCompleted
    } else {
        Status::Correct
    }
}

/// The scheme group of settings comparison schemes (PRJ-067).
pub const SETTINGS_SCHEME_GROUP: &str = "verification.settings";

/// The scheme value listing the compared setting paths, one per line: a path compares that
/// setting and every setting below it.
pub const COMPARED_KEY: &str = "compared";

/// The settings comparison schemes: `Default` compares every project setting.
pub fn settings_schemes() -> SchemeSet {
    SchemeSet::new(
        SETTINGS_SCHEME_GROUP,
        BTreeMap::from([(COMPARED_KEY.to_string(), Value::Text("project".into()))]),
    )
}

/// The setting paths a settings comparison scheme compares.
pub fn compared_paths(values: &BTreeMap<String, Value>) -> Vec<String> {
    values
        .get(COMPARED_KEY)
        .and_then(Value::as_text)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// The scheme values comparing `paths`.
pub fn compared_values(paths: &[String]) -> BTreeMap<String, Value> {
    BTreeMap::from([(COMPARED_KEY.to_string(), Value::Text(paths.join("\n")))])
}

/// Whether setting `path` is `node` or below it (`project.check` covers
/// `project.check.scheme`, not `project.checkpoint`).
pub fn covers(node: &str, path: &str) -> bool {
    path == node
        || path
            .strip_prefix(node)
            .is_some_and(|rest| rest.starts_with(['.', '[']))
}

/// `paths` with `node` (a setting or a group of them) compared or not: a broader entry
/// covering it is spread over the settings of `all` it covers first, so the rest of it stays
/// compared.
pub fn set_compared(paths: &[String], all: &[&str], node: &str, on: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in paths {
        if covers(p, node) && p != node {
            // Spread the broader entry over its settings.
            out.extend(all.iter().filter(|s| covers(p, s)).map(|s| s.to_string()));
        } else {
            out.push(p.clone());
        }
    }
    out.retain(|p| !covers(node, p));
    if on {
        out.push(node.to_string());
    }
    out.sort();
    out.dedup();
    out
}

/// Whether setting or group `node` is compared by `paths`.
pub fn is_compared(paths: &[String], node: &str) -> bool {
    paths.iter().any(|p| covers(p, node))
}

/// A setting that differs (PRJ-066): its path and its value in both projects, as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingDiff {
    pub path: String,
    pub comparison: String,
    pub incoming: String,
}

fn text(v: Option<&Value>) -> String {
    v.map(crate::settings::value_text).unwrap_or_default()
}

/// The project settings covered by `compared` whose values differ between the comparison
/// project's layer and the incoming one's; a value either leaves unset is the default.
pub fn setting_diffs<'a>(
    defs: impl Iterator<Item = &'a SettingDef>,
    compared: &[String],
    comparison: &LayerValues,
    incoming: &LayerValues,
) -> Vec<SettingDiff> {
    let defaults: BTreeMap<&str, &Value> = defs
        .filter(|d| d.layer == Layer::Project)
        .map(|d| (d.path, &d.default))
        .collect();
    let keys: BTreeSet<&str> = defaults
        .keys()
        .copied()
        .chain(comparison.keys().map(String::as_str))
        .chain(incoming.keys().map(String::as_str))
        .filter(|k| compared.iter().any(|c| covers(c, k)))
        .collect();
    keys.into_iter()
        .filter_map(|k| {
            // An indexed value (`path[2]`) unset is its setting's default.
            let base = k.split('[').next().unwrap_or(k);
            let default = defaults.get(base).copied();
            let a = text(comparison.get(k).or(default));
            let b = text(incoming.get(k).or(default));
            (a != b).then(|| SettingDiff {
                path: k.to_string(),
                comparison: a,
                incoming: b,
            })
        })
        .collect()
}

/// The layer differences (PRJ-067): `(layer, what)`, for layers missing from the incoming
/// project or changed in it, and with `report_new` for its new ones.
pub fn layer_diffs(
    comparison: &Layers,
    incoming: &Layers,
    report_new: bool,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for a in comparison.iter() {
        match incoming.iter().find(|b| b.name == a.name) {
            None => out.push((a.name.clone(), "missing".to_string())),
            Some(b) => {
                let theirs: BTreeMap<&str, Value> = crate::layers::values(b).into_iter().collect();
                let changed: Vec<&str> = crate::layers::values(a)
                    .into_iter()
                    .filter(|(k, v)| theirs.get(k) != Some(v))
                    .map(|(k, _)| k)
                    .collect();
                if !changed.is_empty() {
                    out.push((a.name.clone(), format!("changed: {}", changed.join(", "))));
                }
            }
        }
    }
    if report_new {
        for b in incoming.iter() {
            if !comparison.iter().any(|a| a.name == b.name) {
                out.push((b.name.clone(), "new".to_string()));
            }
        }
    }
    out
}

/// The structure identifiers of `doc`: `(block, identifier) -> description`.
fn identifiers(doc: &Document) -> BTreeMap<(String, String), String> {
    use crate::identifier_db as idb;
    doc.of_class(idb::CLASS)
        .map(|o| {
            (
                (
                    o.text(idb::BLOCK_KEY).to_string(),
                    o.text(idb::IDENTIFIER_KEY).to_string(),
                ),
                o.get(idb::DESCRIPTION_KEY)
                    .map(crate::settings::value_text)
                    .unwrap_or_default(),
            )
        })
        .collect()
}

/// The structure identifier differences (PRJ-067: everything of the structure tab, with the
/// structure settings compared as settings): missing, new or with another description.
pub fn identifier_diffs(comparison: &Document, incoming: &Document) -> Vec<String> {
    let (a, b) = (identifiers(comparison), identifiers(incoming));
    let mut out = Vec::new();
    for ((block, id), desc) in &a {
        match b.get(&(block.clone(), id.clone())) {
            None => out.push(format!("identifier {id} ({block}) is missing")),
            Some(d) if d != desc => {
                out.push(format!("identifier {id} ({block}) has another description"))
            }
            Some(_) => {}
        }
    }
    for (block, id) in b.keys() {
        if !a.contains_key(&(block.clone(), id.clone())) {
            out.push(format!("identifier {id} ({block}) is new"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsRegistry;

    #[test]
    fn covered_settings_compare_with_defaults() {
        let reg = SettingsRegistry::standard();
        let path = crate::check::LIMIT_SETTING;
        let mut a = LayerValues::new();
        let b = LayerValues::new();
        // Unset on both sides: equal.
        assert!(setting_diffs(reg.iter(), &["project".into()], &a, &b).is_empty());
        a.insert(path.into(), Value::Int(7));
        let d = setting_diffs(reg.iter(), &["project.check".into()], &a, &b);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].path, path);
        assert_eq!(d[0].comparison, "7");
        // Not compared: no difference.
        assert!(setting_diffs(reg.iter(), &["project.comparison".into()], &a, &b).is_empty());
        assert!(covers("project.check", "project.check.scheme"));
        assert!(!covers("project.check", "project.checkpoint"));
    }

    #[test]
    fn unticking_a_setting_under_a_ticked_group_keeps_the_rest() {
        let all = ["project.a.x", "project.a.y", "project.b.z"];
        let paths = vec!["project".to_string()];
        let v = set_compared(&paths, &all, "project.a.x", false);
        assert_eq!(v, ["project.a.y", "project.b.z"]);
        assert!(!is_compared(&v, "project.a.x") && is_compared(&v, "project.b.z"));
        let v = set_compared(&v, &all, "project.a", true);
        assert_eq!(v, ["project.a", "project.b.z"]);
    }

    #[test]
    fn the_overall_status_follows_the_rows() {
        let row = |status| Row {
            part: Part::Settings,
            status,
            description: String::new(),
        };
        assert_eq!(overall(&[row(Status::Correct)]), Status::Correct);
        assert_eq!(
            overall(&[row(Status::Correct), row(Status::NotCompleted)]),
            Status::NotCompleted
        );
        assert_eq!(
            overall(&[row(Status::NotCompleted), row(Status::Warning)]),
            Status::Warning
        );
        let v = compared_values(&["project.a".into(), "project.b".into()]);
        assert_eq!(compared_paths(&v), ["project.a", "project.b"]);
    }
}
