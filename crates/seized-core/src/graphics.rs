//! Page content (T2.2, ADR-0007): graphical elements and texts are objects under their page,
//! each with its geometry as one [`Value::Shape`] property.

use seized_geom::{Rect, Shape};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// Property holding an element's geometry.
pub const GEOMETRY_KEY: &str = "geometry";
/// Stacking order (GED-026, ADR-0011): sorts the page's elements before creation order.
pub const STACK_KEY: &str = "stack_order";
/// Line thickness in mm (catalog property of graphical elements); none: the thinnest line.
pub const LINE_THICKNESS_KEY: &str = "line_thickness";

/// Classes of page content. Functions are page content when placed (components): their
/// parent is then a page and their geometry their insertion point (ADR-0018).
pub const ELEMENT_CLASSES: [&str; 36] = [
    class::GRAPHICAL_ELEMENT,
    class::TEXT,
    class::DIMENSION,
    class::IMAGE,
    class::QR_CODE,
    crate::function::CLASS,
    crate::boxes::STRUCTURE_BOX_CLASS,
    // ADR-0087: macro boxes.
    crate::macro_box::CLASS,
    // ADR-0088: placeholder objects.
    crate::placeholder::CLASS,
    // ADR-0090: deletion markers.
    crate::revision::DELETION_CLASS,
    // PRJ-069: review comments placed on pages.
    crate::comment::CLASS,
    // ADR-0042: angles, T-nodes, jumpers, break points, diagonal connections.
    crate::connection_symbol::CLASS,
    // ADR-0043: connection definition points.
    crate::definition_point::CLASS,
    // ADR-0045: interruption points.
    crate::interruption::CLASS,
    // ADR-0107: bundle connection points.
    crate::bundle::CLASS,
    // ADR-0046: potential definition and connection points.
    crate::potential::CLASS,
    // ADR-0027: the symbol editor's own elements.
    crate::symbol_page::POINT_CLASS,
    crate::symbol_page::PLACEHOLDER_CLASS,
    crate::symbol_page::ORIGIN_CLASS,
    // ADR-0075: the form editor's own elements.
    crate::form_page::PLACEHOLDER_CLASS,
    crate::form_page::SPECIAL_CLASS,
    crate::form_page::NEXT_FORM_CLASS,
    crate::form_page::AREA_CLASS,
    crate::form_page::ORIGIN_CLASS,
    // ADR-0076: the plot frame editor's property fields.
    crate::frame_page::FIELD_CLASS,
    crate::frame_page::PATH_TEXT_CLASS,
    // ADR-0250: the outline editor's own elements.
    crate::outline_page::ORIGIN_CLASS,
    crate::outline_page::POINT_CLASS,
    crate::outline_page::RECORD_CLASS,
    crate::outline_page::DRILL_CLASS,
    crate::outline_page::FIN_CLASS,
    // ADR-0106: locked areas of panel layouts.
    crate::panel_layout::LOCKED_AREA_CLASS,
    // ADR-0113: segment placements on pre-planning and P&I pages.
    crate::segment_graphics::CLASS,
    // ADR-0112, ADR-0114: net and piping definition points.
    crate::net::CLASS,
    crate::piping::CLASS,
    // ADR-0124: model views.
    crate::model_view::CLASS,
];

/// Whether `o` is page content (drawn in the graphical editor).
pub fn is_element(o: &Object) -> bool {
    ELEMENT_CLASSES.contains(&o.class.as_str())
}

