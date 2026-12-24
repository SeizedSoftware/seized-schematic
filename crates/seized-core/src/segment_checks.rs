//! The pre-planning checks (PRE-041) besides the depth rules: segments and segment
//! definitions as such, segments against their templates, the detailed planning a segment
//! still lacks, and pipings against what the pre-planning says of them.

use std::collections::{BTreeMap, BTreeSet};

use crate::check::{CheckContext, Issue, numbers};
use crate::object::{Object, ObjectId};
use crate::piping as pi;
use crate::planning as pl;
use crate::planning_place as pp;
use crate::segment_graphics as sgr;
use crate::segment_template as st;
use crate::segments::{self as sg, Basic, Definition};

/// The segment a function belongs to, or a segment's own designation, in a message.
fn named(ctx: &CheckContext<'_>, o: &Object) -> String {
    sg::full_designation(ctx.doc, o)
}

/// Segments no definition or place holds, and definitions that cannot be used.
pub(crate) fn validity(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let mut out = Vec::new();
    for o in ctx.doc.of_class(sg::CLASS).filter(|o| ctx.in_scope(o)) {
        let name = o.text(sg::DEFINITION_KEY);
        let problem = if sg::definition_of(ctx.doc, o).is_none() {
            Some(format!("there is no segment definition {name}"))
        } else {
            o.parent.and_then(|p| sg::insert_problem(ctx.doc, p, name))
        };
        if let Some(p) = problem {
            out.push(Issue::new(
                o.id,
                numbers::INVALID_SEGMENT,
                [named(ctx, o), p],
            ));
        }
    }
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    let definitions: Vec<&Object> = ctx.doc.of_class(sg::DEFINITION_CLASS).collect();
    for d in &definitions {
        *names
            .entry(d.text(sg::NAME_KEY).to_lowercase())
            .or_default() += 1;
    }
    for o in definitions.into_iter().filter(|o| ctx.in_scope(o)) {
        let name = o.text(sg::NAME_KEY);
        let problem = if name.trim().is_empty() {
            "it has no name"
        } else if names[&name.to_lowercase()] > 1 {
            "its name exists more than once"
        } else {
            continue;
        };
        out.push(Issue::new(
            o.id,
            numbers::INVALID_SEGMENT_DEFINITION,
            [Definition::of(o).name, problem.to_string()],
        ));
    }
    out
}

/// Segments against their templates: the segments below them, and their macro data.
pub(crate) fn templates(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let doc = ctx.doc;
    let mut out = Vec::new();
    for n in st::nesting_differences(doc, None) {
        let Some(o) = doc.get(n.segment).filter(|o| ctx.in_scope(o)) else {
            continue;
        };
        let template = o.text(st::SEGMENT_KEY).to_string();
        out.extend(n.missing.into_iter().map(|m| {
            Issue::new(
                o.id,
                numbers::NESTED_SEGMENT_MISSING,
                [named(ctx, o), m, template.clone()],
            )
        }));
        out.extend(
            n.superfluous
                .into_iter()
                .filter_map(|id| doc.get(id))
                .map(|x| {
                    Issue::new(
                        x.id,
                        numbers::NESTED_SEGMENT_SUPERFLUOUS,
                        [named(ctx, x), template.clone()],
                    )
                }),
        );
    }
    for o in doc.of_class(sg::CLASS).filter(|o| ctx.in_scope(o)) {
        if [
            pl::MACRO_KEY,
            pl::VARIANT_KEY,
            crate::planning_macro::VALUES_KEY,
        ]
        .iter()
        .any(|k| st::differs(doc, o, k))
        {
            out.push(Issue::new(
                o.id,
                numbers::TEMPLATE_MACRO_DATA,
                [named(ctx, o), o.text(st::SEGMENT_KEY).to_string()],
            ));
        }
    }
    out
}

