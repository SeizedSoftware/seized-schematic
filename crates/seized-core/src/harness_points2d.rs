//! The points of a library part's 2D windows (T10.25, T10.27; spec HPRT-027, HPRT-028,
//! HPRT-041, HPRT-043):
//!
//! * derived from the 3D window: end points (one per end of each leading path) and clip
//!   points (one per 3D clip point) in the default window, and 2D pins (one per 3D pin, a
//!   grouped pin as one square) in every window of a connectable item;
//! * custom dimension points the user adds.
//!
//! The derived points follow the 3D window through the parts database's rules ([`derive`]),
//! in the same step: created where their 3D origin is (about the background's centre),
//! renamed with it and removed with it, but never moved by it, so an arranged symbol stays
//! arranged. In 2D they are moved and turned only; they are not created, deleted or renamed
//! there. Item types whose 2D window is required (HPRT-001) always have one.

use seized_geom::view3d::Vec3;
use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_pins as pn;
use crate::harness_window2d as w2;
use crate::harness_window3d as w3;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::design::Aux;

pub const CLASS: &str = "harness_w2d_point";
/// What the point is: [`END`], [`CLIP`], [`PIN`] or [`DIMENSION`].
pub const KIND_KEY: &str = "harness_w2d_point.kind";
pub const END: &str = "end";
pub const CLIP: &str = "clip";
pub const PIN: &str = "pin";
pub const DIMENSION: &str = "dimension";
pub const NAME_KEY: &str = "harness_w2d_point.name";
/// The 3D object a derived point comes from and, for a leading path, which end (0 the
/// first point, 1 the last).
pub const SOURCE_KEY: &str = "harness_w2d_point.source";
pub const END_KEY: &str = "harness_w2d_point.end";
pub const X_KEY: &str = "harness_w2d_point.x";
pub const Y_KEY: &str = "harness_w2d_point.y";
/// The direction paths enter or leave, degrees (an end point's arrow points out of the
/// shape).
pub const ROTATION_KEY: &str = "harness_w2d_point.rotation";
/// A 2D pin's shape (`round` or `square`), size (its radius or half side, mm) and colour
/// (HPRT-041).
pub const SHAPE_KEY: &str = "harness_w2d_point.shape";
pub const SIZE_KEY: &str = "harness_w2d_point.size";
pub const COLOR_KEY: &str = "harness_w2d_point.color";
/// A dimension point's customized length, added to the placed dimension instead of its
/// real distance (HPRT-043).
pub const CUSTOM_LENGTH_KEY: &str = "harness_w2d_point.custom_length";

/// Whether a 2D pin is drawn with its symbol: it is unless this is no (HPRT-041).
pub const VISIBLE_KEY: &str = "harness_w2d_point.visible";

/// The library's 2D environment settings, on its root (HPRT-041): the shape new single pins
/// get, and the size (mm) and colour of those made for grouped pins and special components.
pub const PIN_SHAPE_SETTING: &str = "parts_db.harness_2d_pin_shape";
pub const PIN_SIZE_SETTING: &str = "parts_db.harness_2d_pin_size";
pub const PIN_COLOR_SETTING: &str = "parts_db.harness_2d_pin_color";
/// The pin shapes.
pub const SHAPES: [(&str, &str); 2] = [("round", "Round"), ("square", "Square")];

/// A 2D pin's size where neither its 3D pin nor the settings give one, mm.
const PIN_SIZE: f64 = 0.5;

/// A point the 3D window calls for.
#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    source: ObjectId,
    end: i64,
    kind: &'static str,
    name: String,
    /// Where it is created, relative to the background's centre, and its direction.
    at: Point,
    rotation: f64,
    /// Pins appear in every window, end and clip points in the default one.
    every_window: bool,
    look: Vec<(&'static str, Value)>,
}

fn angle(d: Vec3) -> f64 {
    if d.x.abs() < 1e-9 && d.y.abs() < 1e-9 {
        0.0
    } else {
        d.y.atan2(d.x).to_degrees()
    }
}

