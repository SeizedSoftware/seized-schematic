//! Planning object data (T7.27, ADR-0113; spec PRE-013…017, MAC-018~, MAC-022~): planned
//! PLC inputs and outputs with their pre-planning symbolic addresses, documents and pages
//! attached to segments, the macro of a planning object with its placeholder values,
//! function templates from the part and of its own, and planning objects made from parts.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::part_reference as pr;
use crate::segments as sg;
use crate::value::Value;

/// A planned PLC input or output of a segment (PRE-013).
pub const PLC_CLASS: &str = "segment_plc_address";
pub const PLC_POSITION_KEY: &str = "segplc.position";
pub const DIRECTION_KEY: &str = "plc_address_direction";
pub const DATA_TYPE_KEY: &str = "plc_address_data_type";
pub const COUNTER_KEY: &str = "plc_address_counter";
/// The row's own symbolic address component.
pub const SYMBOLIC_COMPONENT_KEY: &str = "plc_address_symbolic_address_single_component";
pub const ADDRESS_KEY: &str = "plc_address_address";
pub const FUNCTION_TEXT_KEY: &str = "plc_address_function_text";
pub const MACRO_ID_KEY: &str = "plc_address_macro_id";
/// A segment's symbolic address component (PRE-013).
pub const SEGMENT_SYMBOLIC_KEY: &str = "symbolic_address_single_component";

/// A segment's documents (PRE-014), as JSON rows of file and designation.
pub const DOCUMENTS_KEY: &str = "segment.documents";
/// The pages assigned to a segment (PRE-014), by id, one per line.
pub const PAGES_KEY: &str = "segment.pages";
/// A planning object's macro and variant (PRE-015).
pub const MACRO_KEY: &str = "macro";
pub const VARIANT_KEY: &str = "macro_variant";
/// Its placeholder values (PRE-015): per placeholder name, per variable, the value; JSON.
pub const VALUES_KEY: &str = "segment.placeholder_values";
/// A placeholder object left out of pre-planning (PRE-015, MAC-022~): never on the tab.
pub const NOT_IN_PRE_PLANNING_KEY: &str = "placeholder.not_in_pre_planning";

/// The planned PLC rows of segment `seg`, in order.
pub fn plc_rows(doc: &Document, seg: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.children(seg).filter(|o| o.class == PLC_CLASS).collect();
    v.sort_by_key(|o| o.get(PLC_POSITION_KEY).and_then(Value::as_int).unwrap_or(0));
    v
}

/// The change appending a PLC row to segment `seg` (PRE-013): a copy of row `like`'s
/// defaults (direction, data type, counter) when given.
pub fn new_plc_row(
    doc: &Document,
    seg: ObjectId,
    like: Option<ObjectId>,
) -> Result<(ObjectId, Change), String> {
    let s = doc
        .get(seg)
        .filter(|o| o.class == sg::CLASS)
        .ok_or("PLC rows belong to segments")?;
    if sg::basic_of(doc, s) == Some(sg::Basic::StructureSegment) {
        return Err("Structure segments carry no PLC addresses".into());
    }
    let rows = plc_rows(doc, seg);
    let next = rows
        .last()
        .and_then(|r| r.get(PLC_POSITION_KEY).and_then(Value::as_int))
        .unwrap_or(0)
        + 1;
    let mut o = Object::new(PLC_CLASS);
    o.parent = Some(seg);
    o.props.insert_raw(PLC_POSITION_KEY, 0, Value::Int(next));
    if let Some(src) = like.and_then(|id| doc.get(id)) {
        for k in [DIRECTION_KEY, DATA_TYPE_KEY, COUNTER_KEY] {
            if let Some(v) = src.get(k) {
                o.props.insert_raw(k, 0, v.clone());
            }
        }
    }
    let id = o.id;
    Ok((id, Change::Insert(o)))
}

/// The changes deleting PLC rows `ids` and renumbering the rest of their segment.
pub fn delete_plc_rows(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    let mut out: Vec<Change> = ids.iter().map(|id| Change::Remove(*id)).collect();
    let segs: std::collections::BTreeSet<ObjectId> = ids
        .iter()
        .filter_map(|id| doc.get(*id).and_then(|o| o.parent))
        .collect();
    for seg in segs {
        for (n, r) in plc_rows(doc, seg)
            .into_iter()
            .filter(|r| !ids.contains(&r.id))
            .enumerate()
        {
            let pos = Value::Int(n as i64 + 1);
            if r.get(PLC_POSITION_KEY) != Some(&pos) {
                out.push(Change::set(r.id, PLC_POSITION_KEY, pos));
            }
        }
    }
    out
}

/// The symbolic address (pre-planning) of PLC row `row` (PRE-013): the symbolic address
/// components of its segment and its superiors from the top down, then the row's own:
/// HK1, HW2, MA9 and I1 give `HK1HW2MA9I1`.
pub fn symbolic_address(doc: &Document, row: &Object) -> String {
    let Some(seg) = row.parent.and_then(|p| doc.get(p)) else {
        return String::new();
    };
    let mut out: String = sg::chain(doc, seg)
        .iter()
        .map(|s| s.text(SEGMENT_SYMBOLIC_KEY).trim())
        .collect();
    out.push_str(row.text(SYMBOLIC_COMPONENT_KEY).trim());
    out
}