/// What the detailed planning of each segment lacks: functions for its function templates
/// and PLC addresses, and its macro. A segment nothing is planned for lacks nothing.
pub(crate) fn completeness(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let doc = ctx.doc;
    // By segment too: segments with the same part share its function templates.
    let done: BTreeSet<(ObjectId, ObjectId)> = doc
        .of_class(crate::function::CLASS)
        .filter_map(|f| {
            let item = f.text(pp::ITEM_KEY).parse().ok().map(ObjectId)?;
            Some((pl::linked_segment(f)?, item))
        })
        .collect();
    let mut out = Vec::new();
    for o in doc.of_class(sg::CLASS).filter(|o| ctx.in_scope(o)) {
        if sg::basic_of(doc, o) == Some(Basic::StructureSegment) {
            continue;
        }
        let open = |item: &Object| !done.contains(&(o.id, item.id));
        let templates = pl::templates(doc, o)
            .into_iter()
            .filter(|(t, _)| open(t))
            .count();
        let addresses = pl::plc_rows(doc, o.id)
            .into_iter()
            .filter(|r| open(r))
            .count();
        let macro_open = !o.text(pl::MACRO_KEY).trim().is_empty()
            && pp::placed_macros(doc, o.id).is_empty()
            && pl::pages(doc, o).is_empty();
        let mut lacks = Vec::new();
        if templates > 0 {
            lacks.push(format!("{templates} function template(s)"));
        }
        if addresses > 0 {
            lacks.push(format!("{addresses} PLC address(es)"));
        }
        if macro_open {
            lacks.push("its macro".to_string());
        }
        if !lacks.is_empty() {
            out.push(Issue::new(
                o.id,
                numbers::DETAILED_PLANNING_INCOMPLETE,
                [named(ctx, o), lacks.join(", ")],
            ));
        }
    }
    out
}

