//! The place of a free symbol, an imported drawing, on a nailboard or cable drawing (spec
//! HDOC-036): turned about the three axes, scaled, and how high it lies above the page.
//!
//! The page shows a symbol turned out of it as seen from above, foreshortened, and that
//! cannot be taken back from what is drawn. So its elements keep how they were before
//! ([`LOOK_KEY`]) and how they were then drawn. All that happened to the symbol since (moved,
//! turned, mirrored or scaled by any command of the page) is the map from how it was drawn to
//! how it is now, so no command has to know of this.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::format::Choice;
use crate::graphics;
use crate::groups;
use crate::object::{Document, Object, ObjectId};
use crate::text;
use crate::value::Value;
use seized_geom::{Point, Rect, Shape, Transform};

/// The symbol's turn about the page's X and Y axes, in degrees.
pub const TURN_X_KEY: &str = "harness_free_symbol.turn_x";
pub const TURN_Y_KEY: &str = "harness_free_symbol.turn_y";
/// Its height above the page (mm): higher symbols are drawn over lower ones.
pub const HEIGHT_KEY: &str = "harness_free_symbol.height";
/// An element of a symbol before the symbol was turned out of the page, and as drawn by that
/// ([`Looks`] as JSON).
pub const LOOK_KEY: &str = "harness_free_symbol.look";

/// What a map of the plane changes of an element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Look {
    shape: Shape,
    /// Size, angle and alignment of a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<(f64, f64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Looks {
    flat: Look,
    drawn: Look,
}

/// How a symbol is turned (degrees, about X, Y and Z) and scaled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub turn: [f64; 3],
    pub scale: f64,
}

impl Pose {
    const FLAT: Pose = Pose {
        turn: [0.0; 3],
        scale: 1.0,
    };
}

impl Look {
    fn of(doc: &Document, o: &Object) -> Option<Look> {
        let shape = graphics::shape_of(o)?.clone();
        let layers = crate::layers::Layers::of(doc);
        let look = text::TextLook::of(o, layers.of_element(o), &crate::value::Lang::new(""));
        Some(Look {
            shape,
            text: look.map(|t| (t.size, t.angle, t.alignment.code())),
        })
    }

    /// The look under `t`, which may stretch.
    fn mapped(&self, t: &Transform) -> Look {
        Look {
            shape: self.shape.mapped(t),
            text: self.text.map(|(size, angle, alignment)| {
                let up = Point::ORIGIN.polar(1.0, angle + 90.0);
                // A text seen edge-on keeps a size, however small: none would be the layer's.
                let k = t.apply_vector(up).length().max(0.01);
                (size * k, t.angle_of(angle), alignment)
            }),
        }
    }

    /// Points that go where the shape goes, for a map that mirrors in the order the shape
    /// has them afterwards.
    fn points(&self, mirrored: bool) -> Vec<Point> {
        match &self.shape {
            Shape::Point { at } => vec![*at],
            Shape::Line { a, b } => vec![*a, *b],
            Shape::Polyline { points, .. } => points.clone(),
            Shape::Spline { start, c1, c2, end } => vec![*start, *c1, *c2, *end],
            Shape::Circle { center, .. } => vec![*center],
            Shape::Ellipse {
                center, rx, angle, ..
            } => vec![*center, center.polar(*rx, *angle)],
            s => {
                let mut v = s.vertices();
                if mirrored {
                    v.reverse();
                }
                v
            }
        }
    }
}

/// Free symbol `id`'s elements that have a look, in drawing order.
fn elements(doc: &Document, id: ObjectId) -> Vec<&Object> {
    groups::members(doc, id)
        .into_iter()
        .filter_map(|m| doc.get(m))
        .filter(|o| graphics::shape_of(o).is_some())
        .collect()
}

fn bounds<'a>(looks: impl Iterator<Item = &'a Look>) -> Option<Rect> {
    looks.map(|l| l.shape.bounds()).reduce(Rect::union)
}

