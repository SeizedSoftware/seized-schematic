//! Layers and the environment of harness 2D documents (T10.62, ADR-0166; spec HDOC-006,
//! HDOC-010, HDOC-044): the document's own layers with Visible, Selectable, order, default
//! and type associations; new elements put on their type's layer in the commit's derived
//! stage; Sort; and the environment's grid settings.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// A 2D document's layer.
pub const CLASS: &str = "harness_board_layer";
/// An element's board layer (its id).
pub const ELEMENT_KEY: &str = "harness_board.layer";
/// A layer's place: higher overlaps lower.
pub const ORDER_KEY: &str = "harness_board_layer.order";
pub const VISIBLE_KEY: &str = "harness_board_layer.visible";
pub const SELECTABLE_KEY: &str = "harness_board_layer.selectable";
pub const DEFAULT_KEY: &str = "harness_board_layer.default";
/// The element types associated with the layer, space-separated [`ElementType::key`]s.
pub const TYPES_KEY: &str = "harness_board_layer.types";

/// HDOC-010: the global grid shown; the local rotation grid's step (degrees); the local gap
/// grid's distance (mm) and segmentation.
pub const GLOBAL_GRID_KEY: &str = "harness_board.global_grid";
/// Whether the mouse is drawn to the global grid; unset, as long as it is shown.
pub const GLOBAL_SNAP_KEY: &str = "harness_board.global_snap";
pub const ROTATION_STEP_KEY: &str = "harness_board.rotation_step";
/// How Move segment uses the rotation grid: a [`crate::harness_board_segments::GridMode`]'s
/// label.
pub const ROTATION_MODE_KEY: &str = "harness_board.rotation_mode";
pub const GAP_DISTANCE_KEY: &str = "harness_board.gap_distance";
pub const GAP_SEGMENTS_KEY: &str = "harness_board.gap_segments";
/// Instead of the distance: percent of the shrunk segment's length; and the angle between the
/// grid's rays (HDOC-072).
pub const GAP_PERCENT_KEY: &str = "harness_board.gap_percent";
pub const GAP_ANGLE_KEY: &str = "harness_board.gap_angle";
pub const ROTATION_STEP: f64 = 15.0;
pub const GAP_DISTANCE: f64 = 20.0;
pub const GAP_SEGMENTS: i64 = 1;

/// What an element is, for the type associations (HDOC-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElementType {
    Shape,
    Text,
    Dimension,
    Image,
    /// A connectable object's symbol, derived from a placement.
    Symbol,
}

impl ElementType {
    pub const ALL: [ElementType; 5] = [
        ElementType::Shape,
        ElementType::Text,
        ElementType::Dimension,
        ElementType::Image,
        ElementType::Symbol,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ElementType::Shape => "shape",
            ElementType::Text => "text",
            ElementType::Dimension => "dimension",
            ElementType::Image => "image",
            ElementType::Symbol => "symbol",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ElementType::Shape => "Drawn shapes",
            ElementType::Text => "Texts",
            ElementType::Dimension => "Dimensions",
            ElementType::Image => "Images",
            ElementType::Symbol => "Connectable object symbols",
        }
    }

    fn of_key(k: &str) -> Option<ElementType> {
        ElementType::ALL.into_iter().find(|t| t.key() == k)
    }
}

/// Element `e`'s type.
pub fn element_type(doc: &Document, e: &Object) -> ElementType {
    match e.class.as_str() {
        class::DIMENSION => ElementType::Dimension,
        class::TEXT => ElementType::Text,
        class::IMAGE => ElementType::Image,
        _ if crate::harness_board::source_of(e)
            .and_then(|s| doc.get(s))
            .is_some_and(|s| s.class == hd::PLACEMENT_CLASS) =>
        {
            ElementType::Symbol
        }
        _ => ElementType::Shape,
    }
}

