//! Bound objects and nails on nailboards (T10.64, T14.24; spec HDOC-024, HDOC-029,
//! HDOC-030).
//!
//! An element added in the 2D document can be bound to a control point of the board. It
//! keeps its offset from that point and follows it whenever the board's layout moves the
//! point: on Update, and when segments are moved. A nail is such an element: a circle set
//! off the path at the control point, perpendicular to a straight path or along the
//! bisector of a bend.

use std::collections::BTreeMap;

use seized_geom::{Point, Shape, Transform};

use crate::command::Change;
use crate::harness_board as hb;
use crate::harness_doc as hd;
use crate::harness_nailboard as nb;
use crate::harness_spot::Spot;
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

/// The points a drawn point stands for: several where paths meet.
pub const SPOTS_KEY: &str = "harness_board.points";

fn spots_of(e: &Object) -> impl Iterator<Item = Spot> + '_ {
    e.text(SPOTS_KEY).split(' ').filter_map(Spot::parse)
}

/// Where point `cp` lies on page `page`: the centre of the circle Update drew for it.
pub fn point_on_page(doc: &Document, page: ObjectId, cp: Spot) -> Option<Point> {
    let cp = cp.on_path();
    doc.children(page)
        .filter(|e| spots_of(e).any(|s| s == cp))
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
pub fn bound_to(e: &Object) -> Option<Spot> {
    Spot::parse(e.text(BOUND_KEY))
}

/// Add to harness (HDOC-024): `elements` bound to control point `cp`, keeping where they are.
/// Only objects added in the 2D document can be bound.
pub fn bind(
    doc: &Document,
    page: ObjectId,
    elements: &[ObjectId],
    cp: Spot,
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
pub fn follow(doc: &Document, page: ObjectId, positions: &BTreeMap<Spot, Point>) -> Vec<Change> {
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

/// The directions a nail at `at` stands off in (HDOC-030), the usual one first: to either
/// side of a straight path, along the bisector of a bend, outside before inside; from the
/// board's lines meeting there.
fn off_directions(doc: &Document, page: ObjectId, at: Point) -> [Point; 2] {
    let mut dirs: Vec<Point> = Vec::new();
    let lines = crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| {
            matches!(
                e.text(crate::harness_display::ROLE_KEY),
                "bundle" | "cable" | "wire"
            )
        })
        .filter_map(|e| match crate::graphics::shape_of(e)? {
            Shape::Line { a, b } if a.approx_eq(at) => Some(*b - *a),
            Shape::Line { a, b } if b.approx_eq(at) => Some(*a - *b),
            _ => None,
        })
        .filter_map(unit);
    for d in lines {
        if !dirs.iter().any(|x| x.approx_eq(d)) {
            dirs.push(d);
        }
    }
    let n = match dirs.as_slice() {
        [d] => Point::new(-d.y, d.x),
        // A straight run: either side; a bend: away from both branches.
        [d, e] => unit(*d + *e).map_or(Point::new(-d.y, d.x), |s| Point::new(-s.x, -s.y)),
        _ => Point::new(0.0, 1.0),
    };
    [n, n * -1.0]
}

fn unit(p: Point) -> Option<Point> {
    let l = (p.x * p.x + p.y * p.y).sqrt();
    (l > 1e-9).then(|| Point::new(p.x / l, p.y / l))
}

/// How far the edge of the path at `cp` is from its middle.
fn path_edge(doc: &Document, cp: Spot) -> f64 {
    let path = match cp.on_path() {
        Spot::End(p, _) => Some(p),
        s => doc.get(s.id()).and_then(|o| {
            o.parent
                .filter(|_| o.class == crate::harness_paths::CONTROL_POINT_CLASS)
        }),
    };
    path.and_then(|p| doc.get(p))
        .map_or(0.0, |p| crate::harness_routing::outside(doc, p) / 2.0)
}

/// Where the middle of a nail of `size` at point `cp` stands when its edge is `offset` from
/// the path's edge (HDOC-030): the places the mouse is caught at.
pub fn nail_places(
    doc: &Document,
    page: ObjectId,
    cp: Spot,
    offset: f64,
    size: f64,
) -> Result<[Point; 2], String> {
    let at = point_on_page(doc, page, cp).ok_or("The control point is not on this board")?;
    let out = path_edge(doc, cp) + offset + size / 2.0;
    Ok(off_directions(doc, page, at).map(|n| at + n * out))
}

/// A nail at point `cp` (HDOC-030): a circle of `size` whose middle is `center`, bound to
/// the point. Returns it and the changes.
pub fn nail(
    doc: &Document,
    page: ObjectId,
    cp: Spot,
    center: Point,
    size: f64,
) -> Result<(ObjectId, Vec<Change>), String> {
    let at = point_on_page(doc, page, cp).ok_or("The control point is not on this board")?;
    let path = match cp.on_path() {
        Spot::End(p, _) => doc.get(p),
        s => doc
            .get(s.id())
            .and_then(|o| o.parent)
            .and_then(|p| doc.get(p)),
    };
    if path.is_some_and(|p| crate::harness_ribbon::is_ribbon(doc, p)) {
        return Err("A ribbon cable takes no nails".into());
    }
    let r = size / 2.0;
    let (id, c) = crate::graphics::new_element(page, Shape::Circle { center, radius: r });
    let Change::Insert(mut o) = c else {
        unreachable!()
    };
    let offset = center.distance(at) - path_edge(doc, cp) - r;
    for (k, v) in [
        (BOUND_KEY, Value::Text(cp.to_string())),
        (OFFSET_KEYS[0], Value::Dec(center.x - r - at.x)),
        (OFFSET_KEYS[1], Value::Dec(center.y - r - at.y)),
        (NAIL_KEY, Value::Dec(offset)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    Ok((id, vec![Change::Insert(o)]))
}

/// How new nails of 2D document `board` look (HDOC-075).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NailLook {
    /// How far it reaches across, mm: a symbol of the library as it is drawn there.
    pub size: f64,
    /// The part whose symbol is drawn instead of a circle.
    pub part: Option<ObjectId>,
}

/// The nails document `board` asks for: a symbol the project lacks is named, not passed over.
pub fn nail_look(doc: &Document, board: &Object) -> Result<NailLook, String> {
    use crate::harness_doc_prefs as prefs;
    let number = prefs::text(board, prefs::NAIL_SYMBOL_KEY);
    if number.trim().is_empty() {
        return Ok(NailLook {
            size: prefs::dec(board, prefs::NAIL_SIZE_KEY),
            part: None,
        });
    }
    let part = crate::part_reference::stored(doc, number.trim(), "")
        .ok_or_else(|| format!("{} is not in the project", number.trim()))?;
    let r = nail_symbol(doc, part.id)
        .iter()
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union)
        .ok_or_else(|| format!("{} has no 2D drawing", number.trim()))?;
    Ok(NailLook {
        size: r.width().max(r.height()),
        part: Some(part.id),
    })
}

/// The shapes of nail symbol `part`, wherever its window has them.
pub fn nail_symbol(doc: &Document, part: ObjectId) -> Vec<Shape> {
    use crate::harness_window2d as hw;
    hw::symbol_shapes(doc, part, hw::Use::Nailboard, Point::ORIGIN, 0.0)
}

/// A nail as document `board` wants it at point `cp`, its middle at `center` (HDOC-030).
pub fn place_nail(
    doc: &Document,
    board: &Object,
    cp: Spot,
    center: Point,
    settings: &crate::settings::Settings,
) -> Result<Vec<Change>, String> {
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let look = nail_look(doc, board)?;
    // Made as a circle either way: that refuses ribbon cables and measures the offset.
    let (circle, made) = nail(doc, page, cp, center, look.size)?;
    let Some(part) = look.part.and_then(|p| doc.get(p)) else {
        return Ok(made);
    };
    let offset = made
        .iter()
        .find_map(|c| match c {
            Change::Insert(o) if o.id == circle => o.get(NAIL_KEY).cloned(),
            _ => None,
        })
        .ok_or("The nail has no offset")?;
    let r = nail_symbol(doc, part.id)
        .iter()
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union)
        .ok_or("The nail has no 2D drawing")?;
    let corner = center - Point::new(r.width() / 2.0, r.height() / 2.0);
    let mut out = place_part_symbol(doc, board, part, corner, Some(cp), settings)?;
    // One element of the symbol is the nail, so that a nail counts once.
    if let Some(Change::Insert(o)) = out.first_mut() {
        o.props.insert_raw(NAIL_KEY, 0, offset);
    }
    Ok(out)
}

/// The symbols of entity `o` (HDOC-029), each with a name to choose it by: its part's, and
/// those of the parts an assembly or device is made of.
pub fn entity_symbols(doc: &Document, o: &Object) -> Vec<(String, ObjectId)> {
    let stored = |n: &str, v: &str| crate::part_reference::stored(doc, n, v).map(|p| p.id);
    let own = stored(o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY));
    let inside = own
        .map(|p| crate::harness_part_logic::contents(doc, p))
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, i)| i.graphical)
        .filter_map(|(_, i)| Some((i.number.clone(), stored(&i.number, &i.variant)?)));
    own.map(|p| (o.text(hd::PART_KEY).to_string(), p))
        .into_iter()
        .chain(inside)
        .filter(|(_, p)| {
            !crate::harness_window2d::symbol_shapes(
                doc,
                *p,
                crate::harness_window2d::Use::Nailboard,
                Point::new(0.0, 0.0),
                0.0,
            )
            .is_empty()
        })
        .collect()
}

