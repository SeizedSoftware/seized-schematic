//! Importing pre-planning data (T7.31, ADR-0113; spec PRE-037): segment lists read from a
//! table, mapped to segments by a field assignment scheme, compared with the segments below
//! a target segment, and applied row by row with the actions of the synchronisation.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::segments as sg;
use crate::sync::{Action, Status};
use crate::value::{DisplayFormat, Value};

/// The field assignment schemes (PRE-037), user settings.
pub const SCHEMES_SETTING: &str = "user.pre_planning.import.schemes";
/// A segment's automatic generation code; imported ones get [`AUTO_IMPORT`].
pub const AUTO_KEY: &str = "automatically_generated";
/// The automatic generation code of imported segments (PRE-037: "import").
pub const AUTO_IMPORT: i64 = 2;

/// The property that identifies an existing segment by its object ID (PRE-037): it stands at
/// level 0, the levels below it are found by designation.
pub const OBJECT_ID: &str = "object_id";

/// The scheme the last import used, a user setting.
pub const CURRENT_SETTING: &str = "user.pre_planning.import.current";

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

impl Scheme {
    /// Why the scheme cannot be used: an object kind without an identifying property, or an
    /// object ID below level 0.
    pub fn problem(&self) -> Option<String> {
        let used: Vec<&Field> = self
            .fields
            .iter()
            .filter(|f| !f.property.is_empty())
            .collect();
        if used.is_empty() {
            return Some("Assign at least one external field to a property".into());
        }
        for f in &used {
            if f.property == OBJECT_ID && f.level != 0 {
                return Some("An object ID identifies the segment of level 0".into());
            }
            if !used.iter().any(|x| x.level == f.level && x.identifying) {
                return Some("Mark an identifying property at every level".into());
            }
        }
        None
    }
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
    /// Segments with a segment template take its data afterwards, and the segments of its
    /// subordinate templates.
    pub update_from_templates: bool,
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

/// A record of the source: the line it stands in, counted from 1, and its segments by
/// level, lowest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub line: usize,
    pub parts: Vec<Part>,
}

/// The names of `table`'s external fields: its header, or the columns' numbers from 1.
pub fn field_names(table: &[Vec<String>], header: bool) -> Vec<String> {
    if header {
        let first = table.first().into_iter().flatten();
        first.map(|n| n.trim().to_string()).collect()
    } else {
        (1..=table.iter().map(Vec::len).max().unwrap_or(0))
            .map(|k| k.to_string())
            .collect()
    }
}

/// The records of `table` (PRE-037): per data row, its segments by level, lowest first;
/// rows a filter refuses are left out.
pub fn records(table: &[Vec<String>], header: bool, scheme: &Scheme) -> Vec<Record> {
    let names = field_names(table, header);
    let column = |external: &str| names.iter().position(|n| n == external.trim());
    let mut out = Vec::new();
    for (k, row) in table.iter().enumerate().skip(usize::from(header)) {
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
            out.push(Record { line: k + 1, parts });
        }
    }
    out
}

/// A segment's place in a record: the definitions and identifying values down to it.
pub type Path = Vec<(String, Vec<String>)>;

/// A row of the synchronisation (PRE-037): one segment.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The source's line; none for a segment the source lacks.
    pub line: Option<usize>,
    /// The record's segments down to this one, by definition and identifying values.
    pub path: Path,
    pub part: Option<Part>,
    pub project: Option<ObjectId>,
    pub status: Status,
    pub action: Action,
    /// The properties that differ: key and the project's value.
    pub changed: Vec<(String, String)>,
    /// The segment definition's identifying name.
    pub definition: String,
    /// The full designation, as it is or will be.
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

/// The object ID `p` is identified by, when it is.
fn object_id(p: &Part) -> Option<&str> {
    let named = p.identifying.iter().any(|k| k == OBJECT_ID);
    let value = p.props.iter().find(|(k, _)| k == OBJECT_ID);
    named.then(|| value.map_or("", |(_, v)| v.as_str()))
}