/// A document attached to a segment (PRE-014).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Document_ {
    pub file: String,
    #[serde(default)]
    pub designation: String,
}

/// The documents of segment `o`.
pub fn documents(o: &Object) -> Vec<Document_> {
    serde_json::from_str(o.text(DOCUMENTS_KEY)).unwrap_or_default()
}

/// The change giving segment `id` documents `docs`.
pub fn set_documents(id: ObjectId, docs: &[Document_]) -> Change {
    Change::set(
        id,
        DOCUMENTS_KEY,
        Value::Text(serde_json::to_string(docs).expect("documents serialize")),
    )
}

/// The pages assigned to segment `o` (PRE-014) that still exist.
pub fn pages(doc: &Document, o: &Object) -> Vec<ObjectId> {
    o.text(PAGES_KEY)
        .lines()
        .filter_map(|l| l.trim().parse().ok().map(ObjectId))
        .filter(|id| doc.get(*id).is_some())
        .collect()
}

/// The change assigning `pages` to segment `id` (PRE-014).
pub fn set_pages(id: ObjectId, pages: &[ObjectId]) -> Change {
    let text = pages
        .iter()
        .map(ObjectId::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    Change::set(id, PAGES_KEY, Value::Text(text))
}

/// The assigned pages' full names, comma-separated: what a segment's report row lists
/// (PRE-014).
pub fn pages_text(doc: &Document, o: &Object, structure: &crate::page::PageStructure) -> String {
    pages(doc, o)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .map(|p| crate::page::PageRef(p).full_name(structure))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The placeholder values of planning object `o` (PRE-015): per placeholder, per
/// variable.
pub fn placeholder_values(o: &Object) -> BTreeMap<String, BTreeMap<String, String>> {
    serde_json::from_str(o.text(VALUES_KEY)).unwrap_or_default()
}

/// The change storing placeholder values `values` on planning object `id`.
pub fn set_placeholder_values(
    id: ObjectId,
    values: &BTreeMap<String, BTreeMap<String, String>>,
) -> Change {
    Change::set(
        id,
        VALUES_KEY,
        Value::Text(serde_json::to_string(values).expect("values serialize")),
    )
}

/// Whether placeholder object `o` shows on a planning object's macro tab (PRE-015): not
/// when flagged as not considered in pre-planning.
pub fn considered_in_pre_planning(o: &Object) -> bool {
    !matches!(o.get(NOT_IN_PRE_PLANNING_KEY), Some(Value::Bool(true)))
}

/// The parts of planning object `o`, by number and variant.
pub fn parts(doc: &Document, o: &Object) -> Vec<(String, String)> {
    pr::references(doc, o.id)
        .into_iter()
        .map(|r| {
            (
                r.text(pr::NUMBER_KEY).to_string(),
                r.text(pr::VARIANT_KEY).to_string(),
            )
        })
        .collect()
}

/// The function templates of planning object `o` (PRE-016): its parts' first (read-only,
/// `true`), in part order, then its own.
pub fn templates<'a>(doc: &'a Document, o: &Object) -> Vec<(&'a Object, bool)> {
    let mut out: Vec<(&Object, bool)> = parts(doc, o)
        .iter()
        .filter_map(|(n, v)| crate::parts::find(doc, n, v))
        .flat_map(|p| crate::function_template::templates(doc, p.id))
        .map(|t| (t, true))
        .collect();
    out.extend(
        crate::function_template::templates(doc, o.id)
            .into_iter()
            .map(|t| (t, false)),
    );
    out
}

/// "Find" (PRE-016): the changes copying part `part`'s templates to planning object `o`
/// as its own, without assigning the part.
pub fn copy_templates(doc: &Document, o: ObjectId, part: &Object) -> Vec<Change> {
    let next = crate::function_template::templates(doc, o).len() as i64;
    crate::function_template::templates(doc, part.id)
        .into_iter()
        .enumerate()
        .map(|(n, t)| {
            let mut c = Object::new(crate::function_template::CLASS);
            c.parent = Some(o);
            for (k, slot, v) in t.props.iter() {
                c.props.insert_raw(k, slot, v.clone());
            }
            c.props.insert_raw(
                crate::function_template::POSITION_KEY,
                0,
                Value::Int(next + n as i64 + 1),
            );
            Change::Insert(c)
        })
        .collect()
}

/// New device (planning object) (PRE-017): the changes creating a planning object of
/// definition `definition` below `parent`, designated `designation`, holding part
/// `number` `variant`.
pub fn new_from_part(
    doc: &Document,
    parent: ObjectId,
    definition: &str,
    designation: &str,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    let def = sg::definition(doc, definition).ok_or("No such segment definition")?;
    if sg::Definition::of(def, &crate::value::Lang::new("en")).basic() != sg::Basic::PlanningObject
    {
        return Err("Parts make planning objects".into());
    }
    let (id, change) = sg::new_segment(doc, parent, definition, designation)?;
    let mut out = vec![change];
    out.extend(pr::new_references(id, &[pr::Row::new(number, variant)])?);
    Ok((id, out))
}

/// The planning object definitions a part dropped below `parent` may become (PRE-017).
pub fn part_definitions(doc: &Document, parent: ObjectId) -> Vec<String> {
    let lang = crate::value::Lang::new("en");
    sg::definitions(doc)
        .into_iter()
        .map(|d| sg::Definition::of(d, &lang))
        .filter(|d| d.basic() == sg::Basic::PlanningObject)
        .map(|d| d.name)
        .filter(|n| sg::insert_problem(doc, parent, n).is_none())
        .collect()
}

// Detailed planning (T7.28; PRE-019, PRE-020, PRE-021, PRE-025, PRE-026, PRE-028).

/// A function's linked segment (PRE-020, PRE-021), by id.
pub const LINK_KEY: &str = "segment.linked";
/// The macro ID matching macro contents to templates (PRE-026).
pub const MACRO_ID_FUNCTION_KEY: &str = "macro_id";

/// The segment function `o` is linked to.
pub fn linked_segment(o: &Object) -> Option<ObjectId> {
    o.text(LINK_KEY).parse().ok().map(ObjectId)
}

/// The functions linked to segment `seg`.
pub fn linked_functions(doc: &Document, seg: ObjectId) -> Vec<ObjectId> {
    doc.of_class(crate::function::CLASS)
        .filter(|f| linked_segment(f) == Some(seg))
        .map(|f| f.id)
        .collect()
}

/// The kinds of PLC point a building automation function list counts (PRE-036, VDI 3814
/// section 1), in the list's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Io {
    BinaryOutput,
    AnalogOutput,
    BinaryInput,
    CounterInput,
    AnalogInput,
}

