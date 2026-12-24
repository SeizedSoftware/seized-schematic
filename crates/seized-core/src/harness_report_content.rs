//! What a harness report holds (ADR-0159; spec HDOC-053, HDOC-054): the rows its last update
//! found, stored with it. Between two updates a report does not change with the project, so
//! a list that was sent out stays what it was, and [`outdated`] says that the project has
//! moved on.
//!
//! Stored is every value a row has, shown or not, before sorting and filtering: columns,
//! order and filter only choose from it and need no update. What a report asks for (its
//! harnesses, configuration and options) decides the rows, so changing it updates the report
//! in the same step ([`changed`]).

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_report_cells::cell;
use crate::harness_report_keywords as kw;
use crate::harness_report_types as types;
use crate::harness_reports::{RowKind, query, report_type};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The stored content ([`Content`] as JSON).
pub const CONTENT_KEY: &str = "harness_report.content";
/// When it was updated last (HDOC-054).
pub const UPDATED_KEY: &str = "harness_report.updated";

/// Why a report without content is not exported.
pub const NEVER_UPDATED: &str = "The report has no content yet: update it first";

type Cells = BTreeMap<String, String>;

/// A stored row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub kind: RowKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectId>,
    /// The number and variant of its part, empty for none.
    pub part: (String, String),
    /// Whether it is a wire, whose lengths a wire list adds up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wire: bool,
    /// The values of the type's columns, those it has.
    cells: Cells,
}

/// A report's content. The free properties and the master data of a part stand once, however
/// many rows have it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Content {
    pub entries: Vec<Entry>,
    parts: Vec<((String, String), Cells)>,
}

impl Content {
    /// What report `o` finds in the project now.
    pub fn now(doc: &Document, o: &Object) -> Content {
        let Some(t) = report_type(o) else {
            return Content::default();
        };
        let entries = types::entries(doc, &query(doc, o, t));
        let mut seen = HashSet::new();
        let parts = entries
            .iter()
            .filter(|e| seen.insert(&e.part))
            .filter_map(|e| {
                let p = crate::part_reference::stored(doc, &e.part.0, &e.part.1)?;
                let mut cells = Cells::new();
                for (k, v) in kw::part_keywords(p) {
                    cells.entry(k).or_insert(v);
                }
                Some((e.part.clone(), cells))
            })
            .collect();
        let stored = |e: &crate::harness_report_cells::Entry| Entry {
            kind: e.kind,
            object: e.object,
            part: e.part.clone(),
            wire: e
                .object
                .and_then(|id| doc.get(id))
                .is_some_and(|o| o.text(crate::harness_doc::PATH_KIND_KEY) == "wire"),
            cells: t
                .columns()
                .iter()
                .map(|c| (c.key.to_string(), cell(doc, e, &c.key)))
                .filter(|(_, v)| !v.is_empty())
                .collect(),
        };
        Content {
            entries: entries.iter().map(stored).collect(),
            parts,
        }
    }

    /// The content report `o` holds; none before its first update.
    pub fn stored(o: &Object) -> Option<Content> {
        serde_json::from_str(o.get(CONTENT_KEY)?.as_text()?).ok()
    }

    /// The free properties and master data of part `part` (number and variant), by keyword.
    pub fn part_data(&self, part: &(String, String)) -> Option<&BTreeMap<String, String>> {
        let found = self.parts.iter().find(|(p, _)| p == part)?;
        Some(&found.1)
    }

    /// The value of keyword `key` for `e`, empty when it has none.
    pub fn cell(&self, e: &Entry, key: &str) -> String {
        let of_part = key.starts_with(kw::USERDEF_PREFIX) || key.starts_with(kw::MASTER_PREFIX);
        let cells = if of_part {
            self.part_data(&e.part)
        } else {
            Some(&e.cells)
        };
        cells.and_then(|c| c.get(key)).cloned().unwrap_or_default()
    }
}

/// Whether report `o` is out of date (HDOC-054): the project would fill it differently now,
/// or it was never filled.
pub fn outdated(doc: &Document, o: &Object) -> bool {
    Content::stored(o).is_none_or(|c| c != Content::now(doc, o))
}

/// What an update of report `o` stores in [`CONTENT_KEY`].
pub(crate) fn text(doc: &Document, o: &Object) -> String {
    serde_json::to_string(&Content::now(doc, o)).expect("content serializes")
}

/// The changes updating report `o` at `now`.
pub fn update(doc: &Document, o: &Object, now: i64) -> Vec<Change> {
    vec![
        Change::set(o.id, CONTENT_KEY, Value::Text(text(doc, o))),
        Change::set(o.id, UPDATED_KEY, Value::DateTime(now)),
    ]
}