/// The even map taking `from` to `to`, if there is one.
fn even_map(from: &[Point], to: &[Point], mirrored: bool) -> Option<Transform> {
    if from.is_empty() || from.len() != to.len() {
        return None;
    }
    let middle = |v: &[Point]| {
        let sum = v.iter().fold(Point::ORIGIN, |s, p| s + *p);
        Point::new(sum.x / v.len() as f64, sum.y / v.len() as f64)
    };
    let (mf, mt) = (middle(from), middle(to));
    let (mut re, mut im, mut size) = (0.0, 0.0, 0.0);
    for (f, t) in from.iter().zip(to) {
        let (mut f, t) = (*f - mf, *t - mt);
        if mirrored {
            f.y = -f.y;
        }
        re += f.x * t.x + f.y * t.y;
        im += f.x * t.y - f.y * t.x;
        size += f.x * f.x + f.y * f.y;
    }
    if size < 1e-12 {
        return None;
    }
    let (a, b) = (re / size, im / size);
    if a.hypot(b) < 1e-9 {
        return None;
    }
    let m = if mirrored {
        [[a, b], [b, -a]]
    } else {
        [[a, -b], [b, a]]
    };
    let t = Transform::translate(Point::ORIGIN - mf)
        .then(Transform::of_parts(m, Point::ORIGIN))
        .then(Transform::translate(mt));
    let fits = |(f, w): (&Point, &Point)| t.apply(*f).distance(*w) < 1e-3;
    from.iter().zip(to).all(fits).then_some(t)
}

/// What a symbol is made of: its elements with how they were before it was turned, and what
/// happened to it since it was drawn like that.
struct Symbol<'a> {
    elements: Vec<(&'a Object, Look)>,
    pose: Pose,
    since: Transform,
}

impl<'a> Symbol<'a> {
    fn of(doc: &'a Document, id: ObjectId) -> Option<Symbol<'a>> {
        let block = doc.get(id)?;
        let now: Vec<(&Object, Look)> = elements(doc, id)
            .into_iter()
            .filter_map(|o| Some((o, Look::of(doc, o)?)))
            .collect();
        let stored: Option<Vec<Looks>> = now
            .iter()
            .map(|(o, _)| serde_json::from_str(o.get(LOOK_KEY)?.as_text()?).ok())
            .collect();
        let since = stored.as_ref().and_then(|s| {
            [false, true].into_iter().find_map(|mirrored| {
                let from: Vec<Point> = s.iter().flat_map(|l| l.drawn.points(false)).collect();
                let to: Vec<Point> = now.iter().flat_map(|(_, l)| l.points(mirrored)).collect();
                even_map(&from, &to, mirrored)
            })
        });
        Some(match (stored, since) {
            (Some(stored), Some(since)) => {
                let turn = |key| block.get(key).and_then(Value::as_dec).unwrap_or(0.0);
                Symbol {
                    pose: Pose {
                        turn: [turn(TURN_X_KEY), turn(TURN_Y_KEY), since.angle_of(0.0)],
                        scale: since.scale_factor(),
                    },
                    elements: now
                        .into_iter()
                        .zip(stored)
                        .map(|((o, _), l)| (o, l.flat))
                        .collect(),
                    since,
                }
            }
            // Never turned, or changed in itself since: what is drawn now is its form.
            _ => Symbol {
                elements: now,
                pose: Pose::FLAT,
                since: Transform::IDENTITY,
            },
        })
    }
}

/// How free symbol `id` is turned and scaled.
pub fn pose(doc: &Document, id: ObjectId) -> Pose {
    Symbol::of(doc, id).map_or(Pose::FLAT, |s| s.pose)
}

/// The height of free symbol `id` above the page (mm).
pub fn height(doc: &Document, id: ObjectId) -> f64 {
    doc.get(id)
        .and_then(|o| o.get(HEIGHT_KEY))
        .and_then(Value::as_dec)
        .unwrap_or(0.0)
}

/// The changes turning and scaling free symbol `id` about its middle to `to`.
pub fn set_pose(doc: &Document, id: ObjectId, to: Pose) -> Result<Vec<Change>, String> {
    if !(to.scale.is_finite() && to.scale > 0.0) {
        return Err("The scale must be greater than 0".into());
    }
    let s = Symbol::of(doc, id).ok_or("The symbol is gone")?;
    let around = bounds(s.elements.iter().map(|(_, l)| l)).ok_or("The symbol is empty")?;
    let middle = around.min.lerp(around.max, 0.5);
    // Seen from above, a turn about X shortens Y, and one about Y shortens X and shows what
    // the first raised.
    let [x, y, z] = to.turn;
    let ((sx, cx), (sy, cy)) = (x.to_radians().sin_cos(), y.to_radians().sin_cos());
    let there = Transform::translate(Point::ORIGIN - middle);
    let tilt = there
        .then(Transform::of_parts(
            [[cy, sx * sy], [0.0, cx]],
            Point::ORIGIN,
        ))
        .then(Transform::translate(middle));
    let on_page = s.since.apply(middle);
    let since = s
        .since
        .then(Transform::rotate(z - s.pose.turn[2], on_page))
        .then(Transform::scale(to.scale / s.pose.scale, on_page));

    let layers = crate::layers::Layers::of(doc);
    let mut changes: Vec<Change> = [(TURN_X_KEY, x), (TURN_Y_KEY, y)]
        .into_iter()
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect();
    for (o, flat) in s.elements {
        let drawn = if (x, y) == (0.0, 0.0) {
            flat.clone()
        } else {
            flat.mapped(&tilt)
        };
        changes.push(graphics::set_shape(o.id, drawn.shape.transform(&since)));
        if let Some((size, angle, alignment)) = drawn.text {
            // As the page's own commands turn a text, from how it was drawn.
            let mut t = o.clone();
            let mut props = vec![
                (text::SIZE_KEY, Value::Coord(size)),
                (text::ANGLE_KEY, Value::Dec(angle)),
                (text::ALIGNMENT_KEY, Value::Int(alignment)),
            ];
            for (k, v) in &props {
                t.props.insert_raw(k, 0, v.clone());
            }
            props.extend(text::transform_props(&t, layers.of_element(o), &since));
            changes.extend(props.into_iter().map(|(k, v)| Change::set(o.id, k, v)));
        }
        let looks = serde_json::to_string(&Looks { flat, drawn }).expect("a look serializes");
        changes.push(Change::set(o.id, LOOK_KEY, Value::Text(looks)));
    }
    Ok(changes)
}

/// The changes putting free symbol `id` of page `page` at `to` mm above it: over the free
/// symbols lower than that, under the higher ones.
pub fn set_height(
    doc: &Document,
    page: ObjectId,
    id: ObjectId,
    to: f64,
) -> Result<Vec<Change>, String> {
    if !to.is_finite() {
        return Err("The height is not a number".into());
    }
    let all = graphics::elements(doc, page);
    let (mine, mut order): (Vec<&Object>, Vec<&Object>) = all
        .into_iter()
        .partition(|o| groups::unit_of(doc, o.id, true) == id);
    // Just under the first element of a higher symbol, else just over the last of a lower.
    let of = |o: &&Object| {
        let unit = groups::unit_of(doc, o.id, true);
        let symbol = doc.get(unit).is_some_and(groups::is_group);
        (symbol && crate::harness_board::source_of(o).is_none()).then(|| height(doc, unit))
    };
    let at = order
        .iter()
        .position(|o| of(o).is_some_and(|h| h > to))
        .or_else(|| {
            let last = order.iter().rposition(|o| of(o).is_some_and(|h| h <= to));
            last.map(|k| k + 1)
        })
        .unwrap_or(order.len());
    order.splice(at..at, mine);
    let mut changes = vec![Change::set(id, HEIGHT_KEY, Value::Dec(to))];
    changes.extend(graphics::restacked(&order));
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use seized_geom::pt;

    /// A page with symbol "clip": a rectangle 40 by 20 at the origin, a circle in it and a
    /// text.
    fn page() -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let page = Object::new(crate::props::class::PAGE);
        let id = page.id;
        doc.insert(page);
        let block = symbol(&mut doc, id);
        (doc, id, block)
    }

