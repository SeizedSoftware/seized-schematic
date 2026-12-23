//! Graphical pre-planning (T7.29, ADR-0113; spec PRE-022, PRE-023): segments placed as
//! boxes on pre-planning pages, their hierarchy from nesting, and the cross-references
//! between a segment's placements and its linked functions.

use seized_geom::{Rect, Shape};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::page::PageStructure;
use crate::segments;
use crate::value::Value;

/// A segment's placement on a pre-planning page.
pub const CLASS: &str = "segment_placement";
/// The segment it shows, by id.
pub const SEGMENT_KEY: &str = "segment_placement.segment";
/// The segment's main (first) placement; the others are further ones (PRE-022).
pub const MAIN_KEY: &str = "segment_placement.main";

pub fn is(o: &Object) -> bool {
    o.class == CLASS
}

/// The segment placement `o` shows.
pub fn segment_of(o: &Object) -> Option<ObjectId> {
    o.text(SEGMENT_KEY).parse().ok().map(ObjectId)
}

pub fn is_main(o: &Object) -> bool {
    matches!(o.get(MAIN_KEY), Some(Value::Bool(true)))
}

/// The placements of segment `seg`, the main one first.
pub fn placements_of(doc: &Document, seg: ObjectId) -> Vec<&Object> {
    let mark = seg.to_string();
    let mut v: Vec<&Object> = doc
        .of_class(CLASS)
        .filter(|o| o.text(SEGMENT_KEY) == mark)
        .collect();
    v.sort_by_key(|o| !is_main(o));
    v
}

fn bounds(o: &Object) -> Option<Rect> {
    crate::graphics::shape_of(o).map(Shape::bounds)
}

fn inside(outer: &Rect, inner: &Rect) -> bool {
    outer.min.x <= inner.min.x
        && outer.min.y <= inner.min.y
        && outer.max.x >= inner.max.x
        && outer.max.y >= inner.max.y
        && (outer.max.x - outer.min.x) * (outer.max.y - outer.min.y)
            > (inner.max.x - inner.min.x) * (inner.max.y - inner.min.y)
}

/// The innermost main placement of `page` whose box contains `shape` (PRE-022), not
/// `except`'s.
pub fn container<'a>(
    doc: &'a Document,
    page: ObjectId,
    shape: &Shape,
    except: Option<ObjectId>,
) -> Option<&'a Object> {
    let b = shape.bounds();
    doc.children(page)
        .filter(|o| is(o) && is_main(o) && segment_of(o) != except)
        .filter_map(|o| Some((o, bounds(o)?)))
        .filter(|(_, r)| inside(r, &b))
        .min_by(|(_, x), (_, y)| {
            let area = |r: &Rect| (r.max.x - r.min.x) * (r.max.y - r.min.y);
            area(x).total_cmp(&area(y))
        })
        .map(|(o, _)| o)
}

fn new_placement(page: ObjectId, seg: ObjectId, shape: Shape, main: bool) -> Object {
    let mut o = Object::new(CLASS);
    o.parent = Some(page);
    o.props
        .insert_raw(SEGMENT_KEY, 0, Value::Text(seg.to_string()));
    o.props.insert_raw(MAIN_KEY, 0, Value::Bool(main));
    o.props
        .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
    o
}

fn project_root(doc: &Document) -> Result<ObjectId, String> {
    doc.of_class(crate::props::class::PROJECT)
        .next()
        .map(|o| o.id)
        .ok_or_else(|| "no project".to_string())
}

/// PRE-022: a new segment of definition `definition` drawn as `shape` on `page`, below
/// the segment of the innermost box containing it, else a top node; its main placement.
pub fn new_box(
    doc: &Document,
    page: ObjectId,
    shape: Shape,
    definition: &str,
    designation: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    let parent = match container(doc, page, &shape, None) {
        Some(p) => segment_of(p).ok_or("the box shows no segment")?,
        None => project_root(doc)?,
    };
    let (seg, insert) = segments::new_segment(doc, parent, definition, designation)?;
    Ok((
        seg,
        vec![
            insert,
            Change::Insert(new_placement(page, seg, shape, true)),
        ],
    ))
}