/// The points part `part`'s 3D window calls for: its leading paths' ends, pointing out
/// along the path; its clip points, pointing along their X axis; and, for a connectable
/// item, its pins projected onto XY (HPRT-041: single pins round in their colour and size,
/// a grouped or ribbon grouped pin one square).
fn wanted(doc: &Document, part: &Object) -> Vec<Wanted> {
    let mut out = Vec::new();
    for o in w3::objects(doc, part.id) {
        let world = w3::world(doc, o);
        let name = o.text(w3::NAME_KEY);
        match w3::aux(o) {
            Some(Aux::LeadingPath { points, .. }) if points.len() >= 2 => {
                let p: Vec<Vec3> = points.iter().map(|q| world.apply(*q)).collect();
                let n = p.len();
                for (end, at, out_dir, label) in [
                    (0, p[0], p[0] - p[1], "start"),
                    (1, p[n - 1], p[n - 1] - p[n - 2], "end"),
                ] {
                    out.push(Wanted {
                        source: o.id,
                        end,
                        kind: END,
                        name: format!("{name}: {label}"),
                        at: pt(at.x, at.y),
                        rotation: angle(out_dir),
                        every_window: false,
                        look: Vec::new(),
                    });
                }
            }
            Some(Aux::ClipPoint { .. }) => {
                let at = world.apply(Vec3::default());
                let x = world.apply(Vec3 {
                    x: 1.0,
                    ..Vec3::default()
                }) - at;
                out.push(Wanted {
                    source: o.id,
                    end: 0,
                    kind: CLIP,
                    name: name.to_string(),
                    at: pt(at.x, at.y),
                    rotation: angle(x),
                    every_window: false,
                    look: Vec::new(),
                });
            }
            _ => {}
        }
    }
    if hl::item_type(part).is_some_and(has_2d_pins) {
        let t = hl::item_type(part).expect("checked");
        let settings = doc
            .of_class(crate::parts::DATABASE_CLASS)
            .find(|o| o.parent.is_none());
        let setting = |k: &str| settings.and_then(|o| o.get(k));
        let length = |v: Option<&Value>| {
            v.and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
                .filter(|r| *r > 0.0)
        };
        for p in pn::top_pins(doc, part.id) {
            let (square, name) = match pn::kind(p) {
                pn::PinKind::Connection => continue,
                pn::PinKind::Single => (false, pn::full_name_by(t, p, &Default::default())),
                _ => (true, p.text(pn::DESIGNATION_KEY).to_string()),
            };
            let at = w3::pin_position(p);
            let of_settings = square || t.is_special_component();
            let own = length(p.get(pn::RADIUS_KEY));
            let size = of_settings
                .then_some(PIN_SIZE_SETTING)
                .and_then(|k| length(setting(k)))
                .or(own)
                .unwrap_or(PIN_SIZE);
            let color = of_settings
                .then_some(PIN_COLOR_SETTING)
                .and_then(|k| setting(k)?.as_text())
                .filter(|c| !c.is_empty())
                .unwrap_or(p.text(pn::COLOR_KEY));
            let shape = match setting(PIN_SHAPE_SETTING).and_then(Value::as_text) {
                _ if square => "square",
                Some("square") => "square",
                _ => "round",
            };
            out.push(Wanted {
                source: p.id,
                end: 0,
                kind: PIN,
                name,
                at: pt(at.x, at.y),
                rotation: 0.0,
                every_window: true,
                look: vec![
                    (SHAPE_KEY, Value::Text(shape.into())),
                    (SIZE_KEY, Value::Dec(size)),
                    (COLOR_KEY, Value::Text(color.to_string())),
                ],
            });
        }
    }
    out
}

/// Whether items of type `t` show 2D pins (HPRT-041: connectors, connectable objects,
/// terminals and special components).
fn has_2d_pins(t: ItemType) -> bool {
    t.is_connectable() && !matches!(t, ItemType::Assembly | ItemType::Device)
}

/// The 2D points of part `part`, in all its windows.
pub fn points(doc: &Document, part: ObjectId) -> Vec<&Object> {
    w2::windows(doc, part)
        .into_iter()
        .flat_map(|w| in_window(doc, w.id))
        .collect()
}

/// The 2D points of window `window`.
pub fn in_window(doc: &Document, window: ObjectId) -> Vec<&Object> {
    doc.children(window).filter(|o| o.class == CLASS).collect()
}

