//! Device and routing-connection list import (T8.13, ADR-0130; spec MFG-034, MFG-035): a
//! table mapped by a field assignment scheme into a harness exchange file, compared with the
//! project and applied by the exchange's synchronisation, with parts looked up and assigned.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::device_tag::Completion;
use crate::harness_exchange::{self as hx, File, FileConnection, FileEnd, FileFunction, Item};
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::sync::{Action, Status};
use crate::value::{DisplayFormat, Lang};

/// The field assignment schemes of device lists and of wiring lists (MFG-034): project
/// settings.
pub const DEVICE_SCHEMES_SETTING: &str = "project.list_import.device_schemes";
pub const CONNECTION_SCHEMES_SETTING: &str = "project.list_import.connection_schemes";

/// The import's own fields, beside property keys.
pub const DT: &str = "info:dt_full";
pub const PART_NUMBER: &str = "info:part_number";
pub const ORDER_NUMBER: &str = "info:order_number";
pub const TYPE_DESIGNATION: &str = "info:type_designation";
pub const DEFINITION: &str = "info:definition";
pub const SOURCE_DT: &str = "info:source_dt";
pub const SOURCE_POINT: &str = "info:source_point";
pub const TARGET_DT: &str = "info:target_dt";
pub const TARGET_POINT: &str = "info:target_point";

/// The import's own fields with their labels, as the field assignment offers them.
pub const OWN_FIELDS: [(&str, &str); 9] = [
    (DT, "Device tag (full)"),
    (PART_NUMBER, "Part number"),
    (ORDER_NUMBER, "Order number"),
    (TYPE_DESIGNATION, "Type number"),
    (DEFINITION, "Function definition"),
    (SOURCE_DT, "Source"),
    (SOURCE_POINT, "Source point"),
    (TARGET_DT, "Target"),
    (TARGET_POINT, "Target point"),
];

/// What a list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Devices,
    Connections,
}

impl Kind {
    pub fn setting(self) -> &'static str {
        match self {
            Kind::Devices => DEVICE_SCHEMES_SETTING,
            Kind::Connections => CONNECTION_SCHEMES_SETTING,
        }
    }
}

/// A row of the field assignment (MFG-034): a source column and the property it fills.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    /// The column header, or its 1-based number without headers.
    pub external: String,
    /// A property key or one of the import's own fields; empty: ignored.
    pub property: String,
}

/// A field assignment scheme (MFG-034).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scheme {
    #[serde(default)]
    pub fields: Vec<Field>,
}

/// The predefined "Default" scheme of `kind`.
pub fn default_scheme(kind: Kind) -> Scheme {
    let pairs: &[(&str, &str)] = match kind {
        Kind::Devices => &[("Device tag", DT), ("Part number", PART_NUMBER)],
        Kind::Connections => &[
            ("Source", SOURCE_DT),
            ("Source point", SOURCE_POINT),
            ("Target", TARGET_DT),
            ("Target point", TARGET_POINT),
        ],
    };
    Scheme {
        fields: pairs
            .iter()
            .map(|(e, p)| Field {
                external: e.to_string(),
                property: p.to_string(),
            })
            .collect(),
    }
}

/// A data row: property or own field, value. Empty cells are left out.
pub type Record = BTreeMap<String, String>;

/// The records of `table` (MFG-034), its first row the headers when `header`.
pub fn records(table: &[Vec<String>], header: bool, scheme: &Scheme) -> Vec<Record> {
    let names: Vec<String> = if header {
        table.first().cloned().unwrap_or_default()
    } else {
        (1..=table.iter().map(Vec::len).max().unwrap_or(0))
            .map(|k| k.to_string())
            .collect()
    };
    let column = |external: &str| names.iter().position(|n| n.trim() == external.trim());
    table
        .iter()
        .skip(usize::from(header))
        .map(|row| {
            scheme
                .fields
                .iter()
                .filter(|f| !f.property.is_empty())
                .filter_map(|f| {
                    let v = row.get(column(&f.external)?)?.trim();
                    (!v.is_empty()).then(|| (f.property.clone(), v.to_string()))
                })
                .collect::<Record>()
        })
        .filter(|r| !r.is_empty())
        .collect()
}