/// PRE-022: a placement of existing segment `seg` as `shape` on `page`. The first is its
/// main placement; drawn inside another segment's box it moves the segment below that one.
/// A further placement inside a box is refused.
pub fn place(
    doc: &Document,
    seg: ObjectId,
    page: ObjectId,
    shape: Shape,
) -> Result<Vec<Change>, String> {
    let o = doc.get(seg).ok_or("the segment no longer exists")?;
    let first = placements_of(doc, seg).is_empty();
    let around = container(doc, page, &shape, Some(seg)).and_then(segment_of);
    let mut out = Vec::new();
    match (first, around) {
        (false, Some(_)) => {
            return Err("Only a segment's first placement may lie inside a box".into());
        }
        (true, Some(new_parent)) if o.parent != Some(new_parent) => {
            let name = o.text(segments::DEFINITION_KEY);
            if let Some(p) = segments::insert_problem(doc, new_parent, name) {
                return Err(p);
            }
            out.push(Change::SetParent {
                id: seg,
                parent: Some(new_parent),
            });
        }
        _ => {}
    }
    out.push(Change::Insert(new_placement(page, seg, shape, first)));
    Ok(out)
}

/// A row of the delete planning objects dialog (PRE-054): a segment whose placements a
/// macro variant exchange removed, what to do with it, and where it is still used.
#[derive(Debug, Clone, PartialEq)]
pub struct DeleteRow {
    pub segment: ObjectId,
    pub designation: String,
    /// Delete it (the default), or leave it.
    pub delete: bool,
    /// Placed on a pre-planning page, on a P&I page, linked to functions.
    pub pre_planning: bool,
    pub pandi: bool,
    pub detailed: bool,
}

/// The segments of `before` (segments placed by objects a macro exchange removed) with no
/// placement left (PRE-054): the rows of the delete planning objects dialog, superiors
/// before their subordinates.
pub fn superfluous(doc: &Document, before: &[ObjectId]) -> Vec<DeleteRow> {
    let page_type = |o: &Object| {
        o.parent
            .and_then(|p| doc.get(p))
            .map(|p| crate::page::PageRef(p).page_type())
    };
    let mut rows: Vec<DeleteRow> = Vec::new();
    for seg in before {
        let Some(o) = doc.get(*seg).filter(|o| o.class == segments::CLASS) else {
            continue;
        };
        let placements = placements_of(doc, *seg);
        let pandi = placements
            .iter()
            .any(|p| page_type(p) == Some(crate::PageType::ProcessInstrumentation));
        if pandi || rows.iter().any(|r| r.segment == *seg) {
            continue;
        }
        rows.push(DeleteRow {
            segment: *seg,
            designation: segments::full_designation(doc, o),
            delete: true,
            pre_planning: placements
                .iter()
                .any(|p| page_type(p) == Some(crate::PageType::PrePlanning)),
            pandi,
            detailed: !crate::planning::linked_functions(doc, *seg).is_empty(),
        });
    }
    rows.sort_by_key(|r| {
        doc.get(r.segment)
            .map_or(0, |o| segments::chain(doc, o).len())
    });
    rows
}

/// The changes the delete planning objects dialog makes (PRE-054): the rows marked delete
/// go with their subordinates and placements; "none" leaves a segment.
pub fn delete_superfluous(doc: &Document, rows: &[DeleteRow]) -> Vec<Change> {
    let ids: Vec<ObjectId> = rows
        .iter()
        .filter(|r| r.delete)
        .map(|r| r.segment)
        .collect();
    let mut out = segments::delete(doc, &ids);
    let gone = crate::planning_update::with_descendants(doc, &ids);
    for id in &gone {
        out.extend(
            placements_of(doc, *id)
                .into_iter()
                .map(|p| Change::Remove(p.id)),
        );
    }
    out
}

/// The segments objects `ids` place (PRE-054: what a macro's placements show).
pub fn placed_segments(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| is(o))
        .filter_map(segment_of)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// A segment's colour on P&I pages (catalog property, a palette number).