/// English name of what element `o` is, for tooltips and messages: its class for texts,
/// images, QR codes and dimensions (a text's geometry is only its insertion point), else the
/// kind of its geometry.
pub fn kind_name(o: &Object) -> &'static str {
    match o.class.as_str() {
        class::TEXT => "Text",
        class::IMAGE => "Image",
        class::QR_CODE => "QR code",
        class::DIMENSION => "Dimension",
        crate::function::CLASS if crate::panel_layout::is_panel(o) => "Mounting panel",
        crate::function::CLASS if crate::panel_layout::is_placement(o) => "Part placement",
        crate::function::CLASS => "Component",
        crate::connection_symbol::CLASS => "Connection symbol",
        crate::definition_point::CLASS => "Connection definition point",
        crate::interruption::CLASS => "Interruption point",
        crate::bundle::CLASS => "Bundle connection point",
        crate::potential::CLASS => "Potential definition point",
        crate::net::CLASS => "Net definition point",
        crate::piping::CLASS => "Piping definition point",
        crate::connection::CLASS => "Connection",
        crate::form_page::PLACEHOLDER_CLASS => "Placeholder text",
        crate::form_page::SPECIAL_CLASS => "Special text",
        crate::form_page::NEXT_FORM_CLASS => "Insertion point of next form",
        crate::form_page::AREA_CLASS => "Dynamic area",
        crate::form_page::ORIGIN_CLASS => "Form origin",
        crate::frame_page::FIELD_CLASS => "Title block field",
        crate::frame_page::PATH_TEXT_CLASS => "Column or row text",
        crate::outline_page::ORIGIN_CLASS => "Outline origin",
        crate::outline_page::POINT_CLASS => "Outline definition point",
        crate::outline_page::RECORD_CLASS => "NC record",
        crate::outline_page::DRILL_CLASS => "Drill hole",
        crate::outline_page::FIN_CLASS => "Fin",
        crate::macro_box::CLASS => "Macro box",
        crate::placeholder::CLASS => "Placeholder object",
        crate::panel_layout::LOCKED_AREA_CLASS => "Locked area",
        _ => shape_of(o).map_or("Element", Shape::kind_name),
    }
}

/// The geometry of an element.
pub fn shape_of(o: &Object) -> Option<&Shape> {
    o.get(GEOMETRY_KEY).and_then(Value::as_shape)
}

/// A new graphical element on `page`: its id and the change that inserts it.
pub fn new_element(page: ObjectId, shape: Shape) -> (ObjectId, Change) {
    let mut o = Object::new(class::GRAPHICAL_ELEMENT);
    o.parent = Some(page);
    o.props.insert_raw(GEOMETRY_KEY, 0, Value::Shape(shape));
    (o.id, Change::Insert(o))
}

/// A copy of element `o` on `page` with the geometry `shape`: a new object (fresh id) that
/// keeps every other property, for copy, paste and duplicate (GED-024).
pub fn copy_element(o: &Object, page: ObjectId, shape: Shape) -> (ObjectId, Change) {
    let mut c = Object::new(&o.class);
    c.parent = Some(page);
    c.props = o.props.clone();
    crate::protection::strip_for_copy(&mut c);
    c.props.insert_raw(GEOMETRY_KEY, 0, Value::Shape(shape));
    (c.id, Change::Insert(c))
}

/// Points copy `o` at the copies (`copies`, by the original's id) of the elements it refers
/// to: a property text at the function whose property it shows (GED-089), what a model view
/// drew at the view, a GRAFCET element at the ones it follows (GED-088).
pub fn follow_copies(o: &mut Object, copies: &std::collections::HashMap<ObjectId, ObjectId>) {
    for key in [crate::text::SPECIAL_OWNER_KEY, crate::model_view::OF_KEY] {
        let owner = o
            .get(key)
            .and_then(Value::as_text)
            .and_then(ObjectId::parse)
            .and_then(|id| copies.get(&id));
        if let Some(id) = owner {
            o.props.insert_raw(key, 0, Value::Text(id.to_string()));
        }
    }
    crate::grafcet::follow_copies(o, copies);
}

