//! The bill of materials as a table (T5.27, ADR-0069; spec PDAT-032, PDAT-033, SYS-008):
//! every part of the project with every catalogued field, exported for editing in any
//! spreadsheet program and imported back into the same project, where only the writable
//! fields take effect.
//!
//! The table's first row names the columns by property key, so a file stays readable by the
//! import whatever order or subset of columns the user keeps. Three columns identify a row:
//! the part reference it came from, the project it belongs to and the entry's category.
//! Read-only values are written as they are displayed; the writable ones in the exchange
//! format of the parts exchange, so they come back unchanged.

use std::collections::HashMap;

use crate::bom::{self, Category, Entry, Include};
use crate::command::Change;
use crate::derived::Context;
use crate::function::Function;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::parts_exchange::{self as px, LengthUnit};
use crate::value::Value;

/// The column of the part reference a row came from; empty for a device without a part
/// and a connection's part.
pub const REFERENCE_COLUMN: &str = "reference";
/// The column of the project a row belongs to (PDAT-032: no import into another project).
pub const PROJECT_COLUMN: &str = "project";
/// The column of the entry's category ([`Category::key`]).
pub const CATEGORY_COLUMN: &str = "category";
/// The column of the device tag as shown; an added row names its device by it.
pub const DT_COLUMN: &str = "dt";

/// Where a field's value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The part reference's property.
    Reference,
    /// The device's (main function's) property.
    Device,
    /// The property of the project's copy of the part.
    Part,
    /// Computed over the whole bill of materials.
    Computed(Computed),
}

/// The values computed for a row from the bill of materials (PDAT-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Computed {
    /// The function definition's name.
    Definition,
    /// The representation type's name.
    Representation,
    /// Whether the device has a placed function.
    Placed,
    /// The row's quantity when the device is placed, else 0.
    PlacedQuantity,
    /// The row's quantity when the device is not placed, else 0.
    UnplacedQuantity,
    /// The quantities of all rows of the part added up.
    TotalQuantity,
    /// The lengths of the cables using the part added up.
    TotalCableLength,
    /// The total quantity's purchase price in currency 1 or 2.
    TotalPurchasePrice1,
    TotalPurchasePrice2,
}

/// One column: its key (the header), its slot, where the value comes from and whether the
/// import writes it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub key: &'static str,
    pub slot: u16,
    pub source: Source,
    pub writable: bool,
}

impl Field {
    const fn new(key: &'static str, source: Source) -> Field {
        Field {
            key,
            slot: 0,
            source,
            writable: false,
        }
    }

    const fn slot(key: &'static str, slot: u16, source: Source) -> Field {
        Field {
            key,
            slot,
            source,
            writable: false,
        }
    }

    const fn writable(key: &'static str) -> Field {
        Field {
            key,
            slot: 0,
            source: Source::Reference,
            writable: true,
        }
    }

    /// The column's header: the key, with `:slot` for a slotted property.
    pub fn header(&self) -> String {
        if self.slot == 0 {
            self.key.to_string()
        } else {
            format!("{}:{}", self.key, self.slot)
        }
    }
}

use Computed as C;
use Source::{Device as D, Part as P, Reference as R};

/// The fields written back on import (PDAT-033): part number, variant, record type,
/// quantity, function group, part group, part allocation, assembly, item number and the
/// supplementary text and flag.
pub const WRITABLE: [Field; 11] = [
    Field::writable(pr::NUMBER_KEY),
    Field::writable(pr::VARIANT_KEY),
    Field::writable("part_ref.record_type"),
    Field::writable(pr::COUNT_KEY),
    Field::writable("part_ref.function_group"),
    Field::writable("part_ref.part_group"),
    Field::writable("part_ref.part_allocation"),
    Field::writable("part_ref.assembly"),
    Field::writable(bom::ITEM_NUMBER_KEY),
    Field::writable("part_ref.suppl_field_text"),
    Field::writable("part_ref.suppl_field_yes_no"),
];