fn derived(o: &Object) -> bool {
    o.text(KIND_KEY) != DIMENSION
}

/// A 2D pin's outline at `at`: its circle, or its square.
pub fn pin_shape(o: &Object, at: Point) -> Shape {
    let size = o.get(SIZE_KEY).and_then(Value::as_dec).unwrap_or(PIN_SIZE);
    if o.text(SHAPE_KEY) == "square" {
        Shape::rect(at - pt(size, size), at + pt(size, size))
    } else {
        Shape::Circle {
            center: at,
            radius: size,
        }
    }
}

/// The 2D pins of a symbol placed by `placed` ([`w2::placed_window`]) that are drawn with
/// it (HPRT-041): the 3D pin, the point itself and where it comes.
pub fn placed_pins<'a>(
    doc: &'a Document,
    (window, t): &(&Object, seized_geom::Transform),
) -> Vec<(ObjectId, &'a Object, Point)> {
    in_window(doc, window.id)
        .into_iter()
        .filter(|o| o.text(KIND_KEY) == PIN)
        .filter(|o| o.get(VISIBLE_KEY).and_then(Value::as_bool) != Some(false))
        .filter_map(|o| Some((source(o).0?, o, t.apply(placement(o).0))))
        .collect()
}

/// The custom dimension points of a symbol placed by `placed`, where they come (HPRT-043):
/// those of leading parts are for nailboards, those of items with pins for cable drawings.
pub fn placed_dimension_points<'a>(
    doc: &'a Document,
    (window, t): &(&Object, seized_geom::Transform),
    cable_drawing: bool,
) -> Vec<(&'a Object, Point)> {
    let of = window.parent.and_then(|p| doc.get(p));
    if of
        .and_then(hl::item_type)
        .is_none_or(|x| x.is_leading() == cable_drawing)
    {
        return Vec::new();
    }
    in_window(doc, window.id)
        .into_iter()
        .filter(|o| o.text(KIND_KEY) == DIMENSION)
        .map(|o| (o, t.apply(placement(o).0)))
        .collect()
}

/// The 3D object a point comes from, and which end.
fn source(o: &Object) -> (Option<ObjectId>, i64) {
    (
        ObjectId::parse(o.text(SOURCE_KEY)),
        o.get(END_KEY).and_then(Value::as_int).unwrap_or(0),
    )
}

/// Where a point sits and points (HPRT-028): its position and direction, degrees.
pub fn placement(o: &Object) -> (Point, f64) {
    let d = |k| o.get(k).and_then(Value::as_dec).unwrap_or(0.0);
    (pt(d(X_KEY), d(Y_KEY)), d(ROTATION_KEY))
}

/// The changes bringing part `part`'s 2D windows in line with its 3D window: the default
/// window when its type requires one and it has none (HPRT-001, HPRT-027, HPRT-038), the
/// missing derived points, names following the 3D objects, and the points whose 3D origin is
/// gone removed. Points are never moved; custom dimension points are left alone. Nothing
/// when all is in line.
pub fn sync(doc: &Document, part: ObjectId) -> Vec<Change> {
    let Some(o) = doc.get(part) else {
        return Vec::new();
    };
    let Some(t) = hl::item_type(o) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut windows: Vec<(ObjectId, (f64, f64))> = w2::windows(doc, part)
        .into_iter()
        .map(|w| (w.id, w2::background(w).0))
        .collect();
    if windows.is_empty()
        && crate::harness_part::sections(t).window_2d == crate::harness_part::Avail::Required
    {
        let (id, c) = w2::add_window(doc, part);
        out.push(c);
        let (_, w, h) = w2::PRESETS[0];
        windows.push((id, (w, h)));
    }
    let want = wanted(doc, o);
    for (k, (window, (w, h))) in windows.iter().enumerate() {
        let have: Vec<&Object> = in_window(doc, *window)
            .into_iter()
            .filter(|p| derived(p))
            .collect();
        let here: Vec<&Wanted> = want.iter().filter(|x| x.every_window || k == 0).collect();
        for p in &have {
            match here.iter().find(|x| (Some(x.source), x.end) == source(p)) {
                None => out.push(Change::Remove(p.id)),
                Some(x) if p.text(NAME_KEY) != x.name => {
                    out.push(Change::set(p.id, NAME_KEY, Value::Text(x.name.clone())));
                }
                Some(_) => {}
            }
        }
        for x in here {
            if have.iter().any(|p| source(p) == (Some(x.source), x.end)) {
                continue;
            }
            let mut p = Object::new(CLASS);
            p.parent = Some(*window);
            for (k, v) in [
                (KIND_KEY, Value::Text(x.kind.into())),
                (NAME_KEY, Value::Text(x.name.clone())),
                (SOURCE_KEY, Value::Text(x.source.0.to_string())),
                (END_KEY, Value::Int(x.end)),
                (X_KEY, Value::Dec(w / 2.0 + x.at.x)),
                (Y_KEY, Value::Dec(h / 2.0 + x.at.y)),
                (ROTATION_KEY, Value::Dec(x.rotation)),
            ]
            .into_iter()
            .chain(x.look.iter().cloned())
            {
                p.props.insert_raw(k, 0, v);
            }
            out.push(Change::Insert(p));
        }
    }
    out
}

