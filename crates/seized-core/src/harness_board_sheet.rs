//! Drawing borders and drawing headers of the library on a nailboard or cable drawing
//! (T14.24; ADR-0285, spec HDOC-033, HPRJ-086).
//!
//! Each is an object under the drawing's document that names its library item, where it lies
//! and how large; Update draws it from the item's 2D window. A header's texts with a formula
//! are its fields: they show the General info, or a value of their own while unlocked. That
//! value is kept here, so the library item never changes.

use serde::{Deserialize, Serialize};

use seized_geom::{Rect, Transform, pt};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_nailboard as nb;
use crate::harness_window2d as w2;
use crate::object::{Document, Object, ObjectId};
use crate::value::{Lang, MlText, Value};

pub const CLASS: &str = "harness_board_sheet";
/// Its [`Lies`] as JSON; its library item is named by the keys placements use.
pub const SPEC_KEY: &str = "harness_board_sheet.spec";

/// Where a border or header lies, and its unlocked fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lies {
    /// Its lower left corner.
    pub at: (f64, f64),
    pub scale: f64,
    /// Unlocked fields: the text's id in the library item, and its own value.
    pub own: Vec<(String, String)>,
}

impl Default for Lies {
    fn default() -> Lies {
        Lies {
            at: (0.0, 0.0),
            scale: 1.0,
            own: Vec::new(),
        }
    }
}

impl Lies {
    pub fn of(o: &Object) -> Lies {
        serde_json::from_str(o.text(SPEC_KEY)).unwrap_or_default()
    }

    fn stored(&self) -> Value {
        Value::Text(serde_json::to_string(self).expect("it serializes"))
    }
}

/// A header's field: its text in the library item, what it shows, and whether it is locked
/// to that text's formula.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub id: String,
    pub value: String,
    pub locked: bool,
}

/// The borders and headers of `board`, in the order they were placed.
pub fn of_board(doc: &Document, board: ObjectId) -> Vec<&Object> {
    let mut all: Vec<&Object> = doc.children(board).filter(|o| o.class == CLASS).collect();
    all.sort_by_key(|o| o.id);
    all
}

fn part_of<'d>(doc: &'d Document, o: &Object) -> Option<&'d Object> {
    crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
}

/// Whether `o` is a border: it bounds the background (HDOC-033).
pub(crate) fn is_border(doc: &Document, o: &Object) -> bool {
    part_of(doc, o).and_then(crate::harness_library::item_type)
        == Some(crate::harness_library::ItemType::DrawingBorder)
}

fn window_of<'d>(doc: &'d Document, o: &Object) -> Option<&'d Object> {
    w2::default_window(doc, part_of(doc, o)?.id, w2::Use::Nailboard).map(|(w, _)| w)
}

fn bounds_in(doc: &Document, window: ObjectId) -> Option<Rect> {
    crate::graphics::elements(doc, window)
        .into_iter()
        .filter_map(crate::graphics::shape_of)
        .map(|s| s.bounds())
        .reduce(Rect::union)
}

/// What library item `part` covers with its lower left corner at `at`.
pub fn covers(doc: &Document, part: ObjectId, l: &Lies) -> Option<Rect> {
    let (w, _) = w2::default_window(doc, part, w2::Use::Nailboard)?;
    let r = bounds_in(doc, w.id)?;
    let size = (r.max - r.min) * l.scale;
    let at = pt(l.at.0, l.at.1);
    Some(Rect::from_corners(at, at + size))
}

/// The background of `board` (HDOC-033): what its borders cover together.
pub fn background(doc: &Document, board: ObjectId) -> Option<Rect> {
    of_board(doc, board)
        .into_iter()
        .filter(|o| is_border(doc, o))
        .filter_map(|o| covers(doc, part_of(doc, o)?.id, &Lies::of(o)))
        .reduce(Rect::union)
}

/// Place library item `part` (number, variant), stored in the project, on `board`; Update
/// draws it.
pub fn place(
    doc: &Document,
    board: &Object,
    part: (&str, &str),
    l: &Lies,
) -> Result<(ObjectId, Change), String> {
    let p = crate::part_reference::stored(doc, part.0, part.1)
        .ok_or("The project has no such library item")?;
    covers(doc, p.id, l).ok_or("The library item has no drawing in a 2D window")?;
    check(l)?;
    let c = insert(board.id, part, l);
    let Change::Insert(o) = &c else {
        unreachable!("it inserts");
    };
    Ok((o.id, c))
}