pub const COLOR_KEY: &str = "color_for_pandi_diagram_compatibility";
/// PRE-042: components and placements linked to a coloured segment are drawn in its colour.
pub const COLOR_SETTING: &str = "project.pandi.color_with_segment";

/// A segment's layer for colour and visibility (catalog property, a layer number).
pub const LAYER_COLOR_KEY: &str = "layer_for_color_and_visibility";

/// How a segment shows what is linked to it on P&I pages (PRE-042, PRE-055).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// In this palette colour.
    Color(u8),
    /// Hidden: its layer is switched off.
    Hidden,
}

/// The look object `o` takes from its segment on a P&I page (PRE-042, PRE-055): from a
/// placement's own segment, or the segment a function is linked to, and up through its
/// superiors, the first segment with a layer or a colour decides; at one segment the layer
/// wins over the colour. An invisible layer hides, a visible one gives its colour.
pub fn segment_look(doc: &Document, layers: &crate::layers::Layers, o: &Object) -> Option<Look> {
    let seg = if is(o) {
        segment_of(o)
    } else {
        crate::planning::linked_segment(o)
    }?;
    let seg = doc.get(seg)?;
    for s in segments::chain(doc, seg).into_iter().rev() {
        if let Some(l) = s
            .get(LAYER_COLOR_KEY)
            .and_then(Value::as_int)
            .and_then(|id| layers.get(id))
        {
            return Some(if l.visible {
                Look::Color(l.color)
            } else {
                Look::Hidden
            });
        }
        if let Some(c) = s.get(COLOR_KEY).and_then(Value::as_int) {
            return Some(Look::Color(c.clamp(0, 255) as u8));
        }
    }
    None
}

/// What placement `o` shows as its designation (PRE-045): inside the box of a superior
/// structure segment, the part below that segment; elsewhere the part below its own
/// nearest structure segment, marked with a leading `>`.
pub fn visible_designation(doc: &Document, o: &Object) -> String {
    let Some(seg) = segment_of(o).and_then(|s| doc.get(s)) else {
        return String::new();
    };
    let chain = segments::chain(doc, seg);
    let around = o
        .parent
        .zip(crate::graphics::shape_of(o))
        .and_then(|(page, shape)| container(doc, page, shape, Some(seg.id)))
        .and_then(segment_of);
    if let Some(k) = around.and_then(|b| chain.iter().position(|s| s.id == b)) {
        return segments::joined(doc, &chain[k + 1..]);
    }
    let structure =
        |s: &Object| segments::basic_of(doc, s) == Some(segments::Basic::StructureSegment);
    let own = chain[..chain.len() - 1]
        .iter()
        .rposition(|s| structure(s))
        .map_or(0, |k| k + 1);
    format!(">{}", segments::joined(doc, &chain[own..]))
}

/// The cross-references of placement `o` (PRE-023): the main placement refers to the
/// further ones and to the placed functions linked to the segment, a further placement to
/// the main one. Each with the object it refers to.
pub fn references(doc: &Document, o: &Object, st: &PageStructure) -> Vec<(ObjectId, String)> {
    let Some(seg) = segment_of(o) else {
        return Vec::new();
    };
    let f = crate::xref::Format::default();
    let at = |t: &Object| crate::xref::location(doc, t, o.parent, st, &f);
    let mut out: Vec<(ObjectId, String)> = Vec::new();
    if is_main(o) {
        for p in placements_of(doc, seg).into_iter().filter(|p| p.id != o.id) {
            out.push((p.id, at(p)));
        }
        let linked = crate::planning::linked_functions(doc, seg);
        let main = linked
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|f| crate::function::Function(f).is_placed(doc))
            .find(|f| crate::function::Function(f).is_main())
            .or_else(|| {
                linked
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .find(|f| crate::function::Function(f).is_placed(doc))
            });
        if let Some(f) = main {
            out.push((f.id, at(f)));
        }
    } else if let Some(m) = placements_of(doc, seg).into_iter().find(|p| is_main(p)) {
        out.push((m.id, at(m)));
    }
    out.retain(|(_, t)| !t.is_empty());
    out
}