fn own(key: &str) -> bool {
    key.starts_with("info:")
}

fn properties(r: &Record) -> BTreeMap<String, String> {
    r.iter()
        .filter(|(k, _)| !own(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// The part of record `r` in parts database `central` (MFG-034): by part number, else by
/// order number, else by type designation.
pub fn find_part<'a>(central: &'a Document, r: &Record) -> Option<&'a Object> {
    if let Some(n) = r.get(PART_NUMBER)
        && let Some(p) = crate::parts::find(central, n, "")
    {
        return Some(p);
    }
    for (field, key) in [
        (ORDER_NUMBER, "part.order_number"),
        (TYPE_DESIGNATION, "part.type_number"),
    ] {
        if let Some(v) = r.get(field)
            && let Some(p) = crate::parts::parts(central).find(|p| p.text(key) == v)
        {
            return Some(p);
        }
    }
    None
}

/// A device list read (MFG-034): the exchange file and each DT's part (number, variant).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub file: File,
    pub parts: BTreeMap<String, (String, String)>,
}

/// The exchange file of `records` of `kind`, parts looked up in `central`.
pub fn read(records: &[Record], kind: Kind, central: Option<&Document>) -> Result<Read, String> {
    let mut out = Read::default();
    for r in records {
        match kind {
            Kind::Devices => {
                let dt = r
                    .get(DT)
                    .ok_or("Assign a column to the full device tag: the devices need it")?;
                let part = central.and_then(|c| find_part(c, r));
                let mut definition = r.get(DEFINITION).cloned().unwrap_or_default();
                if let (Some(p), Some(c)) = (part, central) {
                    let pp = crate::parts::Part(p);
                    out.parts.insert(
                        dt.clone(),
                        (pp.number().to_string(), pp.variant().to_string()),
                    );
                    if definition.is_empty()
                        && let Some(t) = pr::main_template(c, p)
                    {
                        definition = t.text(crate::function_template::DEFINITION_KEY).to_string();
                    }
                }
                out.file.functions.push(FileFunction {
                    dt: dt.clone(),
                    definition,
                    properties: properties(r),
                    ..Default::default()
                });
            }
            Kind::Connections => {
                let end = |dt: &str, point: &str| FileEnd {
                    dt: r.get(dt).cloned().unwrap_or_default(),
                    point: r.get(point).cloned().unwrap_or_default(),
                };
                out.file.connections.push(FileConnection {
                    source: end(SOURCE_DT, SOURCE_POINT),
                    target: end(TARGET_DT, TARGET_POINT),
                    properties: properties(r),
                    ..Default::default()
                });
            }
        }
    }
    Ok(out)
}

fn full_dt(o: &Object, c: &Completion) -> String {
    crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax)
}

