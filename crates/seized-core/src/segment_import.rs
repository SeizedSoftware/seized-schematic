//! Importing pre-planning data (T7.31, ADR-0113; spec PRE-037): segment lists read from a
//! table, mapped to segments by a field assignment scheme, compared with the segments below
//! a target segment, and applied row by row with the actions of the synchronisation.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::segments as sg;
use crate::sync::{Action, Status};
use crate::value::Value;

/// The field assignment schemes (PRE-037), user settings.
pub const SCHEMES_SETTING: &str = "user.pre_planning.import.schemes";
/// A segment's automatic generation code; imported ones get [`AUTO_IMPORT`].
pub const AUTO_KEY: &str = "automatically_generated";
/// The automatic generation code of imported segments (PRE-037: "import").
pub const AUTO_IMPORT: i64 = 2;

/// A row of the field assignment (PRE-037).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// The column header, or its 1-based number without headers.
    pub external: String,
    /// The hierarchy level of the segment the column fills: equal levels form one segment.
    pub level: u32,
    /// The segment definition created at that level.
    pub definition: String,
    /// The property set; a row without one is ignored.
    pub property: String,
    #[serde(default)]
    pub identifying: bool,
    /// A value the column must have, or a comparison such as `> 100`; empty: any.
    #[serde(default)]
    pub filter: String,
}

/// A field assignment scheme (PRE-037).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    #[serde(default)]
    pub fields: Vec<Field>,
}

/// The import's options (PRE-037), which decide the default actions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Changed planning objects take the source's data.
    pub overwrite: bool,
    /// No new structure segments or planning objects; only existing ones are updated.
    pub update_only: bool,
    /// Segments gone from the source are deleted.
    pub delete_missing: bool,
}

/// A delimited text's table: lines split at `separator` (PRE-037: blank, tab or any single
/// character).
pub fn read_text(text: &str, separator: char) -> Vec<Vec<String>> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            if separator == ' ' {
                l.split_whitespace().map(str::to_string).collect()
            } else {
                l.split(separator).map(|c| c.trim().to_string()).collect()
            }
        })
        .collect()
}

/// Whether `value` passes `filter`: equality, or a comparison of numbers.
fn passes(value: &str, filter: &str) -> bool {
    let f = filter.trim();
    if f.is_empty() {
        return true;
    }
    for op in [">=", "<=", ">", "<", "="] {
        if let Some(rest) = f.strip_prefix(op) {
            let (Ok(v), Ok(x)) = (
                value.trim().replace(',', ".").parse::<f64>(),
                rest.trim().replace(',', ".").parse::<f64>(),
            ) else {
                return op == "=" && value.trim() == rest.trim();
            };
            return match op {
                ">=" => v >= x,
                "<=" => v <= x,
                ">" => v > x,
                "<" => v < x,
                _ => v == x,
            };
        }
    }
    value.trim() == f
}

/// One segment of a record: its level, definition and properties.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub level: u32,
    pub definition: String,
    pub props: Vec<(String, String)>,
    pub identifying: Vec<String>,
}

/// The records of `table` (PRE-037): per data row, its segments by level, lowest first;
/// rows a filter refuses are left out.
pub fn records(
    table: &[Vec<String>],
    header: bool,
    scheme: &Scheme,
) -> Result<Vec<Vec<Part>>, String> {
    let names: Vec<String> = if header {
        table.first().cloned().unwrap_or_default()
    } else {
        (1..=table.iter().map(Vec::len).max().unwrap_or(0))
            .map(|k| k.to_string())
            .collect()
    };
    let column = |external: &str| names.iter().position(|n| n.trim() == external.trim());
    let mut out = Vec::new();
    for row in table.iter().skip(usize::from(header)) {
        let value = |f: &Field| {
            column(&f.external)
                .and_then(|k| row.get(k))
                .map(|v| v.trim().to_string())
        };
        if scheme
            .fields
            .iter()
            .any(|f| !passes(&value(f).unwrap_or_default(), &f.filter))
        {
            continue;
        }
        let mut parts: Vec<Part> = Vec::new();
        for f in scheme.fields.iter().filter(|f| !f.property.is_empty()) {
            let Some(v) = value(f) else { continue };
            let part = match parts.iter_mut().find(|p| p.level == f.level) {
                Some(p) => p,
                None => {
                    parts.push(Part {
                        level: f.level,
                        definition: f.definition.clone(),
                        props: Vec::new(),
                        identifying: Vec::new(),
                    });
                    parts.last_mut().expect("pushed")
                }
            };
            if f.identifying {
                part.identifying.push(f.property.clone());
            }
            part.props.push((f.property.clone(), v));
        }
        parts.sort_by_key(|p| p.level);
        // The designation identifies where nothing else is marked.
        for p in &mut parts {
            if p.identifying.is_empty() {
                p.identifying.push(sg::DESIGNATION_KEY.to_string());
            }
        }
        if !parts.is_empty() {
            out.push(parts);
        }
    }
    Ok(out)
}

