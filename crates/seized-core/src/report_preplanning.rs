//! Pre-planning reports (T7.33, ADR-0113; spec PRE-034, PRE-036, FDEF-053): structure
//! segment overview and plan, planning object overview and plan, segment template
//! overview and plan, pipe class and substance overview.

use crate::derived::Context;
use crate::form_fill::Record;
use crate::object::{Document, Object};
use crate::part_reference as pr;
use crate::planning as pl;
use crate::report::Item;
use crate::segment_template::{self as st, Kind};
use crate::segments::{self as sg, Basic};

pub const STRUCTURE_OVERVIEW: &str = "pre_planning_structure_segment_overview";
pub const STRUCTURE_PLAN: &str = "pre_planning_structure_segment_plan";
pub const PLANNING_OVERVIEW: &str = "pre_planning_planning_object_overview";
pub const PLANNING_PLAN: &str = "pre_planning_planning_object_plan";
pub const TEMPLATE_OVERVIEW: &str = "pre_planning_segment_template_overview";
pub const TEMPLATE_PLAN: &str = "pre_planning_segment_template_plan";
pub const PIPE_CLASS_OVERVIEW: &str = "pre_planning_pipe_class_overview";
pub const SUBSTANCE_OVERVIEW: &str = "pre_planning_substance_overview";

pub const TYPES: [&str; 8] = [
    STRUCTURE_OVERVIEW,
    STRUCTURE_PLAN,
    PLANNING_OVERVIEW,
    PLANNING_PLAN,
    TEMPLATE_OVERVIEW,
    TEMPLATE_PLAN,
    PIPE_CLASS_OVERVIEW,
    SUBSTANCE_OVERVIEW,
];

/// The class a data element of a pre-planning form type reports (FDEF-053), `None` where
/// the general rules apply (parts, part references, pages, functions).
pub fn element_class(form_type: &str, element: &str) -> Option<&'static str> {
    if !TYPES.contains(&form_type) {
        return None;
    }
    let templates = matches!(
        form_type,
        TEMPLATE_OVERVIEW | PIPE_CLASS_OVERVIEW | SUBSTANCE_OVERVIEW
    );
    let e = element;
    Some(match e {
        "record" if templates => st::CLASS,
        "record" => sg::CLASS,
        e if e.starts_with("segment_template")
            || e.starts_with("pipe_class")
            || e.starts_with("substance") =>
        {
            st::CLASS
        }
        e if e.starts_with("plc_addresses") || e.starts_with("sps_anschluss") => pl::PLC_CLASS,
        e if e.starts_with("placement_pre_planning") => crate::segment_graphics::CLASS,
        e if e.contains("segment")
            || e.contains("planning_object")
            || e.starts_with("pct_loop") =>
        {
            sg::CLASS
        }
        _ => return None,
    })
}

fn is_structure(doc: &Document, o: &Object) -> bool {
    sg::basic_of(doc, o) == Some(Basic::StructureSegment)
}

/// Segments in tree order: superiors before their subordinates, siblings by designation.
fn in_tree_order(doc: &Document) -> Vec<&Object> {
    let mut out = Vec::new();
    let mut roots: Vec<&Object> = doc
        .of_class(sg::CLASS)
        .filter(|o| {
            o.parent
                .and_then(|p| doc.get(p))
                .is_none_or(|p| p.class != sg::CLASS)
        })
        .collect();
    roots.sort_by(|a, b| {
        crate::page::NaturalKey::new(&sg::full_designation(doc, a))
            .cmp(&crate::page::NaturalKey::new(&sg::full_designation(doc, b)))
    });
    fn walk<'a>(doc: &'a Document, o: &'a Object, out: &mut Vec<&'a Object>) {
        out.push(o);
        for c in sg::children(doc, o.id) {
            walk(doc, c, out);
        }
    }
    for r in roots {
        walk(doc, r, &mut out);
    }
    out
}