/// The read-only fields (PDAT-033), after the writable ones.
pub const READ_ONLY: &[Field] = &[
    // The device tag, full and by block, and the structure around it.
    Field::new(crate::derived::DT_FULL_KEY, D),
    Field::new("dt_full_without_project_structures", D),
    Field::new(Block::FunctionalAssignment.key(), D),
    Field::new(Block::FunctionDesignation.key(), D),
    Field::new(Block::InstallationSite.key(), D),
    Field::new(Block::LocationDesignation.key(), D),
    Field::new(Block::DocumentType.key(), D),
    Field::new(Block::UserDefined.key(), D),
    Field::new(Block::Device.key(), D),
    Field::new(Block::ObjectIdentifier.key(), D),
    Field::new("higher_level_function_number_main_identifier", D),
    Field::new("installation_site_sub_identifier_complete", D),
    Field::new("mounting_site_of_mounting_panel", D),
    Field::new("engraving_text", D),
    Field::new(
        crate::function::DEFINITION_KEY,
        Source::Computed(C::Definition),
    ),
    Field::new("technical_characteristics", D),
    Field::new("function_text_automatic", D),
    Field::new(
        crate::function::REPRESENTATION_KEY,
        Source::Computed(C::Representation),
    ),
    Field::new("trade", D),
    Field::new("subtrade_of_part_reference", D),
    Field::new("function_exists_with_multi_line_representation_type", D),
    Field::new("function_exists_with_single_line_representation_type", D),
    Field::new(
        "function_exists_with_pair_cross_reference_representation_type",
        D,
    ),
    Field::new("function_exists_with_overview_representation_type", D),
    Field::new("function_exists_with_p_and_i_diagram_representation", D),
    Field::new("mounting_panel_identifying", D),
    // The reference's own.
    Field::new(pr::POSITION_KEY, R),
    Field::new(bom::GROUP_KEY, R),
    Field::new("part_ref.name_without_project_structures", R),
    Field::new("part_ref.part_is_included_in_a_module", R),
    Field::new("part_ref.suppress_in_bill_of_materials_if_filtered", R),
    Field::new("part_ref.project_part", R),
    // Quantities and totals.
    Field::new("placed", Source::Computed(C::Placed)),
    Field::new(
        "part_ref.number_of_units_quantity_placed",
        Source::Computed(C::PlacedQuantity),
    ),
    Field::new(
        "part_ref.number_of_units_quantity_unplaced",
        Source::Computed(C::UnplacedQuantity),
    ),
    Field::new(
        "part_ref_sum.total_amount_number_of_units",
        Source::Computed(C::TotalQuantity),
    ),
    Field::new(
        "part_ref_sum.total_cable_length",
        Source::Computed(C::TotalCableLength),
    ),
    Field::new(
        "part_ref_sum.total_purchase_price_currency_1",
        Source::Computed(C::TotalPurchasePrice1),
    ),
    Field::new(
        "part_ref_sum.total_purchase_price_currency_2",
        Source::Computed(C::TotalPurchasePrice2),
    ),
    // Master data of the part.
    Field::new("part.type_number", P),
    Field::new("part.order_number", P),
    Field::slot("part.part_designation_n", 1, P),
    Field::slot("part.part_designation_n", 2, P),
    Field::slot("part.part_designation_n", 3, P),
    Field::new(crate::parts::MANUFACTURER_KEY, P),
    Field::new(crate::parts::SUPPLIER_KEY, P),
    Field::new(crate::part_macro::SCHEMATIC_KEY, P),
    Field::new("part.height", P),
    Field::new("part.width", P),
    Field::new("part.depth", P),
    Field::new(crate::parts::SUBGROUP_KEY, P),
    Field::new("part.image_file", P),
    Field::new("part.external_placement", P),
    Field::new("part.wearing_part", P),
    Field::new("part.spare_part", P),
    Field::new("part.lubrication_maintenance", P),
    Field::new("part.service_time", P),
    Field::new("part.stress", P),
    Field::new("part.procurement", P),
    // The three free properties: description, value and unit.
    Field::slot(crate::part_properties::FREE_NAME_KEY, 1, P),
    Field::slot(crate::part_properties::FREE_VALUE_KEY, 1, P),
    Field::slot(crate::part_properties::FREE_UNIT_KEY, 1, P),
    Field::slot(crate::part_properties::FREE_NAME_KEY, 2, P),
    Field::slot(crate::part_properties::FREE_VALUE_KEY, 2, P),
    Field::slot(crate::part_properties::FREE_UNIT_KEY, 2, P),
    Field::slot(crate::part_properties::FREE_NAME_KEY, 3, P),
    Field::slot(crate::part_properties::FREE_VALUE_KEY, 3, P),
    Field::slot(crate::part_properties::FREE_UNIT_KEY, 3, P),
];

