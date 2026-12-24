//! Device and routing-connection list import (T8.13, ADR-0130; spec MFG-034, MFG-035): a
//! table mapped by a field assignment scheme into a harness exchange file, compared with the
//! project and applied by the exchange's synchronisation, with parts looked up and assigned
//! (ADR-0247: terminals and pins, cables, sides of terminals).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::connection_data as cd;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::harness_exchange::{self as hx, File, FileConnection, FileEnd, FileFunction, Item};
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::sync::{Action, Status};
use crate::terminal;
use crate::value::{DisplayFormat, Lang, Value};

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
pub const SOURCE_SIDE: &str = "info:source_side";
pub const TARGET_SIDE: &str = "info:target_side";
/// All connection point designations of a device, separated by [`SEPARATOR`].
pub const POINTS: &str = "info:point_designations";

/// Between the designations of [`POINTS`].
pub const SEPARATOR: char = '\u{b6}';

/// The import's own fields of `kind` with their labels, as the field assignment offers them.
pub fn own_fields(kind: Kind) -> &'static [(&'static str, &'static str)] {
    match kind {
        Kind::Devices => &[
            (DT, "Device tag (full)"),
            (PART_NUMBER, "Part number"),
            (ORDER_NUMBER, "Order number"),
            (TYPE_DESIGNATION, "Type number"),
            (DEFINITION, "Function definition"),
            (terminal::DESIGNATION_KEY, "Terminal / pin designation"),
            (terminal::LEVEL_KEY, "Level"),
            (POINTS, "Connection point designations (all)"),
        ],
        Kind::Connections => &[
            (SOURCE_DT, "Source"),
            (SOURCE_POINT, "Source point"),
            (SOURCE_SIDE, "Source: internal or external"),
            (TARGET_DT, "Target"),
            (TARGET_POINT, "Target point"),
            (TARGET_SIDE, "Target: internal or external"),
            (DT, "Device tag (full)"),
            (PART_NUMBER, "Part number"),
            (ORDER_NUMBER, "Order number"),
            (TYPE_DESIGNATION, "Type number"),
            (DEFINITION, "Function definition"),
        ],
    }
}

/// What a list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Devices,
    Connections,
}

impl Kind {
    /// The class of what it holds.
    pub fn class(self) -> &'static str {
        match self {
            Kind::Devices => crate::function::CLASS,
            Kind::Connections => crate::connection::CLASS,
        }
    }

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

/// Which rows of a table hold what (MFG-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// The rows before the data.
    pub headers: usize,
    /// The row with the field names, counted from 1; 0: the columns have none.
    pub names: usize,
}

impl Layout {
    /// One row of field names, then the data.
    pub const NAMED: Layout = Layout {
        headers: 1,
        names: 1,
    };
}

/// A data row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// The row of the source, from 1.
    pub line: usize,
    /// Property or own field, value. Empty cells are left out.
    pub values: BTreeMap<String, String>,
    /// A cell has blanks or tabs around its value (MFG-035).
    pub stray: bool,
}

impl Record {
    fn get(&self, key: &str) -> Option<&String> {
        self.values.get(key)
    }

    fn text(&self, key: &str) -> String {
        self.get(key).cloned().unwrap_or_default()
    }
}

/// The names of the columns of `table`; their numbers from 1 where it has none.
pub fn columns(table: &[Vec<String>], layout: Layout) -> Vec<String> {
    let count = table.iter().map(Vec::len).max().unwrap_or(0);
    match layout.names.checked_sub(1).and_then(|k| table.get(k)) {
        Some(names) => names.iter().map(|n| n.trim().to_string()).collect(),
        None => (1..=count).map(|k| k.to_string()).collect(),
    }
}

/// The records of `table` (MFG-034).
pub fn records(table: &[Vec<String>], layout: Layout, scheme: &Scheme) -> Vec<Record> {
    let names = columns(table, layout);
    let fields: Vec<(usize, &str)> = scheme
        .fields
        .iter()
        .filter(|f| !f.property.is_empty())
        .filter_map(|f| {
            let at = names.iter().position(|n| n == f.external.trim())?;
            Some((at, f.property.as_str()))
        })
        .collect();
    table
        .iter()
        .enumerate()
        .skip(layout.headers.max(layout.names))
        .map(|(k, row)| {
            let mut r = Record {
                line: k + 1,
                ..Record::default()
            };
            for (at, property) in &fields {
                let Some(cell) = row.get(*at) else { continue };
                let v = cell.trim();
                if !v.is_empty() {
                    r.stray |= v.len() != cell.len();
                    r.values.insert(property.to_string(), v.to_string());
                }
            }
            r
        })
        .filter(|r| !r.values.is_empty())
        .collect()
}