/// The item itself, whether or not the project has its part yet.
pub(crate) fn insert(board: ObjectId, part: (&str, &str), l: &Lies) -> Change {
    let mut o = Object::new(CLASS);
    o.parent = Some(board);
    for (k, v) in [
        (hd::PART_KEY, Value::Text(part.0.into())),
        (hd::VARIANT_KEY, Value::Text(part.1.into())),
        (SPEC_KEY, l.stored()),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    Change::Insert(o)
}

fn check(l: &Lies) -> Result<(), String> {
    if l.scale.is_finite() && l.scale > 0.0 {
        Ok(())
    } else {
        Err("The scale is a number above 0".into())
    }
}

/// Item `id` lying as `l` says.
pub fn set(id: ObjectId, l: &Lies) -> Result<Change, String> {
    check(l)?;
    Ok(Change::set(id, SPEC_KEY, l.stored()))
}

/// Item `o` moved or scaled by `t`; it stays level.
pub fn transform(o: &Object, t: &Transform) -> Result<Change, String> {
    if t.turns() {
        return Err("A drawing border or header stays level".into());
    }
    let mut l = Lies::of(o);
    let at = t.apply(pt(l.at.0, l.at.1));
    l.at = (at.x, at.y);
    l.scale *= t.scale_factor();
    set(o.id, &l)
}

/// The formula fields of header `o` of `board`, as they show.
pub fn fields(
    doc: &Document,
    board: &Object,
    o: &Object,
    format: &crate::value::DisplayFormat,
) -> Vec<Field> {
    let Some(w) = window_of(doc, o) else {
        return Vec::new();
    };
    let l = Lies::of(o);
    let env = env(doc, board, o, format);
    crate::graphics::elements(doc, w.id)
        .into_iter()
        .filter_map(|e| {
            let f = crate::formula::Formula::of(e)?;
            let id = e.id.to_string();
            let own = l.own.iter().find(|(k, _)| *k == id);
            Some(Field {
                value: own.map_or_else(
                    || {
                        crate::formula::show(
                            &f,
                            &crate::formula::Env {
                                object: Some(e),
                                ..env
                            },
                        )
                    },
                    |(_, v)| v.clone(),
                ),
                locked: own.is_none(),
                id,
            })
        })
        .collect()
}

/// Lock value (HDOC-033): field `field` of item `o` with a `value` of its own, or showing
/// the library's again (`None`).
pub fn set_field(o: &Object, field: &str, value: Option<&str>) -> Change {
    let mut l = Lies::of(o);
    l.own.retain(|(k, _)| k != field);
    if let Some(v) = value {
        l.own.push((field.to_string(), v.to_string()));
    }
    Change::set(o.id, SPEC_KEY, l.stored())
}

fn env<'a>(
    doc: &'a Document,
    board: &'a Object,
    o: &Object,
    format: &'a crate::value::DisplayFormat,
) -> crate::formula::Env<'a> {
    crate::formula::Env {
        doc,
        object: None,
        part: part_of(doc, o),
        document: Some(board),
        project: doc
            .of_class(crate::props::class::PROJECT)
            .find(|p| p.parent.is_none()),
        format,
    }
}

