//! Cable trays (T10.49; spec HWS-026): virtual routing carriers drawn as paths with a
//! width, a height and a bending radius, never resized by what runs through them; placed in
//! horizontal and vertical modes; a tray started or ended on another tray splits it and
//! makes a junction belonging to none of them; Split on a control point; Straighten path;
//! Currently filled; the routing direction of their content.

use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::harness_path::Interpolation;

pub const WIDTH_KEY: &str = "harness_path.tray_width";
pub const HEIGHT_KEY: &str = "harness_path.tray_height";
/// The up direction at placement, `x y z`: later changes of the setting do not turn
/// placed trays (HWS-026).
pub const UP_KEY: &str = "harness_path.tray_up";
/// The routing direction of the content (HWS-026, Advanced), a [`Direction`] key.
pub const DIRECTION_KEY: &str = "harness_path.routing_direction";
/// How opaque a tray is drawn, 0 … 1 (HWS-026: reduced to inspect its content).
pub const OPACITY_KEY: &str = "harness_path.tray_opacity";
pub const DEFAULT_OPACITY: f64 = 0.6;
/// A junction of trays (HWS-026): at a point, belonging to none of them.
pub const JUNCTION_CLASS: &str = "harness_tray_junction";
/// The trays meeting at a junction, ids one per line.
pub const JUNCTION_TRAYS_KEY: &str = "harness_tray_junction.trays";
pub const JUNCTION_AT_KEYS: [&str; 3] = [
    "harness_tray_junction.x",
    "harness_tray_junction.y",
    "harness_tray_junction.z",
];

/// The way a tray's content is laid out, seen from its first control point with the tray
/// facing up (HWS-026): the corner or side it fills from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    #[default]
    BottomLeft,
    BottomCentre,
    BottomRight,
    Right,
    TopRight,
    TopCentre,
    TopLeft,
    Left,
}

impl Direction {
    pub const ALL: [Direction; 8] = [
        Direction::BottomLeft,
        Direction::BottomCentre,
        Direction::BottomRight,
        Direction::Right,
        Direction::TopRight,
        Direction::TopCentre,
        Direction::TopLeft,
        Direction::Left,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Direction::BottomLeft => "bottom_left",
            Direction::BottomCentre => "bottom_centre",
            Direction::BottomRight => "bottom_right",
            Direction::Right => "right",
            Direction::TopRight => "top_right",
            Direction::TopCentre => "top_centre",
            Direction::TopLeft => "top_left",
            Direction::Left => "left",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Direction::BottomLeft => "Bottom left",
            Direction::BottomCentre => "Bottom centre",
            Direction::BottomRight => "Bottom right",
            Direction::Right => "Right",
            Direction::TopRight => "Top right",
            Direction::TopCentre => "Top centre",
            Direction::TopLeft => "Top left",
            Direction::Left => "Left",
        }
    }

    pub fn of(key: &str) -> Direction {
        Direction::ALL
            .into_iter()
            .find(|d| d.key() == key)
            .unwrap_or_default()
    }
}

/// A tray's dimensions, chosen at placement (HWS-026), mm, and the up direction then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tray {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub up: [f64; 3],
}

impl Default for Tray {
    fn default() -> Tray {
        Tray {
            width: 100.0,
            height: 60.0,
            radius: 50.0,
            up: [0.0, 0.0, 1.0],
        }
    }
}

/// The two placement modes (HWS-026), switchable after the first point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Horizontal,
    Vertical,
}

fn v(p: [f64; 3]) -> Vec3 {
    v3(p[0], p[1], p[2])
}