fn flag(o: &Object, key: &str) -> bool {
    o.get(key).and_then(Value::as_bool).unwrap_or(true)
}

pub fn visible(l: &Object) -> bool {
    flag(l, VISIBLE_KEY)
}

pub fn selectable(l: &Object) -> bool {
    flag(l, SELECTABLE_KEY)
}

pub fn is_default(l: &Object) -> bool {
    l.get(DEFAULT_KEY).and_then(Value::as_bool) == Some(true)
}

pub fn order(l: &Object) -> i64 {
    l.get(ORDER_KEY).and_then(Value::as_int).unwrap_or(0)
}

/// Layer `l`'s associated types.
pub fn types(l: &Object) -> Vec<ElementType> {
    l.text(TYPES_KEY)
        .split_whitespace()
        .filter_map(ElementType::of_key)
        .collect()
}

/// The layers of 2D document `board`, lowest first.
pub fn layers(doc: &Document, board: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.children(board).filter(|o| o.class == CLASS).collect();
    v.sort_by_key(|l| (order(l), l.id));
    v
}

/// Element `e`'s board layer.
pub fn layer_of<'d>(doc: &'d Document, e: &Object) -> Option<&'d Object> {
    ObjectId::parse(e.text(ELEMENT_KEY))
        .and_then(|l| doc.get(l))
        .filter(|l| l.class == CLASS)
}

/// Element `e`'s rank in the drawing order: its board layer's order, 0 without one.
pub fn rank(doc: &Document, e: &Object) -> i64 {
    layer_of(doc, e).map_or(0, order)
}

/// Whether element `e` is shown and within reach by its board layer.
pub fn shown(doc: &Document, e: &Object) -> bool {
    layer_of(doc, e).is_none_or(visible)
}

pub fn reachable(doc: &Document, e: &Object) -> bool {
    layer_of(doc, e).is_none_or(selectable) && !crate::harness_board_print::passed_over(doc, e)
}

/// The layer an element of type `t` goes on in `board`: the one associated with `t`, else
/// the default.
pub fn layer_for(doc: &Document, board: ObjectId, t: ElementType) -> Option<ObjectId> {
    let ls = layers(doc, board);
    ls.iter()
        .find(|l| types(l).contains(&t))
        .or_else(|| ls.iter().find(|l| is_default(l)))
        .map(|l| l.id)
}

/// A new layer `name` on top of `board`'s, the default when it is the first.
pub fn add(doc: &Document, board: ObjectId, name: &str) -> Result<(ObjectId, Change), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A layer needs a name".into());
    }
    let ls = layers(doc, board);
    if ls.iter().any(|l| l.text(hd::NAME_KEY) == name) {
        return Err(format!("There is a layer {name} already"));
    }
    let mut l = Object::new(CLASS);
    l.parent = Some(board);
    l.props
        .insert_raw(hd::NAME_KEY, 0, Value::Text(name.into()));
    l.props.insert_raw(
        ORDER_KEY,
        0,
        Value::Int(ls.last().map_or(0, |l| order(l) + 1)),
    );
    if ls.is_empty() {
        l.props.insert_raw(DEFAULT_KEY, 0, Value::Bool(true));
    }
    Ok((l.id, Change::Insert(l)))
}

/// Remove layer `l` (HDOC-006): its elements go to the default layer; the default layer
/// stays.
pub fn remove(doc: &Document, board: ObjectId, l: ObjectId) -> Result<Vec<Change>, String> {
    let layer = doc.get(l).ok_or("The layer is gone")?;
    if is_default(layer) {
        return Err("The default layer cannot be removed".into());
    }
    let to = layers(doc, board)
        .into_iter()
        .find(|x| is_default(x))
        .map(|x| x.id);
    let mut out: Vec<Change> = elements_of(doc, board)
        .into_iter()
        .filter(|e| ObjectId::parse(e.text(ELEMENT_KEY)) == Some(l))
        .map(|e| match to {
            Some(d) => Change::set(e.id, ELEMENT_KEY, Value::Text(d.to_string())),
            None => Change::SetProp {
                id: e.id,
                key: ELEMENT_KEY.into(),
                slot: 0,
                value: None,
            },
        })
        .collect();
    out.push(Change::Remove(l));
    Ok(out)
}