/// A connection planning object's source and target segments (PRE-009), by id.
pub const SOURCE_KEY: &str = "source_segment";
pub const TARGET_KEY: &str = "target_segment";

/// The segment a stored source or target names.
pub fn end_of(o: &Object, key: &str) -> Option<ObjectId> {
    o.text(key).parse().ok().map(ObjectId)
}

/// The segment of the innermost box of `page` around point `p`.
fn segment_at(doc: &Document, page: ObjectId, p: seized_geom::Point) -> Option<ObjectId> {
    let dot = Shape::Rectangle {
        corner: seized_geom::Point::new(p.x - 0.01, p.y - 0.01),
        width: 0.02,
        height: 0.02,
        angle: 0.0,
    };
    container(doc, page, &dot, None).and_then(segment_of)
}

/// The closest segment both `a` and `b` lie below, if any.
fn common_parent(doc: &Document, a: ObjectId, b: ObjectId) -> Option<ObjectId> {
    let above = |id: ObjectId| -> Vec<ObjectId> {
        let mut v = Vec::new();
        let mut at = doc.get(id).and_then(|o| o.parent);
        while let Some(p) = at
            .and_then(|p| doc.get(p))
            .filter(|o| o.class == segments::CLASS)
        {
            v.push(p.id);
            at = p.parent;
        }
        v
    };
    let mine = above(b);
    above(a).into_iter().find(|p| mine.contains(p))
}

/// PRE-009: a piping or cable planning object of definition `definition` drawn as the open
/// polyline `points` on `page`, from the box it starts in to the box it ends in.
pub fn new_line(
    doc: &Document,
    page: ObjectId,
    points: Vec<seized_geom::Point>,
    definition: &str,
    designation: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else {
        return Err("A connection planning object needs a start and an end".into());
    };
    let (Some(source), Some(target)) = (segment_at(doc, page, first), segment_at(doc, page, last))
    else {
        return Err("The polyline starts and ends inside segment boxes".into());
    };
    // The closest common ancestor, else the source or its ancestors, else the target's,
    // as the insertion rules allow.
    let chain = |id: ObjectId| -> Vec<ObjectId> {
        let mut v = vec![id];
        let mut at = doc.get(id).and_then(|o| o.parent);
        while let Some(p) = at
            .and_then(|p| doc.get(p))
            .filter(|o| o.class == segments::CLASS)
        {
            v.push(p.id);
            at = p.parent;
        }
        v
    };
    let parent = common_parent(doc, source, target)
        .into_iter()
        .chain(chain(source))
        .chain(chain(target))
        .chain(project_root(doc).ok())
        .find(|p| segments::insert_problem(doc, *p, definition).is_none())
        .ok_or("No segment at the ends takes a connection planning object")?;
    let (seg, insert) = segments::new_segment(doc, parent, definition, designation)?;
    let Change::Insert(mut o) = insert else {
        unreachable!("new_segment inserts");
    };
    o.props
        .insert_raw(SOURCE_KEY, 0, Value::Text(source.to_string()));
    o.props
        .insert_raw(TARGET_KEY, 0, Value::Text(target.to_string()));
    let shape = Shape::Polyline {
        points,
        closed: false,
        bulges: Vec::new(),
    };
    Ok((
        seg,
        vec![
            Change::Insert(o),
            Change::Insert(new_placement(page, seg, shape, true)),
        ],
    ))
}

/// PRE-009 Exchange source and target: the fields swapped, every polyline placement
/// reversed.
pub fn exchange(doc: &Document, seg: ObjectId) -> Vec<Change> {
    let Some(o) = doc.get(seg) else {
        return Vec::new();
    };
    let mut out = vec![
        Change::set(seg, SOURCE_KEY, Value::Text(o.text(TARGET_KEY).to_string())),
        Change::set(seg, TARGET_KEY, Value::Text(o.text(SOURCE_KEY).to_string())),
    ];
    for p in placements_of(doc, seg) {
        if let Some(Shape::Polyline {
            points,
            closed,
            bulges,
        }) = crate::graphics::shape_of(p)
        {
            let mut points = points.clone();
            points.reverse();
            let mut bulges = bulges.clone();
            bulges.reverse();
            out.push(Change::set(
                p.id,
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Polyline {
                    points,
                    closed: *closed,
                    bulges,
                }),
            ));
        }
    }
    out
}