/// The part an object belongs to through 3D window objects, pins, 2D windows and 2D points.
fn owning_part(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    let mut cur = doc.get(id)?;
    while [w3::CLASS, pn::PIN_CLASS, w2::WINDOW_CLASS, CLASS].contains(&cur.class.as_str()) {
        cur = doc.get(cur.parent?)?;
    }
    (cur.class == crate::parts::CLASS).then_some(cur.id)
}

/// The points edit `applied` implies (for the parts database's rules): the parts it touched
/// brought in line, and, when something was removed, those holding derived points whose 3D
/// origin is gone.
pub fn derive(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let mut parts: Vec<ObjectId> = Vec::new();
    let mut add = |p: Option<ObjectId>| {
        if let Some(p) = p
            && !parts.contains(&p)
        {
            parts.push(p);
        }
    };
    for c in applied {
        add(owning_part(doc, c.target()));
    }
    if applied.iter().any(|c| matches!(c, Change::Remove(_))) {
        for p in doc.of_class(CLASS).filter(|p| derived(p)) {
            if source(p).0.is_none_or(|s| !doc.contains(s)) {
                add(owning_part(doc, p.id));
            }
        }
    }
    parts.into_iter().flat_map(|p| sync(doc, p)).collect()
}

const MADE_IN_3D: &str = "End points, clip points and 2D pins come from the 3D window: they are not created, deleted or renamed in 2D";

/// Moves and turns point `id` (HPRT-028, HPRT-041: the only edits derived points take in
/// 2D).
pub fn move_to(
    doc: &Document,
    id: ObjectId,
    at: Point,
    rotation: f64,
) -> Result<Vec<Change>, String> {
    doc.get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("No such point")?;
    Ok(placed(id, at, rotation).into())
}

/// The changes putting point `id` at `at`, turned to `rotation`.
pub(crate) fn placed(id: ObjectId, at: Point, rotation: f64) -> [Change; 3] {
    [
        Change::set(id, X_KEY, Value::Dec(at.x)),
        Change::set(id, Y_KEY, Value::Dec(at.y)),
        Change::set(id, ROTATION_KEY, Value::Dec(rotation)),
    ]
}

/// Deletes point `id`: only a custom dimension point (HPRT-028, HPRT-043).
pub fn remove(doc: &Document, id: ObjectId) -> Result<Change, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("No such point")?;
    if derived(o) {
        return Err(MADE_IN_3D.into());
    }
    Ok(Change::Remove(id))
}

/// Renames point `id`: only a custom dimension point.
pub fn rename(doc: &Document, id: ObjectId, name: &str) -> Result<Change, String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("No such point")?;
    if derived(o) {
        return Err(MADE_IN_3D.into());
    }
    if name.trim().is_empty() {
        return Err("A dimension point needs a name".into());
    }
    Ok(Change::set(id, NAME_KEY, Value::Text(name.trim().into())))
}

