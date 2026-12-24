//! Part references at main functions (T5.7, ADR-0065; spec DEV-044, FUN-034, FUN-035,
//! FUN-043, FUN-044, FUN-050, FUN-051): one `part_reference` object per row of a main
//! function's Parts tab, the project's copies of the parts they name, the data a selected
//! part gives the function and the conflicts that asks about.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::function::Function;
use crate::function_template;
use crate::object::{Document, Object, ObjectId};
use crate::parts::{self, Part};
use crate::props::class;
use crate::value::Value;

pub const CLASS: &str = "part_reference";
pub const NUMBER_KEY: &str = "part_ref.part_number";
pub const VARIANT_KEY: &str = "part_ref.part_variant";
/// The quantity, 1 when chosen (DEV-044).
pub const COUNT_KEY: &str = "part_ref.count";
/// Where the part was chosen from (FUN-033).
pub const SOURCE_KEY: &str = "part_ref.data_source";
/// The row, from 1.
pub const POSITION_KEY: &str = "part_ref.position";
/// The "subset / length" the reference stands for, and its unit (CAB-050).
pub const SUBSET_KEY: &str = "part_ref.subset_length_value";
pub const SUBSET_UNIT_KEY: &str = "part_ref.unit_for_subset_length";
/// At most this many parts per main function (FUN-034).
pub const MAX_ROWS: usize = 50;

/// The function's derived row keys (ADR-0065): slot n reads row n.
pub const FUNCTION_NUMBER_KEY: &str = "part_number";
pub const FUNCTION_VARIANT_KEY: &str = "part_variant";
/// DEV-049: the image file of a function's part n, from the part (shown as an image or QR
/// code through a property arrangement).
pub const FUNCTION_IMAGE_KEY: &str = "image_file_part";
/// DEV-049: external document link n of the function's first part.
pub const FUNCTION_DOCUMENT_KEY: &str = "part_external_document";
/// The part properties they show.
const PART_IMAGE_KEY: &str = "part.image_file";
const PART_DOCUMENT_KEY: &str = "part.external_document_n";

/// The references of function `function`, in row order.
pub fn references(doc: &Document, function: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(function)
        .filter(|o| o.class == CLASS)
        .collect();
    v.sort_by_key(|o| o.get(POSITION_KEY).and_then(Value::as_int).unwrap_or(0));
    v
}

/// One row of a Parts tab as edited (FUN-051): its part, quantity and the reference data
/// typed at it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    pub number: String,
    pub variant: String,
    pub count: i64,
    pub source: String,
    /// `part_ref.*` values the user entered (FUN-044); the others show the part's.
    pub data: BTreeMap<String, Value>,
}

impl Row {
    pub fn new(number: &str, variant: &str) -> Row {
        Row {
            number: number.into(),
            variant: variant.into(),
            count: 1,
            ..Default::default()
        }
    }
}

/// The rows of function `function` as stored.
pub fn rows(doc: &Document, function: ObjectId) -> Vec<Row> {
    references(doc, function)
        .into_iter()
        .map(|r| Row {
            number: r.text(NUMBER_KEY).to_string(),
            variant: r.text(VARIANT_KEY).to_string(),
            count: r.get(COUNT_KEY).and_then(Value::as_int).unwrap_or(1),
            source: r.text(SOURCE_KEY).to_string(),
            data: r
                .props
                .iter()
                .filter(|(k, slot, _)| *slot == 0 && !OWN_KEYS.contains(k))
                .map(|(k, _, v)| (k.to_string(), v.clone()))
                .collect(),
        })
        .collect()
}

/// What a reference object holds besides the reference data.
const OWN_KEYS: [&str; 5] = [NUMBER_KEY, VARIANT_KEY, COUNT_KEY, SOURCE_KEY, POSITION_KEY];

/// The changes giving function `function` exactly `rows` (FUN-051): its old references
/// removed, the rows inserted in order. Refused where the function takes no parts (FUN-001),
/// is device-protected (DEV-063), for more than 50 rows or a row without a part number.
pub fn set_rows(doc: &Document, function: ObjectId, rows: &[Row]) -> Result<Vec<Change>, String> {
    let f = doc.get(function).ok_or("No such function")?;
    if !rows.is_empty() && !Function(f).takes_parts() {
        return Err("Only main functions carry parts".into());
    }
    if crate::protection::device(f) {
        return Err("The device is protected: its parts cannot change".into());
    }
    if rows.len() > MAX_ROWS {
        return Err(format!("A function carries at most {MAX_ROWS} parts"));
    }
    let mut out: Vec<Change> = references(doc, function)
        .iter()
        .map(|r| Change::Remove(r.id))
        .collect();
    out.extend(new_references(function, rows)?);
    Ok(out)
}

/// The reference objects of `rows` under `function`, in order, without checking the
/// function: for functions created in the same step (TRM-033).
pub fn new_references(function: ObjectId, rows: &[Row]) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for (n, row) in rows.iter().enumerate() {
        let (number, variant) = parts::identity(&row.number, &row.variant)?;
        let mut o = Object::new(CLASS);
        o.parent = Some(function);
        o.props.insert_raw(NUMBER_KEY, 0, Value::Text(number));
        o.props.insert_raw(VARIANT_KEY, 0, Value::Text(variant));
        o.props
            .insert_raw(COUNT_KEY, 0, Value::Int(row.count.max(1)));
        if !row.source.is_empty() {
            o.props
                .insert_raw(SOURCE_KEY, 0, Value::Text(row.source.clone()));
        }
        o.props
            .insert_raw(POSITION_KEY, 0, Value::Int(n as i64 + 1));
        for (k, v) in &row.data {
            o.props.insert_raw(k, 0, v.clone());
        }
        out.push(Change::Insert(o));
    }
    Ok(out)
}