/// A segment's place in a record: the definitions and identifying values down to it.
pub type Path = Vec<(String, Vec<String>)>;

/// A row of the synchronisation (PRE-037): one segment.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The record's segments down to this one, by definition and identifying values.
    pub path: Path,
    pub part: Option<Part>,
    pub project: Option<ObjectId>,
    pub status: Status,
    pub action: Action,
    /// The properties that differ: key, source value, project value.
    pub changed: Vec<(String, String, String)>,
    pub name: String,
}

fn key_of(p: &Part) -> (String, Vec<String>) {
    let values = p
        .identifying
        .iter()
        .map(|k| {
            p.props
                .iter()
                .find(|(x, _)| x == k)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        })
        .collect();
    (p.definition.clone(), values)
}

fn matches(o: &Object, p: &Part) -> bool {
    o.text(sg::DEFINITION_KEY) == p.definition
        && p.identifying.iter().all(|k| {
            let v = p
                .props
                .iter()
                .find(|(x, _)| x == k)
                .map(|(_, v)| v.as_str())
                .unwrap_or("");
            o.text(k) == v
        })
}

/// The synchronisation of `records` with the segments below `target` (PRE-037).
pub fn compare(doc: &Document, target: ObjectId, records: &[Vec<Part>], o: &Options) -> Vec<Row> {
    let fmt_text = |obj: &Object, k: &str| obj.text(k).to_string();
    let mut rows: Vec<Row> = Vec::new();
    let mut seen: std::collections::BTreeSet<ObjectId> = Default::default();
    for record in records {
        let mut parent = Some(target);
        let mut path: Path = Vec::new();
        for part in record {
            path.push(key_of(part));
            if rows.iter().any(|r| r.path == path) {
                parent = rows.iter().find(|r| r.path == path).and_then(|r| r.project);
                continue;
            }
            let found: Vec<&Object> = parent
                .map(|p| {
                    sg::children(doc, p)
                        .into_iter()
                        .filter(|c| matches(c, part))
                        .collect()
                })
                .unwrap_or_default();
            let name = path
                .iter()
                .map(|(_, v)| v.join(" "))
                .collect::<Vec<_>>()
                .join(" / ");
            let (status, project, changed) = match found.as_slice() {
                [] => (Status::New, None, Vec::new()),
                [one] => {
                    seen.insert(one.id);
                    let changed: Vec<(String, String, String)> = part
                        .props
                        .iter()
                        .filter(|(k, v)| fmt_text(one, k) != *v)
                        .map(|(k, v)| (k.clone(), v.clone(), fmt_text(one, k)))
                        .collect();
                    let st = if changed.is_empty() {
                        Status::Identical
                    } else {
                        Status::Changed
                    };
                    (st, Some(one.id), changed)
                }
                _ => (Status::Invalid, None, Vec::new()),
            };
            let action = match status {
                Status::New if o.update_only => Action::None,
                Status::New => Action::Import,
                Status::Changed if o.overwrite => Action::Change,
                _ => Action::None,
            };
            parent = project;
            rows.push(Row {
                path: path.clone(),
                part: Some(part.clone()),
                project,
                status,
                action,
                changed,
                name,
            });
        }
    }
    // Deleted in the source: segments below the target of the definitions the records
    // use that no row matched.
    let definitions: std::collections::BTreeSet<&str> = records
        .iter()
        .flatten()
        .map(|p| p.definition.as_str())
        .collect();
    let mut todo = vec![target];
    while let Some(id) = todo.pop() {
        for c in sg::children(doc, id) {
            todo.push(c.id);
            if definitions.contains(c.text(sg::DEFINITION_KEY)) && !seen.contains(&c.id) {
                rows.push(Row {
                    path: Vec::new(),
                    part: None,
                    project: Some(c.id),
                    status: Status::Deleted,
                    action: if o.delete_missing {
                        Action::Delete
                    } else {
                        Action::None
                    },
                    changed: Vec::new(),
                    name: sg::full_designation(doc, c),
                });
            }
        }
    }
    rows
}