/// `changes` of what report `o` asks for, with the update they call for.
pub fn changed(doc: &Document, o: &Object, changes: Vec<Change>, now: i64) -> Vec<Change> {
    let mut after = o.clone();
    for c in &changes {
        if let Change::SetProp {
            id,
            key,
            slot,
            value,
        } = c
            && *id == o.id
        {
            match value {
                Some(v) => {
                    after.props.insert_raw(key, *slot, v.clone());
                }
                None => {
                    after.props.remove(key, *slot);
                }
            }
        }
    }
    let mut out = changes;
    out.extend(update(doc, &after, now));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_project as hpj;
    use crate::harness_reports::tests::slice;
    use crate::harness_reports::{self as rep, ReportType, Shown};

    fn updated(doc: &mut Document, r: ObjectId, at: i64) {
        let cs = update(doc, doc.get(r).unwrap(), at);
        apply_raw(doc, cs);
    }

    fn names(doc: &Document, r: ObjectId) -> Vec<String> {
        rep::rows(doc.get(r).unwrap())
            .into_iter()
            .map(|r| r.cells[0].clone())
            .collect()
    }

    #[test]
    fn a_report_keeps_its_rows_until_it_is_updated() {
        // HDOC-054: the status, and the rows as of the last update.
        let (mut doc, r) = slice();
        let shown = rep::set_columns(r, &[Shown::new("name"), Shown::new("length")]);
        apply_raw(&mut doc, vec![shown]);
        assert!(outdated(&doc, doc.get(r).unwrap()), "never updated");
        assert!(names(&doc, r).is_empty());
        updated(&mut doc, r, 5);
        assert!(!outdated(&doc, doc.get(r).unwrap()));
        let rows = rep::rows(doc.get(r).unwrap());
        let wire = rows[0].object.unwrap();
        // Renaming its first wire: the report says it is out of date and stays as it was.
        let rename = Change::set(wire, hpj::NAME_KEY, Value::Text("Renamed".into()));
        apply_raw(&mut doc, vec![rename]);
        assert!(outdated(&doc, doc.get(r).unwrap()));
        assert_eq!(rep::rows(doc.get(r).unwrap()), rows);
        let o = doc.get(r).unwrap().clone();
        assert_eq!(o.get(UPDATED_KEY), Some(&Value::DateTime(5)));
        // Its wires and their total outlive the wire itself.
        let mut without = doc.clone();
        without.remove(wire);
        assert_eq!(rep::rows(without.get(r).unwrap()), rows);
        updated(&mut doc, r, 9);
        assert!(!outdated(&doc, doc.get(r).unwrap()));
        assert_eq!(names(&doc, r)[0], "Renamed");
        // Another column needs no update.
        apply_raw(
            &mut doc,
            vec![rep::set_columns(r, &[Shown::new("from_object")])],
        );
        assert!(!outdated(&doc, doc.get(r).unwrap()));
        assert_eq!(names(&doc, r)[0], "X1");
    }

    #[test]
    fn what_a_report_asks_for_updates_it_in_the_same_step() {
        // HDOC-056 AC: the pin rows appear with the option.
        let (mut doc, r) = slice();
        let kind = ReportType::ConnectableObject;
        let cs = vec![
            Change::set(r, rep::TYPE_KEY, Value::Text(kind.key().into())),
            Change::set(r, rep::COLUMNS_KEY, Value::Text("name".into())),
        ];
        let cs = changed(&doc, doc.get(r).unwrap(), cs, 1);
        apply_raw(&mut doc, cs);
        assert_eq!(names(&doc, r).len(), 2);
        let option = rep::set_setting(doc.get(r).unwrap(), "show_pins", true);
        let cs = changed(&doc, doc.get(r).unwrap(), vec![option], 2);
        apply_raw(&mut doc, cs);
        assert_eq!(names(&doc, r).len(), 6);
        assert!(!outdated(&doc, doc.get(r).unwrap()));
    }

    #[test]
    fn the_project_tree_updates_reports_and_leaves_current_ones() {
        // HPRJ-013. A copy of a report is as current as the report.
        let (mut doc, r) = slice();
        let node = hpj::Node::Document(r);
        assert_eq!(hpj::out_of_date(&doc, &node), [r]);
        assert!(
            crate::harness_report_keywords::processing_xml(&doc, doc.get(r).unwrap(), "", "")
                .is_err()
        );
        let group = hpj::Node::Group(r, hpj::DocKind::Report);
        assert!(hpj::commands(&doc, &group, false).contains(&hpj::Command::Update));
        updated(&mut doc, r, 1);
        assert!(hpj::out_of_date(&doc, &node).is_empty());
        let (copies, cs) = hpj::copy_nodes(
            &doc,
            &[hpj::CopyOf {
                id: r,
                parent: None,
                name: "Copy".into(),
            }],
        );
        apply_raw(&mut doc, cs);
        let copy = doc.get(copies[0]).unwrap();
        assert!(!outdated(&doc, copy));
        assert_eq!(rep::rows(copy), rep::rows(doc.get(r).unwrap()));
    }
}