/// Item `o` of `board` drawn on `page`, tagged as derived from it. One whose library item is
/// gone draws nothing.
pub fn draw(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    o: &Object,
    format: &crate::value::DisplayFormat,
) -> Vec<Change> {
    let Some(w) = window_of(doc, o) else {
        return Vec::new();
    };
    let Some(r) = bounds_in(doc, w.id) else {
        return Vec::new();
    };
    let l = Lies::of(o);
    let t = Transform::translate(pt(l.at.0, l.at.1) - r.min)
        .then(Transform::scale(l.scale, pt(l.at.0, l.at.1)));
    let (cp, turn) = w2::connecting_point(w);
    let env = env(doc, board, o, format);
    let Ok(placed) = w2::place(doc, w.id, page, cp, turn, &env) else {
        return Vec::new();
    };
    let layers = crate::layers::Layers::of(doc);
    // The copies come in the order of the window's elements that have a shape.
    let from = crate::graphics::elements(doc, w.id)
        .into_iter()
        .filter(|e| crate::graphics::shape_of(e).is_some());
    placed
        .into_iter()
        .zip(from)
        .filter_map(|(c, e)| {
            let Change::Insert(mut n) = c else {
                return None;
            };
            for (k, v) in crate::text::transform_props(&n, layers.of_element(&n), &t) {
                n.props.insert_raw(k, 0, v);
            }
            let shape = crate::graphics::shape_of(&n)?.transform(&t);
            n.props
                .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(shape));
            let id = e.id.to_string();
            if let Some((_, v)) = l.own.iter().find(|(k, _)| *k == id) {
                n.props.insert_raw(
                    crate::text::CONTENT_KEY,
                    0,
                    Value::MlText(MlText::single(Lang::new("en"), v.clone())),
                );
            }
            // It shows what Update worked out; the formula stays the library's.
            n.props.remove(crate::formula::FORMULA_KEY, 0);
            n.props
                .insert_raw(nb::OF_KEY, 0, Value::Text(o.id.to_string()));
            Some(Change::Insert(n))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::formula::{Formula, Scope, Step};
    use crate::graphics::new_element;
    use crate::harness_board_tables::tests::{board, update};
    use crate::harness_library::{ItemType, TYPE_KEY};
    use seized_geom::Shape;

    /// Library item `number` of type `t` in the project's parts: a rectangle of `w` by `h`
    /// with a field showing the drawing's revision. The field's text is returned.
    pub(crate) fn item(
        doc: &mut Document,
        number: &str,
        t: ItemType,
        (w, h): (f64, f64),
    ) -> ObjectId {
        let mut library = Document::new();
        let mut db = Object::new(crate::parts::DATABASE_CLASS);
        db.parent = None;
        let root = db.id;
        library.insert(db);
        let mut p = Object::new(crate::parts::CLASS);
        p.parent = Some(root);
        for (k, v) in [(crate::parts::NUMBER_KEY, number), (TYPE_KEY, t.key())] {
            p.props.insert_raw(k, 0, Value::Text(v.into()));
        }
        let part = p.id;
        library.insert(p);
        let (win, c) = w2::add_window(&library, part);
        apply_raw(&mut library, vec![c]);
        let (_, c) = new_element(win, Shape::rect(pt(5.0, 5.0), pt(5.0 + w, 5.0 + h)));
        apply_raw(&mut library, vec![c]);
        let mut text = Object::new(crate::props::class::TEXT);
        text.parent = Some(win);
        let f = Formula {
            steps: vec![Step::Property {
                scope: Scope::Document,
                key: hd::REVISION_KEY.into(),
                name: "Revision".into(),
                ty: crate::formula::Type::Text,
            }],
        };
        for (k, v) in [
            (
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Point { at: pt(7.0, 7.0) }),
            ),
            (crate::formula::FORMULA_KEY, f.to_value()),
        ] {
            text.props.insert_raw(k, 0, v);
        }
        library.insert(text);
        let cs =
            crate::part_reference::store_parts(doc, &library, &[(number.into(), String::new())])
                .unwrap();
        apply_raw(doc, cs);
        let part = crate::part_reference::stored(doc, number, "").unwrap().id;
        let win = w2::windows(doc, part)[0].id;
        crate::graphics::elements(doc, win)
            .into_iter()
            .find(|e| e.class == crate::props::class::TEXT)
            .unwrap()
            .id
    }

    fn format() -> crate::value::DisplayFormat {
        let s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        crate::value::DisplayFormat::from_settings(&s, Lang::new("en"))
    }

    #[test]
    fn an_unlocked_field_of_a_library_header_leaves_the_library_alone() {
        // HDOC-033 AC.
        let (mut doc, n, page, _) = board();
        apply_raw(&mut doc, hd::set_info(n, hd::REVISION_KEY, "B", 1));
        let text = item(&mut doc, "HEAD", ItemType::DrawingHeader, (180.0, 40.0));
        let l = Lies {
            at: (100.0, 20.0),
            ..Lies::default()
        };
        let (id, c) = place(&doc, doc.get(n).unwrap(), ("HEAD", ""), &l).unwrap();
        apply_raw(&mut doc, vec![c]);
        update(&mut doc, n);
        let shown = |doc: &Document| {
            let mine: Vec<&Object> = crate::graphics::elements(doc, page)
                .into_iter()
                .filter(|e| crate::harness_board::source_of(e) == Some(id))
                .collect();
            let t = mine
                .iter()
                .find(|e| e.class == crate::props::class::TEXT)
                .unwrap();
            let at = mine
                .iter()
                .filter_map(|e| crate::graphics::shape_of(e))
                .map(|s| s.bounds())
                .reduce(Rect::union)
                .unwrap();
            (t.text(crate::text::CONTENT_KEY).to_string(), at)
        };
        let content = |doc: &Document| {
            let f = fields(doc, doc.get(n).unwrap(), doc.get(id).unwrap(), &format());
            (f[0].value.clone(), f[0].locked)
        };
        assert_eq!(content(&doc), ("B".into(), true));
        assert_eq!(
            shown(&doc).1,
            Rect::from_corners(pt(100.0, 20.0), pt(280.0, 60.0))
        );
        let before = doc.get(text).unwrap().clone();
        let c = set_field(doc.get(id).unwrap(), &text.to_string(), Some("Own"));
        apply_raw(&mut doc, vec![c]);
        update(&mut doc, n);
        assert_eq!(content(&doc), ("Own".into(), false));
        assert_eq!(
            doc.get(text),
            Some(&before),
            "the library item is unchanged"
        );
        let c = set_field(doc.get(id).unwrap(), &text.to_string(), None);
        apply_raw(&mut doc, vec![c]);
        assert_eq!(content(&doc), ("B".into(), true));
        assert_eq!(background(&doc, n), None, "a header is no background");
    }

    #[test]
    fn a_border_scales_and_is_the_background() {
        // HDOC-033, HDOC-048.
        let (mut doc, n, _, _) = board();
        item(&mut doc, "A4", ItemType::DrawingBorder, (297.0, 210.0));
        let (id, c) = place(&doc, doc.get(n).unwrap(), ("A4", ""), &Lies::default()).unwrap();
        apply_raw(&mut doc, vec![c]);
        let c = transform(doc.get(id).unwrap(), &Transform::scale(2.0, pt(0.0, 0.0))).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            background(&doc, n),
            Some(Rect::from_corners(pt(0.0, 0.0), pt(594.0, 420.0)))
        );
        let turned = Transform::rotate(90.0, pt(0.0, 0.0));
        assert!(transform(doc.get(id).unwrap(), &turned).is_err());
        assert!(place(&doc, doc.get(n).unwrap(), ("A5", ""), &Lies::default()).is_err());
    }
}
