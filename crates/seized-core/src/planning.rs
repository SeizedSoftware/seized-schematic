//! Planning object data (T7.27, ADR-0113; spec PRE-013…017, MAC-018~, MAC-022~): planned
//! PLC inputs and outputs with their pre-planning symbolic addresses, documents and pages
//! attached to segments, the macro of a planning object with its placeholder values,
//! function templates from the part and of its own, and planning objects made from parts.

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
/// The symbolic address the point gets, unless chosen the pre-planning one (PRE-013).
pub const SYMBOLIC_KEY: &str = "plc_address_symbolic_address";
/// A CPU is known by its configuration project, its PLC station and its name.
pub const CONFIGURATION_PROJECT_KEY: &str = "plc_address_configuration_project";
pub const STATION_KEY: &str = "plc_address_workstation";
pub const CPU_KEY: &str = "plc_address_cpu";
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

/// The changes moving PLC row `id` one place up or down in its segment (PRE-013: the rows
/// follow the order of the points in the macro).
pub fn shift_plc_row(doc: &Document, id: ObjectId, up: bool) -> Vec<Change> {
    let Some(seg) = doc.get(id).and_then(|r| r.parent) else {
        return Vec::new();
    };
    let rows = plc_rows(doc, seg);
    let Some(k) = rows.iter().position(|r| r.id == id) else {
        return Vec::new();
    };
    let other = if up {
        k.checked_sub(1)
    } else {
        Some(k + 1).filter(|n| *n < rows.len())
    };
    let Some(j) = other else {
        return Vec::new();
    };
    let at = |n: usize| Value::Int(n as i64 + 1);
    vec![
        Change::set(rows[k].id, PLC_POSITION_KEY, at(j)),
        Change::set(rows[j].id, PLC_POSITION_KEY, at(k)),
    ]
}

/// "Return" (PRE-013): the changes taking PLC rows `ids` out of their segment's table; an
/// address they hold stays in the project as a free one of the assignment list.
pub fn return_plc_rows(doc: &Document, root: ObjectId, ids: &[ObjectId]) -> Vec<Change> {
    let mut out = delete_plc_rows(doc, ids);
    for r in ids.iter().filter_map(|id| doc.get(*id)) {
        if r.text(ADDRESS_KEY).is_empty() && r.text(SYMBOLIC_KEY).is_empty() {
            continue;
        }
        let mut o = Object::new(crate::plc_list::FREE_CLASS);
        o.parent = Some(root);
        for (from, to) in [
            (CPU_KEY, crate::plc_list::CPU_KEY),
            (ADDRESS_KEY, crate::plc::ADDRESS_KEY),
            (DATA_TYPE_KEY, crate::plc::DATA_TYPE_KEY),
            (SYMBOLIC_KEY, crate::plc::SYMBOLIC_ADDRESS_KEY),
            (FUNCTION_TEXT_KEY, crate::function::FUNCTION_TEXT_KEY),
        ] {
            if let Some(v) = r.get(from) {
                o.props.insert_raw(to, 0, v.clone());
            }
        }
        out.push(Change::Insert(o));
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

/// The changes making `rows` the parts of segment `seg`.
pub fn set_parts(doc: &Document, seg: ObjectId, rows: &[pr::Row]) -> Result<Vec<Change>, String> {
    let mut out: Vec<Change> = pr::references(doc, seg)
        .iter()
        .map(|r| Change::Remove(r.id))
        .collect();
    out.extend(pr::new_references(seg, rows)?);
    Ok(out)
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
/// as its own after the `have` it has, without assigning the part.
pub fn copy_templates(doc: &Document, o: ObjectId, part: &Object, have: i64) -> Vec<Change> {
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
                Value::Int(have + n as i64 + 1),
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
    if sg::Definition::of(def).basic() != sg::Basic::PlanningObject {
        return Err("Parts make planning objects".into());
    }
    let (id, change) = sg::new_segment(doc, parent, definition, designation)?;
    let mut out = vec![change];
    out.extend(pr::new_references(id, &[pr::Row::new(number, variant)])?);
    Ok((id, out))
}

/// The planning object definitions a part dropped below `parent` may become (PRE-017).
pub fn part_definitions(doc: &Document, parent: ObjectId) -> Vec<String> {
    sg::definitions(doc)
        .into_iter()
        .map(sg::Definition::of)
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

/// The first hook-up assembly among the parts of segment `seg` (PRE-035).
pub fn hook_up(doc: &Document, seg: ObjectId) -> Option<&Object> {
    use crate::parts;
    pr::references(doc, seg)
        .into_iter()
        .filter_map(|r| pr::stored(doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY)))
        .find(|p| {
            p.text(parts::GROUP_KEY) == "hook_up"
                && crate::part_structure::record_type(p) == parts::RecordType::Assembly
        })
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
pub const ONLY_STRUCTURE_SETTING: &str = "project.pre_planning.only_structure_segments";
pub const KEEP_PAGE_NAMES_SETTING: &str = "project.pre_planning.keep_page_names";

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
        let changes = vec![link(f, seg), link(g, seg), link(f, seg)];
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
        // The assignment list has it while no point does; an address given there, or read
        // from a PLC program's list, comes back to the segment.
        let lang = crate::value::Lang::new("en");
        let list = |doc: &Document| {
            let scheme = |_: &str| crate::plc_address::PlcScheme::default();
            crate::plc_list::rows(
                doc,
                &Default::default(),
                &lang,
                &Default::default(),
                &scheme,
            )
        };
        let rows = list(&s.doc);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].planned && rows[0].is_free());
        assert_eq!(rows[0].symbolic, "HK1HW2MA9I1");
        assert!(crate::plc_list::delete(&[&rows[0]]).is_err());
        let mut e = crate::plc_list::Edit::of(&rows[0]);
        e.address = "I4.0".into();
        let ch = crate::plc_list::apply_edit(&s.doc, &rows[0], &e, &lang);
        s.commit("address", ch).unwrap();
        assert_eq!(s.doc.get(i1).unwrap().text(ADDRESS_KEY), "I4.0");
        assert_eq!(list(&s.doc)[0].address, "I4.0");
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
        let ch = copy_templates(&s.doc, m2, s.doc.get(part).unwrap(), 0);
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
}