fn own(key: &str) -> bool {
    key.starts_with("info:")
}

fn properties(r: &Record) -> BTreeMap<String, String> {
    r.values
        .iter()
        .filter(|(k, _)| !own(k) && *k != terminal::DESIGNATION_KEY)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// The parts database and what a part says about a device of it.
pub struct Catalogue<'a> {
    pub parts: &'a Document,
    /// The function definition a part gives its device: that of its first function template,
    /// or of its macro.
    pub definition: &'a dyn Fn(&Object) -> Option<String>,
}

/// The product group of wires.
const WIRES: &str = "connections";

/// The part record `r` of a `kind` list means where its number is unknown (MFG-034): by order
/// number, else by type designation; of a wire also by its colour and cross-section.
pub fn matching_part<'a>(parts: &'a Document, r: &Record, kind: Kind) -> Option<&'a Object> {
    for (field, key) in [
        (ORDER_NUMBER, "part.order_number"),
        (TYPE_DESIGNATION, "part.type_number"),
    ] {
        if let Some(v) = r.get(field)
            && let Some(p) = crate::parts::parts(parts).find(|p| p.text(key) == v)
        {
            return Some(p);
        }
    }
    let color = r.get(cd::COLOR_KEY);
    let section = r.get(cd::CROSS_SECTION_KEY);
    if kind != Kind::Connections || (color.is_none() && section.is_none()) {
        return None;
    }
    let number = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok();
    let section_of = |p: &Object| match p.get(crate::thermal::PART_SECTION_KEY)? {
        Value::Dec(v) => Some(*v),
        Value::Int(v) => Some(*v as f64),
        Value::Text(t) => number(t),
        _ => None,
    };
    crate::parts::parts(parts)
        .filter(|p| p.text(crate::parts::GROUP_KEY) == WIRES)
        .find(|p| {
            color
                .is_none_or(|c| cd::part_color(p).is_some_and(|x| x.trim().eq_ignore_ascii_case(c)))
                && section.is_none_or(|s| {
                    number(s)
                        .zip(section_of(p))
                        .is_some_and(|(a, b)| (a - b).abs() < 1e-9)
                })
        })
}

/// A row of the list with the part it means.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub record: Record,
    /// Number and variant; none for a row without a part, or with an unknown one.
    pub part: Option<(String, String)>,
}

impl Line {
    /// The part number the list gives and the parts database does not know (MFG-034).
    pub fn unknown_part(&self) -> Option<&str> {
        let given = self.record.get(PART_NUMBER)?;
        self.part.is_none().then_some(given)
    }
}

/// A list read (MFG-034): the exchange file and, in the same order, its rows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    pub file: File,
    pub lines: Vec<Line>,
}

/// The texts that name the sides of a terminal in a wiring list (MFG-035).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sides {
    pub internal: String,
    pub external: String,
}

impl Default for Sides {
    fn default() -> Self {
        Sides {
            internal: "Internal".into(),
            external: "External".into(),
        }
    }
}

impl Sides {
    fn read(&self, text: Option<&String>) -> Result<Option<bool>, String> {
        let is = |side: &str| {
            text.is_some_and(|t| t.trim().to_lowercase() == side.trim().to_lowercase())
        };
        match text {
            None => Ok(None),
            Some(_) if is(&self.internal) => Ok(Some(true)),
            Some(_) if is(&self.external) => Ok(Some(false)),
            Some(t) => Err(format!(
                "{t} names no side of a terminal: {} or {}",
                self.internal, self.external
            )),
        }
    }
}