/// Set as default (HDOC-006).
pub fn set_default(doc: &Document, board: ObjectId, l: ObjectId) -> Vec<Change> {
    layers(doc, board)
        .into_iter()
        .filter(|x| is_default(x) != (x.id == l))
        .map(|x| Change::set(x.id, DEFAULT_KEY, Value::Bool(x.id == l)))
        .collect()
}

/// Layer `l`'s type associations become `ts`; a type belongs to one layer, so the others
/// give up the ones `l` takes.
pub fn set_types(doc: &Document, board: ObjectId, l: ObjectId, ts: &[ElementType]) -> Vec<Change> {
    let text = |v: &[ElementType]| v.iter().map(|t| t.key()).collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    for x in layers(doc, board) {
        let want: Vec<ElementType> = if x.id == l {
            ts.to_vec()
        } else {
            types(x).into_iter().filter(|t| !ts.contains(t)).collect()
        };
        if want != types(x) {
            out.push(Change::set(x.id, TYPES_KEY, Value::Text(text(&want))));
        }
    }
    out
}

/// Move layer `l` one level forward (up) or backward (HDOC-006): it trades places with its
/// neighbour.
pub fn shift(doc: &Document, board: ObjectId, l: ObjectId, up: bool) -> Vec<Change> {
    let ls = layers(doc, board);
    let Some(k) = ls.iter().position(|x| x.id == l) else {
        return Vec::new();
    };
    let j = if up { k + 1 } else { k.wrapping_sub(1) };
    if j >= ls.len() {
        return Vec::new();
    }
    let mut v = ls;
    v.swap(k, j);
    v.iter()
        .enumerate()
        .filter(|(n, x)| order(x) != *n as i64)
        .map(|(n, x)| Change::set(x.id, ORDER_KEY, Value::Int(n as i64)))
        .collect()
}

/// The elements of `board`'s page.
fn elements_of(doc: &Document, board: ObjectId) -> Vec<&Object> {
    doc.get(board)
        .and_then(|b| ObjectId::parse(b.text(crate::harness_nailboard::PAGE_KEY)))
        .map(|p| crate::graphics::elements(doc, p))
        .unwrap_or_default()
}

/// Sort (HDOC-006): every element of `board`'s page on its type's layer, manual
/// assignments overwritten.
pub fn sort(doc: &Document, board: ObjectId) -> Vec<Change> {
    elements_of(doc, board)
        .into_iter()
        .filter_map(|e| {
            let l = layer_for(doc, board, element_type(doc, e))?;
            (ObjectId::parse(e.text(ELEMENT_KEY)) != Some(l))
                .then(|| Change::set(e.id, ELEMENT_KEY, Value::Text(l.to_string())))
        })
        .collect()
}

/// The derived elements of `page` the user put on another layer than their type's, by slot
/// (HDOC-006: a manual assignment, which Update keeps).
pub(crate) fn assigned(
    doc: &Document,
    board: ObjectId,
    page: ObjectId,
) -> std::collections::BTreeMap<crate::harness_display::Slot, ObjectId> {
    let elements = crate::graphics::elements(doc, page);
    let usual: Vec<(ElementType, Option<ObjectId>)> = ElementType::ALL
        .into_iter()
        .map(|t| (t, layer_for(doc, board, t)))
        .collect();
    crate::harness_display::slots(elements.into_iter())
        .into_iter()
        .filter_map(|(id, slot)| {
            let e = doc.get(id)?;
            let l = layer_of(doc, e)?.id;
            let t = element_type(doc, e);
            (!usual.contains(&(t, Some(l)))).then_some((slot, l))
        })
        .collect()
}