/// Gives item `id`, which `changes` insert, part `row` as its own: the item becomes a main
/// function, for the lists.
pub fn give(id: ObjectId, row: &Row, changes: &mut Vec<Change>) -> Result<(), String> {
    for c in changes.iter_mut() {
        if let Change::Insert(o) = c
            && o.id == id
        {
            let main = Value::Bool(true);
            o.props.insert_raw(crate::function::MAIN_KEY, 0, main);
        }
    }
    changes.extend(new_references(id, std::slice::from_ref(row))?);
    Ok(())
}

/// The references whose function `applied` removes (ADR-0065): they go with it, whichever
/// command deleted it.
pub fn orphaned(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let removed: Vec<ObjectId> = applied
        .iter()
        .filter_map(|c| match c {
            Change::Remove(id) => Some(*id),
            _ => None,
        })
        .collect();
    if removed.is_empty() {
        return Vec::new();
    }
    doc.of_class(CLASS)
        .filter(|r| r.parent.is_some_and(|p| removed.contains(&p)) && !removed.contains(&r.id))
        .map(|r| Change::Remove(r.id))
        .collect()
}

/// The project's parts store (ADR-0065): the `parts_database` object under the project root.
pub fn store(doc: &Document) -> Option<&Object> {
    let root = doc.of_class(class::PROJECT).next()?.id;
    doc.children(root)
        .find(|o| o.class == parts::DATABASE_CLASS)
}

/// The project's copy of part `number` (`variant`).
pub fn stored<'a>(doc: &'a Document, number: &str, variant: &str) -> Option<&'a Object> {
    let s = store(doc)?;
    doc.children(s.id).find(|o| {
        o.class == parts::CLASS && Part(o).number() == number && Part(o).variant() == variant
    })
}

/// The project's copy of part `number`, for places that know no variants: the one without a
/// variant, else the first.
pub fn stored_by_number<'a>(doc: &'a Document, number: &str) -> Option<&'a Object> {
    stored(doc, number, "").or_else(|| {
        doc.children(store(doc)?.id)
            .find(|o| o.class == parts::CLASS && Part(o).number() == number)
    })
}

/// The changes copying the variants `wanted` (number, variant) from `central` into the
/// project's store, with their function templates, accessories and positions (FUN-034,
/// FUN-035, ADR-0071): the store is made when
/// missing; variants the project holds already stay as they are (synchronization refreshes
/// them, T5.11). A variant missing from `central` is refused. The definitions of the part
/// properties the copies hold come along, read-only in the project (EDT-054).
pub fn store_parts(
    project: &Document,
    central: &Document,
    wanted: &[(String, String)],
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    let root = project
        .of_class(class::PROJECT)
        .next()
        .ok_or("No project")?
        .id;
    let store_id = match store(project) {
        Some(s) => s.id,
        None => {
            let mut s = Object::new(parts::DATABASE_CLASS);
            s.parent = Some(root);
            let id = s.id;
            out.push(Change::Insert(s));
            id
        }
    };
    out.extend(copy_parts_into(project, root, store_id, central, wanted)?);
    Ok(out)
}

/// The part of the project (FLU-048) of number `code`, made in the store it has: a copy of its
/// part `template` with everything under it; empty, or where the store lacks that part, a
/// new one of product group fluid power, lines.
pub fn project_part(project: &Document, code: &str, template: &str) -> Result<Vec<Change>, String> {
    let store = store(project).ok_or("The project has no parts")?.id;
    let (number, _) = parts::identity(code, "")?;
    if let Some(from) = stored(project, template, "") {
        let mut copy = project.copy_subtree(from.id, Some(store));
        let part = copy
            .iter_mut()
            .find(|o| o.class == parts::CLASS)
            .ok_or("The part template cannot be copied")?;
        part.props
            .insert_raw(parts::NUMBER_KEY, 0, Value::Text(number));
        return Ok(copy.into_iter().map(Change::Insert).collect());
    }
    let (id, made) = parts::new_part(project, store, &number, "")?;
    let classification = [
        (parts::GENERIC_GROUP_KEY, "fluid_power"),
        (parts::GROUP_KEY, "lines_conduits_fluid"),
    ];
    Ok(std::iter::once(made)
        .chain(
            classification
                .into_iter()
                .map(|(k, v)| Change::set(id, k, Value::Text(v.into()))),
        )
        .collect())
}