fn a(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

/// Point `p` held to `mode` after the points `placed` (HWS-026): horizontally, at the last
/// point's height along `up`; vertically, in the upright plane through the last two
/// points. Without enough points before it, `p` as it is.
pub fn constrain(mode: Mode, up: [f64; 3], placed: &[[f64; 3]], p: [f64; 3]) -> [f64; 3] {
    let up = v(up).normalized();
    let q = v(p);
    match (mode, placed) {
        (Mode::Horizontal, [.., last]) => a(q - up * (q - v(*last)).dot(up)),
        (Mode::Vertical, [.., b, c]) => {
            let along = v(*c) - v(*b);
            let flat = along - up * along.dot(up);
            if flat.length() < 1e-9 {
                return p;
            }
            let n = flat.cross(up).normalized();
            a(q - n * (q - v(*c)).dot(n))
        }
        _ => p,
    }
}

/// Point `p` held to go on level after a vertical one (HWS-026): straight ahead of the last
/// two points, at the last one's height, so that the curve levels out before it turns.
pub fn level(up: [f64; 3], placed: &[[f64; 3]], p: [f64; 3]) -> [f64; 3] {
    constrain(
        Mode::Horizontal,
        up,
        placed,
        constrain(Mode::Vertical, up, placed, p),
    )
}

/// Point `p` held to the line leaving the last of `placed` at `angle` degrees from the way it
/// was reached (from the X axis for the second point), about `up` (HWS-026).
pub fn at_angle(up: [f64; 3], placed: &[[f64; 3]], angle: f64, p: [f64; 3]) -> [f64; 3] {
    let Some(last) = placed.last().map(|p| v(*p)) else {
        return p;
    };
    let up = v(up).normalized();
    let flat = |d: Vec3| d - up * d.dot(up);
    let mut ahead = match placed {
        [.., b, c] => flat(v(*c) - v(*b)),
        _ => flat(v3(1.0, 0.0, 0.0)),
    };
    if ahead.length() < 1e-9 {
        ahead = flat(v3(0.0, 1.0, 0.0));
    }
    let ahead = ahead.normalized();
    let (sin, cos) = angle.to_radians().sin_cos();
    let d = ahead * cos + up.cross(ahead) * sin;
    a(last + d * (v(p) - last).dot(d).max(0.0))
}

/// Whether path `o` is a cable tray.
pub fn is_tray(o: &Object) -> bool {
    o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == PathKind::Tray.key()
}

fn tray(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| is_tray(o))
        .ok_or_else(|| "Choose a cable tray".to_string())
}

fn dec(o: &Object, k: &str, d: f64) -> f64 {
    o.get(k).and_then(Value::as_dec).unwrap_or(d)
}

/// Tray `o`'s dimensions.
pub fn dimensions(o: &Object) -> Tray {
    let d = Tray::default();
    let up: Vec<f64> = o
        .text(UP_KEY)
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    Tray {
        width: dec(o, WIDTH_KEY, d.width),
        height: dec(o, HEIGHT_KEY, d.height),
        radius: dec(o, hpa::RADIUS_KEY, d.radius),
        up: match up[..] {
            [x, y, z] => [x, y, z],
            _ => d.up,
        },
    }
}

fn set_dimensions(id: ObjectId, t: Tray) -> Vec<Change> {
    vec![
        Change::set(id, WIDTH_KEY, Value::Dec(t.width)),
        Change::set(id, HEIGHT_KEY, Value::Dec(t.height)),
        Change::set(id, hpa::RADIUS_KEY, Value::Dec(t.radius)),
        set_up(id, t.up),
    ]
}

/// Tray or duct `id` with its open side to `up`.
pub(crate) fn set_up(id: ObjectId, up: [f64; 3]) -> Change {
    let [x, y, z] = up;
    Change::set(id, UP_KEY, Value::Text(format!("{x} {y} {z}")))
}

/// Where point `p` lies on a tray of `document` within the connection threshold: the tray,
/// and the segment it lies in, or `None` for the segment when it is one of the tray's ends.
fn on_tray(doc: &Document, document: ObjectId, p: [f64; 3]) -> Option<(ObjectId, Option<usize>)> {
    let tol = hr::threshold(doc, document);
    let q = v(p);
    for o in doc.children(document).filter(|o| is_tray(o)) {
        let pts = hpa::points(doc, o);
        let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
            continue;
        };
        if (first.at - q).length() <= tol || (last.at - q).length() <= tol {
            return Some((o.id, None));
        }
        for (k, w) in pts.windows(2).enumerate() {
            let d = w[1].at - w[0].at;
            let len = d.length();
            if len < 1e-9 {
                continue;
            }
            let t = (q - w[0].at).dot(d) / (len * len);
            if (0.0..=1.0).contains(&t) && (w[0].at + d * t - q).length() <= tol {
                return Some((o.id, Some(k)));
            }
        }
    }
    None
}