/// The commit's derived stage (ADR-0166): elements just inserted on a 2D document's page
/// without a board layer go on their type's.
pub fn assign_new(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let mut boards: std::collections::BTreeMap<ObjectId, Option<ObjectId>> = Default::default();
    applied
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) => doc.get(o.id),
            _ => None,
        })
        .filter(|e| crate::graphics::is_element(e) && e.text(ELEMENT_KEY).is_empty())
        .filter_map(|e| {
            let page = e.parent?;
            let board = *boards
                .entry(page)
                .or_insert_with(|| crate::harness_board::document_of_page(doc, page).map(|b| b.id));
            let l = layer_for(doc, board?, element_type(doc, e))?;
            Some(Change::set(e.id, ELEMENT_KEY, Value::Text(l.to_string())))
        })
        .collect()
}

/// An environment value of `board` (HDOC-010), its default when unset.
pub fn environment(board: &Object, key: &str) -> f64 {
    match (board.get(key), key) {
        (Some(Value::Dec(x)), _) => *x,
        (Some(Value::Int(n)), _) => *n as f64,
        (_, ROTATION_STEP_KEY) => ROTATION_STEP,
        (_, GAP_DISTANCE_KEY) => GAP_DISTANCE,
        (_, GAP_SEGMENTS_KEY) => GAP_SEGMENTS as f64,
        _ => 0.0,
    }
}

/// The gap grid's step (mm) along a segment `length` long (HDOC-010, HDOC-072).
pub fn gap_step(board: &Object, length: f64) -> f64 {
    let percent = environment(board, GAP_PERCENT_KEY);
    let distance = if percent > 0.0 {
        length * percent / 100.0
    } else {
        environment(board, GAP_DISTANCE_KEY)
    };
    distance / environment(board, GAP_SEGMENTS_KEY).max(1.0)
}

/// Whether 2D document `board` shows its global grid (HDOC-010): not until it is switched on.
pub fn global_grid(board: &Object) -> bool {
    board.get(GLOBAL_GRID_KEY).and_then(Value::as_bool) == Some(true)
}