    fn symbol(doc: &mut Document, page: ObjectId) -> ObjectId {
        let mut v: Vec<Object> = [
            graphics::new_element(page, Shape::rect(pt(0.0, 0.0), pt(40.0, 20.0))).1,
            graphics::new_element(
                page,
                Shape::Circle {
                    center: pt(10.0, 10.0),
                    radius: 5.0,
                },
            )
            .1,
            text::new_text(
                page,
                pt(5.0, 5.0),
                [
                    (text::SIZE_KEY, Value::Coord(4.0)),
                    (text::CONTENT_KEY, Value::Text("A".into())),
                ],
            )
            .1,
        ]
        .into_iter()
        .map(|c| match c {
            Change::Insert(o) => o,
            c => panic!("{c:?}"),
        })
        .collect();
        groups::block_of(&mut v, "clip");
        let block = v.last().unwrap().id;
        for o in v {
            doc.insert(o);
        }
        block
    }

    fn area(doc: &Document, id: ObjectId) -> (f64, f64) {
        let r = elements(doc, id)
            .into_iter()
            .filter_map(graphics::shape_of)
            .map(Shape::bounds)
            .reduce(Rect::union)
            .unwrap();
        (r.width(), r.height())
    }

    fn turn(doc: &mut Document, id: ObjectId, turn: [f64; 3], scale: f64) {
        let c = set_pose(doc, id, Pose { turn, scale }).unwrap();
        apply_raw(doc, c);
        let p = pose(doc, id);
        for (a, b) in p.turn.iter().zip(turn) {
            assert!((a - b).abs() < 1e-6, "{p:?}");
        }
        assert!((p.scale - scale).abs() < 1e-9, "{p:?}");
    }

