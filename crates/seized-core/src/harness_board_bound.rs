//! Bound objects, nails and fan points on nailboards (T10.64; spec HDOC-024, HDOC-029,
//! HDOC-030, HDOC-040).
//!
//! An element added in the 2D document can be bound to a control point of the board. It
//! keeps its offset from that point and follows it whenever the board's layout moves the
//! point: on Update, and when segments are moved. A nail is such an element: a circle set
//! off the path at the control point, perpendicular to a straight path or along the
//! bisector of a bend. A fan point spreads the wires ending at a control point over a span:
//! changing the span recomputes the spacing, and changing the spacing recomputes the span.

use std::collections::BTreeMap;

use seized_geom::{Point, Shape, Transform};

use crate::command::Change;
use crate::harness_board as hb;
use crate::harness_display as hdi;
use crate::harness_doc as hd;
use crate::harness_nailboard as nb;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The control point an element is bound to (HDOC-024).
pub const BOUND_KEY: &str = "harness_board.bound_to";
/// Its offset from that control point when bound: x, y (mm).
pub const OFFSET_KEYS: [&str; 2] = ["harness_board.offset_x", "harness_board.offset_y"];
/// A nail (HDOC-030): its offset from the path's edge (mm).
pub const NAIL_KEY: &str = "harness_board.nail_offset";
/// The default nail size: its diameter (mm, HDOC-075's default).
pub const NAIL_SIZE: f64 = 6.0;

/// A fan point (HDOC-040).
pub const FAN_CLASS: &str = "harness_fan_point";
/// Its control point.
pub const FAN_AT_KEY: &str = "harness_fan_point.at";
/// "fan_in" (one line) or "fan_out" (each wire at its own place).
pub const FAN_MODE_KEY: &str = "harness_fan_point.mode";
pub const FAN_WIRES_KEY: &str = "harness_fan_point.wires";
pub const FAN_SPAN_KEY: &str = "harness_fan_point.span";
pub const FAN_SPACING_KEY: &str = "harness_fan_point.spacing";
/// The direction of the branches, degrees.
pub const FAN_DIRECTION_KEY: &str = "harness_fan_point.direction";
/// How far the branches reach from the control point (mm).
const FAN_LENGTH: f64 = 20.0;

/// Where control point `cp` lies on page `page`: the centre of the circle Update drew for it.
pub fn point_on_page(doc: &Document, page: ObjectId, cp: ObjectId) -> Option<Point> {
    let key = cp.0.to_string();
    crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| e.text(nb::OF_KEY) == key)
        .find_map(|e| match crate::graphics::shape_of(e)? {
            Shape::Circle { center, .. } => Some(*center),
            _ => None,
        })
}

/// The point an element is placed by: its bounds' lower left corner.
fn anchor(e: &Object) -> Option<Point> {
    crate::graphics::shape_of(e).map(|s| s.bounds().min)
}

fn offset(e: &Object) -> Point {
    let v = |k: &str| e.get(k).and_then(Value::as_dec).unwrap_or(0.0);
    Point::new(v(OFFSET_KEYS[0]), v(OFFSET_KEYS[1]))
}

/// The control point element `e` is bound to.
pub fn bound_to(e: &Object) -> Option<ObjectId> {
    ObjectId::parse(e.text(BOUND_KEY))
}

/// Add to harness (HDOC-024): `elements` bound to control point `cp`, keeping where they are.
/// Only objects added in the 2D document can be bound.
pub fn bind(
    doc: &Document,
    page: ObjectId,
    elements: &[ObjectId],
    cp: ObjectId,
) -> Result<Vec<Change>, String> {
    let at = point_on_page(doc, page, cp).ok_or("The control point is not on this board")?;
    let mut out = Vec::new();
    for e in elements.iter().filter_map(|e| doc.get(*e)) {
        if hb::source_of(e).is_some() {
            return Err("Objects derived from the 3D source follow it already".into());
        }
        let a = anchor(e).ok_or("Only drawn objects can be bound")?;
        out.push(Change::set(e.id, BOUND_KEY, Value::Text(cp.to_string())));
        out.push(Change::set(e.id, OFFSET_KEYS[0], Value::Dec(a.x - at.x)));
        out.push(Change::set(e.id, OFFSET_KEYS[1], Value::Dec(a.y - at.y)));
    }
    Ok(out)
}