/// Adds a custom dimension point named `name` at `at` to window `window` (HPRT-043): only
/// in the symbols of assemblies, devices, connectable objects and leading parts.
pub fn add_dimension_point(
    doc: &Document,
    window: ObjectId,
    at: Point,
    name: &str,
) -> Result<(ObjectId, Change), String> {
    let w = doc
        .get(window)
        .filter(|o| o.class == w2::WINDOW_CLASS)
        .ok_or("No such 2D window")?;
    let t = w
        .parent
        .and_then(|p| doc.get(p))
        .and_then(hl::item_type)
        .ok_or("The window belongs to no library item")?;
    if !(t.is_connectable() || t.is_leading()) {
        return Err(format!("{} symbols take no dimension points", t.label()));
    }
    let name = if name.trim().is_empty() {
        format!(
            "D{}",
            in_window(doc, window)
                .iter()
                .filter(|o| !derived(o))
                .count()
                + 1
        )
    } else {
        name.trim().to_string()
    };
    let mut p = Object::new(CLASS);
    p.parent = Some(window);
    for (k, v) in [
        (KIND_KEY, Value::Text(DIMENSION.into())),
        (NAME_KEY, Value::Text(name)),
        (X_KEY, Value::Dec(at.x)),
        (Y_KEY, Value::Dec(at.y)),
        (ROTATION_KEY, Value::Dec(0.0)),
    ] {
        p.props.insert_raw(k, 0, v);
    }
    Ok((p.id, Change::Insert(p)))
}

/// A dimension point's length (HPRT-043): its direct distance to the window's connecting
/// point.
pub fn length(doc: &Document, point: &Object) -> f64 {
    let Some(w) = point.parent.and_then(|p| doc.get(p)) else {
        return 0.0;
    };
    let (cp, _) = w2::connecting_point(w);
    let (at, _) = placement(point);
    (at - cp).length()
}

/// The length a dimension to point `point` shows: its customized length when it has one.
pub fn placed_length(doc: &Document, point: &Object) -> f64 {
    point
        .get(CUSTOM_LENGTH_KEY)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
        .unwrap_or_else(|| length(doc, point))
}