/// Copies of parts `wanted` of `central` under parts store `store_id` of `target`, with all
/// a placed part needs without `central`: function templates, harness pins, numbers, 3D and
/// 2D windows, accessories and positions, the connection point and drilling patterns, the
/// materials and hatches they name, a wire terminal's crimp applicators, and the part property
/// definitions (under `root`). Parts the store already holds are skipped.
pub fn copy_parts_into(
    target: &Document,
    root: ObjectId,
    store_id: ObjectId,
    central: &Document,
    wanted: &[(String, String)],
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    let mut done: Vec<(String, String)> = Vec::new();
    let mut copied: Vec<&Object> = Vec::new();
    // P3D-035, P3D-011: the connection point and drilling patterns the parts name, those of
    // parts already held included: earlier versions stored parts without them.
    let mut patterns: Vec<(&str, String)> = Vec::new();
    let copies = |rows: crate::part_structure::Rows, part: ObjectId, to: ObjectId| {
        rows.of(central, part).into_iter().map(move |r| {
            let mut c = Object::new(rows.class);
            c.parent = Some(to);
            for (k, slot, v) in r.props.iter() {
                c.props.insert_raw(k, slot, v.clone());
            }
            Change::Insert(c)
        })
    };
    let drilling = crate::drilling::REFS;
    // HPRT-034: a wire terminal's crimp applicators, to choose from where it is placed; those
    // of a held terminal included.
    let applicators: Vec<(String, String)> = wanted
        .iter()
        .filter_map(|(n, v)| parts::find(central, n, v))
        .flat_map(|t| crate::harness_cable::applicators(central, t))
        .map(|a| (Part(a).number().to_string(), Part(a).variant().to_string()))
        .collect();
    // FDEF-087: the parts of a busbar adapter's rails, whose profile they say.
    use crate::part_structure::{KEEP_OUT_AREAS, RAIL_KEYS, RAILS};
    let rails: Vec<(String, String)> = wanted
        .iter()
        .filter_map(|(n, v)| parts::find(central, n, v))
        .flat_map(|p| RAILS.of(central, p.id))
        .map(|r| [3, 4].map(|k| r.text(RAIL_KEYS[k].0).to_string()))
        .filter(|[n, v]| parts::find(central, n, v).is_some())
        .map(<(String, String)>::from)
        .collect();
    // PART-023: the parts an assembly places separately, for their sizes and 3D macros.
    let separate: Vec<(String, String)> = wanted
        .iter()
        .filter_map(|(n, v)| parts::find(central, n, v))
        .flat_map(|p| crate::part_structure::placed_separately(central, p))
        .map(|p| (Part(p).number().to_string(), Part(p).variant().to_string()))
        .collect();
    let named = applicators.iter().chain(&rails).chain(&separate);
    for (number, variant) in wanted.iter().chain(named) {
        if done.contains(&(number.clone(), variant.clone())) {
            continue;
        }
        if let Some(held) = target.children(store_id).find(|o| {
            o.class == parts::CLASS && Part(o).number() == number && Part(o).variant() == variant
        }) {
            done.push((number.clone(), variant.clone()));
            patterns.extend(crate::part_data::pattern_names(target, held));
            if drilling.of(target, held.id).is_empty()
                && let Some(part) = parts::find(central, number, variant)
            {
                patterns.extend(crate::part_data::pattern_names(central, part));
                out.extend(copies(drilling, part.id, held.id));
            }
            for rows in [RAILS, KEEP_OUT_AREAS] {
                if rows.of(target, held.id).is_empty()
                    && let Some(part) = parts::find(central, number, variant)
                {
                    out.extend(copies(rows, part.id, held.id));
                }
            }
            continue;
        }
        done.push((number.clone(), variant.clone()));
        let part = parts::find(central, number, variant)
            .ok_or_else(|| format!("Part {number} ({variant}) is not in the parts database"))?;
        let mut copy = Object::new(parts::CLASS);
        copy.parent = Some(store_id);
        for (k, slot, v) in part.props.iter() {
            copy.props.insert_raw(k, slot, v.clone());
        }
        let copy_id = copy.id;
        copied.push(part);
        patterns.extend(crate::part_data::pattern_names(central, part));
        out.push(Change::Insert(copy));
        for t in function_template::templates(central, part.id) {
            let mut c = Object::new(function_template::CLASS);
            c.parent = Some(copy_id);
            for (k, slot, v) in t.props.iter() {
                c.props.insert_raw(k, slot, v.clone());
            }
            out.push(Change::Insert(c));
        }
        // ADR-0154, ADR-0155, ADR-0160, HWS-003: its harness pins (with a grouped pin's
        // members), cable content tree, external numbers and 3D window, so a placed harness
        // part has its pins, content, geometry and mounting points without the library;
        // HPRJ-034: its documents and its accessories and alternatives to choose from.
        let mut queue: Vec<(ObjectId, ObjectId)> = vec![(part.id, copy_id)];
        let mut renamed = std::collections::HashMap::new();
        let first = out.len();
        while let Some((from, to)) = queue.pop() {
            for child in central.children(from).filter(|c| {
                c.class == crate::harness_pins::PIN_CLASS
                    || c.class == crate::harness_cable::NODE_CLASS
                    || c.class == crate::harness_cable_map::MAP_CLASS
                    || c.class == crate::harness_part::NUMBER_CLASS
                    || c.class == crate::harness_window3d::CLASS
                    || c.class == crate::harness_part_extras::DOCUMENT_CLASS
                    || c.class == crate::harness_part_extras::LINK_CLASS
            }) {
                let mut c = Object::new(&child.class);
                c.parent = Some(to);
                for (k, slot, v) in child.props.iter() {
                    c.props.insert_raw(k, slot, v.clone());
                }
                renamed.insert(child.id, c.id);
                queue.push((child.id, c.id));
                out.push(Change::Insert(c));
            }
        }
        // HWS-011: an assembly has the pins of the connectable objects in it.
        for mut pin in crate::harness_part_logic::contained_pins(central, part) {
            pin.parent = Some(copy_id);
            out.push(Change::Insert(pin));
        }
        // ADR-0160: its 2D windows whole, for nailboard symbols (HPRT-042).
        for w in crate::harness_window2d::windows(central, part.id) {
            out.extend(
                central
                    .copy_subtree(w.id, Some(copy_id))
                    .into_iter()
                    .map(Change::Insert),
            );
        }
        // HPRT-022, HPRT-041: the wire-to-pin rows name their wire nodes by id, the 2D pins
        // their 3D pins: the copies' ids.
        for c in &mut out[first..] {
            if let Change::Insert(o) = c {
                crate::object::follow_copies(o, &renamed);
            }
        }
        // ADR-0071: its accessories and positions, for the parts list's break-up; PART-027:
        // which drilling patterns it uses.
        for rows in [
            crate::part_structure::ACCESSORIES,
            crate::part_structure::POSITIONS,
            drilling,
            RAILS,
            KEEP_OUT_AREAS,
        ] {
            out.extend(copies(rows, part.id, copy_id));
        }
    }
    patterns.sort_unstable();
    patterns.dedup();
    for (class, name) in patterns {
        if crate::part_data::pattern_of(target, class, &name).is_none()
            && let Some(pattern) = crate::part_data::pattern_of(central, class, &name)
        {
            out.extend(
                central
                    .copy_subtree(pattern.id, Some(store_id))
                    .into_iter()
                    .map(Change::Insert),
            );
        }
    }
    // ADR-0164: the materials and hatches the copied parts and their 3D windows name, so a
    // placed part looks as in the library.
    use crate::harness_style as st;
    let mut styles: Vec<(&str, String)> = Vec::new();
    for part in &copied {
        let mut named = vec![
            (
                st::MATERIAL_CLASS,
                part.text(crate::harness_special::MATERIAL_KEY),
            ),
            (
                st::HATCH_CLASS,
                part.text(crate::harness_special::HATCH_KEY),
            ),
        ];
        for o in crate::harness_window3d::objects(central, part.id) {
            named.push((st::MATERIAL_CLASS, o.text(st::MATERIAL_KEY)));
        }
        for (class, name) in named {
            if !name.is_empty() && !styles.iter().any(|(c, n)| *c == class && n == name) {
                styles.push((class, name.to_string()));
            }
        }
    }
    for (class, name) in styles {
        if st::find(target, class, &name).is_none()
            && let Some(style) = st::find(central, class, &name)
        {
            let mut c = style.clone();
            c.id = ObjectId::new();
            c.parent = Some(store_id);
            out.push(Change::Insert(c));
        }
    }
    // The definitions go first, so the copies' values are known when stored.
    let mut definitions = crate::part_properties::carry_definitions(target, root, central, &copied);
    definitions.extend(out);
    Ok(definitions)
}