    fn near(a: (f64, f64), b: (f64, f64)) {
        assert!(
            (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3,
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn a_symbol_turned_out_of_the_page_is_foreshortened_and_comes_back() {
        // HDOC-036.
        let (mut doc, _, id) = page();
        assert_eq!(pose(&doc, id), Pose::FLAT);
        let before: Vec<Look> = elements(&doc, id)
            .iter()
            .map(|o| Look::of(&doc, o).unwrap())
            .collect();
        turn(&mut doc, id, [60.0, 0.0, 0.0], 1.0);
        near(area(&doc, id), (40.0, 10.0));
        turn(&mut doc, id, [60.0, 60.0, 0.0], 1.0);
        turn(&mut doc, id, [0.0, 60.0, 0.0], 1.0);
        near(area(&doc, id), (20.0, 20.0));
        // Edge-on nothing but a line is left, and it still comes back.
        turn(&mut doc, id, [90.0, 0.0, 0.0], 1.0);
        near(area(&doc, id), (40.0, 0.0));
        turn(&mut doc, id, [0.0, 0.0, 90.0], 2.0);
        near(area(&doc, id), (40.0, 80.0));
        turn(&mut doc, id, [0.0, 0.0, 0.0], 1.0);
        for (a, o) in before.iter().zip(elements(&doc, id)) {
            let b = Look::of(&doc, o).unwrap();
            let (p, q) = (a.shape.bounds(), b.shape.bounds());
            assert!(p.min.distance(q.min) < 1e-6 && p.max.distance(q.max) < 1e-6);
            assert_eq!(a.text.map(|t| t.2), b.text.map(|t| t.2));
            assert!((a.text.map_or(0.0, |t| t.0) - b.text.map_or(0.0, |t| t.0)).abs() < 1e-6);
        }
    }

    #[test]
    fn what_the_page_s_commands_do_to_a_turned_symbol_stays() {
        let (mut doc, _, id) = page();
        turn(&mut doc, id, [60.0, 0.0, 0.0], 1.0);
        for t in [
            Transform::translate(pt(100.0, 50.0)),
            Transform::rotate(90.0, pt(3.0, 4.0)),
            Transform::mirror(pt(0.0, 0.0), pt(0.0, 1.0)),
        ] {
            let c: Vec<Change> = elements(&doc, id)
                .iter()
                .map(|o| graphics::set_shape(o.id, graphics::shape_of(o).unwrap().transform(&t)))
                .collect();
            apply_raw(&mut doc, c);
            assert_eq!(pose(&doc, id).turn[0], 60.0);
        }
        near(area(&doc, id), (10.0, 40.0));
        let now = pose(&doc, id);
        let flat = Pose {
            turn: [0.0, 0.0, now.turn[2]],
            ..now
        };
        let c = set_pose(&doc, id, flat).unwrap();
        apply_raw(&mut doc, c);
        near(area(&doc, id), (20.0, 40.0));
        // An element moved by itself: what is drawn is the new form.
        let one = elements(&doc, id)[0];
        let far = graphics::shape_of(one)
            .unwrap()
            .transform(&Transform::translate(pt(5.0, 0.0)));
        let c = graphics::set_shape(one.id, far);
        apply_raw(&mut doc, vec![c]);
        assert_eq!(pose(&doc, id), Pose::FLAT);
    }

    #[test]
    fn a_higher_symbol_lies_over_a_lower_one() {
        let (mut doc, p, a) = page();
        let b = symbol(&mut doc, p);
        let top = |doc: &Document| {
            let last = graphics::elements(doc, p).last().unwrap().id;
            groups::unit_of(doc, last, true)
        };
        assert_eq!(top(&doc), b);
        let c = set_height(&doc, p, a, 10.0).unwrap();
        apply_raw(&mut doc, c);
        assert_eq!((top(&doc), height(&doc, a)), (a, 10.0));
        let c = set_height(&doc, p, a, -1.0).unwrap();
        apply_raw(&mut doc, c);
        assert_eq!(top(&doc), b);
        let c = set_height(&doc, p, b, -2.0).unwrap();
        apply_raw(&mut doc, c);
        assert_eq!(top(&doc), a);
    }
}