/// The exchange file of `records` of `kind`. A part number the parts database has is taken;
/// other parts wait for [`Read::assign_parts`].
pub fn read(
    records: &[Record],
    kind: Kind,
    sides: &Sides,
    catalogue: Option<&Catalogue<'_>>,
) -> Result<Read, String> {
    let mut out = Read::default();
    for r in records {
        match kind {
            Kind::Devices => {
                let dt = r
                    .get(DT)
                    .ok_or("Assign a column to the full device tag: the devices need it")?;
                out.file.functions.push(FileFunction {
                    dt: dt.clone(),
                    definition: r.text(DEFINITION),
                    properties: properties(r),
                    terminal: r.text(terminal::DESIGNATION_KEY),
                    points: r
                        .get(POINTS)
                        .map(|p| p.split(SEPARATOR).map(|d| d.trim().to_string()).collect())
                        .unwrap_or_default(),
                    ..Default::default()
                });
            }
            Kind::Connections => {
                let end = |dt: &str, point: &str, side: &str| -> Result<FileEnd, String> {
                    Ok(FileEnd {
                        dt: r.text(dt),
                        point: r.text(point),
                        internal: sides.read(r.get(side))?,
                    })
                };
                out.file.connections.push(FileConnection {
                    source: end(SOURCE_DT, SOURCE_POINT, SOURCE_SIDE)?,
                    target: end(TARGET_DT, TARGET_POINT, TARGET_SIDE)?,
                    properties: properties(r),
                    cable: r.text(DT),
                    definition: r.text(DEFINITION),
                    ..Default::default()
                });
            }
        }
        out.lines.push(Line {
            record: r.clone(),
            part: None,
        });
    }
    if let Some(c) = catalogue {
        for k in 0..out.lines.len() {
            let number = out.lines[k].record.text(PART_NUMBER);
            if !number.is_empty()
                && let Some(p) = crate::parts::find(c.parts, &number, "")
            {
                out.set_part(k, p, c);
            }
        }
    }
    out.default_definitions();
    Ok(out)
}

impl Read {
    /// Row `k` gets part `part`; a device without a definition takes the part's.
    pub fn set_part(&mut self, k: usize, part: &Object, catalogue: &Catalogue<'_>) {
        let p = crate::parts::Part(part);
        self.lines[k].part = Some((p.number().to_string(), p.variant().to_string()));
        if let Some(f) = self.file.functions.get_mut(k)
            && self.lines[k].record.get(DEFINITION).is_none()
        {
            f.definition = (catalogue.definition)(part).unwrap_or_default();
        }
    }

    /// Assign parts (MFG-035): the rows without a part get the one their other data name.
    /// Returns how many did.
    pub fn assign_parts(&mut self, kind: Kind, catalogue: &Catalogue<'_>) -> usize {
        let mut n = 0;
        for k in 0..self.lines.len() {
            if self.lines[k].part.is_none()
                && let Some(p) = matching_part(catalogue.parts, &self.lines[k].record, kind)
            {
                self.set_part(k, p, catalogue);
                n += 1;
            }
        }
        self.default_definitions();
        n
    }

    /// A row that names a terminal and neither a definition nor a part is what the others of
    /// its DT are, else a terminal: the auxiliary terminals of a level need no part.
    fn default_definitions(&mut self) {
        let library = crate::function_definitions::library();
        let known: BTreeMap<String, String> = self
            .file
            .functions
            .iter()
            .filter(|f| !f.terminal.is_empty() && library.get(&f.definition).is_some())
            .map(|f| (f.dt.clone(), f.definition.clone()))
            .collect();
        for f in &mut self.file.functions {
            if f.definition.is_empty() && !f.terminal.is_empty() {
                f.definition = known
                    .get(&f.dt)
                    .cloned()
                    .unwrap_or_else(|| crate::plc_import::TERMINAL_DEFINITION.to_string());
            }
        }
    }

    /// The line of row `k` of [`compare`]; none for one the list lacks.
    pub fn line(&self, k: usize) -> Option<&Line> {
        self.lines.get(k)
    }
}

/// The part numbers of project object `o`.
pub fn part_numbers(doc: &Document, o: &Object) -> Vec<String> {
    if o.class == crate::connection::CLASS {
        let number = o.text(cd::PART_NUMBER_KEY);
        return if number.is_empty() {
            Vec::new()
        } else {
            vec![number.to_string()]
        };
    }
    pr::rows(doc, o.id).into_iter().map(|r| r.number).collect()
}

/// The designations of `o`'s connection points as a list gives them.
pub fn point_designations(o: &Object) -> String {
    (1..=Function(o).point_count())
        .map(|k| {
            let d = o.props.get(crate::symbol::POINT_DESIGNATION, k as u16);
            d.and_then(Value::as_text).unwrap_or("")
        })
        .collect::<Vec<_>>()
        .join(&SEPARATOR.to_string())
}