/// Copies of `elements` on `page`, each with the geometry and properties `f` gives it (or
/// left out on `None`): each copied element's id with its copy's, in order, and the changes
/// that insert them. A
/// text docked to a main text copied along is docked to that copy; one whose main text stays
/// behind is copied undocked (GED-031). Groups and blocks among `elements` are copied too,
/// and members point at the copies; a member whose group is not among them is copied
/// without membership (ADR-0011).
pub fn copy_elements<'a>(
    elements: impl IntoIterator<Item = &'a Object>,
    page: ObjectId,
    f: impl Fn(&Object) -> Option<(Shape, Vec<(&'static str, Value)>)>,
) -> (Vec<(ObjectId, ObjectId)>, Vec<Change>) {
    let mut map = std::collections::HashMap::new();
    let mut copies = Vec::new();
    let mut groups = Vec::new();
    for o in elements {
        // Groups and blocks along are copied as they are (ADR-0011).
        if crate::groups::is_group(o) {
            let mut g = o.clone();
            g.id = ObjectId::new();
            crate::protection::strip_for_copy(&mut g);
            g.parent = Some(page);
            map.insert(o.id, g.id);
            groups.push(g);
            continue;
        }
        let Some((shape, props)) = f(o) else {
            continue;
        };
        let (id, Change::Insert(mut c)) = copy_element(o, page, shape) else {
            unreachable!("a copy is an insert")
        };
        for (k, v) in props {
            c.props.insert_raw(k, 0, v);
        }
        map.insert(o.id, id);
        copies.push(c);
    }
    for c in &mut copies {
        match crate::text::docked_to(c).map(|main| map.get(&main)) {
            None => {}
            Some(Some(main)) => {
                c.props
                    .insert_raw(crate::text::DOCKED_TO_KEY, 0, Value::Text(main.to_string()));
            }
            Some(None) => {
                for (k, _) in crate::text::undock() {
                    c.props.remove(k, 0);
                }
            }
        }
    }
    // Membership points at the copied group, or goes when the group stays behind.
    for c in copies.iter_mut().chain(&mut groups) {
        match crate::groups::group_of(c).map(|g| map.get(&g)) {
            None => {}
            Some(Some(g)) => {
                c.props
                    .insert_raw(crate::groups::GROUP_KEY, 0, Value::Text(g.to_string()));
            }
            Some(None) => {
                c.props.remove(crate::groups::GROUP_KEY, 0);
            }
        }
    }
    for c in copies.iter_mut().chain(&mut groups) {
        follow_copies(c, &map);
    }
    let source: std::collections::HashMap<ObjectId, ObjectId> =
        map.iter().map(|(old, new)| (*new, *old)).collect();
    let pairs = copies.iter().map(|c| (source[&c.id], c.id)).collect();
    let changes = groups
        .into_iter()
        .chain(copies)
        .map(Change::Insert)
        .collect();
    (pairs, changes)
}

/// The change that gives element `id` the geometry `shape`.
pub fn set_shape(id: ObjectId, shape: Shape) -> Change {
    Change::set(id, GEOMETRY_KEY, Value::Shape(shape))
}

/// The elements of a page in drawing order: by stacking order (GED-026, ADR-0011), then
/// creation order (object ids are time-ordered, ADR-0004), so later elements lie on top.
pub fn elements(doc: &Document, page: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.children(page).filter(|o| is_element(o)).collect();
    // ADR-0166: a harness 2D document's layers come first, then the stack within each.
    v.sort_by_key(|o| {
        (
            crate::harness_board_layers::rank(doc, o),
            stack_order(o),
            o.id,
        )
    });
    v
}

/// Where an element lies in the page's stack: higher on top (GED-026); 0 by default.
pub fn stack_order(o: &Object) -> i64 {
    o.get(STACK_KEY).and_then(Value::as_int).unwrap_or(0)
}

/// Where Arrange puts elements in the page's stack (GED-026, HLIB-058).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restack {
    /// To the top (Foreground).
    Front,
    /// One place up, past the next element above.
    Forward,
    /// One place down.
    Backward,
    /// To the bottom (Background).
    Back,
}