fn matches(o: &Object, p: &Part) -> bool {
    (p.definition.is_empty() || o.text(sg::DEFINITION_KEY) == p.definition)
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

/// The project's value of `part`'s property `key` at `o` when the source's differs.
fn difference(o: &Object, key: &str, text: &str, fmt: &DisplayFormat) -> Option<String> {
    if key == OBJECT_ID {
        return None;
    }
    let mine = o.get(key);
    let mine_text = mine.map(|v| v.display(fmt)).unwrap_or_default();
    let def = crate::props::PropertyRegistry::shared().get(&o.class, key);
    // What the property cannot take differs: applying it reports why.
    let same = match def.map(|d| crate::props::parse_value(d, text, mine, &fmt.lang)) {
        Some(Ok(Some(v))) => Some(&v) == mine,
        Some(Ok(None)) => mine_text.is_empty(),
        _ => false,
    };
    (!same).then_some(mine_text)
}

/// The synchronisation of `records` with the segments below `target` (PRE-037).
pub fn compare(
    doc: &Document,
    target: ObjectId,
    records: &[Record],
    o: &Options,
    fmt: &DisplayFormat,
) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut seen: std::collections::BTreeSet<ObjectId> = Default::default();
    // New segments join it, so that they have full designations too.
    let mut scratch = doc.clone();
    let mut placed: Vec<(Path, Option<ObjectId>, Option<ObjectId>)> = Vec::new();
    for record in records {
        let mut parent = Some(target);
        // Where new segments hang in `scratch`.
        let mut above = Some(target);
        let mut path: Path = Vec::new();
        for part in &record.parts {
            path.push(key_of(part));
            if let Some((_, r, new)) = placed.iter().find(|(p, ..)| *p == path) {
                (parent, above) = (*r, *new);
                continue;
            }
            let by_id = object_id(part);
            let found: Vec<&Object> = if let Some(id) = by_id {
                ObjectId::parse(id)
                    .and_then(|id| doc.get(id))
                    .filter(|o| o.class == sg::CLASS)
                    .into_iter()
                    .collect()
            } else {
                parent
                    .map(|p| {
                        sg::children(doc, p)
                            .into_iter()
                            .filter(|c| matches(c, part))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let (status, project, changed) = match found.as_slice() {
                // An unknown object ID or definition says nothing to create (PRE-037).
                [] if by_id.is_some() || sg::definition(doc, &part.definition).is_none() => {
                    (Status::Invalid, None, Vec::new())
                }
                [] => (Status::New, None, Vec::new()),
                [one] => {
                    seen.insert(one.id);
                    let changed: Vec<(String, String)> = part
                        .props
                        .iter()
                        .filter_map(|(k, v)| Some((k.clone(), difference(one, k, v, fmt)?)))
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
            above = match (status, above) {
                (Status::New, Some(p)) => {
                    let found = part.props.iter().find(|(k, _)| k == sg::DESIGNATION_KEY);
                    let designation = found.map_or("", |(_, v)| v.as_str());
                    let made = sg::new_segment(&scratch, p, &part.definition, designation);
                    made.ok().map(|(id, ch)| {
                        crate::compress::apply_to(&mut scratch, &ch);
                        id
                    })
                }
                _ => project,
            };
            let shown = above.and_then(|id| scratch.get(id));
            let name = shown.map_or_else(
                || key_of(part).1.join(" "),
                |o| sg::full_designation(&scratch, o),
            );
            let definition = shown.map_or(part.definition.as_str(), |o| o.text(sg::DEFINITION_KEY));
            parent = project;
            placed.push((path.clone(), parent, above));
            rows.push(Row {
                line: Some(record.line),
                definition: definition.to_string(),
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
        .flat_map(|r| &r.parts)
        .map(|p| p.definition.as_str())
        .collect();
    // Object IDs name segments anywhere: what is not named is not missing.
    let mut parts = records.iter().flat_map(|r| &r.parts);
    let by_id = parts.any(|p| object_id(p).is_some());
    let mut todo = if by_id { Vec::new() } else { vec![target] };
    while let Some(id) = todo.pop() {
        for c in sg::children(doc, id) {
            todo.push(c.id);
            if definitions.contains(c.text(sg::DEFINITION_KEY)) && !seen.contains(&c.id) {
                rows.push(Row {
                    line: None,
                    definition: c.text(sg::DEFINITION_KEY).to_string(),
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

/// What gives segment `o` of `doc` property `key` as `text`: a segment template is assigned
/// with its own data (PRE-037), everything else read as its type.
fn give(
    doc: &Document,
    o: &Object,
    key: &str,
    text: &str,
    lang: &crate::value::Lang,
) -> Result<Vec<Change>, String> {
    use crate::segment_template as st;
    if key == OBJECT_ID {
        return Ok(Vec::new());
    }
    if key == st::SEGMENT_KEY && !text.is_empty() {
        let t = st::find_kind(doc, st::Kind::Segment, text)
            .ok_or_else(|| format!("Segment template {text} does not exist"))?;
        return st::assign(doc, o.id, t.id);
    }
    Ok(set(o, key, text, lang)?.into_iter().collect())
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
    if def.read_only {
        return Err(format!("The program sets {}", def.name));
    }
    let value = crate::props::parse_value(def, text, o.get(key), lang)?;
    Ok(Some(Change::SetProp {
        id: o.id,
        key: key.into(),
        slot: 0,
        value,
    }))
}

/// The changes of `rows`' actions below `target` (PRE-037), parents first, and what failed;
/// with `skip_errors` a row that fails is left out, else the first failure aborts.
/// `from_templates`: see [`Options::update_from_templates`].
pub fn apply(
    doc: &Document,
    target: ObjectId,
    rows: &[Row],
    skip_errors: bool,
    from_templates: bool,
    lang: &crate::value::Lang,
) -> Result<(Vec<Change>, Vec<String>), String> {
    let mut failed = Vec::new();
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
                // The template first: the row's own values win over its presets.
                let mut draft = crate::draft::Draft::new(&scratch);
                draft.apply(ch.clone());
                let mut props: Vec<_> = part
                    .props
                    .iter()
                    .filter(|(k, _)| k != sg::DESIGNATION_KEY)
                    .collect();
                props.sort_by_key(|(k, _)| k != crate::segment_template::SEGMENT_KEY);
                for (k, v) in props {
                    let more = give(draft.doc(), &o, k, v, lang)?;
                    draft.apply(more.clone());
                    ch.extend(more);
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
                let given = r.part.iter().flat_map(|p| &p.props);
                for (k, v) in given.filter(|(k, _)| r.changed.iter().any(|(c, _)| c == k)) {
                    ch.extend(give(&scratch, o, k, v, lang)?);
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
            Err(e) if skip_errors => failed.push(format!("{}: {e}", r.name)),
            Err(e) => return Err(format!("{}: {e}", r.name)),
        }
    }
    if from_templates {
        use crate::segment_template as st;
        let touched = rows
            .iter()
            .filter(|r| r.action != Action::None)
            .filter_map(|r| {
                let new = made.iter().find(|(p, _)| *p == r.path).map(|(_, id)| *id);
                new.or(r.project)
            });
        let templates: std::collections::BTreeSet<ObjectId> = touched
            .filter_map(|id| st::segment_template(&scratch, scratch.get(id)?).map(|t| t.id))
            .collect();
        for t in templates {
            let ch = st::update_segments(&scratch, t)?;
            push(&mut scratch, &mut out, ch);
        }
    }
    Ok((out, failed))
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
        let fmt = DisplayFormat::new(lang.clone(), lang.clone());
        let first = read_text("Area;Motor;Text\nA1;M1;Pump\n", ';');
        let rec = records(&first, true, &scheme());
        let rows = compare(&s.doc, root, &rec, &Options::default(), &fmt);
        let (ch, _) = apply(&s.doc, root, &rows, false, false, &lang).unwrap();
        s.commit("first import", ch).unwrap();
        // A1 and M1 exist; the new file changes M1's text and adds M2, M3 and area A2's M4.
        let second = read_text(
            "Area;Motor;Text\nA1;M1;Fan\nA1;M2;Pump\nA1;M3;Pump\nA2;M4;Pump\n",
            ';',
        );
        let rec = records(&second, true, &scheme());
        let rows = compare(
            &s.doc,
            root,
            &rec,
            &Options {
                overwrite: true,
                ..Default::default()
            },
            &fmt,
        );
        let count = |st: Status| rows.iter().filter(|r| r.status == st).count();
        assert_eq!(count(Status::Changed), 1);
        assert_eq!(count(Status::New), 4, "M2, M3, A2 and M4");
        assert_eq!(count(Status::Identical), 1, "A1");
        let (ch, _) = apply(&s.doc, root, &rows, false, false, &lang).unwrap();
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
        let rec = records(&third, true, &scheme());
        let rows = compare(
            &s.doc,
            root,
            &rec,
            &Options {
                update_only: true,
                ..Default::default()
            },
            &fmt,
        );
        assert!(
            apply(&s.doc, root, &rows, false, false, &lang)
                .unwrap()
                .0
                .is_empty()
        );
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
            &fmt,
        );
        assert!(
            rows.iter()
                .any(|r| r.status == Status::Deleted && r.action == Action::Delete)
        );
    }

    #[test]
    fn object_ids_identify_and_templates_fill_what_is_imported() {
        // PRE-037: level 0 by object ID, subordinates by designation; an assigned segment
        // template gives its own data, nested segments only with the option.
        use crate::segment_template as st;
        let (mut s, root) = project();
        let lang = crate::value::Lang::new("en");
        let fmt = DisplayFormat::new(lang.clone(), lang.clone());
        let structure = sg::Basic::StructureSegment.builtin_name();
        let object = sg::Basic::PlanningObject.builtin_name();
        let facility = "technical_facility";
        let (area, ch) = sg::new_segment(&s.doc, root, &structure, "A1").unwrap();
        s.commit("area", vec![ch]).unwrap();
        let mut pump = st::Template::new(st::Kind::Segment, "Pump", &object);
        pump.values
            .insert(facility.into(), Value::Text("ACME".into()));
        pump.children = vec!["Motor".into()];
        for t in [st::Template::new(st::Kind::Segment, "Motor", &object), pump] {
            let (_, ch) = st::create(&s.doc, root, &t).unwrap();
            s.commit_system("template", ch).unwrap();
        }
        let field = |external: &str, level, property: &str, identifying| Field {
            external: external.into(),
            level,
            definition: if level == 0 {
                String::new()
            } else {
                object.clone()
            },
            property: property.into(),
            identifying,
            filter: String::new(),
        };
        let scheme = Scheme {
            fields: vec![
                field("ID", 0, OBJECT_ID, true),
                field("Name", 1, sg::DESIGNATION_KEY, true),
                field("Template", 1, st::SEGMENT_KEY, false),
            ],
        };
        assert_eq!(scheme.problem(), None);
        let text = format!("ID;Name;Template\n{};P1;Pump\nunknown;P2;Pump\n", area);
        let rec = records(&read_text(&text, ';'), true, &scheme);
        let rows = compare(&s.doc, root, &rec, &Options::default(), &fmt);
        let status: Vec<_> = rows.iter().map(|r| r.status).collect();
        assert_eq!(
            status[..3],
            [Status::Identical, Status::New, Status::Invalid]
        );
        assert!(rows.iter().all(|r| r.status != Status::Deleted));
        for (nested, count) in [(false, 0), (true, 1)] {
            let (ch, _) = apply(&s.doc, root, &rows, true, nested, &lang).unwrap();
            let mut draft = crate::draft::Draft::new(&s.doc);
            draft.apply(ch);
            let p1 = sg::children(draft.doc(), area)[0].clone();
            assert_eq!(p1.text(sg::DESIGNATION_KEY), "P1");
            assert_eq!(p1.text(facility), "ACME");
            assert_eq!(sg::children(draft.doc(), p1.id).len(), count);
        }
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