fn set(
    o: &Object,
    key: &str,
    text: &str,
    lang: &crate::value::Lang,
) -> Result<Option<Change>, String> {
    let reg = crate::props::PropertyRegistry::shared();
    let Some(def) = reg.get(&o.class, key) else {
        return Err(format!("Segments have no property {key}"));
    };
    let value = crate::props::parse_value(def, text, o.get(key), lang)?;
    Ok(Some(Change::SetProp {
        id: o.id,
        key: key.into(),
        slot: 0,
        value,
    }))
}

/// The changes of `rows`' actions below `target` (PRE-037), parents first; with
/// `skip_errors` a row that fails is left out, else the first failure aborts.
pub fn apply(
    doc: &Document,
    target: ObjectId,
    rows: &[Row],
    skip_errors: bool,
    lang: &crate::value::Lang,
) -> Result<Vec<Change>, String> {
    let mut scratch = doc.clone();
    let mut out: Vec<Change> = Vec::new();
    let mut made: Vec<(Path, ObjectId)> = Vec::new();
    let push = |scratch: &mut Document, out: &mut Vec<Change>, ch: Vec<Change>| {
        for c in &ch {
            crate::compress::apply_to(scratch, c);
        }
        out.extend(ch);
    };
    for r in rows {
        let result: Result<Vec<Change>, String> = (|| match r.action {
            Action::Import => {
                let part = r.part.as_ref().ok_or("nothing to import")?;
                let parent_path = &r.path[..r.path.len().saturating_sub(1)];
                let parent = if parent_path.is_empty() {
                    target
                } else {
                    made.iter()
                        .find(|(p, _)| p == parent_path)
                        .map(|(_, id)| *id)
                        .or_else(|| {
                            rows.iter()
                                .find(|x| x.path == parent_path)
                                .and_then(|x| x.project)
                        })
                        .ok_or("its superior segment is not imported")?
                };
                let designation = part
                    .props
                    .iter()
                    .find(|(k, _)| k == sg::DESIGNATION_KEY)
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                let (id, insert) =
                    sg::new_segment(&scratch, parent, &part.definition, designation)?;
                let Change::Insert(mut o) = insert else {
                    unreachable!("new_segment inserts");
                };
                o.props.insert_raw(AUTO_KEY, 0, Value::Int(AUTO_IMPORT));
                let mut ch = vec![Change::Insert(o.clone())];
                for (k, v) in part.props.iter().filter(|(k, _)| k != sg::DESIGNATION_KEY) {
                    ch.extend(set(&o, k, v, lang)?);
                }
                made.push((r.path.clone(), id));
                Ok(ch)
            }
            Action::Change => {
                let o = r
                    .project
                    .and_then(|id| scratch.get(id))
                    .ok_or("the segment is gone")?;
                let mut ch = Vec::new();
                for (k, v, _) in &r.changed {
                    ch.extend(set(o, k, v, lang)?);
                }
                Ok(ch)
            }
            Action::Delete => Ok(r
                .project
                .map(|id| crate::segment_tree::delete(&scratch, &[id]))
                .unwrap_or_default()),
            Action::None => Ok(Vec::new()),
        })();
        match result {
            Ok(ch) => push(&mut scratch, &mut out, ch),
            Err(_) if skip_errors => {}
            Err(e) => return Err(format!("{}: {e}", r.name)),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        (s, root_id)
    }

    fn scheme() -> Scheme {
        let structure = sg::Basic::StructureSegment.builtin_name();
        let object = sg::Basic::PlanningObject.builtin_name();
        Scheme {
            fields: vec![
                Field {
                    external: "Area".into(),
                    level: 1,
                    definition: structure,
                    property: sg::DESIGNATION_KEY.into(),
                    identifying: true,
                    filter: String::new(),
                },
                Field {
                    external: "Motor".into(),
                    level: 2,
                    definition: object.clone(),
                    property: sg::DESIGNATION_KEY.into(),
                    identifying: true,
                    filter: String::new(),
                },
                Field {
                    external: "Text".into(),
                    level: 2,
                    definition: object,
                    property: sg::TECHNICAL_KEY.into(),
                    identifying: false,
                    filter: String::new(),
                },
            ],
        }
    }

    #[test]
    fn three_new_rows_and_one_changed_show_exactly_those() {
        // PRE-037 acceptance.
        let (mut s, root) = project();
        let lang = crate::value::Lang::new("en");
        let first = read_text("Area;Motor;Text\nA1;M1;Pump\n", ';');
        let rec = records(&first, true, &scheme()).unwrap();
        let rows = compare(&s.doc, root, &rec, &Options::default());
        let ch = apply(&s.doc, root, &rows, false, &lang).unwrap();
        s.commit("first import", ch).unwrap();
        // A1 and M1 exist; the new file changes M1's text and adds M2, M3 and area A2's M4.
        let second = read_text(
            "Area;Motor;Text\nA1;M1;Fan\nA1;M2;Pump\nA1;M3;Pump\nA2;M4;Pump\n",
            ';',
        );
        let rec = records(&second, true, &scheme()).unwrap();
        let rows = compare(
            &s.doc,
            root,
            &rec,
            &Options {
                overwrite: true,
                ..Default::default()
            },
        );
        let count = |st: Status| rows.iter().filter(|r| r.status == st).count();
        assert_eq!(count(Status::Changed), 1);
        assert_eq!(count(Status::New), 4, "M2, M3, A2 and M4");
        assert_eq!(count(Status::Identical), 1, "A1");
        let ch = apply(&s.doc, root, &rows, false, &lang).unwrap();
        s.commit("second import", ch).unwrap();
        let objects: Vec<&Object> = s
            .doc
            .of_class(sg::CLASS)
            .filter(|o| sg::basic_of(&s.doc, o) == Some(sg::Basic::PlanningObject))
            .collect();
        assert_eq!(objects.len(), 4);
        let m1 = objects
            .iter()
            .find(|o| o.text(sg::DESIGNATION_KEY) == "M1")
            .unwrap();
        assert!(m1.get(AUTO_KEY).is_some());
        // Update only: nothing new appears.
        let third = read_text("Area;Motor;Text\nA1;M9;Pump\n", ';');
        let rec = records(&third, true, &scheme()).unwrap();
        let rows = compare(
            &s.doc,
            root,
            &rec,
            &Options {
                update_only: true,
                ..Default::default()
            },
        );
        assert!(apply(&s.doc, root, &rows, false, &lang).unwrap().is_empty());
        // Delete missing: what the source lacks is deleted.
        let rows = compare(
            &s.doc,
            root,
            &rec,
            &Options {
                delete_missing: true,
                update_only: true,
                ..Default::default()
            },
        );
        assert!(
            rows.iter()
                .any(|r| r.status == Status::Deleted && r.action == Action::Delete)
        );
    }

    #[test]
    fn filters_compare_numbers_and_values() {
        assert!(passes("150", "> 100"));
        assert!(!passes("50", "> 100"));
        assert!(passes("Pump", "Pump"));
        assert!(!passes("Fan", "Pump"));
        assert!(passes("x", ""));
    }
}