/// Every field, writable first, in column order.
pub fn fields() -> Vec<Field> {
    WRITABLE.iter().chain(READ_ONLY).copied().collect()
}

/// The header row: the identifying columns, then every field.
pub fn header() -> Vec<String> {
    let mut h = vec![
        REFERENCE_COLUMN.to_string(),
        PROJECT_COLUMN.to_string(),
        CATEGORY_COLUMN.to_string(),
        DT_COLUMN.to_string(),
    ];
    h.extend(fields().iter().map(Field::header));
    h
}

/// Totals over the bill of materials, by part number.
#[derive(Default)]
struct Totals {
    quantity: HashMap<String, i64>,
    cable_length: HashMap<String, f64>,
}

impl Totals {
    fn of(doc: &Document, entries: &[Entry]) -> Totals {
        let mut t = Totals::default();
        for e in entries.iter().filter(|e| !e.number.is_empty()) {
            *t.quantity.entry(e.number.clone()).or_default() += e.quantity;
            if e.category == Category::Cable
                && let Some(Value::Coord(l) | Value::Dec(l)) = e
                    .device
                    .and_then(|d| doc.get(d))
                    .and_then(|f| f.get(crate::cable::LENGTH_KEY))
            {
                *t.cable_length.entry(e.number.clone()).or_default() += l;
            }
        }
        t
    }
}