/// Remove from harness (HDOC-024): `elements` free again.
pub fn unbind(doc: &Document, elements: &[ObjectId]) -> Vec<Change> {
    elements
        .iter()
        .filter_map(|e| doc.get(*e))
        .filter(|e| bound_to(e).is_some())
        .flat_map(|e| {
            [BOUND_KEY, OFFSET_KEYS[0], OFFSET_KEYS[1]].map(|k| Change::SetProp {
                id: e.id,
                key: k.into(),
                slot: 0,
                value: None,
            })
        })
        .collect()
}

/// The changes moving the bound elements of `page` to their control points as they are in
/// `positions` (HDOC-024): each keeps its offset. A control point no longer on the board
/// leaves its elements where they are.
pub fn follow(
    doc: &Document,
    page: ObjectId,
    positions: &BTreeMap<ObjectId, Point>,
) -> Vec<Change> {
    let mut out = Vec::new();
    for e in crate::graphics::elements(doc, page) {
        let (Some(cp), Some(a), Some(shape)) =
            (bound_to(e), anchor(e), crate::graphics::shape_of(e))
        else {
            continue;
        };
        let Some(at) = positions.get(&cp) else {
            continue;
        };
        let d = *at + offset(e) - a;
        if d.x.abs() > 1e-9 || d.y.abs() > 1e-9 {
            out.push(crate::graphics::set_shape(
                e.id,
                shape.transform(&Transform::translate(d)),
            ));
        }
    }
    out
}

/// The unit direction a nail at control point `cp` stands off in (HDOC-030): perpendicular to
/// a straight path, along the bisector outside a bend; from the board's lines meeting there.
fn off_direction(doc: &Document, page: ObjectId, at: Point) -> Point {
    let dirs: Vec<Point> = crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| hb::source_of(e).is_some())
        .filter_map(|e| match crate::graphics::shape_of(e)? {
            Shape::Line { a, b } if a.approx_eq(at) => Some(*b - *a),
            Shape::Line { a, b } if b.approx_eq(at) => Some(*a - *b),
            _ => None,
        })
        .filter_map(unit)
        .collect();
    match dirs.as_slice() {
        [d] => Point::new(-d.y, d.x),
        [d, e] => {
            let s = *d + *e;
            // A straight run: either side; a bend: away from both branches.
            unit(s).map_or(Point::new(-d.y, d.x), |s| Point::new(-s.x, -s.y))
        }
        _ => Point::new(0.0, 1.0),
    }
}

fn unit(p: Point) -> Option<Point> {
    let l = (p.x * p.x + p.y * p.y).sqrt();
    (l > 1e-9).then(|| Point::new(p.x / l, p.y / l))
}