/// The synchronisation of list `read` with the project (MFG-035): the exchange's rows, those
/// of the list first. What lacks the list's part or connection point designations is Changed.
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
    for (r, line) in rows.iter_mut().zip(&read.lines) {
        let Some(o) = r.project.and_then(|id| doc.get(id)) else {
            continue;
        };
        if let Some((number, _)) = &line.part {
            let mine = part_numbers(doc, o);
            if !mine.contains(number) {
                r.changed
                    .push((PART_NUMBER.into(), number.clone(), mine.join(", ")));
            }
        }
        if let Some(points) = line.record.get(POINTS) {
            let mine = point_designations(o);
            let given: Vec<&str> = points.split(SEPARATOR).map(str::trim).collect();
            let given = given.join(&SEPARATOR.to_string());
            if given != mine {
                r.changed.push((POINTS.into(), given, mine));
            }
        }
        if !r.changed.is_empty() && r.status == Status::Identical {
            r.status = Status::Changed;
            r.action = Action::Change;
        }
    }
    rows
}

/// The connection point designations of `f` set on function `id`.
fn set_points(o: &Object, f: &FileFunction) -> Vec<Change> {
    let sets = f.points.iter().enumerate().map(|(k, d)| Change::SetProp {
        id: o.id,
        key: crate::symbol::POINT_DESIGNATION.into(),
        slot: k as u16 + 1,
        value: (!d.is_empty()).then(|| Value::Text(d.clone())),
    });
    sets.collect()
}

