//! Pre-planning reports (T7.33, ADR-0113; spec PRE-034, PRE-036, FDEF-053): structure
//! segment overview and plan, planning object overview and plan, segment template
//! overview and plan, pipe class and substance overview.

use crate::derived::Context;
use crate::form_fill::Record;
use crate::object::{Document, Object, ObjectId};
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

/// The P&I diagram's piping overview (FDEF-053): a row per piping.
pub const PIPING_OVERVIEW: &str = "pandi_diagram_piping_overview";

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
    // PRE-034: the planning objects of other reports' devices, and a piping's.
    if element.starts_with("pct_loop") || element.starts_with("pre_planning_segment") {
        return Some(sg::CLASS);
    }
    if form_type == PIPING_OVERVIEW {
        return match element {
            "record" | "piping" => Some(crate::piping::CLASS),
            "pipe_class" | "substance" => Some(st::CLASS),
            "piping_planning_object" => Some(sg::CLASS),
            _ => None,
        };
    }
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
        e if e.starts_with("plc_addresses") => pl::PLC_CLASS,
        e if e.starts_with("placement_") => crate::segment_graphics::CLASS,
        e if e.starts_with("piping_definition") => crate::piping::CLASS,
        e if e.contains("segment") || e.contains("planning_object") => sg::CLASS,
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
    let functions: Vec<&Object> = pl::linked_functions(doc, o.id)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .collect();
    // The device is the main function's, else that of whichever is linked.
    put(
        "device",
        functions
            .iter()
            .find(|f| crate::function::Function(f).is_main())
            .or(functions.first())
            .copied()
            .into_iter()
            .collect(),
    );
    let plc_points = functions
        .iter()
        .copied()
        .filter(|f| crate::plc::is_point(f))
        .collect();
    put("function", functions);
    // The element's name is the catalogue's own, with a suffix of its own.
    if header {
        r.objects
            .insert("sps_anschluss_kopfobjekt".into(), plc_points);
    } else {
        r.objects.insert("sps_anschluss".into(), plc_points);
    }
    let mut put = |key: &str, objs: Vec<&'a Object>| {
        if !objs.is_empty() {
            r.objects.insert(format!("{key}{suffix}"), objs);
        }
    };
    let (process, planning): (Vec<_>, Vec<_>) = crate::segment_graphics::placements_of(doc, o.id)
        .into_iter()
        .partition(|p| on_process_page(doc, p));
    put("placement_pandi_diagram", process);
    put("placement_pre_planning", planning);
    let (loops, functions) = loops_of(doc, o);
    put("pct_loop", loops);
    put("pct_loop_function", functions);
    put(
        "piping_definition",
        doc.of_class(crate::piping::CLASS)
            .filter(|p| p.text(crate::piping::PLANNING_OBJECT_KEY).parse().ok() == Some(o.id.0))
            .collect(),
    );
    for (key, basic) in [
        ("cable_planning_object", Basic::CablePlanningObject),
        ("piping_planning_object", Basic::PipingPlanningObject),
    ] {
        put(key, connections_at(doc, o, basic));
    }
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

/// Whether placement `p` lies on a P&I diagram page.
fn on_process_page(doc: &Document, p: &Object) -> bool {
    crate::segment_graphics::page_type(doc, p.parent)
        == Some(crate::PageType::ProcessInstrumentation)
}

/// The PCT loop and the PCT loop function segment `o` is or lies in.
fn loops_of<'a>(doc: &'a Document, o: &'a Object) -> (Vec<&'a Object>, Vec<&'a Object>) {
    if crate::pct::is_loop(doc, o) {
        (vec![o], Vec::new())
    } else if crate::pct::is_loop_function(doc, o) {
        (crate::pct::loop_of(doc, o).into_iter().collect(), vec![o])
    } else {
        (Vec::new(), Vec::new())
    }
}