impl Io {
    pub const ALL: [Io; 5] = [
        Io::BinaryOutput,
        Io::AnalogOutput,
        Io::BinaryInput,
        Io::CounterInput,
        Io::AnalogInput,
    ];

    /// The segment's own count, and the count with everything below it.
    pub fn keys(self) -> (&'static str, &'static str) {
        match self {
            Io::BinaryOutput => (
                "number_of_digital_plc_outputs",
                "total_number_of_digital_plc_outputs",
            ),
            Io::AnalogOutput => (
                "number_of_analog_plc_outputs",
                "total_number_of_analog_plc_outputs",
            ),
            Io::BinaryInput => (
                "number_of_digital_plc_inputs",
                "total_number_of_digital_plc_inputs",
            ),
            Io::CounterInput => (
                "number_of_plc_counter_inputs",
                "total_number_of_plc_counter_inputs",
            ),
            Io::AnalogInput => (
                "number_of_analog_plc_inputs",
                "total_number_of_analog_plc_inputs",
            ),
        }
    }
}

/// PLC row directions (PRE-013).
pub const DIRECTION_INPUT: i64 = 1;
pub const DIRECTION_OUTPUT: i64 = 2;

/// What PLC row `row` counts as (PRE-036): by direction, then the counter flag (inputs
/// only), then the data type: `BOOL`, `BIT` or none is binary, any other analog. Rows of
/// undefined direction count nowhere.
pub fn io_kind(row: &Object) -> Option<Io> {
    let binary = matches!(
        row.text(DATA_TYPE_KEY).trim().to_ascii_uppercase().as_str(),
        "" | "BOOL" | "BIT"
    );
    let counter = matches!(row.get(COUNTER_KEY), Some(Value::Bool(true)));
    match row.get(DIRECTION_KEY).and_then(Value::as_int) {
        Some(DIRECTION_INPUT) if counter => Some(Io::CounterInput),
        Some(DIRECTION_INPUT) if binary => Some(Io::BinaryInput),
        Some(DIRECTION_INPUT) => Some(Io::AnalogInput),
        Some(DIRECTION_OUTPUT) if binary => Some(Io::BinaryOutput),
        Some(DIRECTION_OUTPUT) => Some(Io::AnalogOutput),
        _ => None,
    }
}

/// How many PLC rows of segment `seg` count as `io`.
pub fn io_count(doc: &Document, seg: ObjectId, io: Io) -> i64 {
    plc_rows(doc, seg)
        .into_iter()
        .filter(|r| io_kind(r) == Some(io))
        .count() as i64
}

/// The values the structure segment overview sums from a segment and everything below it
/// (PRE-034): the segment property and its total.
pub const SUMMED: [(&str, &str); 5] = [
    ("power_consumption", "total_power_consumption"),
    ("calculation_value", "total_calculation_value"),
    ("expenditure_planning", "total_expenditure_planning"),
    ("expenditure_construction", "total_expenditure_construction"),
    ("expenditure_software", "total_expenditure_software"),
];

/// Whether `key` is one of a segment's derived I/O counts or totals (PRE-034, PRE-036).
pub fn is_total(key: &str) -> bool {
    Io::ALL.iter().any(|io| {
        let (own, total) = io.keys();
        key == own || key == total
    }) || SUMMED.iter().any(|(_, total)| *total == key)
}