/// A part's symbol (HDOC-029), a drawing header or a border on 2D document `board` at `at`,
/// its lower left corner there, bound to `cp` when given. Its texts say what the document
/// says now, and again at each Update.
pub fn place_part_symbol(
    doc: &Document,
    board: &Object,
    part: &Object,
    at: Point,
    cp: Option<Spot>,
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
    // One thing to pick, to name and to move.
    if out.len() > 1 {
        crate::groups::block_of(&mut out, part.text(crate::parts::NUMBER_KEY));
    }
    Ok(out.into_iter().map(Change::Insert).collect())
}

/// Where each point of `page` lies now, from the circles Update drew.
pub fn positions_on_page(doc: &Document, page: ObjectId) -> BTreeMap<Spot, Point> {
    doc.children(page)
        .filter_map(|e| match crate::graphics::shape_of(e)? {
            Shape::Circle { center, .. } => Some((e, *center)),
            _ => None,
        })
        .flat_map(|(e, at)| spots_of(e).map(move |s| (s, at)))
        .collect()
}

/// The points of `page` to choose from: one for each place, a control point or part before
/// the end of a path.
pub fn choices_on_page(doc: &Document, page: ObjectId) -> Vec<Spot> {
    let mut out: Vec<Spot> = doc
        .children(page)
        .filter_map(|e| spots_of(e).next())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The point of `page` nearest to `p`, no farther than `within`.
pub fn point_near(doc: &Document, page: ObjectId, p: Point, within: f64) -> Option<(Spot, Point)> {
    let at = positions_on_page(doc, page);
    choices_on_page(doc, page)
        .into_iter()
        .filter_map(|s| Some((s, *at.get(&s)?)))
        .filter(|(_, q)| q.distance(p) <= within)
        .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
}

/// The changes giving bound element `e` offset `by` from its point (HDOC-024).
pub fn offset_changes(e: ObjectId, by: Point) -> [Change; 2] {
    [
        Change::set(e, OFFSET_KEYS[0], Value::Dec(by.x)),
        Change::set(e, OFFSET_KEYS[1], Value::Dec(by.y)),
    ]
}

/// Whether `o` is a nail.
pub fn is_nail(o: &Object) -> bool {
    o.get(NAIL_KEY).is_some()
}

/// The name a point goes by: its path's name and its number along it, the ends included; a
/// part's or user point's own name.
pub fn point_label(doc: &Document, s: Spot) -> String {
    let name = |id: ObjectId| {
        doc.get(id)
            .map(|o| o.text(hd::NAME_KEY).to_string())
            .unwrap_or_default()
    };
    let count = |path: ObjectId| crate::harness_paths::control_points(doc, path);
    match s {
        Spot::End(path, crate::harness_paths::EndSide::A) => format!("{} 0", name(path)),
        Spot::End(path, crate::harness_paths::EndSide::B) => {
            format!("{} {}", name(path), count(path).len() + 1)
        }
        Spot::Symbol { object, point } => {
            let point = doc
                .get(point)
                .map(|p| p.text(crate::harness_points2d::NAME_KEY))
                .unwrap_or_default();
            format!("{}: {point}", name(object))
        }
        Spot::Left(id) => format!("{} \u{2190}", name(id)),
        Spot::Right(id) => format!("{} \u{2192}", name(id)),
        Spot::At(id) => {
            let path = doc
                .get(id)
                .filter(|c| c.class == crate::harness_paths::CONTROL_POINT_CLASS)
                .and_then(|c| c.parent);
            match path {
                Some(p) => {
                    let k = count(p)
                        .iter()
                        .position(|x| x.id == id)
                        .map_or(0, |k| k + 1);
                    format!("{} {k}", name(p))
                }
                None => name(id),
            }
        }
    }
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
        let cp = Spot::At(
            crate::harness_paths::control_points(&doc, b)
                .last()
                .unwrap()
                .id,
        );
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

    fn distance_to_edge(doc: &Document, page: ObjectId, nail: ObjectId, cp: Spot) -> f64 {
        let at = point_on_page(doc, page, cp).unwrap();
        let Some(Shape::Circle { center, radius }) =
            crate::graphics::shape_of(doc.get(nail).unwrap())
        else {
            panic!("no nail");
        };
        center.distance(at) - radius - path_edge(doc, cp)
    }

    #[test]
    fn a_bound_symbol_and_a_nail_follow_their_control_point() {
        // T10.64 AC: a symbol bound to a control point follows its segment; a nail with
        // offset 10 stays 10 from its control point after the segment moves.
        let (mut doc, n, page, b) = board();
        let cps = crate::harness_paths::control_points(&doc, b);
        let end = Spot::At(cps.last().unwrap().id);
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
        let places = nail_places(&doc, page, end, 10.0, NAIL_SIZE).unwrap();
        let (nail_id, cs) = nail(&doc, page, end, places[0], NAIL_SIZE).unwrap();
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
}