/// What a segment brings to any record: its parts, references, PLC rows, linked functions,
/// pages, superiors, subordinates, links and placements.
fn segment_into<'a>(doc: &'a Document, r: &mut Record<'a>, o: &'a Object, header: bool) {
    let suffix = if header { "_header_object" } else { "" };
    let mut put = |key: &str, objs: Vec<&'a Object>| {
        if !objs.is_empty() {
            r.objects.insert(format!("{key}{suffix}"), objs);
        }
    };
    let refs = pr::references(doc, o.id);
    put(
        "part",
        refs.iter()
            .filter_map(|x| pr::stored(doc, x.text(pr::NUMBER_KEY), x.text(pr::VARIANT_KEY)))
            .collect(),
    );
    put("part_reference", refs);
    put("plc_addresses", pl::plc_rows(doc, o.id));
    put(
        "function",
        pl::linked_functions(doc, o.id)
            .into_iter()
            .filter_map(|id| doc.get(id))
            .collect(),
    );
    put(
        "placement_pre_planning",
        crate::segment_graphics::placements_of(doc, o.id),
    );
    let chain = sg::chain(doc, o);
    put(
        "structure_segment_hierarchical",
        chain
            .iter()
            .copied()
            .filter(|s| is_structure(doc, s))
            .collect(),
    );
    if let Some(sup) = o
        .parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == sg::CLASS)
    {
        put("superior_segment", vec![sup]);
    }
    if let Some(sup) = chain.iter().rev().skip(1).find(|s| is_structure(doc, s)) {
        put("superior_structure_segment", vec![sup]);
    }
    put("linked_segments", sg::linked_below(doc, o));
    put(
        "linked_with_superior_segments",
        sg::links_to(doc, o.id)
            .into_iter()
            .filter_map(|l| l.parent.and_then(|p| doc.get(p)))
            .collect(),
    );
    for (key, end) in [
        ("source_segment", crate::segment_graphics::SOURCE_KEY),
        ("target_segment", crate::segment_graphics::TARGET_KEY),
    ] {
        if let Some(s) = o
            .text(end)
            .parse()
            .ok()
            .map(crate::object::ObjectId)
            .and_then(|id| doc.get(id))
        {
            put(key, vec![s]);
        }
    }
    for (key, kind) in [
        ("pipe_class", Kind::PipeClass),
        ("substance", Kind::Substance),
    ] {
        let key_name = if kind == Kind::PipeClass {
            st::PIPE_CLASS_KEY
        } else {
            st::SUBSTANCE_KEY
        };
        if let Some(t) = st::find_kind(doc, kind, o.text(key_name).trim()) {
            put(key, vec![t]);
        }
    }
    let pages: Vec<&Object> = pl::pages(doc, o)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .collect();
    // Pages read once per header group too (FDEF-053: page is header data in the plans).
    if !pages.is_empty() {
        r.objects.insert("page".into(), pages);
    }
}

fn named<'a>(doc: &Document, mut r: Record<'a>, o: &'a Object) -> Record<'a> {
    r.name = sg::full_designation(doc, o);
    r.device.clone_from(&r.name);
    r
}