/// The part key a reference data key defaults from (FUN-044): `part_ref.X` reads `part.X`;
/// a user-defined part property valid for part references (EDT-056), whose key carries no
/// `part_ref.` prefix (every built-in reference key does), reads itself.
pub fn part_key(reference_key: &str) -> Option<String> {
    Some(match reference_key.strip_prefix("part_ref.") {
        Some(rest) => format!("part.{rest}"),
        None => reference_key.to_string(),
    })
}

/// Reference data `key` of row `row` as shown (FUN-044): the value typed at the row, else
/// the stored part's. The flag says whether it was typed and differs from the part's (shown
/// highlighted).
pub fn shown(project: &Document, row: &Row, key: &str) -> (Option<Value>, bool) {
    let from_part = part_key(key).and_then(|pk| {
        stored(project, &row.number, &row.variant).and_then(|p| p.get(&pk).cloned())
    });
    match row.data.get(key) {
        Some(v) => {
            let differs = from_part.as_ref() != Some(v);
            (Some(v.clone()), differs)
        }
        None => (from_part, false),
    }
}

/// Drops the reference data equal to the part's (FUN-044: reselecting a part removes it).
pub fn drop_identical(project: &Document, row: &mut Row) {
    let keys: Vec<String> = row.data.keys().cloned().collect();
    for k in keys {
        if !shown(project, row, &k).1 {
            row.data.remove(&k);
        }
    }
}

/// What a selected part gives its function (FUN-043): (part key, function key), the first
/// list for every device, the second for cables.
pub const TRANSFER: [(&str, &str); 18] = [
    // PLC-004.
    (DRIVE_TYPE_PART_KEY, DRIVE_TYPE_FUNCTION_KEY),
    ("part.coil_voltage", "coil_voltage"),
    ("part.switching_capacity", "contact_switching_capacity"),
    ("part.plc_type_designation", "plc_type_designation"),
    (
        "part.device_description_file_name",
        "device_description_file_name",
    ),
    ("part.object_description", "object_description"),
    ("part.version", "version"),
    (
        "part.address_range_siemens_step_7_classic",
        "address_range_vendor_step_classic",
    ),
    ("part.bus_coupler_head_station", "bus_coupler_head_station"),
    ("part.cpu", "cpu"),
    ("part.power_supply", "power_supply"),
    ("part.bus_distribution_device", "bus_distribution_device"),
    ("part.plc_station_type", "plc_station_type"),
    (
        "part.plc_device_data_length_inputs",
        "plc_device_data_length_inputs",
    ),
    (
        "part.plc_device_data_length_outputs",
        "plc_device_data_length_outputs",
    ),
    (
        "part.plc_device_template_identifier",
        "plc_device_templateidentifier",
    ),
    (
        "part.connection_point_cross_section",
        "connection_point_cross_section",
    ),
    ("part.plugs_number_of_pins", "plugs_number_of_pins"),
];
pub const CABLE_TRANSFER: [(&str, &str); 7] = [
    (
        "part.number_of_connections",
        "cable_conduit_number_of_connections",
    ),
    (
        "part.cable_conduit_designation_in_graphic",
        "cable_conduit_designation_in_graphic",
    ),
    (
        "part.cable_assignment_diagram_form",
        "cable_assignment_diagram_form",
    ),
    ("part.length_prefabricated", "cable_conduit_length"),
    ("part.voltage", "cables_voltage"),
    // FLU-040: a hose line's or pipe's dimensions at its ends.
    crate::fluid_parts::PART_ENDS[0],
    crate::fluid_parts::PART_ENDS[1],
];
/// Technical characteristics come from the part only when its main template has none
/// (FUN-043).
pub const TECHNICAL_PART_KEY: &str = "part.technical_characteristics";
pub const TECHNICAL_FUNCTION_KEY: &str = "technical_characteristics";
/// The drive device type a selected part gives its function (PLC-004).
pub const DRIVE_TYPE_PART_KEY: &str = "part.drive_device_type";
pub const DRIVE_TYPE_FUNCTION_KEY: &str = "drive_device_type";