/// The connection planning objects of kind `basic` at segment `o`: itself, or those it is
/// the source or target of.
fn connections_at<'a>(doc: &'a Document, o: &'a Object, basic: Basic) -> Vec<&'a Object> {
    use crate::segment_graphics::{SOURCE_KEY, TARGET_KEY, end_of};
    if sg::basic_of(doc, o) == Some(basic) {
        return vec![o];
    }
    doc.of_class(sg::CLASS)
        .filter(|c| {
            [SOURCE_KEY, TARGET_KEY]
                .iter()
                .any(|k| end_of(c, k) == Some(o.id))
        })
        .filter(|c| sg::basic_of(doc, c) == Some(basic))
        .collect()
}

/// PRE-034: the planning objects linked to the devices other reports show. Every element
/// `pct_loop…` and `pre_planning_segment…` of `report_type` reads the segments the functions
/// of the record's device are linked to, those of its main function first; a header element
/// those of the header's device.
pub fn add_linked<'a>(ctx: &Context<'a>, report_type: &str, items: &mut [Item<'a>]) {
    let doc = ctx.doc;
    if TYPES.contains(&report_type) {
        return;
    }
    let elements: Vec<&crate::form::Element> = crate::form::form_type(report_type)
        .map(|t| {
            t.elements
                .iter()
                .filter(|e| {
                    e.key.starts_with("pct_loop") || e.key.starts_with("pre_planning_segment")
                })
                .collect()
        })
        .unwrap_or_default();
    if elements.is_empty()
        || !doc
            .of_class(crate::function::CLASS)
            .any(|f| pl::linked_segment(f).is_some())
    {
        return;
    }
    // Per function, the segments its device's functions are linked to.
    let mut linked: std::collections::HashMap<ObjectId, std::rc::Rc<Vec<&'a Object>>> =
        Default::default();
    for d in crate::function::devices(doc, &ctx.completion) {
        let mut segments: Vec<&Object> = Vec::new();
        for f in d.main.iter().chain(&d.functions) {
            let s = doc
                .get(*f)
                .and_then(pl::linked_segment)
                .and_then(|s| doc.get(s));
            if let Some(s) = s
                && !segments.iter().any(|x| x.id == s.id)
            {
                segments.push(s);
            }
        }
        if !segments.is_empty() {
            let segments = std::rc::Rc::new(segments);
            linked.extend(d.functions.iter().map(|f| (*f, segments.clone())));
        }
    }
    // A part reference stands for the function holding it.
    let of = |o: &Object| {
        linked
            .get(&o.id)
            .or_else(|| linked.get(&o.parent?))
            .cloned()
    };
    for item in items {
        let r = &mut item.record;
        let header = r.header.and_then(of);
        let own = ["record", "device", "function"]
            .iter()
            .filter_map(|k| r.objects.get(*k)?.first())
            .find_map(|o| of(o))
            .or_else(|| header.clone());
        for e in &elements {
            let from = if e.header {
                header.as_ref().or(own.as_ref())
            } else {
                own.as_ref()
            };
            let Some(from) = from else { continue };
            let found: Vec<&Object> = if e.key.starts_with("pct_loop_function") {
                from.iter().flat_map(|s| loops_of(doc, s).1).collect()
            } else if e.key.starts_with("pct_loop") {
                from.iter().flat_map(|s| loops_of(doc, s).0).collect()
            } else {
                from.to_vec()
            };
            if !found.is_empty() {
                r.objects.insert(e.key.clone(), found);
            }
        }
    }
}