/// A segment's derived I/O counts and totals (PRE-034, PRE-036), `None` for other keys.
pub fn derived_total(doc: &Document, o: &Object, key: &str) -> Option<Option<Value>> {
    for io in Io::ALL {
        let (own, total) = io.keys();
        if key == own {
            return Some(Some(Value::Int(io_count(doc, o.id, io))));
        }
        if key == total {
            let n = crate::planning_update::with_descendants(doc, &[o.id])
                .into_iter()
                .map(|id| io_count(doc, id, io))
                .sum();
            return Some(Some(Value::Int(n)));
        }
    }
    let (own, _) = SUMMED.iter().find(|(_, total)| *total == key)?;
    let values: Vec<&Value> = crate::planning_update::with_descendants(doc, &[o.id])
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter_map(|s| s.get(own))
        .collect();
    Some(match values.first() {
        None => None,
        Some(Value::Quantity(q)) => Some(Value::Quantity(crate::units::Quantity::in_base(
            q.group,
            values
                .iter()
                .filter_map(|v| v.as_quantity())
                .map(|q| q.base)
                .sum(),
        ))),
        Some(Value::Dec(_)) | Some(Value::Int(_)) => {
            Some(Value::Dec(values.iter().filter_map(|v| v.as_dec()).sum()))
        }
        // Expenditures are text: read as numbers, text that is none counts 0.
        Some(_) => {
            let sum: f64 = values
                .iter()
                .filter_map(|v| match v {
                    Value::Text(t) => t.trim().replace(',', ".").parse::<f64>().ok(),
                    v => v.as_dec(),
                })
                .sum();
            Some(Value::Text(if sum.fract() == 0.0 {
                format!("{}", sum as i64)
            } else {
                format!("{sum}")
            }))
        }
    })
}

/// The general pre-planning settings (PRE-038).
pub const DEVICE_PROTECTION_SETTING: &str = "project.pre_planning.device_protection";
pub const PAGE_PROTECTION_SETTING: &str = "project.pre_planning.page_protection";
pub const SEVERAL_MACROS_SETTING: &str = "project.pre_planning.several_macros";
pub const MARGIN_SETTING: &str = "project.pre_planning.margin";
pub const SPACING_SETTING: &str = "project.pre_planning.spacing";
pub const BELOW_SETTING: &str = "project.pre_planning.below_each_other";