/// The records of pre-planning report type `report_type`, `None` for other types.
pub fn records<'a>(ctx: &Context<'a>, report_type: &str) -> Option<Vec<Item<'a>>> {
    let doc = ctx.doc;
    let segments = in_tree_order(doc);
    let mut out: Vec<Record<'a>> = Vec::new();
    match report_type {
        STRUCTURE_OVERVIEW => {
            for s in segments.iter().filter(|s| is_structure(doc, s)) {
                let mut r = Record::with("record", s);
                r.objects.insert("structure_segment".into(), vec![s]);
                segment_into(doc, &mut r, s, false);
                out.push(named(doc, r, s));
            }
        }
        STRUCTURE_PLAN => {
            for s in segments.iter().filter(|s| is_structure(doc, s)) {
                let name = sg::full_designation(doc, s);
                let below = sg::children(doc, s.id);
                // A structure segment without subordinates still gets its sheet.
                let rows: Vec<Option<&Object>> = if below.is_empty() {
                    vec![None]
                } else {
                    below.into_iter().map(Some).collect()
                };
                for c in rows {
                    let mut r = Record::with("record", c.unwrap_or(s));
                    r.objects
                        .insert("structure_segment_header_object".into(), vec![s]);
                    segment_into(doc, &mut r, s, true);
                    if let Some(c) = c {
                        r.objects
                            .insert("structure_segment_planning_object".into(), vec![c]);
                        segment_into(doc, &mut r, c, false);
                    }
                    r.header = Some(s);
                    r.group.clone_from(&name);
                    r.page_break.clone_from(&name);
                    out.push(named(doc, r, s));
                }
            }
        }
        PLANNING_OVERVIEW | PLANNING_PLAN => {
            let plan = report_type == PLANNING_PLAN;
            for o in segments.iter().filter(|s| !is_structure(doc, s)) {
                let mut r = Record::with("record", o);
                r.objects.insert("planning_object".into(), vec![o]);
                if plan {
                    r.objects
                        .insert("planning_object_header_object".into(), vec![o]);
                    segment_into(doc, &mut r, o, true);
                    let name = sg::full_designation(doc, o);
                    r.header = Some(o);
                    r.group.clone_from(&name);
                    r.page_break = name;
                }
                segment_into(doc, &mut r, o, false);
                r.objects
                    .insert("subordinate_segment".into(), sg::children(doc, o.id));
                out.push(named(doc, r, o));
            }
        }
        TEMPLATE_OVERVIEW => {
            for t in st::templates(doc)
                .into_iter()
                .filter(|t| st::kind(t) == Kind::Segment)
            {
                let mut r = Record::with("record", t);
                r.objects.insert("segment_template".into(), vec![t]);
                template_parts(doc, &mut r, t);
                r.name = t.text(st::NAME_KEY).to_string();
                out.push(r);
            }
        }
        TEMPLATE_PLAN => {
            for t in st::templates(doc)
                .into_iter()
                .filter(|t| st::kind(t) == Kind::Segment)
            {
                let name = t.text(st::NAME_KEY).to_string();
                let users: Vec<&Object> = segments
                    .iter()
                    .copied()
                    .filter(|s| s.text(st::SEGMENT_KEY) == name)
                    .collect();
                let rows: Vec<Option<&Object>> = if users.is_empty() {
                    vec![None]
                } else {
                    users.into_iter().map(Some).collect()
                };
                for u in rows {
                    let mut r = Record::with("record", u.unwrap_or(t));
                    r.objects.insert("segment_template".into(), vec![t]);
                    template_parts(doc, &mut r, t);
                    if let Some(u) = u {
                        r.objects.insert("planning_object".into(), vec![u]);
                        r.objects
                            .insert("part_reference".into(), pr::references(doc, u.id));
                        r.objects
                            .insert("plc_addresses".into(), pl::plc_rows(doc, u.id));
                        r.objects.insert(
                            "function".into(),
                            pl::linked_functions(doc, u.id)
                                .into_iter()
                                .filter_map(|id| doc.get(id))
                                .collect(),
                        );
                    }
                    r.header = Some(t);
                    r.group.clone_from(&name);
                    r.page_break.clone_from(&name);
                    r.name.clone_from(&name);
                    out.push(r);
                }
            }
        }
        PIPE_CLASS_OVERVIEW | SUBSTANCE_OVERVIEW => {
            let (kind, element) = if report_type == PIPE_CLASS_OVERVIEW {
                (Kind::PipeClass, "pipe_class")
            } else {
                (Kind::Substance, "substance")
            };
            for t in st::templates(doc)
                .into_iter()
                .filter(|t| st::kind(t) == kind)
            {
                let mut r = Record::with("record", t);
                r.objects.insert(element.into(), vec![t]);
                r.name = t.text(st::NAME_KEY).to_string();
                out.push(r);
            }
        }
        _ => return None,
    }
    Some(
        out.into_iter()
            .enumerate()
            .map(|(k, mut r)| {
                r.sort_keys = vec![format!("{k:08}")];
                crate::report::plain(r)
            })
            .collect(),
    )
}