/// The changes adding a junction of `trays` at `at`.
fn junction(document: ObjectId, trays: &[ObjectId], at: [f64; 3]) -> (ObjectId, Change) {
    let mut j = Object::new(JUNCTION_CLASS);
    j.parent = Some(document);
    let ids: Vec<String> = trays.iter().map(|t| t.0.to_string()).collect();
    j.props
        .insert_raw(JUNCTION_TRAYS_KEY, 0, Value::Text(ids.join("\n")));
    for (k, x) in JUNCTION_AT_KEYS.iter().zip(at) {
        j.props.insert_raw(k, 0, Value::Dec(x));
    }
    (j.id, Change::Insert(j))
}

/// The trays meeting at junction `j`.
pub fn junction_trays(j: &Object) -> Vec<ObjectId> {
    j.text(JUNCTION_TRAYS_KEY)
        .lines()
        .filter_map(ObjectId::parse)
        .collect()
}

/// Where junction `j` is.
pub fn junction_at(j: &Object) -> [f64; 3] {
    JUNCTION_AT_KEYS.map(|k| dec(j, k, 0.0))
}

/// A junction's size (HWS-026): as tall as its tallest tray, as wide as its widest; it has
/// none of its own and changes with the trays.
pub fn junction_size(doc: &Document, j: &Object) -> (f64, f64) {
    junction_trays(j)
        .iter()
        .filter_map(|t| doc.get(*t))
        .map(dimensions)
        .fold((0.0, 0.0), |(w, h), t| {
            (f64::max(w, t.width), f64::max(h, t.height))
        })
}

/// What has to move with junctions whose trays moved, or that moved themselves, from `before`
/// to `after`: the junction and the ends of all its trays stay together (HWS-026).
pub(crate) fn follow(before: &Document, after: &Document) -> Vec<Change> {
    let mut out = Vec::new();
    for j in after.of_class(JUNCTION_CLASS) {
        let Some(old) = before.get(j.id).map(junction_at) else {
            continue;
        };
        let tol = j.parent.map_or(0.0, |d| hr::threshold(before, d)).max(1e-6);
        // The ends that met there, and where they are now.
        let ends: Vec<(ObjectId, hpa::EndSide, [f64; 3])> = junction_trays(j)
            .into_iter()
            .flat_map(|t| [(t, hpa::EndSide::A), (t, hpa::EndSide::B)])
            .filter_map(|(t, side)| {
                let End::Free(was) = hpa::end(before.get(t)?, side) else {
                    return None;
                };
                let End::Free(is) = hpa::end(after.get(t)?, side) else {
                    return None;
                };
                ((v(was) - v(old)).length() <= tol).then_some((t, side, is))
            })
            .collect();
        let far = |p: [f64; 3]| (v(p) - v(old)).length() > tol;
        let now = junction_at(j);
        let to = if far(now) {
            now
        } else {
            match ends.iter().find(|e| far(e.2)) {
                Some(e) => e.2,
                None => continue,
            }
        };
        for (k, x) in JUNCTION_AT_KEYS.iter().zip(to) {
            out.push(Change::set(j.id, k, Value::Dec(x)));
        }
        for (t, side, _) in ends {
            out.extend(hpa::end_changes(t, side, End::Free(to)));
        }
    }
    out
}

/// Split cable tray (HWS-026): tray `id` split at its inner control point `cp` into two
/// trays joined by a junction there.
pub fn split(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    cp: ObjectId,
) -> Result<(ObjectId, Vec<Change>), String> {
    tray(doc, id)?;
    let at = hpa::CP_POSITION_KEYS.map(|k| doc.get(cp).map_or(0.0, |c| dec(c, k, 0.0)));
    let (new, mut out) = crate::harness_organizers::split(doc, document, id, cp)?;
    out.push(junction(document, &[id, new], at).1);
    Ok((new, out))
}

/// Tray `id` split where point `at` lies in its segment `k`: a control point inserted there
/// first, then split.
fn split_at(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
    k: usize,
    at: [f64; 3],
) -> Result<(ObjectId, Vec<Change>), String> {
    let cps = hpa::control_points(doc, id);
    let mut out = Vec::new();
    // Control point k - 1 ends segment k's start; the new one goes after it.
    for (n, c) in cps.iter().enumerate().skip(k) {
        out.push(Change::set(
            c.id,
            hpa::CP_ORDER_KEY,
            Value::Int(n as i64 + 1),
        ));
    }
    let mut c = Object::new(hpa::CONTROL_POINT_CLASS);
    c.parent = Some(id);
    for (key, x) in hpa::CP_POSITION_KEYS.iter().zip(at) {
        c.props.insert_raw(key, 0, Value::Dec(x));
    }
    c.props
        .insert_raw(hpa::CP_ORDER_KEY, 0, Value::Int(k as i64));
    let cp = c.id;
    out.push(Change::Insert(c));
    let mut work = doc.clone();
    crate::command::apply_raw(&mut work, out.clone());
    let (new, rest) = crate::harness_organizers::split(&work, document, id, cp)?;
    out.extend(rest);
    Ok((new, out))
}