/// Where automatic dimensioning measures a symbol from (HPRT-043: the total length "with
/// connectable object"): its connecting point. Custom dimension points never take part.
pub fn auto_dimension_points(doc: &Document, window: ObjectId) -> Vec<Point> {
    doc.get(window)
        .map(|w| vec![w2::connecting_point(w).0])
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_library::ItemType;
    use crate::harness_part::test_library::{item, library};
    use seized_geom::primitives::Placement;
    use seized_geom::view3d::v3;

    fn path(points: Vec<Vec3>) -> Aux {
        Aux::LeadingPath {
            points,
            diameter: 10.0,
            min_radius: 5.0,
            max_bundle: 8.0,
            min_bundle: 0.0,
        }
    }

    #[test]
    fn an_end_point_added_in_3d_creates_a_2d_end_point() {
        let (mut s, root) = library(&[ItemType::LeadingPart, ItemType::Connector]);
        let lp = item(&mut s, root, ItemType::LeadingPart, "LP-1");
        // HPRT-027: the default 2D window exists from the start, without points.
        let windows = w2::windows(&s.doc, lp);
        assert_eq!(windows.len(), 1);
        assert!(points(&s.doc, lp).is_empty());
        // Other items get neither.
        let con = item(&mut s, root, ItemType::Connector, "C-1");
        assert!(w2::windows(&s.doc, con).is_empty());
        // T10.25 AC: a leading path in 3D gives its two ends in 2D, pointing outwards.
        let a = path(vec![v3(0.0, 0.0, 0.0), v3(20.0, 0.0, 0.0)]);
        let (pid, cs) = w3::add_aux(&s.doc, lp, &a, &Placement::default(), "Way").unwrap();
        s.commit("path", cs).unwrap();
        let pts = points(&s.doc, lp);
        assert_eq!(pts.len(), 2);
        let start = pts
            .iter()
            .find(|p| p.text(NAME_KEY) == "Way: start")
            .unwrap();
        let end = pts.iter().find(|p| p.text(NAME_KEY) == "Way: end").unwrap();
        assert_eq!(placement(start).1.abs(), 180.0);
        assert_eq!(placement(end).1, 0.0);
        assert_eq!(placement(end).0.x - placement(start).0.x, 20.0);
        // A point moved in 2D stays where it was put through later 3D edits.
        let moved = end.id;
        s.commit("move", vec![Change::set(moved, X_KEY, Value::Dec(1.0))])
            .unwrap();
        let (_, cs) = w3::add_aux(
            &s.doc,
            lp,
            &Aux::ClipPoint {
                radius: 4.0,
                max_bundle: 8.0,
                min_bundle: 0.0,
            },
            &Placement::default(),
            "Clip",
        )
        .unwrap();
        s.commit("clip", cs).unwrap();
        assert_eq!(points(&s.doc, lp).len(), 3);
        assert_eq!(placement(s.doc.get(moved).unwrap()).0.x, 1.0);
        // Renaming the path renames its points; removing it removes them, one undo step.
        s.commit(
            "rename",
            vec![Change::set(pid, w3::NAME_KEY, Value::Text("Main".into()))],
        )
        .unwrap();
        assert!(
            points(&s.doc, lp)
                .iter()
                .any(|p| p.text(NAME_KEY) == "Main: end")
        );
        s.commit("delete", vec![Change::Remove(pid)]).unwrap();
        let left = points(&s.doc, lp);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].text(KIND_KEY), "clip");
        s.undo().unwrap();
        assert_eq!(points(&s.doc, lp).len(), 3);
    }

    fn pin_points(doc: &Document, window: ObjectId) -> Vec<&Object> {
        in_window(doc, window)
            .into_iter()
            .filter(|p| p.text(KIND_KEY) == PIN)
            .collect()
    }

    #[test]
    fn a_2d_pin_stays_where_it_is_when_its_3d_pin_moves() {
        let (mut s, root) = library(&[ItemType::Connector]);
        let con = item(&mut s, root, ItemType::Connector, "C-1");
        // Two pins over each other, 5 mm apart in Z.
        let mut pins = Vec::new();
        for (n, z) in [("1", 0.0), ("2", 5.0)] {
            let (id, c) = pn::add_pin(&s.doc, con, n, [3.0, 4.0, z], 0.5).unwrap();
            s.commit("pin", vec![c]).unwrap();
            pins.push(id);
        }
        // A connector's 2D window is optional: none until added; then it has the pins.
        assert!(w2::windows(&s.doc, con).is_empty());
        let (w, c) = w2::add_window(&s.doc, con);
        s.commit("window", vec![c]).unwrap();
        let at = |doc: &Document, w| -> Vec<Point> {
            pin_points(doc, w).iter().map(|p| placement(p).0).collect()
        };
        let first = at(&s.doc, w);
        assert_eq!(first.len(), 2);
        assert!(
            (first[0] - first[1]).length() < 1e-9,
            "overlapping: {first:?}"
        );
        // T10.27 AC: moving a pin in 3D leaves its 2D pin where it is.
        let turn = seized_geom::primitives::Placement {
            q: seized_geom::model3d::Quat::axis_angle(v3(1.0, 0.0, 0.0), 90.0),
            ..Default::default()
        };
        for p in &pins {
            let cs = w3::transform(&s.doc, s.doc.get(*p).unwrap(), &turn);
            s.commit("turn", cs).unwrap();
        }
        assert_eq!(at(&s.doc, w), first);
        // T10.24 AC (HPRT-040): a window added after turning shows them apart.
        let (w_2, c) = w2::add_window(&s.doc, con);
        s.commit("window", vec![c]).unwrap();
        let second = at(&s.doc, w_2);
        assert!(
            (second[0] - second[1]).length() > 4.9,
            "separated: {second:?}"
        );
        // A new 3D pin appears in both windows; a removed one leaves both.
        let (p3, c) = pn::add_pin(&s.doc, con, "3", [0.0, 0.0, 0.0], 0.5).unwrap();
        s.commit("pin", vec![c]).unwrap();
        assert_eq!(pin_points(&s.doc, w).len(), 3);
        assert_eq!(pin_points(&s.doc, w_2).len(), 3);
        s.commit("delete", vec![Change::Remove(p3)]).unwrap();
        assert_eq!(pin_points(&s.doc, w_2).len(), 2);
        // A grouped pin is one square.
        let (g, cs) = pn::add_group(&s.doc, con, None).unwrap();
        s.commit("group", cs).unwrap();
        let square: Vec<&Object> = pin_points(&s.doc, w)
            .into_iter()
            .filter(|p| source(p).0 == Some(g))
            .collect();
        assert_eq!(square.len(), 1);
        assert_eq!(square[0].text(SHAPE_KEY), "square");
    }

    #[test]
    fn an_end_point_cannot_be_deleted_or_renamed_in_2d_but_moves() {
        let (mut s, root) = library(&[ItemType::LeadingPart]);
        let lp = item(&mut s, root, ItemType::LeadingPart, "LP-1");
        let a = path(vec![v3(0.0, 0.0, 0.0), v3(20.0, 0.0, 0.0)]);
        let (_, cs) = w3::add_aux(&s.doc, lp, &a, &Placement::default(), "Way").unwrap();
        s.commit("path", cs).unwrap();
        let end = points(&s.doc, lp)[0].id;
        // T10.27 AC.
        assert!(remove(&s.doc, end).is_err());
        assert!(rename(&s.doc, end, "Other").is_err());
        let cs = move_to(&s.doc, end, pt(5.0, 6.0), 45.0).unwrap();
        s.commit("move", cs).unwrap();
        assert_eq!(placement(s.doc.get(end).unwrap()), (pt(5.0, 6.0), 45.0));
        // The default window stays (HPRT-027).
        let w = w2::windows(&s.doc, lp)[0].id;
        assert!(w2::remove_window(&s.doc, w).is_err());
    }

    #[test]
    fn a_custom_dimension_point_creates_no_dimension() {
        let (mut s, root) = library(&[ItemType::Connector, ItemType::Part]);
        let con = item(&mut s, root, ItemType::Connector, "C-1");
        let (w, c) = w2::add_window(&s.doc, con);
        s.commit("window", vec![c]).unwrap();
        let (d, c) = add_dimension_point(&s.doc, w, pt(30.0, 40.0), "").unwrap();
        s.commit("dimension point", vec![c]).unwrap();
        let o = s.doc.get(d).unwrap();
        assert_eq!(o.text(NAME_KEY), "D1");
        // Its length is the distance to the connecting point (at the origin).
        assert!((length(&s.doc, o) - 50.0).abs() < 1e-9);
        s.commit(
            "custom",
            vec![Change::set(
                d,
                CUSTOM_LENGTH_KEY,
                Value::Quantity(crate::units::Quantity::in_base(
                    crate::units::UnitGroup::Length,
                    75.0,
                )),
            )],
        )
        .unwrap();
        assert_eq!(placed_length(&s.doc, s.doc.get(d).unwrap()), 75.0);
        // T10.27 AC: automatic dimensioning measures from the connecting point only.
        assert_eq!(auto_dimension_points(&s.doc, w), vec![pt(0.0, 0.0)]);
        // Custom points are renamed and removed; a later sync keeps them.
        let c = rename(&s.doc, d, "Total").unwrap();
        s.commit("rename", vec![c]).unwrap();
        let (_, c) = pn::add_pin(&s.doc, con, "1", [0.0, 0.0, 0.0], 0.5).unwrap();
        s.commit("pin", vec![c]).unwrap();
        assert_eq!(s.doc.get(d).unwrap().text(NAME_KEY), "Total");
        let c = remove(&s.doc, d).unwrap();
        s.commit("remove", vec![c]).unwrap();
        // A mechanical part's symbol takes none.
        let part = item(&mut s, root, ItemType::Part, "P-1");
        let (pw, c) = w2::add_window(&s.doc, part);
        s.commit("window", vec![c]).unwrap();
        assert!(add_dimension_point(&s.doc, pw, pt(0.0, 0.0), "").is_err());
    }

    #[test]
    fn only_a_left_cable_drawing_window_serves_the_right_side_turned() {
        let (mut s, root) = library(&[ItemType::Connector]);
        let con = item(&mut s, root, ItemType::Connector, "C-1");
        let mut ws = Vec::new();
        for _ in 0..3 {
            let (w, c) = w2::add_window(&s.doc, con);
            s.commit("window", vec![c]).unwrap();
            ws.push(w);
        }
        use w2::Use::*;
        // The first window serves everything until others are set.
        for u in w2::Use::ALL {
            assert_eq!(
                w2::default_window(&s.doc, con, u).map(|(w, t)| (w.id, t)),
                Some((ws[0], 0.0))
            );
        }
        // T10.27 AC: windows 2 and 3 as left and right, then only left.
        for (w, u) in [(ws[1], CableLeft), (ws[2], CableRight)] {
            let c = w2::set_default(&s.doc, w, u).unwrap();
            s.commit("default", vec![c]).unwrap();
        }
        let of = |doc: &Document, u| w2::default_window(doc, con, u).map(|(w, t)| (w.id, t));
        assert_eq!(of(&s.doc, CableRight), Some((ws[2], 0.0)));
        assert_eq!(w2::defaults_of(&s.doc, ws[2]), vec![CableRight]);
        s.commit(
            "only left",
            vec![Change::SetProp {
                id: con,
                key: CableRight.key().into(),
                slot: 0,
                value: None,
            }],
        )
        .unwrap();
        assert_eq!(of(&s.doc, CableRight), Some((ws[1], 180.0)));
        assert_eq!(of(&s.doc, CableLeft), Some((ws[1], 0.0)));
        assert_eq!(of(&s.doc, Nailboard), Some((ws[0], 0.0)));
        // Window 3 now serves nothing.
        assert!(w2::defaults_of(&s.doc, ws[2]).is_empty());
    }

    #[test]
    fn a_header_with_a_text_bound_to_a_document_property_is_filled_when_placed() {
        use crate::formula::{Env, Formula, Scope, Step, Type};
        let (mut s, root) = library(&[ItemType::DrawingHeader]);
        let header = item(&mut s, root, ItemType::DrawingHeader, "H-1");
        // HPRT-038: one 2D window by default.
        let w = w2::windows(&s.doc, header)[0].id;
        let mut f = Formula::default();
        f.push(Step::Property {
            scope: Scope::Document,
            key: "harness_doc.name".into(),
            name: "Name".into(),
            ty: Type::Text,
        })
        .unwrap();
        f.push(Step::Prefix("Drawing ".into())).unwrap();
        let (_, c) =
            crate::graphics::new_element(w, seized_geom::Shape::rect(pt(0.0, 0.0), pt(80.0, 20.0)));
        s.commit("frame", vec![c]).unwrap();
        let (_, c) = crate::text::new_text(
            w,
            pt(2.0, 2.0),
            [(crate::text::CONTENT_KEY, Value::Text("Title".into()))],
        );
        s.commit("title", vec![c]).unwrap();
        let (_, c) = crate::text::new_text(
            w,
            pt(2.0, 12.0),
            [(crate::formula::FORMULA_KEY, f.to_value())],
        );
        s.commit("bound", vec![c]).unwrap();
        // A page and a document named "Main harness" to place it in.
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root);
        let page_id = page.id;
        let mut document = Object::new("harness_doc_test");
        document
            .props
            .insert_raw("harness_doc.name", 0, Value::Text("Main harness".into()));
        let fmt = crate::value::DisplayFormat::new(
            crate::value::Lang::new("en"),
            crate::value::Lang::new("en"),
        );
        let doc = &s.doc;
        let env = Env {
            doc,
            object: None,
            part: doc.get(header),
            document: Some(&document),
            project: None,
            format: &fmt,
        };
        let cs = w2::place(doc, header, page_id, pt(100.0, 100.0), &env).unwrap();
        let mut placed = Document::new();
        placed.insert(page);
        for o in cs {
            placed.insert(o);
        }
        let texts: Vec<String> = placed
            .children(page_id)
            .filter(|o| o.class == crate::props::class::TEXT)
            .map(|o| match o.get(crate::text::CONTENT_KEY) {
                Some(Value::MlText(m)) => m.0.values().next().cloned().unwrap_or_default(),
                Some(Value::Text(t)) => t.clone(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(texts.len(), 2);
        assert!(texts.contains(&"Title".to_string()));
        assert!(texts.contains(&"Drawing Main harness".to_string()));
        // The frame's lower left corner came to the point.
        let frame = placed
            .children(page_id)
            .find(|o| o.class != crate::props::class::TEXT)
            .and_then(crate::graphics::shape_of)
            .unwrap()
            .bounds();
        assert_eq!((frame.min.x, frame.min.y), (100.0, 100.0));
    }
}