fn template_parts<'a>(doc: &'a Document, r: &mut Record<'a>, t: &'a Object) {
    let parts: Vec<&Object> = pr::references(doc, t.id)
        .iter()
        .filter_map(|x| pr::stored(doc, x.text(pr::NUMBER_KEY), x.text(pr::VARIANT_KEY)))
        .collect();
    if !parts.is_empty() {
        r.objects.insert("part".into(), parts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::object::ObjectId;
    use crate::props::{PropertyRegistry, class};
    use crate::value::{Lang, Value};

    struct Project {
        s: Session,
        area: ObjectId,
        objects: Vec<ObjectId>,
    }

    /// Structure segment A1 with planning objects M1…M4.
    fn project() -> Project {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        let (area, ch) = sg::new_segment(
            &s.doc,
            root_id,
            &Basic::StructureSegment.builtin_name(),
            "A1",
        )
        .unwrap();
        s.commit("area", vec![ch]).unwrap();
        let objects = (1..=4)
            .map(|n| {
                let (id, ch) = sg::new_segment(
                    &s.doc,
                    area,
                    &Basic::PlanningObject.builtin_name(),
                    &format!("M{n}"),
                )
                .unwrap();
                s.commit("po", vec![ch]).unwrap();
                id
            })
            .collect();
        Project { s, area, objects }
    }

    fn plc_row(s: &mut Session, seg: ObjectId, direction: i64, data_type: &str, counter: bool) {
        let (row, ch) = pl::new_plc_row(&s.doc, seg, None).unwrap();
        s.commit("row", vec![ch]).unwrap();
        let mut ch = vec![
            Change::set(row, pl::DIRECTION_KEY, Value::Int(direction)),
            Change::set(row, pl::DATA_TYPE_KEY, Value::Text(data_type.into())),
        ];
        if counter {
            ch.push(Change::set(row, pl::COUNTER_KEY, Value::Bool(true)));
        }
        s.commit("row data", ch).unwrap();
    }

    fn context(doc: &Document) -> (crate::settings::Settings, crate::value::DisplayFormat) {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        let _ = doc;
        (settings, fmt)
    }

    #[test]
    fn the_planning_object_overview_lists_parts_and_plc_addresses() {
        // PRE-034 acceptance.
        let mut p = project();
        let m1 = p.objects[0];
        let ch =
            pr::new_references(m1, &[pr::Row::new("P.1", ""), pr::Row::new("P.2", "")]).unwrap();
        p.s.commit("parts", ch).unwrap();
        plc_row(&mut p.s, m1, pl::DIRECTION_INPUT, "BOOL", false);
        let (settings, fmt) = context(&p.s.doc);
        let ctx = crate::derived::Context::new(&p.s.doc, &settings, fmt);
        let items = records(&ctx, PLANNING_OVERVIEW).unwrap();
        assert_eq!(
            items.len(),
            4,
            "every planning object, not the structure segment"
        );
        let first = &items[0].record;
        assert!(first.name.ends_with("M1"), "{}", first.name);
        assert_eq!(first.objects["part_reference"].len(), 2);
        assert_eq!(first.objects["plc_addresses"].len(), 1);
        assert_eq!(first.objects["superior_structure_segment"][0].id, p.area);
        // The classes placeholders offer.
        assert_eq!(
            crate::form::element_class(PLANNING_OVERVIEW, "plc_addresses"),
            pl::PLC_CLASS
        );
        assert_eq!(
            crate::form::element_class(PLANNING_OVERVIEW, "planning_object"),
            sg::CLASS
        );
        assert_eq!(
            crate::form::element_class(PIPE_CLASS_OVERVIEW, "record"),
            st::CLASS
        );
        assert_eq!(
            crate::form::element_class(PLANNING_OVERVIEW, "part"),
            crate::parts::CLASS
        );
        // The structure segment plan: a row per subordinate, the segment as header.
        let plan = records(&ctx, STRUCTURE_PLAN).unwrap();
        assert_eq!(plan.len(), 4);
        assert!(
            plan.iter()
                .all(|i| i.record.header.map(|h| h.id) == Some(p.area))
        );
    }

    #[test]
    fn the_vdi_list_counts_inputs_and_outputs() {
        // PRE-036 acceptance: the I/O counts per object, and their totals above.
        let mut p = project();
        let (m1, m2) = (p.objects[0], p.objects[1]);
        plc_row(&mut p.s, m1, pl::DIRECTION_INPUT, "BOOL", false);
        plc_row(&mut p.s, m1, pl::DIRECTION_INPUT, "", false);
        plc_row(&mut p.s, m1, pl::DIRECTION_INPUT, "INT", true);
        plc_row(&mut p.s, m1, pl::DIRECTION_OUTPUT, "REAL", false);
        plc_row(&mut p.s, m2, pl::DIRECTION_INPUT, "WORD", false);
        plc_row(&mut p.s, m2, 0, "BOOL", false);
        let (settings, fmt) = context(&p.s.doc);
        let ctx = crate::derived::Context::new(&p.s.doc, &settings, fmt);
        let get = |id: ObjectId, key: &str| {
            crate::derived::value(&ctx, p.s.doc.get(id).unwrap(), key, 0)
                .and_then(|v| v.as_int())
                .unwrap_or(-1)
        };
        assert_eq!(get(m1, "number_of_digital_plc_inputs"), 2);
        assert_eq!(get(m1, "number_of_plc_counter_inputs"), 1);
        assert_eq!(get(m1, "number_of_analog_plc_outputs"), 1);
        assert_eq!(get(m1, "number_of_digital_plc_outputs"), 0);
        assert_eq!(get(m2, "number_of_analog_plc_inputs"), 1);
        assert_eq!(get(p.area, "total_number_of_analog_plc_inputs"), 1);
        assert_eq!(get(p.area, "total_number_of_digital_plc_inputs"), 2);
        let display = ctx.display.clone();
        drop(ctx);
        // Summed values: expenditures read as numbers.
        p.s.commit(
            "effort",
            vec![
                Change::set(m1, "expenditure_planning", Value::Text("2.5".into())),
                Change::set(m2, "expenditure_planning", Value::Text("4".into())),
            ],
        )
        .unwrap();
        let ctx = crate::derived::Context::new(&p.s.doc, &settings, display);
        assert_eq!(
            crate::derived::value(
                &ctx,
                p.s.doc.get(p.area).unwrap(),
                "total_expenditure_planning",
                0
            ),
            Some(Value::Text("6.5".into()))
        );
    }

    #[test]
    fn a_hook_up_filter_gives_one_page_per_used_hook_up() {
        // PRE-035 acceptance: M1 and M2 share hook-up H1, M3 has H2, M4 an ordinary
        // assembly; filtered by the hook-up product group, two blocks.
        let mut p = project();
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        let mut ids = std::collections::BTreeMap::new();
        for (number, kind, group) in [
            ("H1", crate::parts::RecordType::Assembly, "hook_up"),
            ("H2", crate::parts::RecordType::Assembly, "hook_up"),
            ("ASM", crate::parts::RecordType::Assembly, "general"),
            ("BRACKET", crate::parts::RecordType::Component, "hook_up"),
        ] {
            let (id, Change::Insert(mut o)) =
                crate::parts::new_part(&central, db_id, number, "").unwrap()
            else {
                panic!()
            };
            o.props.insert_raw(
                crate::parts::RECORD_TYPE_KEY,
                0,
                Value::Int(crate::format::Choice::code(kind)),
            );
            o.props
                .insert_raw(crate::parts::GROUP_KEY, 0, Value::Text(group.into()));
            central.insert(o);
            ids.insert(number, id);
        }
        for parent in ["H1", "H2", "ASM"] {
            let (_, c) = crate::part_structure::POSITIONS.add(
                &central,
                ids[parent],
                &[(
                    crate::part_structure::POS_PART_KEY,
                    Value::Text("BRACKET".into()),
                )],
            );
            let Change::Insert(o) = c else { panic!() };
            central.insert(o);
        }
        let all: Vec<(String, String)> = ["H1", "H2", "ASM", "BRACKET"]
            .iter()
            .map(|n| (n.to_string(), String::new()))
            .collect();
        let ch = pr::store_parts(&p.s.doc, &central, &all).unwrap();
        p.s.commit("store", ch).unwrap();
        for (seg, part) in p.objects.iter().zip(["H1", "H1", "H2", "ASM"]) {
            let ch = pr::new_references(*seg, &[pr::Row::new(part, "")]).unwrap();
            p.s.commit("hook-up", ch).unwrap();
        }
        let (settings, fmt) = context(&p.s.doc);
        let ctx = crate::derived::Context::new(&p.s.doc, &settings, fmt);
        let items = crate::report::records(
            &ctx,
            crate::report::ASSEMBLY_MODULE_OVERVIEW,
            &Default::default(),
            &crate::form::Form::new("f", crate::report::ASSEMBLY_MODULE_OVERVIEW),
        );
        let mut pages: Vec<String> = items
            .iter()
            .filter(|i| {
                i.record
                    .header
                    .is_some_and(|h| h.text(crate::parts::GROUP_KEY) == "hook_up")
            })
            .map(|i| i.record.page_break.clone())
            .collect();
        pages.dedup();
        assert_eq!(pages, ["H1", "H2"]);
        assert_eq!(items.len(), 3, "H1 once, H2, ASM");
    }
}