/// Whether the last two of `points` keep to what a tray does (HWS-026): level, or within the
/// upright plane it came in.
fn runs_on(up: Vec3, points: &[Vec3]) -> bool {
    let level = |d: Vec3| d.dot(up).abs() <= 1e-6 * d.length().max(1.0);
    match points {
        [.., a, b, c] => {
            let (before, last) = (*b - *a, *c - *b);
            let side = (before - up * before.dot(up)).cross(up);
            level(last) || last.dot(side).abs() <= 1e-6 * last.length() * side.length()
        }
        _ => true,
    }
}

/// Merge control points of two trays (HPRJ-077): the end of tray `moved` nearest to its
/// place goes to the point of tray `kept`, where the two meet in a junction; `kept` is split
/// where the point is no end of it.
pub(crate) fn join(
    doc: &Document,
    document: ObjectId,
    (kept, at): (ObjectId, Vec3),
    (moved, from): (ObjectId, Vec3),
) -> Result<Vec<Change>, String> {
    let near = |p: Vec3, q: Vec3| (p - q).length() <= hr::threshold(doc, document);
    let o = tray(doc, moved)?;
    let mut points: Vec<Vec3> = hpa::points(doc, o).iter().map(|p| p.at).collect();
    let start = points.first().is_some_and(|p| near(*p, from));
    if start {
        points.reverse();
    }
    let last = points.last_mut().ok_or("The cable tray has no points")?;
    if !near(*last, from) {
        return Err("Choose an end of the cable tray that is moved".into());
    }
    *last = at;
    let up = v(dimensions(o).up).normalized();
    if !runs_on(up, &points) {
        return Err("The cable tray would neither run level nor climb straight on".into());
    }
    let side = if start {
        hpa::EndSide::A
    } else {
        hpa::EndSide::B
    };
    let mut out = hpa::end_changes(moved, side, End::Free(a(at)));
    // Into the junction that is there already.
    let there = doc
        .children(document)
        .find(|j| j.class == JUNCTION_CLASS && near(v(junction_at(j)), at));
    if let Some(j) = there {
        let mut trays: Vec<String> = junction_trays(j).iter().map(ObjectId::to_string).collect();
        trays.push(moved.to_string());
        let trays = Value::Text(trays.join("\n"));
        out.push(Change::set(j.id, JUNCTION_TRAYS_KEY, trays));
        return Ok(out);
    }
    let inner = hpa::control_points(doc, kept).into_iter().find(|c| {
        let p = hpa::CP_POSITION_KEYS.map(|k| dec(c, k, 0.0));
        near(v(p), at)
    });
    let mut trays = vec![kept, moved];
    if let Some(c) = inner {
        let (new, cs) = crate::harness_organizers::split(doc, document, kept, c.id)?;
        out.extend(cs);
        trays.push(new);
    }
    out.push(junction(document, &trays, a(at)).1);
    Ok(out)
}

/// Place a cable tray (HWS-026) of dimensions `t` through `points` (at least two). An end
/// on another tray joins it by a junction: inside that tray, which is split there (three
/// trays, one junction); at its end, the two trays.
pub fn place(
    doc: &Document,
    document: ObjectId,
    t: Tray,
    points: &[[f64; 3]],
) -> Result<(ObjectId, Vec<Change>), String> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Err("A cable tray needs two points".into());
    };
    if points.len() < 2 {
        return Err("A cable tray needs two points".into());
    }
    if t.width <= 0.0 || t.height <= 0.0 || t.radius < 0.0 {
        return Err("Width and height must be positive".into());
    }
    let mut d = Draft::new(PathKind::Tray, Interpolation::RoundedCorners);
    d.start = Some(End::Free(*first));
    d.points = points[1..points.len() - 1].to_vec();
    let (id, mut out) = hpa::finish(doc, document, &d, End::Free(*last), None)?;
    out.extend(set_dimensions(id, t));
    let mut work = doc.clone();
    for p in [*first, *last] {
        // Found in the document before this tray, so it never joins itself.
        let Some((other, seg)) = on_tray(&work, document, p) else {
            continue;
        };
        let trays = match seg {
            Some(k) => {
                let (new, cs) = split_at(&work, document, other, k, p)?;
                crate::command::apply_raw(&mut work, cs.clone());
                out.extend(cs);
                vec![other, new, id]
            }
            None => vec![other, id],
        };
        out.push(junction(document, &trays, p).1);
    }
    Ok((id, out))
}