/// The changes moving elements `chosen` of `page` in its stack, keeping their order among
/// themselves (GED-026, HLIB-058). The page's elements are renumbered in the new order, so
/// one step up or down always passes exactly one other element.
pub fn restack(doc: &Document, page: ObjectId, chosen: &[ObjectId], how: Restack) -> Vec<Change> {
    let all = elements(doc, page);
    let (mine, others): (Vec<&Object>, Vec<&Object>) =
        all.iter().partition(|o| chosen.contains(&o.id));
    if mine.is_empty() {
        return Vec::new();
    }
    let order: Vec<&Object> = match how {
        Restack::Front => others.iter().chain(mine.iter()).copied().collect(),
        Restack::Back => mine.iter().chain(others.iter()).copied().collect(),
        Restack::Forward | Restack::Backward => {
            // Each chosen element trades places with its neighbour that is not chosen.
            let mut v: Vec<&Object> = all.clone();
            let n = v.len();
            let idx: Vec<usize> = if how == Restack::Forward {
                (0..n).rev().collect()
            } else {
                (0..n).collect()
            };
            for k in idx {
                if !chosen.contains(&v[k].id) {
                    continue;
                }
                let j = if how == Restack::Forward {
                    k + 1
                } else {
                    k.wrapping_sub(1)
                };
                // HDOC-044: an element passes only its own layer's elements.
                let same = |a: &Object, b: &Object| {
                    crate::harness_board_layers::rank(doc, a)
                        == crate::harness_board_layers::rank(doc, b)
                };
                if j < n && !chosen.contains(&v[j].id) && same(v[k], v[j]) {
                    v.swap(k, j);
                }
            }
            v
        }
    };
    restacked(&order)
}

/// The changes giving the elements of a page the stack `order` has them in, lowest first.
pub fn restacked(order: &[&Object]) -> Vec<Change> {
    order
        .iter()
        .enumerate()
        .filter(|(k, o)| stack_order(o) != *k as i64)
        .map(|(k, o)| Change::set(o.id, STACK_KEY, Value::Int(k as i64)))
        .collect()
}

/// The area the page's elements cover; `None` for an empty page.
pub fn extent(doc: &Document, page: ObjectId) -> Option<Rect> {
    elements(doc, page)
        .into_iter()
        .filter_map(shape_of)
        .map(Shape::bounds)
        .reduce(Rect::union)
}

/// The visible page area (GED-002): with a plot frame, the graphical elements inside it
/// (texts never count: they may overhang the frame edge); without one, every element.
pub fn visible_area(doc: &Document, page: ObjectId, frame: Option<Rect>) -> Option<Rect> {
    elements(doc, page)
        .into_iter()
        .filter(|o| frame.is_none() || o.class == class::GRAPHICAL_ELEMENT)
        .filter_map(shape_of)
        .map(Shape::bounds)
        .filter(|b| frame.is_none_or(|f| f.contains_rect(*b)))
        .reduce(Rect::union)
}

#[cfg(test)]
mod tests {
    #[test]
    fn elements_are_named_by_what_they_are() {
        // GED-002: a text's geometry is its insertion point, but it is a text.
        let (_, c) = crate::text::new_text(ObjectId::new(), seized_geom::pt(1.0, 1.0), []);
        let Change::Insert(t) = c else { panic!() };
        assert_eq!(kind_name(&t), "Text");
        let (_, c) = new_element(
            ObjectId::new(),
            Shape::rect(seized_geom::pt(0.0, 0.0), seized_geom::pt(1.0, 1.0)),
        );
        let Change::Insert(r) = c else { panic!() };
        assert_eq!(kind_name(&r), "Rectangle");
    }

    #[test]
    fn copies_of_docked_texts_follow_their_main_texts_copy() {
        // GED-031: copied with its main text, a docked text docks to the main text's copy;
        // copied alone, it is copied undocked.
        use crate::text;
        let page = ObjectId::new();
        let (_, Change::Insert(main)) = text::new_text(page, seized_geom::pt(0.0, 0.0), []) else {
            panic!()
        };
        let (_, Change::Insert(mut docked)) = text::new_text(page, seized_geom::pt(0.0, -5.0), [])
        else {
            panic!()
        };
        docked
            .props
            .insert_raw(text::DOCKED_TO_KEY, 0, Value::Text(main.id.to_string()));
        let same = |o: &Object| Some((shape_of(o)?.clone(), Vec::new()));
        let (pairs, changes) = copy_elements([&main, &docked], page, same);
        let Change::Insert(copy) = &changes[1] else {
            panic!()
        };
        assert_eq!(pairs[0].0, main.id);
        assert_eq!(
            text::docked_to(copy),
            Some(pairs[0].1),
            "docked to the copy"
        );
        let (_, changes) = copy_elements([&docked], page, same);
        let Change::Insert(alone) = &changes[0] else {
            panic!()
        };
        assert_eq!(text::docked_to(alone), None, "undocked");
    }

    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use seized_geom::pt;