/// Whether device `f` has a placed function.
fn placed(doc: &Document, f: &Object, c: &crate::device_tag::Completion) -> bool {
    crate::function::device_of(doc, f.id, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .any(|o| Function(o).is_placed(doc))
}

/// The bill of materials as rows, the header first (PDAT-032: all parts and all fields,
/// whatever the navigator's filter and the bill-of-materials settings).
pub fn export(ctx: &Context<'_>, project: ObjectId) -> Vec<Vec<String>> {
    let doc = ctx.doc;
    let entries = bom::entries(doc, &ctx.completion, &Include::default());
    let totals = Totals::of(doc, &entries);
    let fields = fields();
    let mut rows = vec![header()];
    for e in &entries {
        let reference = e.references.first().and_then(|r| doc.get(*r));
        let device = e
            .device
            .and_then(|d| doc.get(d))
            .filter(|o| o.class == crate::function::CLASS);
        let part = pr::stored(doc, &e.number, &e.variant);
        let is_placed = device.is_some_and(|f| placed(doc, f, &ctx.completion));
        let mut row = vec![
            reference.map(|r| r.id.to_string()).unwrap_or_default(),
            project.to_string(),
            e.category.key().to_string(),
            e.dt.clone(),
        ];
        for f in &fields {
            let shown = |v: Option<Value>| v.map(|v| v.display(&ctx.display)).unwrap_or_default();
            let of = |o: Option<&Object>| {
                o.and_then(|o| {
                    crate::derived::value(ctx, o, f.key, f.slot)
                        .or_else(|| o.props.get(f.key, f.slot).cloned())
                })
            };
            let cell = match f.source {
                Source::Reference if f.writable => writable_value(e, reference, f.key)
                    .and_then(|v| px::encode(&v, LengthUnit::Mm))
                    .unwrap_or_default(),
                Source::Reference => shown(of(reference)),
                Source::Device => shown(of(device)),
                Source::Part => shown(of(part)),
                Source::Computed(c) => computed(ctx, c, e, device, part, is_placed, &totals),
            };
            row.push(cell);
        }
        rows.push(row);
    }
    rows
}

/// A writable field's value of entry `e`: the entry's own for number, variant and
/// quantity (a connection's part has no reference), else the reference's.
fn writable_value(e: &Entry, reference: Option<&Object>, key: &str) -> Option<Value> {
    match key {
        pr::NUMBER_KEY => Some(Value::Text(e.number.clone())),
        pr::VARIANT_KEY => Some(Value::Text(e.variant.clone())),
        pr::COUNT_KEY if !e.number.is_empty() => Some(Value::Int(e.quantity)),
        _ => reference.and_then(|r| r.get(key).cloned()),
    }
}

fn computed(
    ctx: &Context<'_>,
    c: Computed,
    e: &Entry,
    device: Option<&Object>,
    part: Option<&Object>,
    is_placed: bool,
    totals: &Totals,
) -> String {
    let price = |key: &str| -> String {
        let Some(p) = part else {
            return String::new();
        };
        let Some(each) = p.get(key).and_then(Value::as_dec) else {
            return String::new();
        };
        let unit = p
            .get("part.price_unit")
            .and_then(Value::as_int)
            .filter(|u| *u > 0)
            .unwrap_or(1) as f64;
        let total = totals.quantity.get(&e.number).copied().unwrap_or(0) as f64;
        Value::Dec(each * total / unit).display(&ctx.display)
    };
    match c {
        C::Definition => device
            .and_then(|f| Function(f).definition())
            .map(|d| d.name().to_string())
            .unwrap_or_default(),
        C::Representation => device
            .map(|f| Function(f).representation().label().to_string())
            .unwrap_or_default(),
        C::Placed => Value::Bool(is_placed).display(&ctx.display),
        C::PlacedQuantity => (if is_placed { e.quantity } else { 0 }).to_string(),
        C::UnplacedQuantity => (if is_placed { 0 } else { e.quantity }).to_string(),
        C::TotalQuantity => totals
            .quantity
            .get(&e.number)
            .map(i64::to_string)
            .unwrap_or_default(),
        C::TotalCableLength => totals
            .cable_length
            .get(&e.number)
            .map(|l| Value::Dec(*l).display(&ctx.display))
            .unwrap_or_default(),
        C::TotalPurchasePrice1 => price("part.purchase_price_price_unit_currency_1"),
        C::TotalPurchasePrice2 => price("part.purchase_price_price_unit_currency_2"),
    }
}

/// What an import changes (PDAT-032).
#[derive(Debug, Default)]
pub struct Import {
    pub changes: Vec<Change>,
    /// The parts the changed and added rows use, for the caller to store in the project.
    pub parts: Vec<(String, String)>,
    pub updated: usize,
    pub added: usize,
    /// One message per refused row, by its line in the file (the header is line 1).
    pub errors: Vec<String>,
}

/// One row's writable values, by key.
type Values = Vec<(&'static str, Value)>;

/// The changes importing `rows` (a header row, then one row per part) into the project
/// `project` (PDAT-032). Rows of a reference take its writable values; rows without one
/// add their part to the device of their DT, or as a project part when no device has it.
/// A file of another project is refused whole.
pub fn import(
    doc: &Document,
    c: &crate::device_tag::Completion,
    project: ObjectId,
    rows: &[Vec<String>],
) -> Result<Import, String> {
    let (head, body) = rows.split_first().ok_or("The file is empty")?;
    let col = |name: &str| head.iter().position(|h| h.trim() == name);
    let reference_col = col(REFERENCE_COLUMN).ok_or("The file has no reference column")?;
    let project_col = col(PROJECT_COLUMN).ok_or("The file has no project column")?;
    let category_col = col(CATEGORY_COLUMN);
    let dt_col = col(DT_COLUMN);
    let writable: Vec<(Field, usize)> = WRITABLE
        .iter()
        .filter_map(|f| col(f.key).map(|i| (*f, i)))
        .collect();
    let registry = crate::props::PropertyRegistry::standard();
    fn cell(r: &[String], i: usize) -> &str {
        r.get(i).map_or("", |s| s.trim())
    }
    let mut out = Import::default();
    let devices: HashMap<String, ObjectId> = crate::function::devices(doc, c)
        .into_iter()
        .filter_map(|d| {
            let main = d.main?;
            let f = doc.get(main)?;
            Some((crate::device_tag::shown(doc, f, c), main))
        })
        .collect();
    // Per function: its rows as imported, then the rows added to it.
    let mut functions: Vec<(ObjectId, Vec<pr::Row>)> = Vec::new();
    let function_rows = |functions: &mut Vec<(ObjectId, Vec<pr::Row>)>, f: ObjectId| -> usize {
        if let Some(i) = functions.iter().position(|(x, _)| *x == f) {
            return i;
        }
        functions.push((f, pr::rows(doc, f)));
        functions.len() - 1
    };
    for (n, r) in body.iter().enumerate() {
        let line = n + 2;
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let in_project = cell(r, project_col);
        if !in_project.is_empty() && in_project != project.to_string() {
            return Err("The file was exported from another project".into());
        }
        if category_col.is_some_and(|i| cell(r, i) == Category::Connection.key()) {
            // A connection's part is the connection's own data, not a reference.
            continue;
        }
        let mut values: Values = Vec::new();
        let mut bad = None;
        for (f, i) in &writable {
            let Some(def) = registry.get(pr::CLASS, f.key) else {
                continue;
            };
            match px::decode(cell(r, *i), def.value_type, LengthUnit::Mm) {
                Ok(v) => values.push((f.key, v)),
                Err(e) => bad = Some(format!("{}: {e}", f.key)),
            }
        }
        if let Some(e) = bad {
            out.errors.push(format!("Line {line}: {e}"));
            continue;
        }
        let text = |values: &Values, key: &str| {
            values
                .iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, v)| v.as_text().map(str::to_string))
        };
        let reference = cell(r, reference_col);
        if reference.is_empty() {
            // A row without a reference adds its part (PDAT-032).
            let Some(number) = text(&values, pr::NUMBER_KEY).filter(|n| !n.is_empty()) else {
                continue;
            };
            let variant = text(&values, pr::VARIANT_KEY).unwrap_or_default();
            let mut row = pr::Row::new(&number, &variant);
            apply(&mut row, &values);
            out.parts.push((number.clone(), variant.clone()));
            out.added += 1;
            match dt_col.map(|i| cell(r, i)).and_then(|dt| devices.get(dt)) {
                Some(f) => {
                    let i = function_rows(&mut functions, *f);
                    functions[i].1.push(row);
                }
                None => {
                    let mut o = bom::new_project_part(project, &number, &variant, row.count);
                    for (k, v) in &row.data {
                        o.props.insert_raw(k, 0, v.clone());
                    }
                    out.changes.push(Change::Insert(o));
                }
            }
            continue;
        }
        let Some(id) = reference.parse().ok().map(ObjectId) else {
            out.errors
                .push(format!("Line {line}: {reference} is no reference"));
            continue;
        };
        let Some(old) = doc.get(id).filter(|o| o.class == pr::CLASS) else {
            out.errors
                .push(format!("Line {line}: the part reference no longer exists"));
            continue;
        };
        let parent = old.parent.and_then(|p| doc.get(p));
        match parent {
            Some(f) if f.class == crate::function::CLASS => {
                let i = function_rows(&mut functions, f.id);
                let k = pr::references(doc, f.id)
                    .iter()
                    .position(|x| x.id == id)
                    .expect("a reference of its function");
                let before = functions[i].1[k].clone();
                apply(&mut functions[i].1[k], &values);
                if functions[i].1[k] != before {
                    out.updated += 1;
                    let row = &functions[i].1[k];
                    out.parts.push((row.number.clone(), row.variant.clone()));
                }
            }
            _ => {
                // A project part: the reference replaced by its edited copy.
                let mut o = old.clone();
                for (k, v) in &values {
                    if *v == Value::default_for(v.value_type())
                        && !matches!(*k, pr::NUMBER_KEY | pr::VARIANT_KEY)
                    {
                        o.props.remove(k, 0);
                    } else {
                        o.props.insert_raw(k, 0, v.clone());
                    }
                }
                if o.props != old.props {
                    o.id = ObjectId::new();
                    out.parts.push((
                        o.text(pr::NUMBER_KEY).to_string(),
                        o.text(pr::VARIANT_KEY).to_string(),
                    ));
                    out.changes.push(Change::Remove(old.id));
                    out.changes.push(Change::Insert(o));
                    out.updated += 1;
                }
            }
        }
    }
    for (f, rows) in functions {
        if rows == pr::rows(doc, f) {
            continue;
        }
        match pr::set_rows(doc, f, &rows) {
            Ok(c) => out.changes.extend(c),
            Err(e) => {
                let dt = doc
                    .get(f)
                    .map(|o| crate::device_tag::shown(doc, o, c))
                    .unwrap_or_default();
                out.errors.push(format!("{dt}: {e}"));
            }
        }
    }
    out.parts.sort();
    out.parts.dedup();
    Ok(out)
}