/// A value the part gives the function (FUN-043, FUN-050): `current` is the function's
/// value, if any; differing non-empty values are conflicts the user resolves.
#[derive(Debug, Clone, PartialEq)]
pub struct Transfer {
    pub function_key: String,
    /// The function property's slot: 0, 1 for the indexed drive device type (PLC-004), the
    /// subdevice's for subdevice data (PLC-023).
    pub slot: u16,
    pub part_key: String,
    pub value: Value,
    pub current: Option<Value>,
}

impl Transfer {
    pub fn conflicts(&self) -> bool {
        self.current.as_ref().is_some_and(|c| *c != self.value)
    }
}

/// How a conflict is resolved (FUN-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resolution {
    Retain,
    #[default]
    Overwrite,
    /// The part's value after the function's (texts only; others overwrite).
    Attach,
}

/// The main template of a part: its first template of a definition that may be a main
/// function (FUN-035).
pub fn main_template<'a>(doc: &'a Document, part: &Object) -> Option<&'a Object> {
    let lib = crate::function_definitions::library();
    function_template::templates(doc, part.id)
        .into_iter()
        .find(|t| {
            lib.get(t.text(function_template::DEFINITION_KEY))
                .is_some_and(|d| d.main)
        })
}

/// What the stored part `part` gives function `function` (FUN-043), equal values left out.
pub fn transfers(project: &Document, function: &Object, part: &Object) -> Vec<Transfer> {
    let cable = crate::cable::is_cable(function);
    let mut pairs: Vec<(&str, &str)> = TRANSFER.to_vec();
    if cable {
        pairs.extend(CABLE_TRANSFER);
    }
    let template_technical = main_template(project, part)
        .and_then(|t| t.get(function_template::TECHNICAL_KEY))
        .is_some();
    if !template_technical {
        pairs.push((TECHNICAL_PART_KEY, TECHNICAL_FUNCTION_KEY));
    }
    let mut out: Vec<Transfer> = pairs
        .into_iter()
        .filter_map(|(pk, fk)| {
            let value = part.get(pk)?.clone();
            let current = function.get(fk).cloned();
            (current.as_ref() != Some(&value)).then(|| Transfer {
                function_key: fk.into(),
                slot: 0,
                part_key: pk.into(),
                value,
                current,
            })
        })
        .collect();
    // PLC-023: the part's subdevices, each into its slot.
    let slots = crate::plc::SUBDEVICE_TRANSFER
        .into_iter()
        .flat_map(|(pk, fk)| (1..=crate::plc::SUBDEVICES).map(move |k| (pk, fk, k)));
    for (part_key, function_key, slot) in slots {
        let Some(value) = part.props.get(part_key, slot).cloned() else {
            continue;
        };
        let current = function.props.get(function_key, slot).cloned();
        if current.as_ref() != Some(&value) {
            out.push(Transfer {
                function_key: function_key.into(),
                slot,
                part_key: part_key.into(),
                value,
                current,
            });
        }
    }
    // FUN-043: the main template's technical characteristics, when it has them.
    if template_technical
        && let Some(value) = main_template(project, part)
            .and_then(|t| t.get(function_template::TECHNICAL_KEY).cloned())
    {
        let current = function.get(TECHNICAL_FUNCTION_KEY).cloned();
        if current.as_ref() != Some(&value) {
            out.push(Transfer {
                function_key: TECHNICAL_FUNCTION_KEY.into(),
                slot: 0,
                part_key: function_template::TECHNICAL_KEY.into(),
                value,
                current,
            });
        }
    }
    out
}

/// The changes applying `transfers` to function `function` with `resolve` deciding each
/// conflict (FUN-050); values without a conflict are written.
pub fn apply_transfers(
    function: ObjectId,
    transfers: &[Transfer],
    resolve: impl Fn(&Transfer) -> Resolution,
) -> Vec<Change> {
    transfers
        .iter()
        .filter_map(|t| {
            let value = if !t.conflicts() {
                t.value.clone()
            } else {
                match resolve(t) {
                    Resolution::Retain => return None,
                    Resolution::Overwrite => t.value.clone(),
                    Resolution::Attach => match (&t.current, &t.value) {
                        (Some(Value::Text(a)), Value::Text(b)) => Value::Text(format!("{a} {b}")),
                        _ => t.value.clone(),
                    },
                }
            };
            Some(Change::SetProp {
                id: function,
                key: t.function_key.clone(),
                slot: t.slot,
                value: Some(value),
            })
        })
        .collect()
}