/// The changes giving device protection to every function `changes` links to a segment
/// (PRE-038: functions placed, assigned or generated for planning objects), for callers
/// with the setting on.
pub fn protect_linked(changes: &[Change]) -> Vec<Change> {
    let mut ids: Vec<ObjectId> = Vec::new();
    for c in changes {
        let id = match c {
            Change::SetProp {
                id,
                key,
                value: Some(_),
                ..
            } if key == LINK_KEY => *id,
            Change::Insert(o) if !o.text(LINK_KEY).is_empty() => o.id,
            _ => continue,
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids.into_iter()
        .map(|id| crate::protection::set_device(id, true))
        .collect()
}

/// The change linking function `id` to segment `seg`.
pub fn link(id: ObjectId, seg: ObjectId) -> Change {
    Change::set(id, LINK_KEY, Value::Text(seg.to_string()))
}

/// Split (PRE-021): the change removing function `id`'s link.
pub fn split(id: ObjectId) -> Change {
    Change::SetProp {
        id,
        key: LINK_KEY.into(),
        slot: 0,
        value: None,
    }
}

/// The DT a function of planning object `seg` takes (PRE-028): the object's complete
/// structure identifiers and product aspect; when another device not linked to it has that
/// DT already, the next free subcounter (`M1` → `M1.1`, `M1.2` …).
pub fn device_tag(
    doc: &Document,
    seg: &Object,
    c: &crate::device_tag::Completion,
) -> Vec<(crate::identifier::Block, String)> {
    use crate::identifier::{Block, DEVICE_BLOCKS};
    let mut tag: Vec<(Block, String)> = DEVICE_BLOCKS
        .iter()
        .map(|b| (*b, sg::complete(doc, seg, *b, &c.syntax)))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    let base = sg::complete(doc, seg, Block::Device, &c.syntax);
    if base.is_empty() {
        return tag;
    }
    let sep = c.syntax.separator(Block::Device).to_string();
    let others: Vec<String> = doc
        .of_class(crate::function::CLASS)
        .filter(|f| linked_segment(f) != Some(seg.id))
        .map(|f| f.text(Block::Device.key()).to_string())
        .collect();
    let mut dt = base.clone();
    let mut n = 0;
    while others.contains(&dt) {
        n += 1;
        dt = format!("{base}{sep}{n}");
    }
    tag.retain(|(b, _)| *b != Block::Device);
    tag.push((Block::Device, dt));
    tag
}

/// Placing planning object `seg` (PRE-020): its templates (the part's, then its own) as new
/// unplaced functions under `root`, of the templates' definitions and designations, with
/// the object's DT (PRE-028), linked to it, its parts at the main one.
pub fn functions_from_templates(
    doc: &Document,
    root: ObjectId,
    seg: ObjectId,
    c: &crate::device_tag::Completion,
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    use crate::function_template as ft;
    let o = doc.get(seg).ok_or("No such segment")?;
    let templates = templates(doc, o);
    if templates.is_empty() {
        return Err("The planning object has no function templates".into());
    }
    let tag = device_tag(doc, o, c);
    let mut scratch = doc.clone();
    let mut ids = Vec::new();
    let mut out = Vec::new();
    for (t, _) in templates {
        let (id, mut changes) =
            crate::function::create(&scratch, root, t.text(ft::DEFINITION_KEY), &tag, c)?;
        if let Some(Change::Insert(f)) = changes.first_mut() {
            for (n, d) in t
                .text(ft::DESIGNATIONS_KEY)
                .split(['\n', ';', '¦'])
                .map(str::trim)
                .enumerate()
                .filter(|(_, d)| !d.is_empty())
            {
                f.props.insert_raw(
                    crate::symbol::POINT_DESIGNATION,
                    n as u16 + 1,
                    Value::Text(d.into()),
                );
            }
            f.props
                .insert_raw(LINK_KEY, 0, Value::Text(seg.to_string()));
            if let Some(m) = t.get(MACRO_ID_FUNCTION_KEY) {
                f.props.insert_raw(MACRO_ID_FUNCTION_KEY, 0, m.clone());
            }
        }
        for ch in &changes {
            crate::compress::apply_to(&mut scratch, ch);
        }
        let main = scratch
            .get(id)
            .is_some_and(|f| crate::function::Function(f).is_main());
        out.extend(changes);
        if main {
            let rows: Vec<pr::Row> = parts(doc, o)
                .into_iter()
                .map(|(n, v)| pr::Row::new(&n, &v))
                .collect();
            if !rows.is_empty() {
                out.extend(pr::new_references(id, &rows)?);
            }
        }
        ids.push(id);
    }
    Ok((ids, out))
}

/// Assign (PRE-021): the changes linking function `function` to segment `seg`; a main
/// function without parts takes the object's. Structure segments are assigned to structure
/// boxes only; protected functions are refused.
pub fn assign(doc: &Document, seg: ObjectId, function: ObjectId) -> Result<Vec<Change>, String> {
    let s = doc.get(seg).ok_or("No such segment")?;
    let f = doc.get(function).ok_or("No such function")?;
    let structure = sg::basic_of(doc, s) == Some(sg::Basic::StructureSegment);
    if structure != (f.class == crate::boxes::STRUCTURE_BOX_CLASS) {
        return Err(if structure {
            "A structure segment is assigned to a structure box".into()
        } else {
            "Assign a planning object to a function".into()
        });
    }
    if crate::protection::device(f) {
        return Err("The function is protected".into());
    }
    let mut out = vec![link(function, seg)];
    out.extend(cable_data(s, f));
    if f.class == crate::function::CLASS
        && crate::function::Function(f).is_main()
        && pr::references(doc, function).is_empty()
    {
        let rows: Vec<pr::Row> = parts(doc, s)
            .into_iter()
            .map(|(n, v)| pr::Row::new(&n, &v))
            .collect();
        out.extend(pr::new_references(function, &rows)?);
    }
    Ok(out)
}

/// PRE-010: a cable planning object's cable type, length and number of conductors given
/// to the cable function it is assigned to; nothing for other segments or functions.
fn cable_data(seg: &Object, f: &Object) -> Vec<Change> {
    use crate::cable;
    if !cable::is_cable(f) || seg.get("cable_type").is_none() && seg.get("cable_length").is_none() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let text = seg.text("cable_type").trim();
    if !text.is_empty() {
        out.push(Change::set(f.id, cable::TYPE_KEY, Value::Text(text.into())));
    }
    if let Some(Value::Quantity(q)) = seg.get("cable_length")
        && let Some(m) = q.group.unit("m")
    {
        use crate::format::Choice;
        out.push(Change::set(
            f.id,
            cable::LENGTH_KEY,
            Value::Dec(q.value_in(m)),
        ));
        out.push(Change::set(
            f.id,
            cable::LENGTH_UNIT_KEY,
            Value::Int(crate::connection_data::LengthUnit::M.code()),
        ));
    }
    let conductors = seg.text("no_of_conductors").trim();
    if !conductors.is_empty() {
        out.push(Change::set(
            f.id,
            cable::CONNECTIONS_KEY,
            Value::Text(conductors.into()),
        ));
    }
    out
}

/// The pairs (template, function) of planning object templates and a macro's functions
/// (PRE-026): by equal macro ID where both carry one, else by definition, each used once.
pub fn match_templates(templates: &[&Object], functions: &[&Object]) -> Vec<(ObjectId, ObjectId)> {
    use crate::function_template as ft;
    let id = |o: &Object| o.text(MACRO_ID_FUNCTION_KEY).trim().to_string();
    let mut used: Vec<ObjectId> = Vec::new();
    let mut out = Vec::new();
    // Macro IDs first, so a definition match never takes an object another ID names.
    for t in templates.iter().filter(|t| !id(t).is_empty()) {
        if let Some(f) = functions
            .iter()
            .find(|f| !used.contains(&f.id) && id(f) == id(t))
        {
            used.push(f.id);
            out.push((t.id, f.id));
        }
    }
    let matched: Vec<ObjectId> = out.iter().map(|(t, _)| *t).collect();
    for t in templates.iter().filter(|t| !matched.contains(&t.id)) {
        if let Some(f) = functions.iter().find(|f| {
            !used.contains(&f.id)
                && id(f).is_empty()
                && crate::own_definitions::same(
                    crate::function::Function(f).definition_key(),
                    t.text(ft::DEFINITION_KEY),
                )
        }) {
            used.push(f.id);
            out.push((t.id, f.id));
        }
    }
    out
}

/// What a pre-planning macro holds (PRE-019): segment `seg` with its whole sub-structure,
/// its links, PLC rows, templates and part references, as copies; assignments of pages
/// left out.
pub fn subtree(doc: &Document, seg: ObjectId) -> Vec<Object> {
    let mut out = Vec::new();
    let mut todo = vec![seg];
    while let Some(id) = todo.pop() {
        let Some(o) = doc.get(id) else { continue };
        let mut c = o.clone();
        if c.class == sg::CLASS {
            c.props.remove(PAGES_KEY, 0);
        }
        out.push(c);
        todo.extend(
            doc.children(id)
                .filter(|x| {
                    matches!(
                        x.class.as_str(),
                        sg::CLASS
                            | sg::LINK_CLASS
                            | PLC_CLASS
                            | crate::function_template::CLASS
                            | pr::CLASS
                    )
                })
                .map(|x| x.id),
        );
    }
    out
}

/// The changes inserting macro contents `objects` below `parent` (PRE-019): fresh ids,
/// links inside the macro pointing at their copies; refused when it holds structure segments
/// and `parent` is or lies below a planning object.
pub fn insert_subtree(
    doc: &Document,
    parent: ObjectId,
    objects: &[Object],
) -> Result<Vec<Change>, String> {
    let ids: std::collections::BTreeSet<ObjectId> = objects.iter().map(|o| o.id).collect();
    let tops: Vec<&Object> = objects
        .iter()
        .filter(|o| o.parent.is_none_or(|p| !ids.contains(&p)))
        .collect();
    for t in &tops {
        if t.class != sg::CLASS {
            return Err("A pre-planning macro holds segments".into());
        }
        if let Some(p) = sg::insert_problem(doc, parent, t.text(sg::DEFINITION_KEY)) {
            return Err(p);
        }
    }
    let p = doc.get(parent).ok_or("No such segment")?;
    let below_object = p.class == sg::CLASS
        && sg::chain(doc, p)
            .iter()
            .any(|s| sg::basic_of(doc, s) == Some(sg::Basic::PlanningObject));
    let has_structure = objects.iter().any(|o| {
        o.class == sg::CLASS
            && sg::definition(doc, o.text(sg::DEFINITION_KEY))
                .map(|d| sg::Definition::of(d, &crate::value::Lang::new("en")).basic())
                == Some(sg::Basic::StructureSegment)
    });
    if below_object && has_structure {
        return Err(
            "A macro with structure segments is not inserted below a planning object".into(),
        );
    }
    let map: BTreeMap<ObjectId, ObjectId> =
        objects.iter().map(|o| (o.id, ObjectId::new())).collect();
    Ok(objects
        .iter()
        .map(|o| {
            let mut c = o.clone();
            c.id = map[&o.id];
            c.parent = Some(
                o.parent
                    .and_then(|p| map.get(&p).copied())
                    .unwrap_or(parent),
            );
            if c.class == sg::LINK_CLASS
                && let Some(t) = sg::link_target(o).and_then(|t| map.get(&t))
            {
                c.props
                    .insert_raw(sg::LINK_TARGET_KEY, 0, Value::Text(t.to_string()));
            }
            Change::Insert(c)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use sg::Basic;

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, id);
        s.commit_system("defs", ch).unwrap();
        (s, id)
    }

    fn segment(s: &mut Session, parent: ObjectId, kind: Basic, d: &str, sym: &str) -> ObjectId {
        let (id, ch) = sg::new_segment(&s.doc, parent, &kind.builtin_name(), d).unwrap();
        s.commit("seg", vec![ch]).unwrap();
        s.commit(
            "sym",
            vec![Change::set(
                id,
                SEGMENT_SYMBOLIC_KEY,
                Value::Text(sym.into()),
            )],
        )
        .unwrap();
        id
    }

    #[test]
    fn linked_functions_get_device_protection() {
        // PRE-038: what links functions to segments protects them, once each.
        let (f, g, seg) = (ObjectId::new(), ObjectId::new(), ObjectId::new());
        let changes = vec![link(f, seg), link(g, seg), link(f, seg), split(g)];
        let out = protect_linked(&changes);
        assert_eq!(
            out,
            [
                crate::protection::set_device(f, true),
                crate::protection::set_device(g, true)
            ]
        );
    }

    #[test]
    fn symbolic_addresses_join_down_the_tree() {
        // PRE-013 acceptance: HK1, HW2, MA9 with input I1 give HK1HW2MA9I1; structure
        // segments carry no rows; a new row copies the selected one's defaults.
        let (mut s, root) = project();
        let hk = segment(&mut s, root, Basic::StructureSegment, "Heating", "HK1");
        let hw = segment(&mut s, hk, Basic::StructureSegment, "Water", "HW2");
        let ma = segment(&mut s, hw, Basic::PlanningObject, "Pump", "MA9");
        assert!(new_plc_row(&s.doc, hw, None).is_err());
        let (i1, ch) = new_plc_row(&s.doc, ma, None).unwrap();
        s.commit("row", vec![ch]).unwrap();
        s.commit(
            "i1",
            vec![
                Change::set(i1, SYMBOLIC_COMPONENT_KEY, Value::Text("I1".into())),
                Change::set(i1, DIRECTION_KEY, Value::Int(1)),
                Change::set(i1, DATA_TYPE_KEY, Value::Text("BOOL".into())),
            ],
        )
        .unwrap();
        assert_eq!(
            symbolic_address(&s.doc, s.doc.get(i1).unwrap()),
            "HK1HW2MA9I1"
        );
        let (i2, ch) = new_plc_row(&s.doc, ma, Some(i1)).unwrap();
        s.commit("row2", vec![ch]).unwrap();
        assert_eq!(s.doc.get(i2).unwrap().text(DATA_TYPE_KEY), "BOOL");
        s.commit("del", delete_plc_rows(&s.doc, &[i1])).unwrap();
        let rows = plc_rows(&s.doc, ma);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get(PLC_POSITION_KEY), Some(&Value::Int(1)));
    }

    #[test]
    fn pages_documents_and_values_are_kept() {
        // PRE-014 acceptance: two assigned pages are listed in the report row; PRE-015:
        // placeholder values stored per placeholder and variable.
        let (mut s, root) = project();
        let b = segment(&mut s, root, Basic::StructureSegment, "B", "");
        let m = segment(&mut s, b, Basic::PlanningObject, "M", "");
        let mut ids = Vec::new();
        for n in ["1", "2"] {
            let mut p = Object::new(class::PAGE);
            p.parent = Some(root);
            p.props.insert_raw("page_name", 0, Value::Text(n.into()));
            ids.push(p.id);
            s.commit("page", vec![Change::Insert(p)]).unwrap();
        }
        s.commit("pages", vec![set_pages(m, &ids)]).unwrap();
        let o = s.doc.get(m).unwrap();
        let text = pages_text(&s.doc, o, &crate::page::PageStructure::default());
        assert!(
            text.contains('1') && text.contains('2') && text.contains(", "),
            "{text}"
        );
        let docs = [Document_ {
            file: "$(DOC)/pump.pdf".into(),
            designation: "Data sheet".into(),
        }];
        s.commit("docs", vec![set_documents(m, &docs)]).unwrap();
        assert_eq!(documents(s.doc.get(m).unwrap()), docs);
        let mut values = BTreeMap::new();
        values.insert(
            "Motor".to_string(),
            BTreeMap::from([("P".to_string(), "11".to_string())]),
        );
        s.commit("values", vec![set_placeholder_values(m, &values)])
            .unwrap();
        assert_eq!(placeholder_values(s.doc.get(m).unwrap()), values);
    }

    #[test]
    fn planning_objects_from_parts_with_templates() {
        // PRE-017 acceptance: a part dropped onto a structure segment makes a planning object
        // holding that part; PRE-016: its templates first, then its own; Find copies
        // templates without the part.
        let (mut s, root) = project();
        let b = segment(&mut s, root, Basic::StructureSegment, "B", "");
        let (part, ch) = crate::parts::new_part(&s.doc, root, "K.1", "").unwrap();
        s.commit("part", vec![ch]).unwrap();
        let coil = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == crate::function_definitions::ReportRole::Coil
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let (_, ch) = crate::function_template::add(&s.doc, part, &coil).unwrap();
        s.commit("tpl", vec![ch]).unwrap();
        let defs = part_definitions(&s.doc, b);
        assert_eq!(defs, [Basic::PlanningObject.builtin_name()]);
        let (m, ch) = new_from_part(&s.doc, b, &defs[0], "Contactor", "K.1", "").unwrap();
        s.commit("m", ch).unwrap();
        let o = s.doc.get(m).unwrap();
        assert_eq!(parts(&s.doc, o), [("K.1".to_string(), String::new())]);
        let t = templates(&s.doc, o);
        assert_eq!(t.len(), 1);
        assert!(t[0].1, "from the part");
        // Another object: Find copies the templates only.
        let (m2, ch) = sg::new_segment(&s.doc, b, &defs[0], "Other").unwrap();
        s.commit("m2", vec![ch]).unwrap();
        let ch = copy_templates(&s.doc, m2, s.doc.get(part).unwrap());
        s.commit("find", ch).unwrap();
        let o2 = s.doc.get(m2).unwrap();
        assert!(parts(&s.doc, o2).is_empty());
        let t = templates(&s.doc, o2);
        assert_eq!(t.len(), 1);
        assert!(!t[0].1, "its own");
        // Own templates by definition.
        let (_, ch) = crate::function_template::add(&s.doc, m2, &coil).unwrap();
        s.commit("own", vec![ch]).unwrap();
        assert_eq!(templates(&s.doc, s.doc.get(m2).unwrap()).len(), 2);
    }

    fn coil() -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == crate::function_definitions::ReportRole::Coil
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone()
    }

    #[test]
    fn templates_become_linked_functions_numbered_uniquely() {
        // PRE-020 acceptance: an object with two templates places two linked functions;
        // PRE-028 acceptance: a second object of the same product aspect gets a subcounter.
        let (mut s, root) = project();
        let c = crate::device_tag::Completion::default();
        let b = segment(&mut s, root, Basic::StructureSegment, "B", "");
        let key = sg::component_key(crate::identifier::Block::Device);
        let mut objects = Vec::new();
        for d in ["Pump 1", "Pump 2"] {
            let m = segment(&mut s, b, Basic::PlanningObject, d, "");
            s.commit("pa", vec![Change::set(m, key, Value::Text("M1".into()))])
                .unwrap();
            for _ in 0..2 {
                let (_, ch) = crate::function_template::add(&s.doc, m, &coil()).unwrap();
                s.commit("t", vec![ch]).unwrap();
            }
            objects.push(m);
        }
        let (ids, ch) = functions_from_templates(&s.doc, root, objects[0], &c).unwrap();
        s.commit("place", ch).unwrap();
        assert_eq!(ids.len(), 2);
        for id in &ids {
            let f = s.doc.get(*id).unwrap();
            assert_eq!(linked_segment(f), Some(objects[0]));
            assert_eq!(f.text(crate::identifier::Block::Device.key()), "M1");
        }
        assert_eq!(linked_functions(&s.doc, objects[0]).len(), 2);
        let (ids, ch) = functions_from_templates(&s.doc, root, objects[1], &c).unwrap();
        s.commit("place2", ch).unwrap();
        assert_eq!(
            s.doc
                .get(ids[0])
                .unwrap()
                .text(crate::identifier::Block::Device.key()),
            "M1.1"
        );
    }

    #[test]
    fn assign_split_macro_ids_and_pre_planning_macros() {
        // PRE-021 acceptance: an object with a part assigned to a coil: the coil takes the
        // part and is linked; split removes the link. PRE-026 acceptance: two cable
        // definitions get their own templates by macro ID. PRE-019 acceptance: a subtree
        // inserted elsewhere gives the same tree.
        let (mut s, root) = project();
        let c = crate::device_tag::Completion::default();
        let b = segment(&mut s, root, Basic::StructureSegment, "B", "");
        let m = segment(&mut s, b, Basic::PlanningObject, "M", "");
        s.commit(
            "part",
            pr::new_references(m, &[pr::Row::new("K.1", "")]).unwrap(),
        )
        .unwrap();
        let (k, ch) = crate::function::create(
            &s.doc,
            root,
            &coil(),
            &[(crate::identifier::Block::Device, "K1".into())],
            &c,
        )
        .unwrap();
        s.commit("k", ch).unwrap();
        s.commit("assign", assign(&s.doc, m, k).unwrap()).unwrap();
        assert_eq!(linked_segment(s.doc.get(k).unwrap()), Some(m));
        assert_eq!(pr::rows(&s.doc, k)[0].number, "K.1");
        assert!(
            assign(&s.doc, b, k).is_err(),
            "a structure segment goes to a structure box"
        );
        s.commit("split", vec![split(k)]).unwrap();
        assert!(linked_segment(s.doc.get(k).unwrap()).is_none());
        // Macro IDs: two templates and two functions of one definition.
        let mut t1 = Object::new(crate::function_template::CLASS);
        let mut t2 = t1.clone();
        t2.id = ObjectId::new();
        let mut f1 = Object::new(crate::function::CLASS);
        let mut f2 = Object::new(crate::function::CLASS);
        for (o, def) in [
            (&mut t1, crate::function_template::DEFINITION_KEY),
            (&mut t2, crate::function_template::DEFINITION_KEY),
        ] {
            o.props.insert_raw(def, 0, Value::Text(coil()));
        }
        for f in [&mut f1, &mut f2] {
            f.props
                .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(coil()));
        }
        t1.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W2".into()));
        t2.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W1".into()));
        f1.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W1".into()));
        f2.props
            .insert_raw(MACRO_ID_FUNCTION_KEY, 0, Value::Text("W2".into()));
        let pairs = match_templates(&[&t1, &t2], &[&f1, &f2]);
        assert!(pairs.contains(&(t1.id, f2.id)) && pairs.contains(&(t2.id, f1.id)));
        // Pre-planning macro.
        let (_, ch) = crate::function_template::add(&s.doc, m, &coil()).unwrap();
        s.commit("tpl", vec![ch]).unwrap();
        let other = segment(&mut s, root, Basic::StructureSegment, "C", "");
        let objects = subtree(&s.doc, b);
        s.commit("insert", insert_subtree(&s.doc, other, &objects).unwrap())
            .unwrap();
        let copy = sg::children(&s.doc, other);
        assert_eq!(copy.len(), 1);
        assert_eq!(copy[0].text(sg::DESIGNATION_KEY), "B");
        let inner = sg::children(&s.doc, copy[0].id);
        assert_eq!(inner[0].text(sg::DESIGNATION_KEY), "M");
        assert_eq!(templates(&s.doc, inner[0]).len(), 1);
        assert!(
            insert_subtree(&s.doc, m, &objects).is_err(),
            "structure below a planning object"
        );
    }
}