/// The changes giving tray `id` the height `h`: its path runs along its bottom, so its
/// points move when the document holds the middle or the top in place (HDOC-073).
pub fn set_height(doc: &Document, id: ObjectId, h: f64) -> Result<Vec<Change>, String> {
    use crate::harness_doc_prefs as prefs;
    let o = tray(doc, id)?;
    if h <= 0.0 {
        return Err("Width and height must be positive".into());
    }
    let t = dimensions(o);
    let grows = h - t.height;
    let pin = o
        .parent
        .and_then(|d| doc.get(d))
        .map(|d| prefs::text(d, prefs::HEIGHT_PIN_KEY))
        .unwrap_or_default();
    let down = match pin.as_str() {
        prefs::PIN_CENTRE => grows / 2.0,
        prefs::PIN_TOP => grows,
        _ => 0.0,
    };
    let mut out = vec![Change::set(id, HEIGHT_KEY, Value::Dec(h))];
    if down == 0.0 {
        return Ok(out);
    }
    let by = v(t.up).normalized() * -down;
    for c in hpa::control_points(doc, id) {
        let p = v(hpa::CP_POSITION_KEYS.map(|k| dec(c, k, 0.0))) + by;
        for (k, x) in hpa::CP_POSITION_KEYS.iter().zip(a(p)) {
            out.push(Change::set(c.id, k, Value::Dec(x)));
        }
    }
    for side in [hpa::EndSide::A, hpa::EndSide::B] {
        if let End::Free(p) = hpa::end(o, side) {
            out.extend(hpa::end_changes(id, side, End::Free(a(v(p) + by))));
        }
    }
    Ok(out)
}

/// Straighten path (HWS-026): tray `id`'s control points brought to its start's height
/// along its up direction, so a move along it no longer drags a section.
pub fn straighten(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let o = tray(doc, id)?;
    let up = v(dimensions(o).up).normalized();
    let start = hpa::points(doc, o)
        .first()
        .map(|p| p.at)
        .ok_or("The tray has no points")?;
    let mut out = Vec::new();
    for c in hpa::control_points(doc, id) {
        let p = v(hpa::CP_POSITION_KEYS.map(|k| dec(c, k, 0.0)));
        let q = p - up * (p - start).dot(up);
        for (k, x) in hpa::CP_POSITION_KEYS.iter().zip(a(q)) {
            out.push(Change::set(c.id, k, Value::Dec(x)));
        }
    }
    Ok(out)
}

/// Currently filled (HWS-026), percent: the cross-sections of what is routed through tray
/// `o` over the tray's; spacing is not counted, so it may read below 100 % when the
/// content overflows.
pub fn filled(doc: &Document, document: ObjectId, o: &Object) -> f64 {
    let t = dimensions(o);
    let content: f64 = hr::content(doc, document, o.id)
        .iter()
        .filter_map(|c| doc.get(*c))
        .map(|c| {
            let d = hr::outside(doc, c);
            std::f64::consts::PI * d * d / 4.0
        })
        .fold(0.0, |s, x| s + x);
    100.0 * content / (t.width * t.height)
}

/// Tray `o`'s opacity.
pub fn opacity(o: &Object) -> f64 {
    dec(o, OPACITY_KEY, DEFAULT_OPACITY).clamp(0.0, 1.0)
}