/// `values` written into part row `row`: number, variant and quantity to the row's own, the
/// others to its entered data (an empty value clears it).
fn apply(row: &mut pr::Row, values: &Values) {
    for (k, v) in values {
        match *k {
            pr::NUMBER_KEY => row.number = v.as_text().unwrap_or_default().to_string(),
            pr::VARIANT_KEY => row.variant = v.as_text().unwrap_or_default().to_string(),
            pr::COUNT_KEY => row.count = v.as_int().unwrap_or(1).max(1),
            // An empty cell clears the value; it adds nothing where none was.
            _ if *v == Value::default_for(v.value_type()) => {
                row.data.remove(*k);
            }
            _ => {
                row.data.insert(k.to_string(), v.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::function_definitions::ReportRole;
    use crate::props::PropertyRegistry;

    fn device(s: &mut Session, dt: &str, parts: &[(&str, i64)]) -> ObjectId {
        let key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::Device && !d.deprecated)
            .unwrap()
            .key
            .clone();
        let mut o = Object::new(crate::function::CLASS);
        o.props
            .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(key));
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        o.props
            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
        let id = o.id;
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        let rows: Vec<pr::Row> = parts
            .iter()
            .map(|(n, q)| pr::Row {
                count: *q,
                ..pr::Row::new(n, "")
            })
            .collect();
        s.commit("p", pr::new_references(id, &rows).unwrap())
            .unwrap();
        id
    }

    #[test]
    fn the_bill_of_materials_round_trips_through_a_table() {
        // PDAT-032 acceptance: export, edit a quantity, import, the change is there; a row
        // naming an existing DT adds the part there, an unknown DT makes a project part; a
        // file of another project is refused. PDAT-033: every catalogued field is a column.
        let root = Object::new(crate::props::class::PROJECT);
        let project = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        let k1 = device(&mut s, "K1", &[("0815", 2)]);
        device(&mut s, "K2", &[]);
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let mut rows = export(&Context::new(&s.doc, &settings, fmt.clone()), project);
        let head = rows[0].clone();
        assert_eq!(head.len(), 4 + fields().len());
        for key in [
            pr::NUMBER_KEY,
            pr::COUNT_KEY,
            bom::ITEM_NUMBER_KEY,
            "part.part_designation_n:3",
            "part_ref_sum.total_amount_number_of_units",
            "part.external_placement",
            Block::FunctionalAssignment.key(),
        ] {
            assert!(head.iter().any(|h| h == key), "{key}");
        }
        let col = |k: &str| head.iter().position(|h| h == k).unwrap();
        let k1_row = rows
            .iter()
            .position(|r| r[col(DT_COLUMN)] == "-K1")
            .unwrap();
        assert_eq!(rows[k1_row][col(pr::COUNT_KEY)], "2");
        assert_eq!(
            rows[k1_row][col("part_ref_sum.total_amount_number_of_units")],
            "2"
        );
        // Edit: the quantity, an item number; add a part to K2 and one to an unknown DT.
        rows[k1_row][col(pr::COUNT_KEY)] = "5".into();
        rows[k1_row][col(bom::ITEM_NUMBER_KEY)] = "10".into();
        let mut added = vec![String::new(); head.len()];
        added[col(DT_COLUMN)] = "-K2".into();
        added[col(pr::NUMBER_KEY)] = "0915".into();
        added[col(pr::COUNT_KEY)] = "1".into();
        rows.push(added.clone());
        added[col(DT_COLUMN)] = "-Z9".into();
        added[col(pr::NUMBER_KEY)] = "BOX".into();
        rows.push(added);
        // The table survives CSV.
        let rows = crate::csv::parse(&crate::csv::write(&rows, ';'));
        let c = crate::device_tag::Completion::default();
        let i = import(&s.doc, &c, project, &rows).unwrap();
        assert!(i.errors.is_empty(), "{:?}", i.errors);
        assert_eq!((i.updated, i.added), (1, 2));
        s.commit("import", i.changes).unwrap();
        let row = &pr::rows(&s.doc, k1)[0];
        assert_eq!(row.count, 5);
        assert_eq!(
            row.data.get(bom::ITEM_NUMBER_KEY),
            Some(&Value::Text("10".into()))
        );
        let all = bom::entries(&s.doc, &c, &Include::default());
        assert!(all.iter().any(|e| e.dt == "-K2" && e.number == "0915"));
        assert!(all.iter().any(|e| e.project_part && e.number == "BOX"));
        // Nothing changed: importing the same export again changes nothing.
        let ctx = Context::new(&s.doc, &settings, fmt);
        let again = import(&s.doc, &c, project, &export(&ctx, project)).unwrap();
        assert!(again.changes.is_empty() && again.updated == 0 && again.added == 0);
        // Another project's file.
        let other = import(&s.doc, &c, ObjectId::new(), &export(&ctx, project));
        assert!(other.is_err());
    }
}