    #[test]
    fn elements_live_under_their_page_in_creation_order() {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let page = Object::new(class::PAGE);
        let pid = page.id;
        s.commit_system("page", vec![Change::Insert(page)]).unwrap();
        let (a, ins_a) = new_element(
            pid,
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(10.0, 0.0),
            },
        );
        let (b, ins_b) = new_element(pid, Shape::rect(pt(5.0, 5.0), pt(20.0, 15.0)));
        s.commit("draw", vec![ins_a, ins_b]).unwrap();
        let ids: Vec<ObjectId> = elements(&s.doc, pid).iter().map(|o| o.id).collect();
        assert_eq!(ids, [a, b]);
        assert_eq!(
            extent(&s.doc, pid),
            Some(Rect::from_corners(pt(0.0, 0.0), pt(20.0, 15.0)))
        );
        // Moving is one property change, and undoable.
        s.commit(
            "move",
            vec![set_shape(
                a,
                Shape::Line {
                    a: pt(0.0, 50.0),
                    b: pt(10.0, 50.0),
                },
            )],
        )
        .unwrap();
        assert_eq!(extent(&s.doc, pid).unwrap().max.y, 50.0);
        s.undo().unwrap();
        assert_eq!(extent(&s.doc, pid).unwrap().max.y, 15.0);
    }

    #[test]
    fn the_visible_area_ignores_what_lies_outside_the_plot_frame() {
        // GED-002 acceptance (the zoom part; PDF output follows in T2.23).
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let page = Object::new(class::PAGE);
        let pid = page.id;
        let (_, inside) = new_element(pid, Shape::rect(pt(20.0, 20.0), pt(60.0, 40.0)));
        let (_, outside) = new_element(pid, Shape::rect(pt(500.0, 20.0), pt(520.0, 40.0)));
        s.commit_system("page", vec![Change::Insert(page), inside, outside])
            .unwrap();
        let frame = Rect::from_corners(pt(0.0, 0.0), pt(420.0, 297.0));
        assert_eq!(
            visible_area(&s.doc, pid, Some(frame)),
            Some(Rect::from_corners(pt(20.0, 20.0), pt(60.0, 40.0)))
        );
        assert_eq!(
            visible_area(&s.doc, pid, None).unwrap().max.x,
            520.0,
            "no frame"
        );
    }

    #[test]
    fn restacking_moves_the_chosen_and_keeps_their_order() {
        let mut doc = Document::new();
        let page = Object::new(class::PAGE);
        let pid = page.id;
        doc.insert(page);
        let mut ids = Vec::new();
        for k in 0..4 {
            let (id, c) = new_element(
                pid,
                Shape::Point {
                    at: seized_geom::pt(k as f64, 0.0),
                },
            );
            if let Change::Insert(o) = c {
                doc.insert(o);
            }
            ids.push(id);
        }
        let order =
            |doc: &Document| -> Vec<ObjectId> { elements(doc, pid).iter().map(|o| o.id).collect() };
        let apply = |doc: &mut Document, cs: Vec<Change>| {
            for c in cs {
                if let Change::SetProp {
                    id,
                    key,
                    value: Some(v),
                    ..
                } = c
                {
                    doc.get_mut(id).unwrap().props.insert_raw(&key, 0, v);
                }
            }
        };
        let cs = restack(&doc, pid, &[ids[0], ids[1]], Restack::Front);
        apply(&mut doc, cs);
        assert_eq!(order(&doc), [ids[2], ids[3], ids[0], ids[1]]);
        let cs = restack(&doc, pid, &[ids[2]], Restack::Forward);
        apply(&mut doc, cs);
        assert_eq!(order(&doc), [ids[3], ids[2], ids[0], ids[1]]);
        let cs = restack(&doc, pid, &[ids[1]], Restack::Backward);
        apply(&mut doc, cs);
        assert_eq!(order(&doc), [ids[3], ids[2], ids[1], ids[0]]);
        let cs = restack(&doc, pid, &[ids[0]], Restack::Back);
        apply(&mut doc, cs);
        assert_eq!(order(&doc), [ids[0], ids[3], ids[2], ids[1]]);
    }
}
