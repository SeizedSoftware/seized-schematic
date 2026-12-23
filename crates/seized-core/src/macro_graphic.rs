//! A macro's content as plain graphics (ADR-0256): for functional placing with a macro
//! graphic (GED-089) and for part placements drawn by their part's macro (GED-072). What
//! has logic in the macro (components, connection symbols) is only drawn here.

use seized_geom::{Rect, Shape, Transform, pt};

use crate::connection;
use crate::object::{Document, Object};
use crate::props::class;
use crate::symbol::{Label, Variant};
use crate::value::Value;

/// The graphics of a macro variant's `objects`, about its handle: graphical elements and
/// free texts as they are, components and connection symbols by their symbols in `doc`,
/// boxes by their outline, and the autoconnect lines between them. None when it draws
/// nothing (a 3D macro).
pub fn of(doc: &Document, objects: &[Object]) -> Option<Variant> {
    let mut out = Variant::default();
    for o in objects {
        if o.class == class::TEXT {
            out.labels.extend(label(o));
        } else if let Some((_, v)) = crate::component::placed_variant(doc, o) {
            out.shapes.extend(v.shapes);
            out.labels.extend(v.labels);
        } else if let Some(s) = crate::graphics::shape_of(o)
            && !matches!(s, Shape::Point { .. } | Shape::Dimension(_))
        {
            out.shapes.push(s.clone());
        }
    }
    let points: Vec<connection::PagePoint> = objects
        .iter()
        .flat_map(|o| connection::object_points(doc, o))
        .collect();
    let breaks: Vec<_> = objects
        .iter()
        .filter_map(crate::connection_symbol::break_point)
        .collect();
    for l in connection::autoconnect_lines(&points, &breaks) {
        let (a, b) = (points[l.a].at, points[l.b].at);
        if !a.approx_eq(b) {
            out.shapes.push(Shape::Line { a, b });
        }
    }
    (!out.shapes.is_empty()).then_some(out)
}

/// A free text as a fixed label; none for one showing a property, which has no owner here.
fn label(o: &Object) -> Option<Label> {
    if crate::text::Special::of(o).is_some() {
        return None;
    }
    let Shape::Point { at } = crate::graphics::shape_of(o)? else {
        return None;
    };
    let text = match o.get(crate::text::CONTENT_KEY)? {
        Value::Text(t) => t.clone(),
        Value::MlText(t) => t.0.values().next()?.clone(),
        _ => return None,
    };
    let number = |k: &str| match o.get(k) {
        Some(Value::Coord(v) | Value::Dec(v)) => Some(*v),
        _ => None,
    };
    Some(Label {
        text,
        at: *at,
        size: number(crate::text::SIZE_KEY).unwrap_or(2.5),
        align: o
            .get(crate::text::ALIGNMENT_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0),
    })
}

/// The space the shapes of `v` take.
pub fn bounds(v: &Variant) -> Option<Rect> {
    v.shapes.iter().map(Shape::bounds).reduce(|a, b| a.union(b))
}

/// `v` scaled by `k` about its origin, its texts with it.
pub fn scaled(v: &Variant, k: f64) -> Variant {
    let mut out = v.transformed(&Transform::scale(k, pt(0.0, 0.0)), (false, false));
    for l in &mut out.labels {
        l.size *= k;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_macro_becomes_shapes_and_labels() {
        let (_, line) = {
            let page = crate::object::ObjectId::new();
            crate::graphics::new_element(
                page,
                Shape::Line {
                    a: pt(0.0, 0.0),
                    b: pt(10.0, 4.0),
                },
            )
        };
        let page = crate::object::ObjectId::new();
        let (_, text) = crate::text::new_text(
            page,
            pt(1.0, 2.0),
            [
                (crate::text::CONTENT_KEY, Value::Text("M".into())),
                (crate::text::SIZE_KEY, Value::Coord(4.0)),
            ],
        );
        let objects: Vec<Object> = [line, text]
            .into_iter()
            .map(|c| match c {
                crate::command::Change::Insert(o) => o,
                _ => unreachable!(),
            })
            .collect();
        let doc = Document::new();
        let v = of(&doc, &objects).unwrap();
        assert_eq!(bounds(&v).unwrap().width(), 10.0);
        let half = scaled(&v, 0.5);
        assert_eq!(bounds(&half).unwrap().height(), 2.0);
        assert_eq!(
            (half.labels[0].size, half.labels[0].at),
            (2.0, pt(0.5, 1.0))
        );
        assert!(of(&doc, &[]).is_none());
    }
}