/// The changes applying `rows` (MFG-035): the exchange's, then the connection point
/// designations, main terminals and parts of what was imported or changed, the parts copied
/// from `parts` into the project.
pub fn apply(
    doc: &Document,
    read: &Read,
    rows: &[hx::Row],
    parts: Option<&Document>,
    c: &Completion,
    options: &crate::connection::Options,
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    // The definitions may have come with parts assigned after the comparison.
    let mut rows = rows.to_vec();
    for (r, f) in rows.iter_mut().zip(&read.file.functions) {
        r.item = Item::Function(Some(f.clone()));
    }
    for r in rows.iter().filter(|r| r.action == Action::Import) {
        if let Item::Function(Some(f)) = &r.item
            && f.definition.is_empty()
        {
            return Err(format!(
                "{}: neither a function definition nor a part with a main function is given",
                f.name()
            ));
        }
    }
    let (mut out, objects) = hx::apply_rows(doc, &rows, c, options, lang)?;
    let mut scratch = doc.clone();
    crate::compress::apply_all(&mut scratch, &out);
    let mut wanted: Vec<(ObjectId, (String, String))> = Vec::new();
    for ((r, line), id) in rows.iter().zip(&read.lines).zip(&objects) {
        if !matches!(r.action, Action::Import | Action::Change) {
            continue;
        }
        let Some(o) = id.and_then(|id| scratch.get(id)) else {
            continue;
        };
        let mut sets = Vec::new();
        if let Item::Function(Some(f)) = &r.item {
            sets.extend(set_points(o, f));
            // A terminal of a level without a part belongs to the one that has it.
            if r.action == Action::Import && terminal::is_terminal(o) {
                let auxiliary =
                    line.part.is_none() && line.record.get(terminal::LEVEL_KEY).is_some();
                let main = Value::Bool(!auxiliary);
                sets.push(Change::set(o.id, crate::function::MAIN_TERMINAL_KEY, main));
            }
        }
        if let Some(part) = &line.part {
            wanted.push((o.id, part.clone()));
        }
        crate::compress::apply_all(&mut scratch, &sets);
        out.extend(sets);
    }
    if wanted.is_empty() {
        return Ok(out);
    }
    let parts = parts.ok_or("no parts database is open")?;
    let names: Vec<(String, String)> = wanted.iter().map(|(_, p)| p.clone()).collect();
    let stored = pr::store_parts(&scratch, parts, &names)?;
    crate::compress::apply_all(&mut scratch, &stored);
    out.extend(stored);
    for (id, (number, variant)) in wanted {
        let Some(o) = scratch.get(id) else { continue };
        if part_numbers(&scratch, o).contains(&number) {
            continue;
        }
        let sets = if o.class == crate::connection::CLASS {
            vec![
                Change::set(id, cd::PART_NUMBER_KEY, Value::Text(number)),
                Change::set(id, cd::PART_VARIANT_KEY, Value::Text(variant)),
            ]
        } else {
            pr::set_rows(&scratch, id, &[pr::Row::new(&number, &variant)])?
        };
        crate::compress::apply_all(&mut scratch, &sets);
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

    fn definition_of(central: &Document, part: &Object) -> Option<String> {
        let t = pr::main_template(central, part)?;
        Some(t.text(crate::function_template::DEFINITION_KEY).to_string())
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
        let recs = records(&t, Layout::NAMED, &scheme);
        assert_eq!(recs.len(), 2);
        let definition = |p: &Object| definition_of(&central.doc, p);
        let catalogue = Catalogue {
            parts: &central.doc,
            definition: &definition,
        };
        let sides = Sides::default();
        let mut read = read(&recs, Kind::Devices, &sides, Some(&catalogue)).unwrap();
        assert!(read.lines[0].part.is_some() && read.lines[1].part.is_none());
        assert_eq!(read.assign_parts(Kind::Devices, &catalogue), 1);
        assert!(read.lines[1].part.is_some(), "K2 by its order number");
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
        let bare = records(&t, Layout::NAMED, &Scheme::default());
        assert!(bare.is_empty());
        let no_dt = vec![Record {
            values: BTreeMap::from([(PART_NUMBER.to_string(), "SIE.3RT".to_string())]),
            ..Record::default()
        }];
        assert!(read_err(&no_dt).contains("full device tag"));
    }

    fn read_err(r: &[Record]) -> String {
        read(r, Kind::Devices, &Sides::default(), None).unwrap_err()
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
        let recs = records(&t, Layout::NAMED, &default_scheme(Kind::Connections));
        let read = read(&recs, Kind::Connections, &Sides::default(), None).unwrap();
        let rows = compare(&s.doc, &read, Kind::Connections, &c, &fmt());
        let status: Vec<Status> = rows.iter().map(|r| r.status).collect();
        assert_eq!(status, [Status::New, Status::Invalid]);
        let options = crate::connection::Options::default();
        let ch = apply(&s.doc, &read, &rows, None, &c, &options, &Lang::new("en")).unwrap();
        s.commit("import", ch).unwrap();
        assert_eq!(crate::connection::connections(&s.doc).count(), 1);
    }

    /// `list` read, compared and applied; the rows' statuses.
    fn import(
        s: &mut Session,
        list: &[&[&str]],
        kind: Kind,
        fields: &[(&str, &str)],
        central: Option<&Document>,
    ) -> Vec<Status> {
        let c = Completion::default();
        let scheme = Scheme {
            fields: fields
                .iter()
                .map(|(e, p)| Field {
                    external: e.to_string(),
                    property: p.to_string(),
                })
                .collect(),
        };
        let recs = records(&table(list), Layout::NAMED, &scheme);
        let definition = |p: &Object| definition_of(central?, p);
        let catalogue = central.map(|parts| Catalogue {
            parts,
            definition: &definition,
        });
        let mut read = read(&recs, kind, &Sides::default(), catalogue.as_ref()).unwrap();
        if let Some(c) = &catalogue {
            read.assign_parts(kind, c);
        }
        let rows = compare(&s.doc, &read, kind, &c, &fmt());
        let options = crate::connection::Options::default();
        let en = Lang::new("en");
        let ch = apply(&s.doc, &read, &rows, central, &c, &options, &en).unwrap();
        s.commit("import", ch).unwrap();
        let again = compare(&s.doc, &read, kind, &c, &fmt());
        let listed = again.iter().take(recs.len());
        assert!(
            listed.clone().all(|r| r.status == Status::Identical),
            "{again:?}"
        );
        rows.iter().map(|r| r.status).collect()
    }

    fn empty() -> Session {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(Object::new(class::PROJECT))])
            .unwrap();
        s
    }

    const TERMINALS: [(&str, &str); 4] = [
        ("Tag", DT),
        ("No", terminal::DESIGNATION_KEY),
        ("Level", terminal::LEVEL_KEY),
        ("Part", PART_NUMBER),
    ];

    #[test]
    fn terminals_of_a_strip_are_told_apart_by_designation_and_level() {
        // MFG-034: a terminal with a part is a main terminal, one of a level without a part
        // an auxiliary one.
        let central = central();
        let mut s = empty();
        let list: &[&[&str]] = &[
            &["Tag", "No", "Level", "Part"],
            &["-X1", "1", "1", "SIE.3RT"],
            &["-X1", "1", "2", ""],
            &["-X1", "2", "", ""],
        ];
        // The part's template is a coil: the definition is given by the list.
        let mut fields = TERMINALS.to_vec();
        fields.push(("Definition", DEFINITION));
        let definition = crate::plc_import::TERMINAL_DEFINITION;
        let list: Vec<Vec<&str>> = list
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let last = match k {
                    0 => "Definition",
                    1 => definition,
                    _ => "",
                };
                r.iter().copied().chain([last]).collect()
            })
            .collect();
        let list: Vec<&[&str]> = list.iter().map(Vec::as_slice).collect();
        let status = import(&mut s, &list, Kind::Devices, &fields, Some(&central.doc));
        assert_eq!(status, [Status::New; 3]);
        let mut found: Vec<(String, i64, bool)> = s
            .doc
            .of_class(crate::function::CLASS)
            .filter(|o| terminal::is_terminal(o))
            .map(|o| {
                let designation = terminal::designation(o).to_string();
                (designation, terminal::level(o), terminal::is_main(o))
            })
            .collect();
        found.sort();
        let expected = [("1", 1, true), ("1", 2, false), ("2", 0, true)];
        assert_eq!(found, expected.map(|(d, l, m)| (d.to_string(), l, m)));
        // Read again without the second level: that terminal alone is additional.
        let status = import(
            &mut s,
            &[list[0], list[1], list[3]],
            Kind::Devices,
            &fields,
            Some(&central.doc),
        );
        assert_eq!(status[..2], [Status::Identical; 2]);
        assert_eq!(status[2..], [Status::Deleted]);
    }

    #[test]
    fn a_wire_leaves_a_terminal_on_the_side_the_list_says_and_is_in_its_cable() {
        let mut s = empty();
        let strip: &[&[&str]] = &[&["Tag", "No"], &["-X1", "1"], &["-X1", "2"], &["-X2", "1"]];
        import(&mut s, strip, Kind::Devices, &TERMINALS[..2], None);
        let wires: &[&[&str]] = &[
            &["From", "At", "Side", "To", "On", "Cable", "Colour"],
            &["-X1", "1", "external", "-X2", "1", "-W1", "BK"],
            &["-X1", "2", "Internal", "-X2", "1", "", ""],
        ];
        let fields = [
            ("From", SOURCE_DT),
            ("At", SOURCE_POINT),
            ("Side", SOURCE_SIDE),
            ("To", TARGET_DT),
            ("On", TARGET_POINT),
            ("Cable", DT),
            ("Colour", cd::COLOR_KEY),
        ];
        let status = import(&mut s, wires, Kind::Connections, &fields, None);
        assert_eq!(status, [Status::New; 2]);
        let at = |x: Option<crate::connection::End>| {
            let e = x.unwrap();
            let o = s.doc.get(e.function).unwrap();
            let internal = terminal::internal_sides(&s.doc, o)[e.point - 1];
            (terminal::designation(o).to_string(), internal)
        };
        let ends: Vec<_> = crate::connection::connections(&s.doc)
            .flat_map(|k| [at(k.source()), at(k.target())])
            .collect();
        assert!(ends.contains(&("1".into(), false)) && ends.contains(&("2".into(), true)));
        let cables = crate::cable::cables(&s.doc, &Completion::default());
        assert_eq!(cables.len(), 1);
        assert_eq!(
            (cables[0].dt.as_str(), cables[0].connections.len()),
            ("-W1", 1)
        );
        assert_eq!(cables[0].functions.len(), 1, "created unplaced");
        // Neither internal nor external.
        let sides = Sides::default();
        assert!(sides.read(Some(&"left".to_string())).is_err());
    }

    #[test]
    fn all_point_designations_come_in_one_cell_and_stray_blanks_are_noticed() {
        let mut s = empty();
        let list: &[&[&str]] = &[
            &["Tag", "Points", "Definition"],
            &["-K1 ", "A1\u{b6}A2", COIL],
            &["-K2", "", COIL],
        ];
        let fields = [("Tag", DT), ("Points", POINTS), ("Definition", DEFINITION)];
        import(&mut s, list, Kind::Devices, &fields, None);
        let k1 = s
            .doc
            .of_class(crate::function::CLASS)
            .find(|o| o.text(Block::Device.key()) == "K1")
            .unwrap();
        assert_eq!(point_designations(k1), "A1\u{b6}A2");
        let scheme = Scheme {
            fields: vec![Field {
                external: "1".into(),
                property: DT.into(),
            }],
        };
        // Two rows above the data, none of them with names.
        let layout = Layout {
            headers: 2,
            names: 0,
        };
        let recs = records(
            &table(&[&["Plant"], &["Tag"], &["-K1 "], &["-K2"]]),
            layout,
            &scheme,
        );
        let read: Vec<(usize, bool)> = recs.iter().map(|r| (r.line, r.stray)).collect();
        assert_eq!(read, [(3, true), (4, false)]);
    }
}