/// The drive device type of `function` (PLC-004): its own, else its device part's.
/// A part reaches a function without device selection too (a macro, the parts list), and
/// then only the part names the type.
pub fn drive_type(doc: &Document, function: &Object) -> String {
    let own = Some(function.text(DRIVE_TYPE_FUNCTION_KEY)).filter(|t| !t.is_empty());
    let of_part = || {
        let refs = references(doc, function.id);
        let r = refs.first()?;
        stored(doc, r.text(NUMBER_KEY), r.text(VARIANT_KEY))?
            .get(DRIVE_TYPE_PART_KEY)
            .and_then(Value::as_text)
    };
    own.or_else(of_part).unwrap_or_default().to_string()
}

/// Row `slot` (from 1) of a function's derived part keys (ADR-0065).
pub fn derived(doc: &Document, function: &Object, key: &str, slot: u16) -> Option<Value> {
    let refs = references(doc, function.id);
    // DEV-049: values of the parts the function names (the project's copies); replacing the
    // part changes them.
    let part_value = |r: &Object, k: &str, slot: u16| {
        crate::parts::find(doc, r.text(NUMBER_KEY), r.text(VARIANT_KEY))
            .and_then(|p| p.props.get(k, slot))
            .and_then(Value::as_text)
            .filter(|t| !t.is_empty())
            .map(|t| Value::Text(t.to_string()))
    };
    match key {
        FUNCTION_IMAGE_KEY => {
            return part_value(
                refs.get(usize::from(slot).checked_sub(1)?)?,
                PART_IMAGE_KEY,
                0,
            );
        }
        FUNCTION_DOCUMENT_KEY => return part_value(refs.first()?, PART_DOCUMENT_KEY, slot),
        _ => {}
    }
    let r = refs.get(usize::from(slot).checked_sub(1)?)?;
    let k = match key {
        FUNCTION_NUMBER_KEY => NUMBER_KEY,
        FUNCTION_VARIANT_KEY => VARIANT_KEY,
        _ => return None,
    };
    let v = r.text(k);
    (!v.is_empty()).then(|| Value::Text(v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    /// A project with one page.
    struct Project {
        s: Session,
        page: ObjectId,
    }

    impl Project {
        fn new() -> Project {
            let mut s = Session::new(Document::new(), PropertyRegistry::standard());
            let root = Object::new(class::PROJECT);
            let mut page = Object::new(class::PAGE);
            page.parent = Some(root.id);
            let page_id = page.id;
            s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
                .unwrap();
            Project { s, page: page_id }
        }

        fn coil(&mut self, dt: &str) -> ObjectId {
            let tag = [(Block::Device, dt.to_string())];
            let (id, c) =
                crate::function::create(&self.s.doc, self.page, COIL, &tag, &Default::default())
                    .unwrap();
            self.s.commit("f", c).unwrap();
            id
        }

        fn apply(&mut self, c: Vec<Change>) {
            self.s.commit("c", c).unwrap();
        }
    }

    /// A central database with a contactor part and its templates.
    fn central() -> (Session, ObjectId) {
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
            "voltage",
            vec![Change::set(
                p,
                "part.coil_voltage",
                Value::Quantity(
                    crate::units::Quantity::parse(crate::units::UnitGroup::Voltage, "24 V", None)
                        .unwrap(),
                ),
            )],
        )
        .unwrap();
        (s, p)
    }

    #[test]
    fn part_properties_come_along_and_show_at_references() {
        // EDT-054/056: storing a part brings its user-defined property, read-only in the
        // project; valid for part references, the row shows the part's value.
        use crate::user_properties::{self as up, UserProperty};
        let (mut c, part) = central();
        let root = c.doc.get(part).unwrap().parent.unwrap();
        let mut prop = UserProperty::for_parts("Acme.Color");
        prop.part_references = true;
        let (_, ch) = up::create(&c.doc, root, &prop).unwrap();
        c.commit("prop", vec![ch]).unwrap();
        c.commit(
            "v",
            vec![Change::set(part, "Acme.Color", Value::Text("red".into()))],
        )
        .unwrap();
        let mut p = Project::new();
        let k = p.coil("K1");
        let mut changes =
            store_parts(&p.s.doc, &c.doc, &[("SIE.3RT".into(), String::new())]).unwrap();
        changes.extend(set_rows(&p.s.doc, k, &[Row::new("SIE.3RT", "")]).unwrap());
        p.apply(changes);
        let copy = up::find(&p.s.doc, "Acme.Color").unwrap();
        assert!(copy.from_parts);
        assert!(p.s.registry.get(CLASS, "Acme.Color").is_some());
        let row = &rows(&p.s.doc, k)[0];
        assert_eq!(
            shown(&p.s.doc, row, "Acme.Color").0,
            Some(Value::Text("red".into()))
        );
    }

    #[test]
    fn rows_are_stored_in_order_at_main_functions_only() {
        // DEV-044 acceptance: two parts chosen give two rows of quantity 1; FUN-001: only
        // main functions carry parts.
        let mut p = Project::new();
        let k1 = p.coil("K1");
        let aux = p.coil("K1");
        let rows_in = vec![Row::new("SIE.3RT", ""), Row::new("SIE.AUX", "1")];
        let c = set_rows(&p.s.doc, k1, &rows_in).unwrap();
        p.apply(c);
        let got = rows(&p.s.doc, k1);
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].variant, "1");
        assert!(got.iter().all(|r| r.count == 1));
        assert!(
            set_rows(&p.s.doc, aux, &rows_in).is_err(),
            "an auxiliary function"
        );
        // The function's derived keys read the rows.
        let f = p.s.doc.get(k1).unwrap();
        assert_eq!(
            derived(&p.s.doc, f, FUNCTION_NUMBER_KEY, 2),
            Some(Value::Text("SIE.AUX".into()))
        );
        assert_eq!(derived(&p.s.doc, f, FUNCTION_NUMBER_KEY, 3), None);
        // Reordering moves whole rows.
        let mut swapped = got.clone();
        swapped.swap(0, 1);
        let c = set_rows(&p.s.doc, k1, &swapped).unwrap();
        p.apply(c);
        assert_eq!(rows(&p.s.doc, k1)[0].number, "SIE.AUX");
        assert_eq!(references(&p.s.doc, k1).len(), 2, "the old rows are gone");
        // Deleting the function deletes its rows, in the same undo step.
        p.apply(vec![Change::Remove(k1)]);
        assert!(p.s.doc.of_class(CLASS).next().is_none());
        p.s.undo().unwrap();
        assert_eq!(references(&p.s.doc, k1).len(), 2);
        // Fifty-one rows are refused.
        let many = vec![Row::new("P", ""); MAX_ROWS + 1];
        assert!(set_rows(&p.s.doc, k1, &many).is_err());
    }

    #[test]
    fn a_device_protected_function_keeps_its_parts() {
        // DEV-063: device protection blocks part selection.
        let mut p = Project::new();
        let k1 = p.coil("K1");
        p.s.commit_system(
            "protect",
            vec![Change::set(
                k1,
                crate::protection::DEVICE_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        assert!(set_rows(&p.s.doc, k1, &[Row::new("P", "")]).is_err());
    }

    #[test]
    fn parts_are_copied_into_the_project_once_with_their_templates() {
        // FUN-034, PART-001: the project keeps its parts; a part placed twice is stored once.
        let (c, _) = central();
        let mut p = Project::new();
        let want = vec![("SIE.3RT".to_string(), String::new())];
        let ch = store_parts(&p.s.doc, &c.doc, &want).unwrap();
        p.apply(ch);
        let stored_part = stored(&p.s.doc, "SIE.3RT", "").expect("stored");
        assert_eq!(
            function_template::templates(&p.s.doc, stored_part.id).len(),
            1
        );
        assert!(
            store_parts(&p.s.doc, &c.doc, &want).unwrap().is_empty(),
            "already held"
        );
        assert!(store_parts(&p.s.doc, &c.doc, &[("NONE".into(), String::new())]).is_err());
    }

    #[test]
    fn selecting_a_coil_part_writes_its_voltage_and_asks_on_conflicts() {
        // FUN-043 acceptance: the coil voltage reaches the coil function. FUN-050: a
        // differing value is a conflict; "retain" keeps the function's.
        let (c, _) = central();
        let mut p = Project::new();
        let k1 = p.coil("K1");
        let ch = store_parts(&p.s.doc, &c.doc, &[("SIE.3RT".into(), String::new())]).unwrap();
        p.apply(ch);
        let part = stored(&p.s.doc, "SIE.3RT", "").unwrap();
        let t = transfers(&p.s.doc, p.s.doc.get(k1).unwrap(), part);
        assert_eq!(t.len(), 1);
        assert!(!t[0].conflicts());
        let ch = apply_transfers(k1, &t, |_| Resolution::Retain);
        p.apply(ch);
        assert!(p.s.doc.get(k1).unwrap().get("coil_voltage").is_some());
        // Another voltage at the function: a conflict.
        p.apply(vec![Change::set(
            k1,
            "coil_voltage",
            Value::Quantity(
                crate::units::Quantity::parse(crate::units::UnitGroup::Voltage, "230 V", None)
                    .unwrap(),
            ),
        )]);
        let part = stored(&p.s.doc, "SIE.3RT", "").unwrap();
        let t = transfers(&p.s.doc, p.s.doc.get(k1).unwrap(), part);
        assert!(t[0].conflicts());
        let before = p.s.doc.get(k1).unwrap().get("coil_voltage").cloned();
        let ch = apply_transfers(k1, &t, |_| Resolution::Retain);
        assert!(ch.is_empty());
        let ch = apply_transfers(k1, &t, |_| Resolution::Overwrite);
        p.apply(ch);
        assert_ne!(
            p.s.doc.get(k1).unwrap().get("coil_voltage").cloned(),
            before
        );
    }

    #[test]
    fn reference_data_defaults_from_the_part_and_shows_overrides() {
        // FUN-044 acceptance: an overwritten value is marked; cleared, the part's comes back;
        // reselecting drops values equal to the part's.
        let (c, p_central) = central();
        let mut central = c;
        central
            .commit(
                "group",
                vec![Change::set(
                    p_central,
                    "part.part_group",
                    Value::Text("G1".into()),
                )],
            )
            .unwrap();
        let mut p = Project::new();
        let ch = store_parts(&p.s.doc, &central.doc, &[("SIE.3RT".into(), String::new())]).unwrap();
        p.apply(ch);
        let mut row = Row::new("SIE.3RT", "");
        assert_eq!(
            shown(&p.s.doc, &row, "part_ref.part_group"),
            (Some(Value::Text("G1".into())), false)
        );
        row.data
            .insert("part_ref.part_group".into(), Value::Text("G2".into()));
        assert_eq!(
            shown(&p.s.doc, &row, "part_ref.part_group"),
            (Some(Value::Text("G2".into())), true)
        );
        row.data
            .insert("part_ref.part_group".into(), Value::Text("G1".into()));
        drop_identical(&p.s.doc, &mut row);
        assert!(row.data.is_empty());
    }

    #[test]
    fn a_part_reached_without_selection_gives_its_drive_device_type() {
        // PLC-004: a macro or the parts list puts the part there and nothing on the function;
        // selection copies the type, and a type of the function's own wins.
        let (central, _) = central();
        let mut p = Project::new();
        let k1 = p.coil("K1");
        let ch = store_parts(&p.s.doc, &central.doc, &[("SIE.3RT".into(), String::new())]).unwrap();
        p.apply(ch);
        let part = stored(&p.s.doc, "SIE.3RT", "").unwrap().id;
        let mut ch = set_rows(&p.s.doc, k1, &[Row::new("SIE.3RT", "")]).unwrap();
        let text = |t: &str| Value::Text(t.into());
        ch.push(Change::set(part, DRIVE_TYPE_PART_KEY, text("Converter")));
        p.apply(ch);
        assert_eq!(drive_type(&p.s.doc, p.s.doc.get(k1).unwrap()), "Converter");
        let part = p.s.doc.get(part).unwrap();
        let t = transfers(&p.s.doc, p.s.doc.get(k1).unwrap(), part);
        p.apply(apply_transfers(k1, &t, |_| Resolution::Overwrite));
        let copied = |p: &Project| {
            p.s.doc
                .get(k1)
                .unwrap()
                .text(DRIVE_TYPE_FUNCTION_KEY)
                .to_string()
        };
        assert_eq!(copied(&p), "Converter");
        p.apply(vec![Change::set(
            k1,
            DRIVE_TYPE_FUNCTION_KEY,
            text("Encoder"),
        )]);
        assert_eq!(drive_type(&p.s.doc, p.s.doc.get(k1).unwrap()), "Encoder");
    }

    #[test]
    fn the_transfer_tables_name_existing_keys_of_equal_types() {
        let reg = PropertyRegistry::standard();
        for (pk, fk) in TRANSFER.iter().chain(CABLE_TRANSFER.iter()) {
            let p = reg.get(parts::CLASS, pk).unwrap_or_else(|| panic!("{pk}"));
            let f = reg
                .get(crate::function::CLASS, fk)
                .unwrap_or_else(|| panic!("{fk}"));
            assert_eq!(p.value_type, f.value_type, "{pk} -> {fk}");
        }
        for (pk, fk) in crate::plc::SUBDEVICE_TRANSFER {
            let p = reg.get(parts::CLASS, pk).unwrap_or_else(|| panic!("{pk}"));
            let f = reg
                .get(crate::function::CLASS, fk)
                .unwrap_or_else(|| panic!("{fk}"));
            assert_eq!(p.value_type, f.value_type, "{pk} -> {fk}");
            for d in [p, f] {
                assert_eq!(
                    d.slots,
                    crate::props::Slots::Fixed(crate::plc::SUBDEVICES),
                    "{}",
                    d.key
                );
            }
        }
    }

    #[test]
    fn a_function_shows_its_parts_image_and_documents() {
        // DEV-049 acceptance (the value behind the QR or image display): the function shows
        // its part's image file and document links; another part changes them.
        let (mut c, p) = central();
        c.commit(
            "image",
            vec![
                Change::set(p, PART_IMAGE_KEY, Value::Text("C:/img/3rt.png".into())),
                Change::SetProp {
                    id: p,
                    key: PART_DOCUMENT_KEY.into(),
                    slot: 2,
                    value: Some(Value::Text("https://example.com/3rt.pdf".into())),
                },
            ],
        )
        .unwrap();
        let root = c.doc.of_class(parts::DATABASE_CLASS).next().unwrap().id;
        let (_, other) = parts::new_part(&c.doc, root, "OTHER", "").unwrap();
        c.commit("other", vec![other]).unwrap();
        let mut proj = Project::new();
        let k = proj.coil("K1");
        let mut changes = store_parts(
            &proj.s.doc,
            &c.doc,
            &[
                ("SIE.3RT".into(), String::new()),
                ("OTHER".into(), String::new()),
            ],
        )
        .unwrap();
        changes.extend(set_rows(&proj.s.doc, k, &[Row::new("SIE.3RT", "")]).unwrap());
        proj.apply(changes);
        let f = proj.s.doc.get(k).unwrap();
        assert_eq!(
            derived(&proj.s.doc, f, FUNCTION_IMAGE_KEY, 1),
            Some(Value::Text("C:/img/3rt.png".into()))
        );
        assert_eq!(
            derived(&proj.s.doc, f, FUNCTION_DOCUMENT_KEY, 2),
            Some(Value::Text("https://example.com/3rt.pdf".into()))
        );
        let c2 = set_rows(&proj.s.doc, k, &[Row::new("OTHER", "")]).unwrap();
        proj.apply(c2);
        let f = proj.s.doc.get(k).unwrap();
        assert_eq!(derived(&proj.s.doc, f, FUNCTION_IMAGE_KEY, 1), None);
    }
}