/// Pipings on the diagrams against the pre-planning: the ends of the piping planning object
/// their definition point names, and connections given another pipe class on their way.
pub(crate) fn pipings(ctx: &CheckContext<'_>) -> Vec<Issue> {
    let doc = ctx.doc;
    if doc.of_class(pi::CLASS).next().is_none() {
        return Vec::new();
    }
    let options = crate::connection::Options::default();
    let mut members: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    let mut out = Vec::new();
    for (c, d) in pi::pipings(doc, &options) {
        let Some(p) = d.pdp.and_then(|p| doc.get(p)) else {
            continue;
        };
        members.entry(p.id).or_default().push(c);
        let class = p.text(pi::PIPE_CLASS_KEY).trim();
        let own = d.values.get(pi::PIPE_CLASS_KEY).map_or("", String::as_str);
        if !class.is_empty() && own != class && doc.get(c).is_some_and(|c| ctx.in_scope(c)) {
            out.push(Issue::new(
                c,
                numbers::PIPING_OTHER_CLASS,
                [
                    p.text(pi::NAME_KEY).to_string(),
                    own.to_string(),
                    class.to_string(),
                ],
            ));
        }
    }
    let flows = pi::flows(doc, &options);
    for (p, connections) in members {
        let Some(p) = doc.get(p).filter(|p| ctx.in_scope(p)) else {
            continue;
        };
        let Some(plan) = p
            .text(pi::PLANNING_OBJECT_KEY)
            .parse()
            .ok()
            .and_then(|id| doc.get(ObjectId(id)))
        else {
            continue;
        };
        let (from, to) = pi::ends(&flows, &connections);
        for (key, reached, side) in [
            (sgr::SOURCE_KEY, from, "source"),
            (sgr::TARGET_KEY, to, "target"),
        ] {
            let Some(wanted) = sgr::end_of(plan, key) else {
                continue;
            };
            // What the ends' functions, or the segments above them, are planned as.
            let planned: Vec<&Object> = reached
                .iter()
                .filter_map(|f| pl::linked_segment(doc.get(*f)?))
                .filter_map(|s| doc.get(s))
                .collect();
            if planned.is_empty()
                || planned
                    .iter()
                    .any(|s| sg::chain(doc, s).iter().any(|x| x.id == wanted))
            {
                continue;
            }
            out.push(Issue::new(
                p.id,
                numbers::PIPING_ENDS,
                [
                    p.text(pi::NAME_KEY).to_string(),
                    side.to_string(),
                    planned
                        .iter()
                        .map(|s| named(ctx, s))
                        .collect::<Vec<_>>()
                        .join(", "),
                    doc.get(wanted).map(|s| named(ctx, s)).unwrap_or_default(),
                ],
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::found;
    use crate::command::{Change, Session};
    use crate::object::Document;
    use crate::props::{PropertyRegistry, class};
    use crate::value::Value;

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, id);
        s.commit_system("defs", ch).unwrap();
        (s, id)
    }

    fn segment(s: &mut Session, parent: ObjectId, kind: Basic, d: &str) -> ObjectId {
        let (id, ch) = sg::new_segment(&s.doc, parent, &kind.builtin_name(), d).unwrap();
        s.commit("segment", vec![ch]).unwrap();
        id
    }

    fn text(id: ObjectId, key: &str, v: &str) -> Change {
        Change::set(id, key, Value::Text(v.into()))
    }

    #[test]
    fn a_segment_without_a_definition_or_with_a_double_one_is_reported() {
        let (mut s, root) = project();
        let area = segment(&mut s, root, Basic::StructureSegment, "A1");
        assert!(found(&s.doc, numbers::INVALID_SEGMENT).is_empty());
        assert!(found(&s.doc, numbers::INVALID_SEGMENT_DEFINITION).is_empty());
        s.commit_system("lose", vec![text(area, sg::DEFINITION_KEY, "gone.one")])
            .unwrap();
        let issues = found(&s.doc, numbers::INVALID_SEGMENT);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].args[1].contains("gone.one"));
        let mut own = Definition::builtin(Basic::PlanningObject);
        own.name = "my.pump".into();
        for _ in 0..2 {
            let (_, c) = sg::new_definition(root, &own);
            s.commit_system("def", vec![c]).unwrap();
        }
        assert_eq!(found(&s.doc, numbers::INVALID_SEGMENT_DEFINITION).len(), 2);
    }

    #[test]
    fn a_segment_away_from_its_template_is_reported() {
        let (mut s, root) = project();
        let area = segment(&mut s, root, Basic::StructureSegment, "A1");
        let mut template = |name: &str, children: &[&str]| {
            let macro_ = Value::Text("drive.szsmacro".into());
            let t = st::Template {
                name: name.into(),
                description: Default::default(),
                kind: st::Kind::Segment,
                values: [(pl::MACRO_KEY.to_string(), macro_)].into(),
                held: Vec::new(),
                definition: Basic::PlanningObject.builtin_name(),
                children: children.iter().map(|c| c.to_string()).collect(),
            };
            let (id, ch) = st::create(&s.doc, root, &t).unwrap();
            s.commit("t", ch).unwrap();
            id
        };
        template("Motor", &[]);
        let drive = template("Drive", &["Motor"]);
        let (id, ch) = st::instantiate(&s.doc, area, drive, "D1").unwrap();
        s.commit_system("place", ch).unwrap();
        for n in [
            numbers::NESTED_SEGMENT_MISSING,
            numbers::NESTED_SEGMENT_SUPERFLUOUS,
            numbers::TEMPLATE_MACRO_DATA,
        ] {
            assert!(found(&s.doc, n).is_empty(), "{n}");
        }
        s.commit("other macro", vec![text(id, pl::MACRO_KEY, "own.szsmacro")])
            .unwrap();
        assert_eq!(found(&s.doc, numbers::TEMPLATE_MACRO_DATA).len(), 1);
        let below = s
            .doc
            .children(id)
            .find(|o| o.class == sg::CLASS)
            .unwrap()
            .id;
        s.commit("delete", vec![Change::Remove(below)]).unwrap();
        let issues = found(&s.doc, numbers::NESTED_SEGMENT_MISSING);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].args[1], "Motor");
    }

    #[test]
    fn what_is_planned_and_not_placed_is_reported() {
        let (mut s, root) = project();
        let area = segment(&mut s, root, Basic::StructureSegment, "A1");
        let motor = segment(&mut s, area, Basic::PlanningObject, "M1");
        assert!(found(&s.doc, numbers::DETAILED_PLANNING_INCOMPLETE).is_empty());
        let mut row = Object::new(pl::PLC_CLASS);
        row.parent = Some(motor);
        let row_id = row.id;
        s.commit_system("row", vec![Change::Insert(row)]).unwrap();
        s.commit("macro", vec![text(motor, pl::MACRO_KEY, "m.szsmacro")])
            .unwrap();
        let issues = found(&s.doc, numbers::DETAILED_PLANNING_INCOMPLETE);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].args[1], "1 PLC address(es), its macro");
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(root);
        let f_id = f.id;
        s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        s.commit_system(
            "place",
            vec![
                text(f_id, pl::LINK_KEY, &motor.to_string()),
                text(f_id, pp::ITEM_KEY, &row_id.to_string()),
            ],
        )
        .unwrap();
        let issues = found(&s.doc, numbers::DETAILED_PLANNING_INCOMPLETE);
        assert_eq!(issues[0].args[1], "its macro");
    }
}