/// The changes setting tray `id`'s routing direction.
pub fn set_direction(doc: &Document, id: ObjectId, d: Direction) -> Result<Change, String> {
    tray(doc, id)?;
    Ok(Change::set(id, DIRECTION_KEY, Value::Text(d.key().into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn trays(doc: &Document, document: ObjectId) -> Vec<&Object> {
        doc.children(document).filter(|o| is_tray(o)).collect()
    }

    #[test]
    fn a_tray_started_on_another_makes_three_trays_and_one_junction_as_tall_as_the_taller() {
        let (mut doc, document) = fixture();
        let low = Tray {
            height: 40.0,
            ..Tray::default()
        };
        let (first, cs) =
            place(&doc, document, low, &[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]).unwrap();
        apply_raw(&mut doc, cs);
        let tall = Tray {
            height: 80.0,
            width: 50.0,
            ..Tray::default()
        };
        let (_, cs) = place(
            &doc,
            document,
            tall,
            &[[400.0, 0.0, 0.0], [400.0, 600.0, 0.0]],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(trays(&doc, document).len(), 3);
        let js: Vec<&Object> = doc
            .children(document)
            .filter(|o| o.class == JUNCTION_CLASS)
            .collect();
        assert_eq!(js.len(), 1);
        assert_eq!(junction_trays(js[0]).len(), 3);
        assert_eq!(junction_size(&doc, js[0]), (100.0, 80.0));
        assert_eq!(junction_at(js[0]), [400.0, 0.0, 0.0]);
        // The first tray now ends at the junction; the split-off one runs on from it.
        let pts = hpa::points(&doc, doc.get(first).unwrap());
        assert!((pts.last().unwrap().at - v3(400.0, 0.0, 0.0)).length() < 1e-9);
        // The trays keep their own dimensions: none resized.
        assert_eq!(dimensions(doc.get(first).unwrap()).height, 40.0);
    }

    #[test]
    fn a_tray_ended_on_another_tray_s_end_joins_the_two() {
        let (mut doc, document) = fixture();
        let (_, cs) = place(
            &doc,
            document,
            Tray::default(),
            &[[0.0; 3], [500.0, 0.0, 0.0]],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let (_, cs) = place(
            &doc,
            document,
            Tray::default(),
            &[[500.0, 0.0, 0.0], [500.0, 500.0, 0.0]],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(trays(&doc, document).len(), 2);
        let j = doc
            .children(document)
            .find(|o| o.class == JUNCTION_CLASS)
            .unwrap();
        assert_eq!(junction_trays(j).len(), 2);
    }

    #[test]
    fn split_makes_two_trays_joined_by_a_junction_and_straighten_levels_the_points() {
        let (mut doc, document) = fixture();
        let (id, cs) = place(
            &doc,
            document,
            Tray::default(),
            &[
                [0.0; 3],
                [300.0, 0.0, 20.0],
                [600.0, 0.0, 0.0],
                [900.0, 0.0, 0.0],
            ],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let cs = straighten(&doc, id).unwrap();
        apply_raw(&mut doc, cs);
        let pts = hpa::points(&doc, doc.get(id).unwrap());
        assert!(pts.iter().all(|p| p.at.z.abs() < 1e-9));
        let cp = hpa::control_points(&doc, id)[1].id;
        let (new, cs) = split(&doc, document, id, cp).unwrap();
        apply_raw(&mut doc, cs);
        assert!(is_tray(doc.get(new).unwrap()));
        assert_eq!(
            dimensions(doc.get(new).unwrap()),
            dimensions(doc.get(id).unwrap())
        );
        let j = doc
            .children(document)
            .find(|o| o.class == JUNCTION_CLASS)
            .unwrap();
        assert_eq!(junction_trays(j), vec![id, new]);
    }

    #[test]
    fn a_bundle_auto_routes_into_a_tray_only_with_into_cable_trays() {
        let (mut doc, document) = fixture();
        let (t, cs) = place(
            &doc,
            document,
            Tray::default(),
            &[[0.0; 3], [800.0, 0.0, 0.0]],
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let mut d = Draft::new(PathKind::Bundle, Interpolation::Spline);
        d.start = Some(End::Free([0.0, 0.0, 30.0]));
        let (b, cs) = hpa::finish(&doc, document, &d, End::Free([800.0, 0.0, 30.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        let bundles = hr::Targets {
            into_bundles: true,
            ..hr::Targets::default()
        };
        assert!(hr::auto_route(&doc, document, b, &bundles).is_err());
        let trays = hr::Targets {
            into_trays: true,
            ..hr::Targets::default()
        };
        let cs = hr::auto_route(&doc, document, b, &trays).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(hr::content(&doc, document, t), vec![b]);
        // A tray is never resized by what it holds.
        assert_eq!(dimensions(doc.get(t).unwrap()), Tray::default());
        assert!(doc.get(t).unwrap().get(hpa::DIAMETER_KEY).is_none());
    }

    #[test]
    fn after_a_vertical_point_the_curve_levels_out_and_an_angle_holds_the_way() {
        let up = [0.0, 0.0, 1.0];
        let placed = [[0.0; 3], [100.0, 0.0, 0.0], [150.0, 0.0, 80.0]];
        assert_eq!(level(up, &placed, [220.0, 40.0, 10.0]), [220.0, 0.0, 80.0]);
        let near = |a: [f64; 3], b: [f64; 3]| (v(a) - v(b)).length() < 1e-9;
        let p = at_angle(up, &placed[..2], 90.0, [130.0, 60.0, 5.0]);
        assert!(near(p, [100.0, 60.0, 0.0]), "{p:?}");
        let p = at_angle(up, &placed[..1], 45.0, [10.0, 0.0, 0.0]);
        assert!(near(p, [5.0, 5.0, 0.0]), "{p:?}");
    }

    #[test]
    fn a_junction_and_its_trays_move_together() {
        let (mut doc, document) = fixture();
        for pts in [
            [[0.0; 3], [400.0, 0.0, 0.0]],
            [[200.0, 0.0, 0.0], [200.0, 300.0, 0.0]],
        ] {
            let (_, cs) = place(&doc, document, Tray::default(), &pts).unwrap();
            apply_raw(&mut doc, cs);
        }
        let j = doc.of_class(JUNCTION_CLASS).next().unwrap().id;
        let to = [220.0, 30.0, 0.0];
        let t = trays(&doc, document)
            .into_iter()
            .find(|t| hpa::end(t, hpa::EndSide::B) == End::Free([200.0, 0.0, 0.0]))
            .unwrap()
            .id;
        let cs = hpa::end_changes(t, hpa::EndSide::B, End::Free(to));
        let cs = crate::harness_follow::settled(&doc, cs);
        apply_raw(&mut doc, cs);
        assert_eq!(junction_at(doc.get(j).unwrap()), to);
        let meet = trays(&doc, document)
            .iter()
            .flat_map(|t| [hpa::EndSide::A, hpa::EndSide::B].map(|s| hpa::end(t, s)))
            .filter(|e| *e == End::Free(to))
            .count();
        assert_eq!(meet, 3);
    }

    #[test]
    fn horizontal_and_vertical_modes_hold_the_point() {
        let up = [0.0, 0.0, 1.0];
        assert_eq!(
            constrain(Mode::Horizontal, up, &[[0.0, 0.0, 5.0]], [10.0, 3.0, 40.0]),
            [10.0, 3.0, 5.0]
        );
        // Upright plane through the last two horizontal points (along X): Y is held.
        assert_eq!(
            constrain(
                Mode::Vertical,
                up,
                &[[0.0; 3], [100.0, 0.0, 0.0]],
                [120.0, 7.0, 50.0]
            ),
            [120.0, 0.0, 50.0]
        );
        assert_eq!(
            constrain(Mode::Vertical, up, &[[0.0; 3]], [1.0, 2.0, 3.0]),
            [1.0, 2.0, 3.0]
        );
    }

    #[test]
    fn currently_filled_is_the_content_cross_section_over_the_tray_s() {
        let (mut doc, document) = fixture();
        let t = Tray {
            width: 10.0,
            height: 10.0,
            ..Tray::default()
        };
        let (id, cs) = place(&doc, document, t, &[[0.0; 3], [500.0, 0.0, 0.0]]).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(filled(&doc, document, doc.get(id).unwrap()), 0.0);
        // A bundle of 10 mm routed through it.
        let mut d = Draft::new(PathKind::Bundle, Interpolation::Spline);
        d.start = Some(End::Free([0.0; 3]));
        let (b, cs) = hpa::finish(&doc, document, &d, End::Free([500.0, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        apply_raw(
            &mut doc,
            vec![
                Change::set(b, hpa::DIAMETER_KEY, Value::Dec(10.0)),
                hr::set_routed(
                    b,
                    &[hr::Segment {
                        organizer: id,
                        index: 0,
                    }],
                ),
            ],
        );
        let f = filled(&doc, document, doc.get(id).unwrap());
        assert!((f - 25.0 * std::f64::consts::PI).abs() < 1e-9, "{f}");
    }
}