/// The part numbers function `id` carries, joined.
fn part_numbers(doc: &Document, id: ObjectId) -> String {
    pr::rows(doc, id)
        .iter()
        .map(|r| r.number.clone())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The synchronisation of list `read` with the project (MFG-035): the exchange's rows, a
/// function whose parts lack the list's part Changed.
pub fn compare(
    doc: &Document,
    read: &Read,
    kind: Kind,
    c: &Completion,
    fmt: &DisplayFormat,
) -> Vec<hx::Row> {
    let scope = match kind {
        Kind::Devices => hx::Scope::Devices,
        Kind::Connections => hx::Scope::Connections,
    };
    let mut rows = hx::compare(doc, &read.file, c, fmt, scope);
    for r in &mut rows {
        let (Item::Function(Some(f)), Some(id)) = (&r.item, r.project) else {
            continue;
        };
        let Some((number, _)) = read.parts.get(&f.dt) else {
            continue;
        };
        let mine = part_numbers(doc, id);
        if !pr::rows(doc, id).iter().any(|x| &x.number == number) {
            r.changed.push((PART_NUMBER.into(), number.clone(), mine));
            if r.status == Status::Identical {
                r.status = Status::Changed;
                r.action = Action::Change;
            }
        }
    }
    rows
}

/// The changes applying `rows` (MFG-035): the exchange's, then the parts of imported and
/// changed functions copied from `central` into the project and assigned.
pub fn apply(
    doc: &Document,
    read: &Read,
    rows: &[hx::Row],
    central: Option<&Document>,
    c: &Completion,
    options: &crate::connection::Options,
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    for r in rows.iter().filter(|r| r.action == Action::Import) {
        if let Item::Function(Some(f)) = &r.item
            && f.definition.is_empty()
        {
            return Err(format!(
                "{}: neither a function definition nor a part with a main function is given",
                f.dt
            ));
        }
    }
    let mut out = hx::apply(doc, rows, c, options, lang)?;
    let mut scratch = doc.clone();
    for ch in &out {
        crate::compress::apply_to(&mut scratch, ch);
    }
    let wanted: Vec<(String, (String, String))> = rows
        .iter()
        .filter(|r| matches!(r.action, Action::Import | Action::Change))
        .filter_map(|r| match &r.item {
            Item::Function(Some(f)) => Some((f.dt.clone(), read.parts.get(&f.dt)?.clone())),
            _ => None,
        })
        .collect();
    if wanted.is_empty() {
        return Ok(out);
    }
    let central = central.ok_or("no parts database is open")?;
    let parts: Vec<(String, String)> = wanted.iter().map(|(_, p)| p.clone()).collect();
    let stored = pr::store_parts(&scratch, central, &parts)?;
    for ch in &stored {
        crate::compress::apply_to(&mut scratch, ch);
    }
    out.extend(stored);
    for (dt, (number, variant)) in wanted {
        let Some(f) = scratch
            .of_class(crate::function::CLASS)
            .find(|o| full_dt(o, c) == dt)
            .map(|o| o.id)
        else {
            continue;
        };
        if pr::rows(&scratch, f).iter().any(|x| x.number == number) {
            continue;
        }
        let sets = pr::set_rows(&scratch, f, &[pr::Row::new(&number, &variant)])?;
        for ch in &sets {
            crate::compress::apply_to(&mut scratch, ch);
        }
        out.extend(sets);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::function_template;
    use crate::identifier::Block;
    use crate::parts;
    use crate::props::{PropertyRegistry, class};

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    fn fmt() -> DisplayFormat {
        let s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        DisplayFormat::from_settings(&s, Lang::new("en"))
    }

    /// A parts database with contactor 3RT (main template: a coil), order number 3RT-1.
    fn central() -> Session {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("C");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (p, c) = parts::new_part(&s.doc, root_id, "SIE.3RT", "").unwrap();
        s.commit("part", vec![c]).unwrap();
        let coil = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && d.main && d.key.contains("/coil/coil_2"))
            .unwrap()
            .key
            .clone();
        let (_, c) = function_template::add(&s.doc, p, &coil).unwrap();
        s.commit("template", vec![c]).unwrap();
        s.commit(
            "order",
            vec![Change::set(
                p,
                "part.order_number",
                crate::value::Value::Text("3RT-1".into()),
            )],
        )
        .unwrap();
        s
    }

    /// A project with device -K9, which no list names.
    fn project(c: &Completion) -> Session {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (_, ch) =
            crate::function::create(&s.doc, root_id, COIL, &[(Block::Device, "K9".into())], c)
                .unwrap();
        s.commit("f", ch).unwrap();
        s
    }

    fn table(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    }

    #[test]
    fn a_list_of_tags_and_part_numbers_gives_unplaced_devices() {
        // MFG-034 AC; MFG-035 AC: the Delete action on an Additional device removes it.
        let c = Completion::default();
        let mut s = project(&c);
        let central = central();
        let t = table(&[
            &["Device tag", "Part number", "Order"],
            &["-K1", "SIE.3RT", ""],
            &["-K2", "", "3RT-1"],
        ]);
        let mut scheme = default_scheme(Kind::Devices);
        scheme.fields.push(Field {
            external: "Order".into(),
            property: ORDER_NUMBER.into(),
        });
        let recs = records(&t, true, &scheme);
        assert_eq!(recs.len(), 2);
        let read = read(&recs, Kind::Devices, Some(&central.doc)).unwrap();
        assert_eq!(read.parts.len(), 2, "K2 by its order number");
        let mut rows = compare(&s.doc, &read, Kind::Devices, &c, &fmt());
        let status: Vec<(String, Status)> =
            rows.iter().map(|r| (r.name.clone(), r.status)).collect();
        assert_eq!(
            status,
            [
                ("-K1".to_string(), Status::New),
                ("-K2".to_string(), Status::New),
                ("-K9".to_string(), Status::Deleted),
            ]
        );
        rows[2].action = Action::Delete;
        let options = crate::connection::Options::default();
        let ch = apply(
            &s.doc,
            &read,
            &rows,
            Some(&central.doc),
            &c,
            &options,
            &Lang::new("en"),
        )
        .unwrap();
        s.commit("import", ch).unwrap();
        let devices: Vec<String> = crate::function::devices(&s.doc, &c)
            .into_iter()
            .map(|d| d.tag)
            .collect();
        assert_eq!(devices, ["-K1", "-K2"], "K9 deleted");
        for d in crate::function::devices(&s.doc, &c) {
            let f = d.main.unwrap();
            assert!(!crate::function::Function(s.doc.get(f).unwrap()).is_placed(&s.doc));
            assert_eq!(pr::rows(&s.doc, f)[0].number, "SIE.3RT");
        }
        // Again: identical, without the deleted device.
        let rows = compare(&s.doc, &read, Kind::Devices, &c, &fmt());
        assert!(
            rows.iter().all(|r| r.status == Status::Identical),
            "{rows:?}"
        );
        // The full device tag is required.
        let bare = records(&t, true, &Scheme::default());
        assert!(bare.is_empty());
        let no_dt = vec![Record::from([(
            PART_NUMBER.to_string(),
            "SIE.3RT".to_string(),
        )])];
        assert!(read_err(&no_dt).contains("full device tag"));
    }

    fn read_err(r: &[Record]) -> String {
        read(r, Kind::Devices, None).unwrap_err()
    }

    #[test]
    fn a_wiring_list_creates_connections_between_existing_ends_only() {
        // MFG-034: unrouted connections where both ends exist; MFG-035: Invalid otherwise.
        let c = Completion::default();
        let mut s = project(&c);
        let root = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let (_, ch) =
            crate::function::create(&s.doc, root, COIL, &[(Block::Device, "K1".into())], &c)
                .unwrap();
        s.commit("f", ch).unwrap();
        for f in s
            .doc
            .of_class(crate::function::CLASS)
            .map(|o| o.id)
            .collect::<Vec<_>>()
        {
            s.commit_system(
                "points",
                vec![Change::SetProp {
                    id: f,
                    key: crate::symbol::POINT_DESIGNATION.into(),
                    slot: 1,
                    value: Some(crate::value::Value::Text("A1".into())),
                }],
            )
            .unwrap();
        }
        let t = table(&[
            &["Source", "Source point", "Target", "Target point"],
            &["-K1", "A1", "-K9", "A1"],
            &["-K1", "A1", "-K7", "A1"],
        ]);
        let recs = records(&t, true, &default_scheme(Kind::Connections));
        let read = read(&recs, Kind::Connections, None).unwrap();
        let rows = compare(&s.doc, &read, Kind::Connections, &c, &fmt());
        let status: Vec<Status> = rows.iter().map(|r| r.status).collect();
        assert_eq!(status, [Status::New, Status::Invalid]);
        let options = crate::connection::Options::default();
        let ch = apply(&s.doc, &read, &rows, None, &c, &options, &Lang::new("en")).unwrap();
        s.commit("import", ch).unwrap();
        assert_eq!(crate::connection::connections(&s.doc).count(), 1);
    }
}