/// The piping overview (FDEF-053): a row per piping, of its first definition point, with
/// the devices its connections reach. Its source and target are where the flow enters and
/// leaves it (PRE-049).
fn pipings<'a>(doc: &'a Document) -> Vec<Record<'a>> {
    use crate::piping as pi;
    let options = &crate::connection::Options::default();
    let mut members: std::collections::BTreeMap<ObjectId, Vec<ObjectId>> = Default::default();
    for (c, d) in pi::pipings(doc, options) {
        if let Some(p) = d.pdp {
            members.entry(p).or_default().push(c);
        }
    }
    let flows = pi::flows(doc, options);
    let mut out = Vec::new();
    for p in doc.of_class(pi::CLASS) {
        let Some(connections) = members.get(&p.id) else {
            continue;
        };
        let (from, to) = pi::ends(&flows, connections);
        let mut all: Vec<ObjectId> = connections
            .iter()
            .filter_map(|c| flows.direction.get(c))
            .flat_map(|(a, b)| [a.function, b.function])
            .collect();
        all.sort();
        all.dedup();
        let get = |ids: Vec<ObjectId>| -> Vec<&'a Object> {
            ids.into_iter().filter_map(|id| doc.get(id)).collect()
        };
        let mut r = Record::with("record", p);
        for (key, objs) in [
            ("piping", vec![p]),
            ("device", get(all)),
            ("device_source", get(from)),
            ("device_target", get(to)),
            (
                "pipe_class",
                st::find_kind(doc, Kind::PipeClass, p.text(pi::PIPE_CLASS_KEY).trim())
                    .into_iter()
                    .collect(),
            ),
            (
                "substance",
                st::find_kind(doc, Kind::Substance, p.text(pi::SUBSTANCE_KEY).trim())
                    .into_iter()
                    .collect(),
            ),
            (
                "piping_planning_object",
                p.text(pi::PLANNING_OBJECT_KEY)
                    .parse()
                    .ok()
                    .and_then(|id| doc.get(ObjectId(id)))
                    .into_iter()
                    .collect(),
            ),
        ] {
            if !objs.is_empty() {
                r.objects.insert(key.into(), objs);
            }
        }
        r.name = p.text(pi::NAME_KEY).to_string();
        r.device.clone_from(&r.name);
        out.push(r);
    }
    out.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.name).cmp(&crate::page::NaturalKey::new(&b.name))
    });
    out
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
                        segment_into(doc, &mut r, u, false);
                        // The parts are the template's (FDEF-053: header data).
                        template_parts(doc, &mut r, t);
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
        PIPING_OVERVIEW => out = pipings(doc),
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

    fn motor_definition() -> String {
        let library = crate::function_definitions::library();
        let d = library
            .definitions
            .iter()
            .find(|d| d.name().contains("Three-phase motor"));
        d.expect("a motor").key.clone()
    }

    /// Function `-M1` linked to segment `seg`, on a page of its own.
    fn linked_motor(p: &mut Project, seg: ObjectId) -> ObjectId {
        let root = p.s.doc.of_class(class::PROJECT).next().unwrap().id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root);
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page.id);
        let id = f.id;
        f.props.insert_raw(
            crate::identifier::Block::Device.key(),
            0,
            Value::Text("M1".into()),
        );
        f.props.insert_raw(
            crate::function::DEFINITION_KEY,
            0,
            Value::Text(motor_definition()),
        );
        f.props
            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
        p.s.commit("page", vec![Change::Insert(page), Change::Insert(f)])
            .unwrap();
        p.s.commit("link", vec![pl::link(id, seg)]).unwrap();
        id
    }

    #[test]
    fn other_reports_show_the_planning_objects_of_their_devices() {
        // PRE-034: the dedicated elements of the device tag list and the parts list.
        let mut p = project();
        let m1 = p.objects[0];
        let motor = linked_motor(&mut p, m1);
        let ch = pr::new_references(motor, &[pr::Row::new("P.1", "")]).unwrap();
        p.s.commit("part", ch).unwrap();
        let (settings, fmt) = context(&p.s.doc);
        let ctx = crate::derived::Context::new(&p.s.doc, &settings, fmt);
        for t in [crate::report::DEVICE_TAG_LIST, crate::report::PARTS_LIST] {
            let form = crate::form::Form::new("f", t);
            let items = crate::report::records(&ctx, t, &Default::default(), &form);
            assert_eq!(items.len(), 1, "{t}");
            assert_eq!(
                items[0].record.objects["pre_planning_segment"][0].id, m1,
                "{t}"
            );
        }
        assert_eq!(
            crate::form::element_class(crate::report::PARTS_LIST, "pct_loop"),
            sg::CLASS
        );
        // The planning object's own record names the device it became.
        let items = records(&ctx, PLANNING_OVERVIEW).unwrap();
        assert_eq!(items[0].record.objects["device"][0].id, motor);
    }

    #[test]
    fn parts_entered_only_at_planning_objects_count_with_the_option() {
        // PRE-034: a part the linked function holds as well counts once.
        let mut p = project();
        let (m1, m2) = (p.objects[0], p.objects[1]);
        let motor = linked_motor(&mut p, m1);
        for (owner, part) in [(m1, "P.1"), (motor, "P.1"), (m1, "P.2"), (m2, "P.3")] {
            let ch = pr::new_references(owner, &[pr::Row::new(part, "")]).unwrap();
            p.s.commit("part", ch).unwrap();
        }
        let (settings, fmt) = context(&p.s.doc);
        let ctx = crate::derived::Context::new(&p.s.doc, &settings, fmt);
        let numbers = |on: bool| {
            let mut include = crate::bom::Include::default();
            if !on {
                include
                    .categories
                    .retain(|c| *c != crate::bom::Category::PrePlanning);
            }
            let mut bom: Vec<String> = crate::bom::entries(&p.s.doc, &ctx.completion, &include)
                .into_iter()
                .filter(|e| !e.number.is_empty())
                .map(|e| e.number)
                .collect();
            bom.sort();
            let settings = crate::report::RecordSettings {
                include,
                ..Default::default()
            };
            let t = crate::report::PARTS_LIST;
            let mut list: Vec<String> =
                crate::report::records(&ctx, t, &settings, &crate::form::Form::new("f", t))
                    .into_iter()
                    .map(|i| i.record.name)
                    .collect();
            list.sort();
            assert_eq!(bom, list);
            bom
        };
        assert_eq!(numbers(true), ["P.1", "P.2", "P.3"]);
        assert_eq!(numbers(false), ["P.1"]);
    }

    #[test]
    fn the_function_list_shows_the_counts_of_every_section() {
        // PRE-036 acceptance with the delivered form and the sample's planning objects.
        use crate::building_automation as ba;
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(id);
        page.props
            .insert_raw("page_type", 0, Value::Text("pid".into()));
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let ch = ba::missing(&s.doc, id).unwrap();
        s.commit("properties", ch).unwrap();
        let ch = ba::sample(&s.doc, id, page_id).unwrap();
        s.commit("sample", ch).unwrap();
        let (settings, fmt) = context(&s.doc);
        let ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        let recs: Vec<Record> = records(&ctx, PLANNING_OVERVIEW)
            .unwrap()
            .into_iter()
            .map(|i| i.record)
            .collect();
        let form = crate::form_starter::named(ba::FUNCTION_LIST).unwrap();
        let options = crate::form_fill::Options {
            ctx: &ctx,
            identical: String::new(),
            min_rows: 0,
            replace_connections: Default::default(),
            variable_values: None,
            hide_identical: crate::form_fill::Against::Nothing,
        };
        let pages = crate::form_fill::fill(form, &recs, &options, |_, _| String::new());
        assert_eq!(pages.len(), 1);
        let row = |name: &str| -> Vec<&str> {
            let y = pages[0].texts.iter().find(|t| t.text == name).unwrap().at.y;
            pages[0]
                .texts
                .iter()
                .filter(|t| t.at.y == y)
                .skip(2)
                .map(|t| t.text.as_str())
                .collect()
        };
        // Zeros stay blank: one binary output, one analog output, two binary inputs, then
        // the sections of properties.
        assert_eq!(
            row("Supply fan"),
            ["1", "1", "2", "1", "1", "1", "1", "2", "4"]
        );
        assert_eq!(row("Heat meter"), ["1", "1", "1", "1"]);
        // The totals below: section 1.
        let totals: Vec<&str> = {
            let y = pages[0]
                .texts
                .iter()
                .map(|t| t.at.y)
                .fold(f64::MAX, f64::min);
            pages[0]
                .texts
                .iter()
                .filter(|t| t.at.y == y)
                .take(5)
                .map(|t| t.text.as_str())
                .collect()
        };
        assert_eq!(totals, ["3", "3", "5", "1", "1"]);
    }
}