/// Whether the mouse is drawn to the global grid of `board`: as long as it is shown, unless
/// the drawing says otherwise (HPRJ-004: an invisible grid that snaps, a free one that does
/// not).
pub fn global_snap(board: &Object) -> bool {
    board
        .get(GLOBAL_SNAP_KEY)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| global_grid(board))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_project::{self as hpj, DocKind};
    use crate::props::PropertyRegistry;
    use seized_geom::{Dim, DimKind, Point, Shape};

    /// A nailboard with its page, in a session.
    fn session() -> (Session, ObjectId, ObjectId) {
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        let mut board = Object::new(hpj::DOCUMENT_CLASS);
        board.props.insert_raw(
            hpj::KIND_KEY,
            0,
            Value::Text(DocKind::Nailboard.key().into()),
        );
        board.props.insert_raw(
            crate::harness_nailboard::PAGE_KEY,
            0,
            Value::Text(page.id.0.to_string()),
        );
        let ids = (board.id, page.id);
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "p",
            vec![
                Change::Insert(root),
                Change::Insert(page),
                Change::Insert(board),
            ],
        )
        .unwrap();
        (s, ids.0, ids.1)
    }

    fn line(page: ObjectId, y: f64) -> (ObjectId, Change) {
        crate::graphics::new_element(
            page,
            Shape::Line {
                a: Point::new(0.0, y),
                b: Point::new(10.0, y),
            },
        )
    }

    #[test]
    fn a_dimension_lands_on_its_associated_layer_and_sort_overrides_manual_assignments() {
        // T10.62 AC: with "dimension" associated with layer B a placed dimension lands on B,
        // and Sort overrides manual assignments.
        let (mut s, board, page) = session();
        let (a, c) = add(&s.doc, board, "A").unwrap();
        s.commit("layer", vec![c]).unwrap();
        let (b, c) = add(&s.doc, board, "B").unwrap();
        s.commit("layer", vec![c]).unwrap();
        assert!(is_default(s.doc.get(a).unwrap()));
        let cs = set_types(&s.doc, board, b, &[ElementType::Dimension]);
        s.commit("types", cs).unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let dim = Dim {
            kind: DimKind::Aligned,
            chain: Default::default(),
            points: vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
            angle: 0.0,
            offset: 8.0,
            radius: 0.0,
            value_at: None,
        };
        let (d, c) = crate::dimension::new_dimension(page, dim, &settings);
        let (l, c2) = line(page, 0.0);
        s.commit("place", vec![c, c2]).unwrap();
        let on = |s: &Session, e: ObjectId| layer_of(&s.doc, s.doc.get(e).unwrap()).map(|l| l.id);
        assert_eq!(on(&s, d), Some(b));
        assert_eq!(on(&s, l), Some(a));
        // A manual assignment, then Sort.
        s.commit(
            "manual",
            vec![Change::set(l, ELEMENT_KEY, Value::Text(b.to_string()))],
        )
        .unwrap();
        assert_eq!(on(&s, l), Some(b));
        let cs = sort(&s.doc, board);
        s.commit("sort", cs).unwrap();
        assert_eq!(on(&s, l), Some(a));
        // B is above A: the line on A is drawn first.
        let order: Vec<ObjectId> = crate::graphics::elements(&s.doc, page)
            .iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(order, [l, d]);
        // Hidden and unselectable layers; a removed layer's elements go to the default.
        s.commit(
            "hide",
            vec![Change::set(b, VISIBLE_KEY, Value::Bool(false))],
        )
        .unwrap();
        assert!(!shown(&s.doc, s.doc.get(d).unwrap()));
        assert!(remove(&s.doc, board, a).is_err());
        let cs = remove(&s.doc, board, b).unwrap();
        s.commit("remove", cs).unwrap();
        assert_eq!(on(&s, d), Some(a));
    }

    #[test]
    fn an_element_sent_back_stays_within_its_layer() {
        // T10.62 AC: an object sent to back is covered (by a former lower object), within its
        // own layer.
        let (mut s, board, page) = session();
        let (_, c) = add(&s.doc, board, "A").unwrap();
        s.commit("layer", vec![c]).unwrap();
        let (b, c) = add(&s.doc, board, "B").unwrap();
        s.commit("layer", vec![c]).unwrap();
        let (x, c) = line(page, 0.0);
        let (y, c2) = line(page, 1.0);
        let (z, c3) = line(page, 2.0);
        s.commit("lines", vec![c, c2, c3]).unwrap();
        s.commit(
            "z on B",
            vec![Change::set(z, ELEMENT_KEY, Value::Text(b.to_string()))],
        )
        .unwrap();
        let ids = |s: &Session| -> Vec<ObjectId> {
            crate::graphics::elements(&s.doc, page)
                .iter()
                .map(|e| e.id)
                .collect()
        };
        let before = ids(&s);
        assert_eq!(before.last(), Some(&z));
        // y sent to back: below x now, still under z's layer.
        let cs = crate::graphics::restack(&s.doc, page, &[y], crate::graphics::Restack::Back);
        s.commit("back", cs).unwrap();
        assert_eq!(ids(&s), [y, x, z]);
        // x forward cannot pass z, which is on the layer above.
        let cs = crate::graphics::restack(&s.doc, page, &[x], crate::graphics::Restack::Forward);
        s.commit("forward", cs).unwrap();
        assert_eq!(ids(&s), [y, x, z]);
        // Layer B moved below A: z goes to the bottom.
        let cs = shift(&s.doc, board, b, false);
        s.commit("shift", cs).unwrap();
        assert_eq!(ids(&s)[0], z);
    }
}