/// A nail at control point `cp` (HDOC-030): a circle of `size` whose edge stands `offset`
/// from the path, bound to the point. Returns it and the changes.
pub fn nail(
    doc: &Document,
    page: ObjectId,
    cp: ObjectId,
    offset: f64,
    size: f64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let at = point_on_page(doc, page, cp).ok_or("The control point is not on this board")?;
    let n = off_direction(doc, page, at);
    let r = size / 2.0;
    let center = at + Point::new(n.x * (offset + r), n.y * (offset + r));
    let (id, c) = crate::graphics::new_element(page, Shape::Circle { center, radius: r });
    let Change::Insert(mut o) = c else {
        unreachable!()
    };
    let a = Point::new(center.x - r, center.y - r);
    for (k, v) in [
        (BOUND_KEY, Value::Text(cp.to_string())),
        (OFFSET_KEYS[0], Value::Dec(a.x - at.x)),
        (OFFSET_KEYS[1], Value::Dec(a.y - at.y)),
        (NAIL_KEY, Value::Dec(offset)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    Ok((id, vec![Change::Insert(o)]))
}

/// A part's symbol (HDOC-029), a drawing header or a border on 2D document `board` at `at`,
/// its lower left corner there, bound to `cp` when given. Its texts say what the document
/// says now, and again at each Update.
pub fn place_part_symbol(
    doc: &Document,
    board: &Object,
    part: &Object,
    at: Point,
    cp: Option<ObjectId>,
    settings: &crate::settings::Settings,
) -> Result<Vec<Change>, String> {
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let format =
        crate::value::DisplayFormat::from_settings(settings, crate::value::Lang::new("en"));
    let env = crate::harness_drawing::formula_env(doc, board, None, Some(part), &format);
    let mut out = crate::harness_window2d::place(doc, part.id, page, at, &env)?;
    if let Some(cp) = cp {
        let p = point_on_page(doc, page, cp).ok_or("The control point is not on this board")?;
        for o in &mut out {
            let a = anchor(o).unwrap_or(p);
            o.props
                .insert_raw(BOUND_KEY, 0, Value::Text(cp.to_string()));
            o.props.insert_raw(OFFSET_KEYS[0], 0, Value::Dec(a.x - p.x));
            o.props.insert_raw(OFFSET_KEYS[1], 0, Value::Dec(a.y - p.y));
        }
    }
    Ok(out.into_iter().map(Change::Insert).collect())
}

/// Fan point `f`'s values: wires, span, spacing (HDOC-040).
pub fn fan_values(f: &Object) -> (i64, f64, f64) {
    let wires = f
        .get(FAN_WIRES_KEY)
        .and_then(Value::as_int)
        .unwrap_or(1)
        .max(1);
    let span = f.get(FAN_SPAN_KEY).and_then(Value::as_dec).unwrap_or(0.0);
    let spacing = f
        .get(FAN_SPACING_KEY)
        .and_then(Value::as_dec)
        .unwrap_or(0.0);
    (wires, span, spacing)
}

/// A new fan point of nailboard `board` at control point `cp` for `wires` wires, fanned out
/// over `span`.
pub fn new_fan(board: ObjectId, cp: ObjectId, wires: i64, span: f64) -> (ObjectId, Change) {
    let mut f = Object::new(FAN_CLASS);
    f.parent = Some(board);
    let wires = wires.max(1);
    let spacing = spacing_of(wires, span);
    for (k, v) in [
        (FAN_AT_KEY, Value::Text(cp.to_string())),
        (FAN_MODE_KEY, Value::Text("fan_out".into())),
        (FAN_WIRES_KEY, Value::Int(wires)),
        (FAN_SPAN_KEY, Value::Dec(span)),
        (FAN_SPACING_KEY, Value::Dec(spacing)),
        (FAN_DIRECTION_KEY, Value::Dec(0.0)),
    ] {
        f.props.insert_raw(k, 0, v);
    }
    (f.id, Change::Insert(f))
}

/// Add fan point (HDOC-040): a new fan point of `board` at control point `cp` on `page`,
/// drawn at once.
pub fn add_fan(
    doc: &Document,
    board: ObjectId,
    page: ObjectId,
    cp: ObjectId,
    wires: i64,
    span: f64,
) -> Result<Vec<Change>, String> {
    let at = point_on_page(doc, page, cp).ok_or("The control point is not on this board")?;
    let (id, c) = new_fan(board, cp, wires, span);
    let Change::Insert(f) = &c else {
        unreachable!()
    };
    let mut out = Vec::new();
    for s in fan_shapes(f, at) {
        let (_, line) = crate::graphics::new_element(page, s);
        if let Change::Insert(mut o) = line {
            o.props
                .insert_raw(nb::OF_KEY, 0, Value::Text(id.0.to_string()));
            out.push(Change::Insert(o));
        }
    }
    out.insert(0, c);
    Ok(out)
}

fn spacing_of(wires: i64, span: f64) -> f64 {
    if wires > 1 {
        span / (wires - 1) as f64
    } else {
        0.0
    }
}

/// Wire span (HDOC-040): set, and the spacing recomputed.
pub fn set_span(f: &Object, span: f64) -> Vec<Change> {
    let (wires, ..) = fan_values(f);
    vec![
        Change::set(f.id, FAN_SPAN_KEY, Value::Dec(span)),
        Change::set(f.id, FAN_SPACING_KEY, Value::Dec(spacing_of(wires, span))),
    ]
}

/// Wire spacing (HDOC-040): set, and the span recomputed.
pub fn set_spacing(f: &Object, spacing: f64) -> Vec<Change> {
    let (wires, ..) = fan_values(f);
    vec![
        Change::set(f.id, FAN_SPACING_KEY, Value::Dec(spacing)),
        Change::set(
            f.id,
            FAN_SPAN_KEY,
            Value::Dec(spacing * (wires - 1).max(0) as f64),
        ),
    ]
}

/// The fan points of nailboard `board`.
pub fn fans(doc: &Document, board: ObjectId) -> Vec<&Object> {
    doc.children(board)
        .filter(|o| o.class == FAN_CLASS)
        .collect()
}

/// Fan point `f`'s lines on its board, from its control point at `at`: one line fanning in,
/// or one per wire spread over the span across the direction.
pub fn fan_shapes(f: &Object, at: Point) -> Vec<Shape> {
    let (wires, span, spacing) = fan_values(f);
    let dir = f
        .get(FAN_DIRECTION_KEY)
        .and_then(Value::as_dec)
        .unwrap_or(0.0)
        .to_radians();
    let (d, n) = (
        Point::new(dir.cos(), dir.sin()),
        Point::new(-dir.sin(), dir.cos()),
    );
    let tip = |k: f64| {
        Point::new(
            at.x + d.x * FAN_LENGTH + n.x * k,
            at.y + d.y * FAN_LENGTH + n.y * k,
        )
    };
    if f.text(FAN_MODE_KEY) == "fan_in" {
        return vec![Shape::Line { a: at, b: tip(0.0) }];
    }
    (0..wires)
        .map(|k| Shape::Line {
            a: at,
            b: tip(-span / 2.0 + spacing * k as f64),
        })
        .collect()
}

/// The changes redrawing every fan point of `board` on `page` with control point positions
/// `positions`: their old lines go, new ones come, each tagged with its fan point.
pub fn draw_fans(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    positions: &BTreeMap<ObjectId, Point>,
) -> Vec<Change> {
    let set = hdi::active(doc, board);
    let mut out = Vec::new();
    for f in fans(doc, board.id) {
        let key = f.id.0.to_string();
        out.extend(
            crate::graphics::elements(doc, page)
                .into_iter()
                .filter(|e| e.text(nb::OF_KEY) == key)
                .map(|e| Change::Remove(e.id)),
        );
        let Some(at) = ObjectId::parse(f.text(FAN_AT_KEY)).and_then(|cp| positions.get(&cp)) else {
            continue;
        };
        for s in fan_shapes(f, *at) {
            let (_, c) = crate::graphics::new_element(page, s);
            out.push(hdi::tagged(c, f.id, "fan", &set, []));
        }
    }
    out
}

/// Where each control point of `page` lies now, from the circles Update drew.
pub fn positions_on_page(doc: &Document, page: ObjectId) -> BTreeMap<ObjectId, Point> {
    crate::graphics::elements(doc, page)
        .into_iter()
        .filter_map(|e| {
            let cp = hb::source_of(e)?;
            let o = doc.get(cp)?;
            (o.class == crate::harness_paths::CONTROL_POINT_CLASS).then_some(())?;
            match crate::graphics::shape_of(e)? {
                Shape::Circle { center, .. } => Some((cp, *center)),
                _ => None,
            }
        })
        .collect()
}

/// Whether `o` is a nail.
pub fn is_nail(o: &Object) -> bool {
    o.get(NAIL_KEY).is_some()
}

/// The name a bound element's control point goes by: its path's name and number.
pub fn point_label(doc: &Document, cp: ObjectId) -> String {
    let Some(c) = doc.get(cp) else {
        return String::new();
    };
    let path = c.parent.and_then(|p| doc.get(p));
    let k = path
        .map(|p| crate::harness_paths::control_points(doc, p.id))
        .and_then(|v| v.iter().position(|x| x.id == cp))
        .map_or(0, |k| k + 1);
    format!("{} {k}", path.map_or("", |p| p.text(hd::NAME_KEY)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_nailboard::tests::{document, workspace};
    use crate::harness_project::DocKind;

    /// The WH1 nailboard of [`workspace`], updated, with its page.
    fn board() -> (Document, ObjectId, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        doc.insert(root);
        let (ws, h, b) = workspace(&mut doc);
        let n = document(&mut doc, DocKind::Nailboard);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(rid);
        let pid = page.id;
        doc.insert(page);
        let c = nb::set_sources(
            &doc,
            doc.get(n).unwrap(),
            &[nb::Source {
                document: ws,
                harness: h,
            }],
        )
        .unwrap();
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(n, nb::PAGE_KEY, Value::Text(pid.0.to_string())),
            ],
        );
        update(&mut doc, n);
        (doc, n, pid, b)
    }

    fn update(doc: &mut Document, n: ObjectId) {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let cs = nb::update(doc, doc.get(n).unwrap(), &settings, 0).unwrap();
        apply_raw(doc, cs);
    }

    /// Moves the bundle's last control point in 3D: the board's segment moves with it.
    fn move_segment(doc: &mut Document, b: ObjectId, n: ObjectId) {
        let cp = crate::harness_paths::control_points(doc, b)
            .last()
            .unwrap()
            .id;
        doc.get_mut(cp).unwrap().props.insert_raw(
            crate::harness_paths::CP_POSITION_KEYS[1],
            0,
            Value::Dec(500.0),
        );
        update(doc, n);
    }

    #[test]
    fn a_part_symbol_goes_where_it_is_clicked_and_follows_the_point_it_is_bound_to() {
        // HDOC-029 AC: its lower left corner at the click, bound to a control point.
        use crate::harness_window2d as hw;
        let (mut doc, n, page, b) = board();
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let mut add = |class: &str, parent: ObjectId| {
            let mut o = Object::new(class);
            o.parent = Some(parent);
            let id = o.id;
            doc.insert(o);
            id
        };
        let store = add(crate::parts::DATABASE_CLASS, root);
        let part = add(crate::parts::CLASS, store);
        let (w, c) = hw::add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let place = |doc: &Document, at, cp| {
            let (board, part) = (doc.get(n).unwrap(), doc.get(part).unwrap());
            place_part_symbol(doc, board, part, at, cp, &settings)
        };
        let at = Point::new(-40.0, -30.0);
        assert!(place(&doc, at, None).is_err());
        let (_, c) = crate::graphics::new_element(
            w,
            Shape::rect(Point::new(7.0, 8.0), Point::new(17.0, 13.0)),
        );
        apply_raw(&mut doc, vec![c]);
        let cp = crate::harness_paths::control_points(&doc, b)
            .last()
            .unwrap()
            .id;
        let cs = place(&doc, at, Some(cp)).unwrap();
        let Change::Insert(o) = &cs[0] else { panic!() };
        let id = o.id;
        apply_raw(&mut doc, cs);
        assert!(anchor(doc.get(id).unwrap()).unwrap().approx_eq(at));
        let before = at - point_on_page(&doc, page, cp).unwrap();
        move_segment(&mut doc, b, n);
        let now = point_on_page(&doc, page, cp).unwrap();
        assert!(
            anchor(doc.get(id).unwrap())
                .unwrap()
                .approx_eq(now + before)
        );
    }

    fn distance_to_edge(doc: &Document, page: ObjectId, nail: ObjectId, cp: ObjectId) -> f64 {
        let at = point_on_page(doc, page, cp).unwrap();
        let Some(Shape::Circle { center, radius }) =
            crate::graphics::shape_of(doc.get(nail).unwrap())
        else {
            panic!("no nail");
        };
        center.distance(at) - radius
    }

    #[test]
    fn a_bound_symbol_and_a_nail_follow_their_control_point() {
        // T10.64 AC: a symbol bound to a control point follows its segment; a nail with
        // offset 10 stays 10 from its control point after the segment moves.
        let (mut doc, n, page, b) = board();
        let cps = crate::harness_paths::control_points(&doc, b);
        let end = cps.last().unwrap().id;
        let at = point_on_page(&doc, page, end).unwrap();
        let (sym, c) = crate::graphics::new_element(
            page,
            Shape::Circle {
                center: at + Point::new(30.0, 5.0),
                radius: 2.0,
            },
        );
        apply_raw(&mut doc, vec![c]);
        let cs = bind(&doc, page, &[sym], end).unwrap();
        apply_raw(&mut doc, cs);
        let (nail_id, cs) = nail(&doc, page, end, 10.0, NAIL_SIZE).unwrap();
        apply_raw(&mut doc, cs);
        assert!((distance_to_edge(&doc, page, nail_id, end) - 10.0).abs() < 1e-6);
        move_segment(&mut doc, b, n);
        let moved = point_on_page(&doc, page, end).unwrap();
        assert!(!moved.approx_eq(at), "the segment moved");
        let Some(Shape::Circle { center, .. }) =
            crate::graphics::shape_of(doc.get(sym).unwrap()).cloned()
        else {
            panic!()
        };
        assert!(
            center.approx_eq(moved + Point::new(30.0, 5.0)),
            "{center:?} {moved:?}"
        );
        assert!((distance_to_edge(&doc, page, nail_id, end) - 10.0).abs() < 1e-6);
        // Derived content cannot be bound; unbinding frees the symbol.
        let derived = crate::graphics::elements(&doc, page)
            .into_iter()
            .find(|e| hb::source_of(e).is_some())
            .unwrap()
            .id;
        assert!(bind(&doc, page, &[derived], end).is_err());
        let cs = unbind(&doc, &[sym]);
        apply_raw(&mut doc, cs);
        assert!(bound_to(doc.get(sym).unwrap()).is_none());
    }

    #[test]
    fn changing_the_wire_span_recomputes_the_spacing() {
        // T10.64 AC: changing the wire span recomputes the spacing, and the other way round.
        let (mut doc, n, page, b) = board();
        let cp = crate::harness_paths::control_points(&doc, b)[0].id;
        let (f, c) = new_fan(n, cp, 5, 20.0);
        apply_raw(&mut doc, vec![c]);
        assert_eq!(fan_values(doc.get(f).unwrap()), (5, 20.0, 5.0));
        let cs = set_span(doc.get(f).unwrap(), 40.0);
        apply_raw(&mut doc, cs);
        assert_eq!(fan_values(doc.get(f).unwrap()), (5, 40.0, 10.0));
        let cs = set_spacing(doc.get(f).unwrap(), 2.5);
        apply_raw(&mut doc, cs);
        assert_eq!(fan_values(doc.get(f).unwrap()), (5, 10.0, 2.5));
        // Update draws its five lines at the control point.
        update(&mut doc, n);
        let key = f.0.to_string();
        let lines = crate::graphics::elements(&doc, page)
            .into_iter()
            .filter(|e| e.text(nb::OF_KEY) == key)
            .count();
        assert_eq!(lines, 5);
    }
}