/// Whether `o` is a piping or cable planning object.
pub fn is_connection_object(doc: &Document, o: &Object) -> bool {
    matches!(
        segments::basic_of(doc, o),
        Some(segments::Basic::PipingPlanningObject | segments::Basic::CablePlanningObject)
    )
}

/// Connection planning objects without a source or target (PRE-009: the check).
pub fn without_ends(doc: &Document) -> Vec<&Object> {
    doc.of_class(segments::CLASS)
        .filter(|o| is_connection_object(doc, o))
        .filter(|o| {
            [SOURCE_KEY, TARGET_KEY]
                .iter()
                .any(|k| end_of(o, k).and_then(|id| doc.get(id)).is_none())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::Point;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::Rectangle {
            corner: Point::new(x, y),
            width: w,
            height: h,
            angle: 0.0,
        }
    }

    fn project() -> (Session, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props.insert_raw(
            "page_type",
            0,
            Value::Text(crate::PageType::PrePlanning.key().into()),
        );
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let ch = segments::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        (s, root_id, page_id)
    }

    fn name(b: segments::Basic) -> String {
        b.builtin_name()
    }

    #[test]
    fn a_variant_with_fewer_loops_lists_the_loops_to_delete() {
        // PRE-054 acceptance: two loops placed on a P&I page; the exchange removes one's
        // placement. It is listed; "none" keeps it, delete removes it.
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        page.props.insert_raw(
            "page_type",
            0,
            Value::Text(crate::PageType::ProcessInstrumentation.key().into()),
        );
        let page_id = page.id;
        let mut s = crate::command::Session::new(
            Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let ch = segments::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        let (area, ch) = segments::new_segment(
            &s.doc,
            root_id,
            &segments::Basic::StructureSegment.builtin_name(),
            "A",
        )
        .unwrap();
        s.commit("A", vec![ch]).unwrap();
        let mut loops = Vec::new();
        let mut placements = Vec::new();
        for (k, d) in ["T 1", "T 2"].into_iter().enumerate() {
            let (l, ch) =
                segments::new_segment(&s.doc, area, &segments::Basic::PctLoop.builtin_name(), d)
                    .unwrap();
            s.commit("loop", vec![ch]).unwrap();
            let shape = Shape::Rectangle {
                corner: seized_geom::pt(10.0 + 30.0 * k as f64, 10.0),
                width: 10.0,
                height: 10.0,
                angle: 0.0,
            };
            let ch = place(&s.doc, l, page_id, shape).unwrap();
            s.commit("place", ch).unwrap();
            loops.push(l);
            placements.push(placements_of(&s.doc, l)[0].id);
        }
        let before = placed_segments(&s.doc, &placements);
        assert_eq!(before.len(), 2);
        // The new variant has only the first loop's placement.
        s.commit("exchange", vec![Change::Remove(placements[1])])
            .unwrap();
        let mut rows = superfluous(&s.doc, &before);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].segment, loops[1]);
        assert!(rows[0].delete && !rows[0].pandi);
        // "none" keeps it.
        rows[0].delete = false;
        assert!(delete_superfluous(&s.doc, &rows).is_empty());
        rows[0].delete = true;
        let ch = delete_superfluous(&s.doc, &rows);
        s.commit("delete", ch).unwrap();
        assert!(s.doc.get(loops[1]).is_none());
        assert!(s.doc.get(loops[0]).is_some());
    }

    #[test]
    fn a_loop_inside_its_structure_box_omits_the_structure() {
        // PRE-045 acceptance: inside box "A" no "A"; outside, the reduced form after ">".
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut s = crate::command::Session::new(
            Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let ch = segments::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        let rect = |x: f64, y: f64, w: f64| Shape::Rectangle {
            corner: seized_geom::pt(x, y),
            width: w,
            height: w,
            angle: 0.0,
        };
        let (a, ch) = new_box(
            &s.doc,
            page_id,
            rect(0.0, 0.0, 100.0),
            &segments::Basic::StructureSegment.builtin_name(),
            "A",
        )
        .unwrap();
        s.commit("A", ch).unwrap();
        let (l, ch) =
            segments::new_segment(&s.doc, a, &segments::Basic::PctLoop.builtin_name(), "T 1")
                .unwrap();
        s.commit("loop", vec![ch]).unwrap();
        let ch = place(&s.doc, l, page_id, rect(10.0, 10.0, 10.0)).unwrap();
        s.commit("inside", ch).unwrap();
        let ch = place(&s.doc, l, page_id, rect(200.0, 10.0, 10.0)).unwrap();
        s.commit("outside", ch).unwrap();
        let shown: Vec<String> = placements_of(&s.doc, l)
            .into_iter()
            .map(|p| visible_designation(&s.doc, p))
            .collect();
        assert_eq!(shown, ["T 1", ">T 1"]);
        assert_eq!(
            segments::full_designation(&s.doc, s.doc.get(l).unwrap()),
            "A T 1"
        );
    }

    #[test]
    fn a_box_drawn_inside_another_becomes_its_child() {
        // PRE-022 acceptance: the navigator shows the new segment under the outer one.
        let (mut s, root, page) = project();
        let structure = name(segments::Basic::StructureSegment);
        let (outer, ch) = new_box(
            &s.doc,
            page,
            rect(10.0, 10.0, 200.0, 100.0),
            &structure,
            "A1",
        )
        .unwrap();
        s.commit("outer", ch).unwrap();
        let (inner, ch) =
            new_box(&s.doc, page, rect(20.0, 20.0, 50.0, 30.0), &structure, "B1").unwrap();
        s.commit("inner", ch).unwrap();
        assert_eq!(s.doc.get(outer).unwrap().parent, Some(root), "a top node");
        assert_eq!(s.doc.get(inner).unwrap().parent, Some(outer));
        let (po, ch) = new_box(
            &s.doc,
            page,
            rect(25.0, 25.0, 10.0, 10.0),
            &name(segments::Basic::PlanningObject),
            "M1",
        )
        .unwrap();
        s.commit("po", ch).unwrap();
        assert_eq!(
            s.doc.get(po).unwrap().parent,
            Some(inner),
            "the innermost box"
        );
        // A further placement elsewhere is fine, inside a box refused.
        let ch = place(&s.doc, inner, page, rect(300.0, 10.0, 40.0, 40.0)).unwrap();
        s.commit("again", ch).unwrap();
        assert_eq!(placements_of(&s.doc, inner).len(), 2);
        assert!(!is_main(placements_of(&s.doc, inner)[1]));
        assert!(place(&s.doc, inner, page, rect(30.0, 30.0, 5.0, 5.0)).is_err());
    }

    #[test]
    fn placing_an_unplaced_segment_inside_a_box_moves_it_there() {
        let (mut s, root, page) = project();
        let structure = name(segments::Basic::StructureSegment);
        let (outer, ch) = new_box(
            &s.doc,
            page,
            rect(10.0, 10.0, 200.0, 100.0),
            &structure,
            "A1",
        )
        .unwrap();
        s.commit("outer", ch).unwrap();
        let (loose, c) = segments::new_segment(&s.doc, root, &structure, "Z9").unwrap();
        s.commit("loose", vec![c]).unwrap();
        let ch = place(&s.doc, loose, page, rect(20.0, 20.0, 30.0, 30.0)).unwrap();
        s.commit("place", ch).unwrap();
        assert_eq!(s.doc.get(loose).unwrap().parent, Some(outer));
        // The main placement refers to the further one; the further one back.
        let ch = place(&s.doc, loose, page, rect(300.0, 20.0, 30.0, 30.0)).unwrap();
        s.commit("further", ch).unwrap();
        let ps = placements_of(&s.doc, loose);
        let st = PageStructure::default();
        assert_eq!(references(&s.doc, ps[0], &st).len(), 1);
        assert_eq!(references(&s.doc, ps[1], &st)[0].0, ps[0].id);
    }

    #[test]
    fn swapping_a_piping_object_flips_its_polyline_and_fields() {
        // PRE-009 acceptance.
        let (mut s, _, page) = project();
        let structure = name(segments::Basic::StructureSegment);
        let (a, ch) = new_box(&s.doc, page, rect(10.0, 10.0, 40.0, 40.0), &structure, "A").unwrap();
        s.commit("a", ch).unwrap();
        let (b, ch) =
            new_box(&s.doc, page, rect(100.0, 10.0, 40.0, 40.0), &structure, "B").unwrap();
        s.commit("b", ch).unwrap();
        let points = vec![
            Point::new(30.0, 30.0),
            Point::new(70.0, 30.0),
            Point::new(120.0, 30.0),
        ];
        let (pipe, ch) = new_line(
            &s.doc,
            page,
            points.clone(),
            &name(segments::Basic::PipingPlanningObject),
            "P1",
        )
        .unwrap();
        s.commit("pipe", ch).unwrap();
        let o = s.doc.get(pipe).unwrap();
        assert_eq!(
            (end_of(o, SOURCE_KEY), end_of(o, TARGET_KEY)),
            (Some(a), Some(b))
        );
        assert!(without_ends(&s.doc).is_empty());
        let ch = exchange(&s.doc, pipe);
        s.commit("swap", ch).unwrap();
        let o = s.doc.get(pipe).unwrap();
        assert_eq!(
            (end_of(o, SOURCE_KEY), end_of(o, TARGET_KEY)),
            (Some(b), Some(a))
        );
        let p = placements_of(&s.doc, pipe)[0];
        let Some(Shape::Polyline { points: now, .. }) = crate::graphics::shape_of(p) else {
            panic!("a polyline")
        };
        assert_eq!(now.first(), points.last());
        // Not starting in a box: refused.
        assert!(
            new_line(
                &s.doc,
                page,
                vec![Point::new(500.0, 500.0), Point::new(120.0, 30.0)],
                &name(segments::Basic::PipingPlanningObject),
                "P2",
            )
            .is_err()
        );
    }

    #[test]
    fn a_30_m_cable_planning_object_gives_the_cable_30_m() {
        // PRE-010 acceptance: assigning a cable planning object to a cable transfers its
        // length, type and number of conductors.
        use crate::units::{Quantity, UnitGroup};
        let (mut s, root, page) = project();
        let structure = name(segments::Basic::StructureSegment);
        let (area, c) = segments::new_segment(&s.doc, root, &structure, "A").unwrap();
        s.commit("a", vec![c]).unwrap();
        let (po, c) = segments::new_segment(
            &s.doc,
            area,
            &name(segments::Basic::CablePlanningObject),
            "W1",
        )
        .unwrap();
        s.commit("po", vec![c]).unwrap();
        let g = UnitGroup::from_key("length").unwrap();
        let m = g.unit("m").unwrap();
        s.commit(
            "data",
            vec![
                Change::set(
                    po,
                    "cable_length",
                    Value::Quantity(Quantity::new(g, 30.0, m)),
                ),
                Change::set(po, "cable_type", Value::Text("ÖLFLEX 4G1,5".into())),
                Change::set(po, "no_of_conductors", Value::Text("4".into())),
            ],
        )
        .unwrap();
        let c = crate::device_tag::Completion::default();
        let (w, ch) = crate::cable::new_line(
            &s.doc,
            page,
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            false,
            &c,
        )
        .unwrap();
        s.commit("cable", ch).unwrap();
        let ch = crate::planning::assign(&s.doc, po, w).unwrap();
        s.commit("assign", ch).unwrap();
        let o = s.doc.get(w).unwrap();
        assert_eq!(
            o.get(crate::cable::LENGTH_KEY).and_then(Value::as_dec),
            Some(30.0)
        );
        assert_eq!(o.text(crate::cable::TYPE_KEY), "ÖLFLEX 4G1,5");
        assert_eq!(o.text(crate::cable::CONNECTIONS_KEY), "4");
    }
}
