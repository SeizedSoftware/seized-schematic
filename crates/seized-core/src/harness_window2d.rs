//! A library part's 2D windows (T10.23, ADR-0160; spec HLIB-057, HLIB-058, HLIB-059,
//! HLIB-060, HLIB-064): symbol drawings in the page-graphics model (ADR-0007) under the part,
//! each a page-like object holding its elements, groups (ADR-0011) and stacking order, with
//! its background size and global grid; the element commands that differ from pages (flip
//! about the selection keeping texts readable, rotation and scale as properties), the grid
//! modes' snapping, and the shapes pages do not draw (rectangular grids, ellipses by their
//! axes).

use seized_geom::{Point, Shape, Transform, pt};

use crate::command::Change;
use crate::graphics;
use crate::groups;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A 2D window (HLIB-057), under its part.
pub const WINDOW_CLASS: &str = "harness_w2d";
pub const NAME_KEY: &str = "harness_w2d.name";
/// The background's size, mm (HLIB-059): not part of the drawing, never placed with it.
pub const WIDTH_KEY: &str = "harness_w2d.width";
pub const HEIGHT_KEY: &str = "harness_w2d.height";
pub const BACKGROUND_SHOWN_KEY: &str = "harness_w2d.background_shown";
/// The global grid's distances, mm; both 0 hides it and frees movement (HLIB-059).
pub const GRID_X_KEY: &str = "harness_w2d.grid_x";
pub const GRID_Y_KEY: &str = "harness_w2d.grid_y";
pub const GRID_MODE_KEY: &str = "harness_w2d.grid_mode";
/// An element's (or group's) name, flags, rotation and scale in a 2D window (HLIB-064).
pub const ELEMENT_NAME_KEY: &str = "harness_w2d.element_name";
pub const SELECTABLE_KEY: &str = "harness_w2d.selectable";
pub const HIGHLIGHTABLE_KEY: &str = "harness_w2d.highlightable";
pub const ROTATION_KEY: &str = "harness_w2d.rotation";
pub const SCALE_KEY: &str = "harness_w2d.scale";
/// The window's connecting point (HPRT-042): where the longest wire's end meets the symbol
/// and the direction it comes in, degrees; every window has exactly one, at the origin
/// pointing right unless moved or turned.
pub const CP_X_KEY: &str = "harness_w2d.cp_x";
pub const CP_Y_KEY: &str = "harness_w2d.cp_y";
pub const CP_ROTATION_KEY: &str = "harness_w2d.cp_rotation";

/// A merged group (HPRT-047): one aggregate, moved as a whole but not expanded or edited
/// until exploded. Imported symbols arrive as one, named after their file (HPRT-046).
pub const MERGED_KEY: &str = "harness_w2d.merged";

/// The background presets (HLIB-059), landscape, mm.
pub const PRESETS: [(&str, f64, f64); 5] = [
    ("A4", 297.0, 210.0),
    ("A3", 420.0, 297.0),
    ("A2", 594.0, 420.0),
    ("A1", 841.0, 594.0),
    ("A0", 1189.0, 841.0),
];

/// The grid modes (HLIB-059).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridMode {
    /// Grid hidden, no snapping.
    #[default]
    Free,
    /// Snap to other objects' key points only.
    KeyPoints,
    /// Grid hidden, snapping to it.
    InvisibleGrid,
    /// Grid shown, no snapping.
    FreeGrid,
    /// Grid shown, snapping to it.
    VisibleGrid,
}

impl GridMode {
    pub const ALL: [GridMode; 5] = [
        GridMode::Free,
        GridMode::KeyPoints,
        GridMode::InvisibleGrid,
        GridMode::FreeGrid,
        GridMode::VisibleGrid,
    ];

    pub fn key(self) -> &'static str {
        match self {
            GridMode::Free => "free",
            GridMode::KeyPoints => "key_points",
            GridMode::InvisibleGrid => "invisible_grid",
            GridMode::FreeGrid => "free_grid",
            GridMode::VisibleGrid => "visible_grid",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GridMode::Free => "Free drawing",
            GridMode::KeyPoints => "Key points",
            GridMode::InvisibleGrid => "Invisible grid",
            GridMode::FreeGrid => "Free grid",
            GridMode::VisibleGrid => "Visible grid",
        }
    }

    pub fn of(key: &str) -> GridMode {
        GridMode::ALL
            .into_iter()
            .find(|m| m.key() == key)
            .unwrap_or_default()
    }

    pub fn shows_grid(self) -> bool {
        matches!(self, GridMode::FreeGrid | GridMode::VisibleGrid)
    }

    pub fn snaps_to_grid(self) -> bool {
        matches!(self, GridMode::InvisibleGrid | GridMode::VisibleGrid)
    }
}

fn dec(o: &Object, key: &str, default: f64) -> f64 {
    o.get(key).and_then(Value::as_dec).unwrap_or(default)
}

/// The windows of part `part`, in creation order.
pub fn windows(doc: &Document, part: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(part)
        .filter(|o| o.class == WINDOW_CLASS)
        .collect();
    v.sort_by_key(|o| o.id);
    v
}

/// Adds a 2D window to part `part` (HLIB-057, Ctrl+F2): A4 background shown, grid 5 mm
/// hidden in free drawing mode. Its connecting point (HPRT-042) starts at the origin
/// pointing right; a special component's at the background's centre (HPRT-018).
pub fn add_window(doc: &Document, part: ObjectId) -> (ObjectId, Change) {
    let n = windows(doc, part).len() + 1;
    let mut o = Object::new(WINDOW_CLASS);
    o.parent = Some(part);
    let (_, w, h) = PRESETS[0];
    for (k, v) in [
        (NAME_KEY, Value::Text(format!("2D window {n}"))),
        (WIDTH_KEY, Value::Dec(w)),
        (HEIGHT_KEY, Value::Dec(h)),
        (BACKGROUND_SHOWN_KEY, Value::Bool(true)),
        (GRID_X_KEY, Value::Dec(5.0)),
        (GRID_Y_KEY, Value::Dec(5.0)),
        (GRID_MODE_KEY, Value::Text(GridMode::Free.key().into())),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    if doc
        .get(part)
        .and_then(crate::harness_library::item_type)
        .is_some_and(|t| t.is_special_component())
    {
        o.props.insert_raw(CP_X_KEY, 0, Value::Dec(w / 2.0));
        o.props.insert_raw(CP_Y_KEY, 0, Value::Dec(h / 2.0));
    }
    (o.id, Change::Insert(o))
}

/// Removes window `id` with its drawing (HLIB-057, Ctrl+Shift+F2). Removing a part's last
/// window is allowed, the part then has none, except for the types whose 2D window is
/// required (HPRT-001: leading parts, assemblies, 2D elements ...).
pub fn remove_window(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let w = doc
        .get(id)
        .filter(|o| o.class == WINDOW_CLASS)
        .ok_or("No such 2D window")?;
    // HPRT-001, HPRT-027, HPRT-038: an item whose 2D window is required keeps one.
    if let Some(part) = w.parent
        && doc
            .get(part)
            .and_then(crate::harness_library::item_type)
            .is_some_and(|t| {
                crate::harness_part::sections(t).window_2d == crate::harness_part::Avail::Required
            })
        && windows(doc, part).len() == 1
    {
        return Err("This item always has a 2D window".into());
    }
    Ok(crate::command::remove_subtree(doc, id))
}

/// The connecting point (HPRT-042): its position and direction, degrees.
pub fn connecting_point(o: &Object) -> (Point, f64) {
    (
        pt(dec(o, CP_X_KEY, 0.0), dec(o, CP_Y_KEY, 0.0)),
        dec(o, CP_ROTATION_KEY, 0.0),
    )
}

/// What a part's 2D window stands for in documents (HPRT-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Nailboard,
    CableLeft,
    CableRight,
}

impl Use {
    pub const ALL: [Use; 3] = [Use::Nailboard, Use::CableLeft, Use::CableRight];

    /// The part's key naming the window for this use.
    pub fn key(self) -> &'static str {
        match self {
            Use::Nailboard => NAILBOARD_WINDOW_KEY,
            Use::CableLeft => CABLE_LEFT_WINDOW_KEY,
            Use::CableRight => CABLE_RIGHT_WINDOW_KEY,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Use::Nailboard => "Nailboard",
            Use::CableLeft => "Cable drawing left",
            Use::CableRight => "Cable drawing right",
        }
    }
}

/// The windows a part's nailboard and cable drawing sides use, by id, on the part.
pub const NAILBOARD_WINDOW_KEY: &str = "part.harness_nailboard_window";
pub const CABLE_LEFT_WINDOW_KEY: &str = "part.harness_cable_left_window";
pub const CABLE_RIGHT_WINDOW_KEY: &str = "part.harness_cable_right_window";

fn named_window<'a>(doc: &'a Document, part: &Object, key: &str) -> Option<&'a Object> {
    let id = ObjectId::parse(part.text(key))?;
    doc.get(id)
        .filter(|w| w.class == WINDOW_CLASS && w.parent == Some(part.id))
}

/// The window part `part` shows for `u` and the turn it gets, degrees (HPRT-044): the one
/// set for that use; for a cable drawing side set on the other side only, that one turned
/// by 180 degrees; otherwise the first window, unturned.
pub fn default_window(doc: &Document, part: ObjectId, u: Use) -> Option<(&Object, f64)> {
    let p = doc.get(part)?;
    if let Some(w) = named_window(doc, p, u.key()) {
        return Some((w, 0.0));
    }
    let other = match u {
        Use::Nailboard => None,
        Use::CableLeft => Some(Use::CableRight),
        Use::CableRight => Some(Use::CableLeft),
    };
    if let Some(w) = other.and_then(|o| named_window(doc, p, o.key())) {
        return Some((w, 180.0));
    }
    windows(doc, part).into_iter().next().map(|w| (w, 0.0))
}

/// The change making window `window` its part's default for `u` (Part > Defaults).
pub fn set_default(doc: &Document, window: ObjectId, u: Use) -> Result<Change, String> {
    let w = doc
        .get(window)
        .filter(|o| o.class == WINDOW_CLASS)
        .ok_or("No such 2D window")?;
    let part = w.parent.ok_or("The window belongs to no part")?;
    Ok(Change::set(
        part,
        u.key(),
        Value::Text(window.0.to_string()),
    ))
}

/// The uses window `window` is the default for (HPRT-044: a window that is none shows so).
pub fn defaults_of(doc: &Document, window: ObjectId) -> Vec<Use> {
    let Some(part) = doc.get(window).and_then(|w| w.parent) else {
        return Vec::new();
    };
    Use::ALL
        .into_iter()
        .filter(|u| {
            default_window(doc, part, *u).is_some_and(|(w, turn)| w.id == window && turn == 0.0)
        })
        .collect()
}

/// The transform placing part `part`'s window for `u` as a symbol, and the window.
pub fn placed_window(
    doc: &Document,
    part: ObjectId,
    u: Use,
    at: Point,
    direction: f64,
) -> Option<(&Object, Transform)> {
    let (w, turn) = default_window(doc, part, u)?;
    Some((w, placing(w, at, direction + turn)))
}

/// The transform placing window `w`'s drawing with its connecting point at `at`, turned so
/// the point's direction runs along `direction` (degrees).
fn placing(w: &Object, at: Point, direction: f64) -> Transform {
    let (cp, rot) = connecting_point(w);
    Transform::translate(at - cp).then(Transform::rotate(direction - rot, at))
}

/// The shapes of part `part`'s window for `u` placed as a symbol (HPRT-042, HPRT-044): its connecting point at `at`, turned so the point's direction runs along
/// `direction` (degrees: the direction the wire comes in).
pub fn symbol_shapes(
    doc: &Document,
    part: ObjectId,
    u: Use,
    at: Point,
    direction: f64,
) -> Vec<Shape> {
    let Some((w, t)) = placed_window(doc, part, u, at, direction) else {
        return Vec::new();
    };
    graphics::elements(doc, w.id)
        .into_iter()
        .filter(|o| o.class != crate::props::class::TEXT)
        .filter_map(graphics::shape_of)
        .map(|s| s.transform(&t))
        .collect()
}

/// What an element of a window has there only: it is placed without them.
const LIBRARY_ONLY: [&str; 7] = [
    groups::GROUP_KEY,
    graphics::STACK_KEY,
    ANCHORS_KEY,
    ELEMENT_NAME_KEY,
    SELECTABLE_KEY,
    HIGHLIGHTABLE_KEY,
    crate::harness_symbol::STYLE_FORMULAS_KEY,
];

/// The drawing of window `w` for page `page`, moved by `t`, in drawing order: each element
/// with the one of the window it is a copy of, with the look it was given in the library;
/// texts and formula-driven properties show their values in `env` (HDOC-017, HPRT-039), and
/// a text with a formula keeps it.
pub(crate) fn drawing(
    doc: &Document,
    w: &Object,
    page: ObjectId,
    t: &Transform,
    env: &crate::formula::Env,
) -> Vec<(ObjectId, Object)> {
    let layers = crate::layers::Layers::of(doc);
    let turned = |o: &mut Object, t: &Transform| {
        let Some(s) = graphics::shape_of(o).map(|s| s.transform(t)) else {
            return;
        };
        for (k, v) in crate::text::transform_props(o, layers.of_element(o), t) {
            o.props.insert_raw(k, 0, v);
        }
        o.props
            .insert_raw(graphics::GEOMETRY_KEY, 0, Value::Shape(s));
    };
    let mut out = Vec::new();
    for o in graphics::elements(doc, w.id) {
        if graphics::shape_of(o).is_none() {
            continue;
        }
        let mut copy = o.clone();
        copy.id = ObjectId::new();
        copy.parent = Some(page);
        if let Some(f) = crate::formula::Formula::of(o) {
            let shown = crate::text::neutral(crate::formula::show(&f, env));
            copy.props.insert_raw(crate::text::CONTENT_KEY, 0, shown);
        }
        for k in LIBRARY_ONLY {
            copy.props.remove(k, 0);
        }
        let driven = crate::harness_symbol::formulas(o);
        for mut copy in crate::harness_symbol::driven_look(copy, &driven, env) {
            turned(&mut copy, t);
            // A text that came upside down is turned over in its place.
            let look = crate::text::TextLook::of(&copy, layers.of_element(o), &env.format.lang)
                .filter(|l| copy.class == crate::props::class::TEXT && upside_down(l.angle));
            if let Some(c) = look.map(|l| l.corners()) {
                turned(&mut copy, &Transform::rotate(180.0, c[0].mid(c[2])));
            }
            out.push((o.id, copy));
        }
    }
    out
}

fn upside_down(angle: f64) -> bool {
    let a = angle.rem_euclid(360.0);
    a > 90.0 + 1e-6 && a < 270.0 - 1e-6
}

/// What a placed text last took from its formula: it follows the formula's value until the
/// text is replaced by hand (HPRT-038).
pub const SHOWN_KEY: &str = "harness_w2d.shown";

/// Part `part`'s 2D drawing placed on page `page` (HPRT-038, HDOC-029, HPRJ-086: a drawing
/// header, a border or any symbol), its lower left corner at `at`: its shapes as elements and
/// its texts, those with a formula showing its value in `env` (the placed text keeps the
/// formula, so it stays a replaceable value; texts without one are fixed titles).
pub fn place(
    doc: &Document,
    part: ObjectId,
    page: ObjectId,
    at: Point,
    env: &crate::formula::Env,
) -> Result<Vec<Object>, String> {
    let (w, turn) = default_window(doc, part, Use::Nailboard).ok_or("The part has no 2D symbol")?;
    let t = Transform::rotate(turn, Point::ORIGIN);
    let corner = drawing(doc, w, page, &t, env)
        .iter()
        .filter_map(|(_, o)| graphics::shape_of(o).map(Shape::bounds))
        .reduce(seized_geom::Rect::union)
        .ok_or("The part's 2D window is empty")?
        .min;
    let t = t.then(Transform::translate(at - corner));
    let mut out: Vec<Object> = drawing(doc, w, page, &t, env)
        .into_iter()
        .map(|(_, o)| o)
        .collect();
    for o in &mut out {
        if crate::formula::Formula::of(o).is_some()
            && let Some(v) = o.get(crate::text::CONTENT_KEY).cloned()
        {
            o.props.insert_raw(SHOWN_KEY, 0, v);
        }
    }
    Ok(out)
}

/// Text `o` of a drawing showing what `f` gives from the next [`refresh_texts`] on, or its
/// words as they are now.
pub fn bind_text(o: &Object, f: Option<&crate::formula::Formula>) -> Vec<Change> {
    let words = o.get(crate::text::CONTENT_KEY).cloned();
    let formula = f.map_or_else(|| Value::Text(String::new()), |f| f.to_value());
    vec![
        Change::set(o.id, crate::formula::FORMULA_KEY, formula),
        // What stands there now is not the user's word against the formula's.
        Change::set(
            o.id,
            SHOWN_KEY,
            words.unwrap_or_else(|| crate::text::neutral(String::new())),
        ),
    ]
}

/// The placed texts of page `page` brought to what their formulas give now, those replaced
/// by hand left alone.
pub fn refresh_texts(doc: &Document, page: ObjectId, env: &crate::formula::Env) -> Vec<Change> {
    let mut out = Vec::new();
    for o in graphics::elements(doc, page) {
        let (Some(f), Some(last)) = (crate::formula::Formula::of(o), o.get(SHOWN_KEY)) else {
            continue;
        };
        let now = crate::text::neutral(crate::formula::show(&f, env));
        if o.get(crate::text::CONTENT_KEY) == Some(last) && now != *last {
            out.push(Change::set(o.id, crate::text::CONTENT_KEY, now.clone()));
            out.push(Change::set(o.id, SHOWN_KEY, now));
        }
    }
    out
}

/// The background (HLIB-059): size in mm and whether it is shown.
pub fn background(o: &Object) -> ((f64, f64), bool) {
    let (_, w, h) = PRESETS[0];
    (
        (dec(o, WIDTH_KEY, w), dec(o, HEIGHT_KEY, h)),
        o.get(BACKGROUND_SHOWN_KEY).and_then(Value::as_bool) != Some(false),
    )
}

/// The global grid (HLIB-059): its distances and mode. Both distances 0: no grid at all,
/// whatever the mode.
pub fn grid(o: &Object) -> ((f64, f64), GridMode) {
    (
        (dec(o, GRID_X_KEY, 5.0), dec(o, GRID_Y_KEY, 5.0)),
        GridMode::of(o.text(GRID_MODE_KEY)),
    )
}

/// Whether the grid is drawn.
pub fn grid_shown(o: &Object) -> bool {
    let ((gx, gy), mode) = grid(o);
    (gx > 0.0 || gy > 0.0) && mode.shows_grid()
}

/// Where point `p` lands under window `o`'s grid mode (HLIB-059): on the nearest key point
/// of `keys` within `tol` in key point mode, on the grid where the mode snaps and a distance
/// is set (an axis with distance 0 stays free), else where it is.
pub fn snap(o: &Object, p: Point, keys: &[Point], tol: f64) -> Point {
    let ((gx, gy), mode) = grid(o);
    match mode {
        GridMode::KeyPoints => keys
            .iter()
            .map(|k| ((*k - p).length(), *k))
            .filter(|(d, _)| *d <= tol)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(p, |(_, k)| k),
        m if m.snaps_to_grid() => {
            let on = |v: f64, g: f64| if g > 0.0 { (v / g).round() * g } else { v };
            pt(on(p.x, gx), on(p.y, gy))
        }
        _ => p,
    }
}

/// The key points of window `window`'s elements (HLIB-059): their element points.
pub fn key_points(doc: &Document, window: ObjectId) -> Vec<Point> {
    graphics::elements(doc, window)
        .into_iter()
        .filter_map(graphics::shape_of)
        .flat_map(Shape::element_points)
        .collect()
}

/// The elements that `ids` stand for: groups resolved to their members (ADR-0011).
pub fn resolve(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for id in ids {
        let members = groups::members(doc, *id);
        if members.is_empty() {
            out.push(*id);
        } else {
            out.extend(members);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Copy (HLIB-004): the elements `ids` stand for, with the groups chosen among `ids` and those
/// within them. The window's points belong to its 3D window and stay.
pub fn copy(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Object>, String> {
    let mut groups_in: Vec<&Object> = Vec::new();
    let mut out: Vec<Object> = Vec::new();
    for o in resolve(doc, ids).into_iter().filter_map(|id| doc.get(id)) {
        if graphics::shape_of(o).is_none() {
            continue;
        }
        out.push(o.clone());
        let chain: Vec<&Object> =
            std::iter::successors(groups::group_of(o).and_then(|g| doc.get(g)), |g| {
                groups::group_of(g).and_then(|g| doc.get(g))
            })
            .collect();
        let chosen = chain.iter().rposition(|g| ids.contains(&g.id));
        for g in chain.into_iter().take(chosen.map_or(0, |k| k + 1)) {
            if !groups_in.iter().any(|x| x.id == g.id) {
                groups_in.push(g);
            }
        }
    }
    if out.is_empty() {
        return Err("Select elements of the drawing first".into());
    }
    out.extend(groups_in.into_iter().cloned());
    Ok(out)
}

/// Paste (HLIB-004): what [`copy`] took into 2D window `window`, moved by `by`. The new
/// elements and groups, those in another new group left out, and the changes.
pub fn paste(clip: &[Object], window: ObjectId, by: Point) -> (Vec<ObjectId>, Vec<Change>) {
    let t = Transform::translate(by);
    let (_, changes) = graphics::copy_elements(clip, window, |o| {
        Some((graphics::shape_of(o)?.transform(&t), Vec::new()))
    });
    let tops = changes
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) if groups::group_of(o).is_none() => Some(o.id),
            _ => None,
        })
        .collect();
    (tops, changes)
}

/// The changes transforming elements `ids` (groups resolved) by `t` (HLIB-058): shapes
/// transformed; texts keep reading left to right and scale their size; the window's points
/// go along and turn with it, and the rotation and scale the properties show are kept up.
pub fn transform(doc: &Document, ids: &[ObjectId], t: &Transform) -> Vec<Change> {
    use crate::harness_points2d as p2;
    let layers = crate::layers::Layers::of(doc);
    let mut out = Vec::new();
    for id in resolve(doc, ids) {
        let Some(o) = doc.get(id) else { continue };
        if o.class == p2::CLASS {
            let (at, a) = p2::placement(o);
            let ahead = at + pt(a.to_radians().cos(), a.to_radians().sin());
            let (to, d) = (t.apply(at), t.apply(ahead) - t.apply(at));
            out.extend(p2::placed(id, to, d.y.atan2(d.x).to_degrees()));
            continue;
        }
        let Some(s) = graphics::shape_of(o) else {
            continue;
        };
        out.push(graphics::set_shape(id, s.transform(t)));
        for (k, v) in crate::text::transform_props(o, layers.of_element(o), t) {
            out.push(Change::set(id, k, v));
        }
    }
    // A mirrored drawing keeps the values it had: they are measured in its own directions.
    let (x, y) = (t.apply_vector(pt(1.0, 0.0)), t.apply_vector(pt(0.0, 1.0)));
    let (angle, scale) = (x.y.atan2(x.x).to_degrees(), x.length());
    if x.x * y.y - x.y * y.x > 0.0 && (angle.abs() > 1e-9 || (scale - 1.0).abs() > 1e-9) {
        for o in ids.iter().filter_map(|id| doc.get(*id)) {
            if TURNED.contains(&o.class.as_str()) {
                let (r, s) = rotation_and_scale(o);
                // Ten decimals: a turn there and back ends at the value it began with.
                let r = ((r + angle).rem_euclid(360.0) * 1e10).round() / 1e10;
                out.push(Change::set(o.id, ROTATION_KEY, Value::Dec(r % 360.0)));
                out.push(Change::set(o.id, SCALE_KEY, Value::Dec(s * scale)));
            }
        }
    }
    out
}

/// The classes whose rotation and scale are properties (HLIB-064).
pub const TURNED: [&str; 4] = [
    crate::props::class::GRAPHICAL_ELEMENT,
    crate::props::class::TEXT,
    crate::props::class::DIMENSION,
    crate::props::class::GROUP,
];

/// Dragging the handle of element `id` at `from` to `to` (HLIB-058). What it does depends on
/// the shape: a corner or an end goes along, a circle's or ellipse's outline changes the
/// radius it lies on, an arc's end runs along the arc, a centre takes the shape with it.
pub fn reshape(doc: &Document, id: ObjectId, from: Point, to: Point) -> Option<Change> {
    let s = graphics::shape_of(doc.get(id)?)?;
    let e = pt(1e-6, 1e-6);
    let at = seized_geom::Rect::from_corners(from - e, from + e);
    let d = to - from;
    let centred = s.center().is_some_and(|c| at.contains(c));
    let new = match s {
        Shape::Circle { center, .. } if !centred => Shape::Circle {
            center: *center,
            radius: (to - *center).length(),
        },
        Shape::Ellipse {
            center,
            rx,
            ry,
            angle,
        } if !centred => {
            let x = pt(angle.to_radians().cos(), angle.to_radians().sin());
            let y = pt(-x.y, x.x);
            let (old, new) = (from - *center, to - *center);
            let major = old.dot(x).abs() > old.dot(y).abs();
            Shape::Ellipse {
                center: *center,
                rx: if major { new.dot(x).abs() } else { *rx },
                ry: if major { *ry } else { new.dot(y).abs() },
                angle: *angle,
            }
        }
        Shape::Arc(a) | Shape::Sector(a) if !centred => {
            let v = to - a.center;
            let deg = v.y.atan2(v.x).to_degrees();
            let mut a = *a;
            if at.contains(a.start_point()) {
                a.sweep = (a.end() - deg).rem_euclid(360.0);
                a.start = deg.rem_euclid(360.0);
            } else {
                a.sweep = (deg - a.start).rem_euclid(360.0);
            }
            match s {
                Shape::Arc(_) => Shape::Arc(a),
                _ => Shape::Sector(a),
            }
        }
        Shape::Rectangle { corner, angle, .. } if !centred => {
            let back = Transform::rotate(-angle, *corner);
            let there = Transform::rotate(*angle, *corner);
            let (f, t) = (back.apply(from), back.apply(to));
            s.transform(&back)
                .stretch(seized_geom::Rect::from_corners(f - e, f + e), t - f)
                .transform(&there)
        }
        _ if centred => s.transform(&Transform::translate(d)),
        _ => s.stretch(at, d),
    };
    let flat = |s: &Shape| {
        let b = s.bounds();
        b.max.x - b.min.x < seized_geom::EPS && b.max.y - b.min.y < seized_geom::EPS
    };
    (new != *s && !flat(&new)).then(|| graphics::set_shape(id, new))
}

/// The area Fit to background shows (HLIB-058): the background, which stands where a
/// drawing border's edge does.
pub fn background_area(o: &Object) -> seized_geom::Rect {
    let ((w, h), _) = background(o);
    seized_geom::Rect::from_corners(pt(0.0, 0.0), pt(w, h))
}

/// What an end of an annotation's leader or of a dimension is fixed to (HLIB-061): point
/// `point` of element `to`, which it follows.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Anchor {
    /// Which point of the anchored object: 0 its first, 1 its second.
    end: usize,
    to: String,
    point: usize,
}

/// The ends of a leader or a dimension fixed to key points, as JSON.
pub const ANCHORS_KEY: &str = "harness_w2d.anchors";

/// The key point of window `window` within `tol` of `p`: its element, its number among the
/// element's points, and where it is.
fn key_point_at(
    doc: &Document,
    window: ObjectId,
    p: Point,
    tol: f64,
) -> Option<(ObjectId, usize, Point)> {
    graphics::elements(doc, window)
        .into_iter()
        .filter_map(|o| Some((o.id, graphics::shape_of(o)?)))
        .flat_map(|(id, s)| {
            s.element_points()
                .into_iter()
                .enumerate()
                .map(move |(k, q)| (id, k, q))
        })
        .map(|x| ((x.2 - p).length(), x))
        .filter(|x| x.0 <= tol)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// `points` moved onto the key points of `window` within `tol` of them, and the property
/// that keeps them there; `None` without any.
pub fn anchored(doc: &Document, window: ObjectId, points: &mut [Point], tol: f64) -> Option<Value> {
    let mut held = Vec::new();
    for (end, p) in points.iter_mut().enumerate() {
        if let Some((to, point, at)) = key_point_at(doc, window, *p, tol) {
            *p = at;
            let to = to.0.to_string();
            held.push(Anchor { end, to, point });
        }
    }
    (!held.is_empty())
        .then(|| Value::Text(serde_json::to_string(&held).expect("anchors serialize")))
}

/// Shape `s` with its end `end` at `p`: a line's end or a dimension's measured point.
fn with_end(s: &Shape, end: usize, p: Point) -> Shape {
    let mut s = s.clone();
    match &mut s {
        Shape::Line { a, b } => *(if end == 0 { a } else { b }) = p,
        Shape::Dimension(d) => {
            if let Some(x) = d.points.get_mut(end) {
                *x = p;
            }
            if let (seized_geom::DimKind::Aligned, [a, b]) = (d.kind, &d.points[..]) {
                d.angle = (b.y - a.y).atan2(b.x - a.x).to_degrees();
            }
        }
        _ => {}
    }
    s
}

/// The leaders and dimensions that follow edit `applied` (for the parts database's rules):
/// an end fixed to a key point goes where that point went.
pub fn derive(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let mut windows: Vec<ObjectId> = applied
        .iter()
        .filter_map(|c| doc.get(c.target())?.parent)
        .filter(|w| doc.get(*w).is_some_and(|o| o.class == WINDOW_CLASS))
        .collect();
    windows.sort();
    windows.dedup();
    let mut out = Vec::new();
    for o in windows.into_iter().flat_map(|w| graphics::elements(doc, w)) {
        let held: Vec<Anchor> = serde_json::from_str(o.text(ANCHORS_KEY)).unwrap_or_default();
        let Some(s) = graphics::shape_of(o).filter(|_| !held.is_empty()) else {
            continue;
        };
        let new = held.iter().fold(s.clone(), |s, a| {
            let at = ObjectId::parse(&a.to)
                .and_then(|id| graphics::shape_of(doc.get(id)?))
                .and_then(|t| t.element_points().get(a.point).copied());
            at.map_or_else(|| s.clone(), |p| with_end(&s, a.end, p))
        });
        if new != *s {
            out.push(graphics::set_shape(o.id, new));
        }
    }
    out
}

/// The centre of the box around elements `ids` (groups resolved).
pub fn center(doc: &Document, ids: &[ObjectId]) -> Option<Point> {
    resolve(doc, ids)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter_map(graphics::shape_of)
        .map(Shape::bounds)
        .reduce(seized_geom::Rect::union)
        .map(|r| r.center())
}

/// Flip (HLIB-058): mirrored about the vertical (horizontal flip) or horizontal axis through
/// the selection's centre; texts are never mirrored, they keep reading left to right.
pub fn flip(doc: &Document, ids: &[ObjectId], horizontal: bool) -> Result<Vec<Change>, String> {
    let c = center(doc, ids).ok_or("Select the objects to flip")?;
    let t = if horizontal {
        Transform::mirror(c, c + pt(0.0, 1.0))
    } else {
        Transform::mirror(c, c + pt(1.0, 0.0))
    };
    Ok(transform(doc, ids, &t))
}

/// An element's rotation (degrees) and scale as its properties show them (HLIB-064).
pub fn rotation_and_scale(o: &Object) -> (f64, f64) {
    (dec(o, ROTATION_KEY, 0.0), dec(o, SCALE_KEY, 1.0))
}

/// Sets element (or group) `id`'s rotation and scale (HLIB-064): the drawing turns and grows
/// about its centre by the difference to the values it had.
pub fn set_rotation_and_scale(
    doc: &Document,
    id: ObjectId,
    rotation: f64,
    scale: f64,
) -> Result<Vec<Change>, String> {
    if scale <= 0.0 {
        return Err("The scale must be more than 0".into());
    }
    let o = doc.get(id).ok_or("No such object")?;
    let (r0, s0) = rotation_and_scale(o);
    let c = center(doc, &[id]).ok_or("The object has no geometry")?;
    let t = Transform::scale(scale / s0, c).then(Transform::rotate(rotation - r0, c));
    let mut out = transform(doc, &[id], &t);
    // As typed, not as reached by turning.
    out.push(Change::set(id, ROTATION_KEY, Value::Dec(rotation)));
    out.push(Change::set(id, SCALE_KEY, Value::Dec(scale)));
    Ok(out)
}

/// A rectangular grid (HLIB-060): the rectangle from `corner` along `width` (a point setting
/// the width and direction) to `height` (a point setting the height), with `rows` × `columns`
/// cells; the outline and the inner lines.
pub fn grid_shapes(
    corner: Point,
    width: Point,
    height: Point,
    rows: usize,
    columns: usize,
) -> Option<Vec<Shape>> {
    let u = width - corner;
    let w = u.length();
    if w < seized_geom::EPS || rows == 0 || columns == 0 {
        return None;
    }
    let x = u * (1.0 / w);
    let y = pt(-x.y, x.x);
    let h = (height - corner).dot(y);
    if h.abs() < seized_geom::EPS {
        return None;
    }
    let at = |a: f64, b: f64| corner + x * a + y * b;
    let mut out = vec![Shape::polyline(
        vec![at(0.0, 0.0), at(w, 0.0), at(w, h), at(0.0, h)],
        true,
    )];
    for k in 1..columns {
        let a = w * k as f64 / columns as f64;
        out.push(Shape::Line {
            a: at(a, 0.0),
            b: at(a, h),
        });
    }
    for k in 1..rows {
        let b = h * k as f64 / rows as f64;
        out.push(Shape::Line {
            a: at(0.0, b),
            b: at(w, b),
        });
    }
    Some(out)
}

/// A rectangle by three points (HLIB-060): its first corner, the end of its width, and a
/// point its height reaches; the fourth corner completes it.
pub fn rectangle(corner: Point, width: Point, height: Point) -> Option<Shape> {
    let u = width - corner;
    let w = u.length();
    if w < seized_geom::EPS {
        return None;
    }
    let up = pt(-u.y / w, u.x / w);
    let h = (height - corner).dot(up);
    (h.abs() > seized_geom::EPS).then(|| Shape::Rectangle {
        // The height runs counter-clockwise of the width: below it, the other side is first.
        corner: corner + up * h.min(0.0),
        width: w,
        height: h.abs(),
        angle: u.y.atan2(u.x).to_degrees(),
    })
}

/// A spline along `points` (HLIB-060): it starts and ends at the outer ones and is drawn
/// towards the others. Four points are one curve of the page editor; more are a uniform
/// B-spline, whose curves join smoothly.
pub fn spline(points: &[Point]) -> Vec<Shape> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let curve =
        |start: Point, c1: Point, c2: Point, end: Point| Shape::Spline { start, c1, c2, end };
    match points {
        [_] | [_, _] => Vec::new(),
        [a, b, c] => vec![curve(
            *a,
            *a + (*b - *a) * (2.0 / 3.0),
            *c + (*b - *c) * (2.0 / 3.0),
            *c,
        )],
        [a, b, c, d] => vec![curve(*a, *b, *c, *d)],
        _ => {
            // The outer points count three times: the curve then starts and ends on them.
            let mut p = vec![*first; 2];
            p.extend(points);
            p.extend([*last; 2]);
            let on = |a: Point, b: Point, c: Point| (a + b * 4.0 + c) * (1.0 / 6.0);
            p.windows(4)
                .map(|w| {
                    curve(
                        on(w[0], w[1], w[2]),
                        (w[1] * 2.0 + w[2]) * (1.0 / 3.0),
                        (w[1] + w[2] * 2.0) * (1.0 / 3.0),
                        on(w[1], w[2], w[3]),
                    )
                })
                .collect()
        }
    }
}

/// An ellipse by its axes (HLIB-060): the centre of the major axis, its end, and a point
/// setting the minor half-axis (its distance from the major axis).
pub fn ellipse(center: Point, major_end: Point, minor: Point) -> Option<Shape> {
    let u = major_end - center;
    let rx = u.length();
    if rx < seized_geom::EPS {
        return None;
    }
    let x = u * (1.0 / rx);
    let ry = (minor - center).dot(pt(-x.y, x.x)).abs();
    (ry > seized_geom::EPS).then(|| Shape::Ellipse {
        center,
        rx,
        ry,
        angle: x.y.atan2(x.x).to_degrees(),
    })
}

/// Whether `o` is a merged group (HPRT-047).
pub fn is_merged(o: &Object) -> bool {
    groups::is_group(o) && o.get(MERGED_KEY).and_then(Value::as_bool) == Some(true)
}

/// The merged group element or group `id` lies in, itself included.
pub fn merged_group_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    let mut cur = doc.get(id);
    while let Some(o) = cur {
        if is_merged(o) {
            return Some(o.id);
        }
        cur = groups::group_of(o).and_then(|g| doc.get(g));
    }
    None
}

/// Why objects `ids` cannot be edited (HPRT-047: a merged group and what it holds take no
/// edits but moving the whole), if they cannot.
pub fn check_editable(doc: &Document, ids: &[ObjectId]) -> Result<(), String> {
    match ids.iter().find_map(|id| merged_group_of(doc, *id)) {
        Some(g) => Err(format!(
            "{} cannot be edited: explode it first",
            doc.get(g)
                .map_or("The merged group", |o| o.text(ELEMENT_NAME_KEY))
        )),
        None => Ok(()),
    }
}

/// The number the next merged group of window `window` gets.
fn next_merged(doc: &Document, window: ObjectId) -> usize {
    doc.children(window).filter(|o| is_merged(o)).count() + 1
}

/// Merge group (HPRT-047): elements and groups `units` of window `window` become one merged
/// group, "Merged group: n". Texts and pictures are not merged.
pub fn merge(
    doc: &Document,
    window: ObjectId,
    units: &[ObjectId],
) -> Result<(ObjectId, Vec<Change>), String> {
    if units.is_empty() {
        return Err("Select the objects to merge".into());
    }
    for id in resolve(doc, units) {
        let o = doc.get(id).ok_or("No such object")?;
        if o.parent != Some(window) {
            return Err("Only objects of this window are merged".into());
        }
        if [crate::props::class::TEXT, crate::props::class::IMAGE].contains(&o.class.as_str()) {
            return Err("Texts and pictures cannot be merged".into());
        }
    }
    let name = format!("Merged group: {}", next_merged(doc, window));
    Ok(merged(window, units, &name))
}

/// A merged group named `name` of `units` in `window`.
fn merged(window: ObjectId, units: &[ObjectId], name: &str) -> (ObjectId, Vec<Change>) {
    let (g, mut cs) = groups::group(window, units, None);
    cs.push(Change::set(g, MERGED_KEY, Value::Bool(true)));
    cs.push(Change::set(g, ELEMENT_NAME_KEY, Value::Text(name.into())));
    (g, cs)
}

/// An imported drawing's elements `ids` as one symbol named after `file`'s stem (HPRT-046):
/// merged until exploded.
pub fn imported_symbol(
    window: ObjectId,
    ids: &[ObjectId],
    file: &std::path::Path,
) -> (ObjectId, Vec<Change>) {
    let name = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Symbol".into());
    merged(window, ids, &name)
}

/// Explode symbol (HPRT-046, HPRT-047): merged group `id` becomes an ordinary group of the
/// same name, its elements and subgroups editable again.
pub fn explode(doc: &Document, id: ObjectId) -> Result<Change, String> {
    let g = doc.get(id).ok_or("No such object")?;
    if !is_merged(g) {
        return Err("Only a merged group or imported symbol is exploded".into());
    }
    Ok(Change::SetProp {
        id,
        key: MERGED_KEY.into(),
        slot: 0,
        value: None,
    })
}

/// Ungroup (HLIB-058) groups `ids`; a merged group is refused (HPRT-047: explode it).
pub fn ungroup(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Change>, String> {
    if let Some(g) = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .find(|o| is_merged(o))
    {
        return Err(format!(
            "{} cannot be expanded: explode it first",
            g.text(ELEMENT_NAME_KEY)
        ));
    }
    let cs: Vec<Change> = ids.iter().flat_map(|g| groups::dissolve(doc, *g)).collect();
    if cs.is_empty() {
        return Err("Select a group".into());
    }
    Ok(cs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::props::class;

    fn part() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let p = Object::new(crate::parts::CLASS);
        let id = p.id;
        doc.insert(p);
        (doc, id)
    }

    #[test]
    fn windows_grid_modes_and_snapping() {
        let (mut doc, part) = part();
        let (w1, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        // T10.23 AC: a second 2D window is added.
        let (w2, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        assert_eq!(windows(&doc, part).len(), 2);
        assert_eq!(doc.get(w2).unwrap().text(NAME_KEY), "2D window 2");
        let cs = remove_window(&doc, w2).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(windows(&doc, part).len(), 1);
        // Visible grid snaps; T10.23 AC: distance 0 hides the grid and stops snapping.
        let set = |doc: &mut Document, k: &str, v: Value| {
            doc.get_mut(w1).unwrap().props.insert_raw(k, 0, v);
        };
        set(&mut doc, GRID_MODE_KEY, Value::Text("visible_grid".into()));
        let w = doc.get(w1).unwrap();
        assert!(grid_shown(w));
        assert_eq!(snap(w, pt(7.4, 2.2), &[], 1.0), pt(5.0, 0.0));
        set(&mut doc, GRID_X_KEY, Value::Dec(0.0));
        set(&mut doc, GRID_Y_KEY, Value::Dec(0.0));
        let w = doc.get(w1).unwrap();
        assert!(!grid_shown(w));
        assert_eq!(snap(w, pt(7.4, 2.2), &[], 1.0), pt(7.4, 2.2));
        // Key points mode snaps to the nearest one in reach only.
        set(&mut doc, GRID_MODE_KEY, Value::Text("key_points".into()));
        let w = doc.get(w1).unwrap();
        let keys = [pt(10.0, 10.0)];
        assert_eq!(snap(w, pt(10.4, 9.8), &keys, 1.0), pt(10.0, 10.0));
        assert_eq!(snap(w, pt(13.0, 9.8), &keys, 1.0), pt(13.0, 9.8));
        assert_eq!(background(w), ((297.0, 210.0), true));
    }

    #[test]
    fn a_copied_group_is_pasted_into_another_window_beside_where_it_stood() {
        // HLIB-004: Copy and Paste in the 2D window.
        let (mut doc, part) = part();
        let (w1, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let (w2, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let mut two = Vec::new();
        for x in [0.0, 20.0] {
            let (id, c) = graphics::new_element(w1, Shape::rect(pt(x, 0.0), pt(x + 5.0, 5.0)));
            apply_raw(&mut doc, vec![c]);
            two.push(id);
        }
        let (g, cs) = groups::group(w1, &two, None);
        apply_raw(&mut doc, cs);
        let clip = copy(&doc, &[g]).unwrap();
        let (made, cs) = paste(&clip, w2, pt(10.0, 0.0));
        apply_raw(&mut doc, cs);
        assert_eq!(made.len(), 1, "the group stands for its elements");
        let there = resolve(&doc, &made);
        assert_eq!(there.len(), 2);
        let mut xs: Vec<f64> = there
            .iter()
            .map(|id| {
                let o = doc.get(*id).unwrap();
                assert_eq!(o.parent, Some(w2));
                graphics::shape_of(o).unwrap().bounds().min.x
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        assert_eq!(xs, [10.0, 30.0]);
        assert!(copy(&doc, &[]).is_err());
    }

    #[test]
    fn a_flipped_group_keeps_its_text_readable_and_scale_two_doubles() {
        let (mut doc, part) = part();
        let (w, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let (r, c) = graphics::new_element(w, Shape::rect(pt(0.0, 0.0), pt(10.0, 5.0)));
        apply_raw(&mut doc, vec![c]);
        let (t, c) =
            crate::text::new_text(w, pt(2.0, 2.0), [(crate::text::ANGLE_KEY, Value::Dec(0.0))]);
        apply_raw(&mut doc, vec![c]);
        let (g, cs) = groups::group(w, &[r, t], None);
        apply_raw(&mut doc, cs);
        // T10.23 AC: a horizontally flipped group keeps its text unmirrored.
        let cs = flip(&doc, &[g], true).unwrap();
        apply_raw(&mut doc, cs);
        let text = doc.get(t).unwrap();
        let at = graphics::shape_of(text).unwrap().vertices()[0];
        assert!((at.x - 8.0).abs() < 1e-9, "{at:?}");
        let angle = text
            .get(crate::text::ANGLE_KEY)
            .and_then(Value::as_dec)
            .unwrap_or(0.0);
        assert!(angle.rem_euclid(360.0).abs() < 1e-9, "{angle}");
        assert_eq!(doc.get(t).unwrap().class, class::TEXT);
        // T10.23 AC: a rectangle scaled 2 doubles in size.
        let cs = set_rotation_and_scale(&doc, r, 0.0, 2.0).unwrap();
        apply_raw(&mut doc, cs);
        let b = graphics::shape_of(doc.get(r).unwrap()).unwrap().bounds();
        assert!((b.width() - 20.0).abs() < 1e-9 && (b.height() - 10.0).abs() < 1e-9);
        assert_eq!(rotation_and_scale(doc.get(r).unwrap()), (0.0, 2.0));
        assert!(set_rotation_and_scale(&doc, r, 0.0, 0.0).is_err());
    }

    #[test]
    fn grids_and_ellipses_by_their_axes() {
        let g = grid_shapes(pt(0.0, 0.0), pt(30.0, 0.0), pt(0.0, 20.0), 2, 3).unwrap();
        // Outline, 2 inner columns, 1 inner row.
        assert_eq!(g.len(), 4);
        assert!(grid_shapes(pt(0.0, 0.0), pt(0.0, 0.0), pt(0.0, 20.0), 2, 3).is_none());
        let e = ellipse(pt(0.0, 0.0), pt(0.0, 10.0), pt(4.0, 3.0)).unwrap();
        let Shape::Ellipse { rx, ry, angle, .. } = e else {
            panic!("an ellipse")
        };
        assert!((rx - 10.0).abs() < 1e-9 && (ry - 4.0).abs() < 1e-9 && (angle - 90.0).abs() < 1e-9);
    }

    #[test]
    fn a_connecting_point_turned_90_degrees_turns_the_symbol() {
        let (mut doc, part) = part();
        let (w, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        // A 10 × 2 bar to the right of the connecting point at the origin.
        let (_, c) = graphics::new_element(w, Shape::rect(pt(0.0, -1.0), pt(10.0, 1.0)));
        apply_raw(&mut doc, vec![c]);
        let bounds = |doc: &Document| {
            symbol_shapes(doc, part, Use::Nailboard, pt(100.0, 100.0), 0.0)[0].bounds()
        };
        let b = bounds(&doc);
        assert!((b.width() - 10.0).abs() < 1e-9 && (b.min.x - 100.0).abs() < 1e-9);
        doc.get_mut(w)
            .unwrap()
            .props
            .insert_raw(CP_ROTATION_KEY, 0, Value::Dec(90.0));
        let b = bounds(&doc);
        assert!(
            (b.height() - 10.0).abs() < 1e-9 && (b.width() - 2.0).abs() < 1e-9,
            "{b:?}"
        );
        // Copies keep their groups: the copy's members point at the copied group.
        let (r, c) = graphics::new_element(w, Shape::Point { at: pt(0.0, 0.0) });
        apply_raw(&mut doc, vec![c]);
        let (s2, c) = graphics::new_element(w, Shape::Point { at: pt(1.0, 0.0) });
        apply_raw(&mut doc, vec![c]);
        let (g, cs) = groups::group(w, &[r, s2], None);
        apply_raw(&mut doc, cs);
        let copies = doc.copy_subtree(w, Some(part));
        let new_g = copies.iter().find(|o| groups::is_group(o)).unwrap().id;
        assert_ne!(new_g, g);
        let in_group = copies
            .iter()
            .filter(|o| groups::group_of(o) == Some(new_g))
            .count();
        assert_eq!(in_group, 2);
    }

    #[test]
    fn a_merged_group_cannot_be_edited_and_explodes_back() {
        let (mut doc, part) = part();
        let (w, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let mut ids = Vec::new();
        for x in [0.0, 10.0] {
            let (id, c) = graphics::new_element(
                w,
                Shape::Line {
                    a: pt(x, 0.0),
                    b: pt(x, 5.0),
                },
            );
            apply_raw(&mut doc, vec![c]);
            ids.push(id);
        }
        // T10.28 AC: merged, it is neither edited nor expanded.
        let (g, cs) = merge(&doc, w, &ids).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(
            doc.get(g).unwrap().text(ELEMENT_NAME_KEY),
            "Merged group: 1"
        );
        assert!(check_editable(&doc, &[ids[0]]).is_err());
        assert!(check_editable(&doc, &[g]).is_err());
        assert!(ungroup(&doc, &[g]).is_err());
        // Moving it as a whole still works.
        let cs = transform(&doc, &[g], &Transform::translate(pt(1.0, 0.0)));
        assert_eq!(cs.len(), 2);
        // Texts are not merged.
        let (t, c) = crate::text::new_text(w, pt(0.0, 0.0), []);
        apply_raw(&mut doc, vec![c]);
        assert!(merge(&doc, w, &[t]).is_err());
        // Exploded, it is an ordinary group again: one line is edited.
        let c = explode(&doc, g).unwrap();
        apply_removal(&mut doc, c);
        assert!(check_editable(&doc, &[ids[0]]).is_ok());
        assert!(explode(&doc, g).is_err());
        assert!(ungroup(&doc, &[g]).is_ok());
    }

    #[test]
    fn an_imported_symbol_is_named_after_its_file_and_explodes_into_editable_lines() {
        let (mut doc, part) = part();
        let (w, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let (l, c) = graphics::new_element(
            w,
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(5.0, 0.0),
            },
        );
        apply_raw(&mut doc, vec![c]);
        let (g, cs) = imported_symbol(w, &[l], std::path::Path::new("/tmp/plug top.dxf"));
        apply_raw(&mut doc, cs);
        assert_eq!(doc.get(g).unwrap().text(ELEMENT_NAME_KEY), "plug top");
        assert!(check_editable(&doc, &[l]).is_err());
        // T10.28 AC: exploded, a single line is edited.
        let c = explode(&doc, g).unwrap();
        apply_removal(&mut doc, c);
        assert!(check_editable(&doc, &[l]).is_ok());
        let cs = transform(&doc, &[l], &Transform::translate(pt(0.0, 3.0)));
        apply_raw(&mut doc, cs);
        assert_eq!(
            graphics::shape_of(doc.get(l).unwrap())
                .unwrap()
                .bounds()
                .min
                .y,
            3.0
        );
        assert_eq!(doc.get(g).unwrap().text(ELEMENT_NAME_KEY), "plug top");
    }

    /// A property removal, which [`apply`] skips.
    fn apply_removal(doc: &mut Document, c: Change) {
        if let Change::SetProp {
            id,
            key,
            value: None,
            ..
        } = c
        {
            doc.get_mut(id).unwrap().props.remove(&key, 0);
        }
    }

    #[test]
    fn handles_reshape_by_the_kind_of_shape() {
        let (mut doc, part) = part();
        let (w, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let mut dragged = |s: Shape, from: Point, to: Point| {
            let (id, c) = graphics::new_element(w, s);
            apply_raw(&mut doc, vec![c]);
            let c = reshape(&doc, id, from, to).expect("it changes");
            apply_raw(&mut doc, vec![c]);
            graphics::shape_of(doc.get(id).unwrap()).unwrap().clone()
        };
        let circle = Shape::Circle {
            center: pt(5.0, 5.0),
            radius: 2.0,
        };
        let r = dragged(circle.clone(), pt(7.0, 5.0), pt(9.0, 5.0));
        assert!(matches!(r, Shape::Circle { radius, .. } if (radius - 4.0).abs() < 1e-9));
        let r = dragged(circle, pt(5.0, 5.0), pt(6.0, 5.0));
        assert!(
            matches!(r, Shape::Circle { center, radius } if center == pt(6.0, 5.0) && radius == 2.0)
        );
        let e = ellipse(pt(0.0, 0.0), pt(4.0, 0.0), pt(0.0, 2.0)).unwrap();
        let r = dragged(e, pt(0.0, 2.0), pt(0.0, 3.0));
        assert!(matches!(r, Shape::Ellipse { rx, ry, .. } if rx == 4.0 && (ry - 3.0).abs() < 1e-9));
        let r = dragged(
            Shape::rect(pt(0.0, 0.0), pt(4.0, 2.0)),
            pt(4.0, 2.0),
            pt(6.0, 5.0),
        );
        let b = r.bounds();
        assert!(
            (b.max - pt(6.0, 5.0)).length() < 1e-9 && b.min.length() < 1e-9,
            "{b:?}"
        );
    }

    #[test]
    fn rectangles_by_three_points_and_splines_by_any_number() {
        // HLIB-060: a height below the width still gives the rectangle picked.
        let r = rectangle(pt(0.0, 0.0), pt(10.0, 0.0), pt(3.0, -4.0)).unwrap();
        let b = r.bounds();
        assert!((b.min - pt(0.0, -4.0)).length() < 1e-9 && (b.max - pt(10.0, 0.0)).length() < 1e-9);
        assert!(rectangle(pt(0.0, 0.0), pt(10.0, 0.0), pt(3.0, 0.0)).is_none());
        let pts = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(|x| pt(x, x * (5.0 - x)));
        let s = spline(&pts);
        let ends = |s: &Shape| match s {
            Shape::Spline { start, end, .. } => (*start, *end),
            _ => panic!("a spline"),
        };
        assert!((ends(&s[0]).0 - pts[0]).length() < 1e-9);
        assert!((ends(s.last().unwrap()).1 - pts[5]).length() < 1e-9);
        for w in s.windows(2) {
            assert!((ends(&w[0]).1 - ends(&w[1]).0).length() < 1e-9, "they join");
        }
        assert!(spline(&pts[..2]).is_empty() && spline(&pts[..4]).len() == 1);
    }

    #[test]
    fn turning_and_scaling_show_in_the_properties() {
        let (mut doc, part) = part();
        let (w, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let (r, c) = graphics::new_element(w, Shape::rect(pt(0.0, 0.0), pt(10.0, 5.0)));
        apply_raw(&mut doc, vec![c]);
        let t = Transform::rotate(90.0, pt(0.0, 0.0));
        let cs = transform(&doc, &[r], &t);
        apply_raw(&mut doc, cs);
        let cs = transform(&doc, &[r], &Transform::scale(2.0, pt(0.0, 0.0)));
        apply_raw(&mut doc, cs);
        let (rot, scale) = rotation_and_scale(doc.get(r).unwrap());
        assert!((rot - 90.0).abs() < 1e-9 && (scale - 2.0).abs() < 1e-9);
        let cs = set_rotation_and_scale(&doc, r, 0.0, 1.0).unwrap();
        apply_raw(&mut doc, cs);
        let b = graphics::shape_of(doc.get(r).unwrap()).unwrap().bounds();
        assert!((b.max.x - b.min.x - 10.0).abs() < 1e-9 && (b.max.y - b.min.y - 5.0).abs() < 1e-9);
        assert_eq!(rotation_and_scale(doc.get(r).unwrap()), (0.0, 1.0));
    }

    #[test]
    fn a_leader_and_a_dimension_follow_the_key_points_they_are_fixed_to() {
        let (mut doc, part) = part();
        let (w, c) = add_window(&doc, part);
        apply_raw(&mut doc, vec![c]);
        let (r, c) = graphics::new_element(w, Shape::rect(pt(0.0, 0.0), pt(10.0, 5.0)));
        apply_raw(&mut doc, vec![c]);
        let mut pts = [pt(9.8, 5.1), pt(20.0, 20.0)];
        let held = anchored(&doc, w, &mut pts, 0.5).expect("near a corner");
        assert_eq!(pts[0], pt(10.0, 5.0));
        let (l, c) = graphics::new_element(
            w,
            Shape::Line {
                a: pts[0],
                b: pts[1],
            },
        );
        apply_raw(&mut doc, vec![c, Change::set(l, ANCHORS_KEY, held)]);
        let cs = transform(&doc, &[r], &Transform::translate(pt(1.0, 2.0)));
        apply_raw(&mut doc, cs.clone());
        let follow = derive(&doc, &cs);
        assert_eq!(follow.len(), 1);
        apply_raw(&mut doc, follow);
        let s = graphics::shape_of(doc.get(l).unwrap()).unwrap();
        assert_eq!(
            *s,
            Shape::Line {
                a: pt(11.0, 7.0),
                b: pt(20.0, 20.0)
            }
        );
        assert!(derive(&doc, &cs).is_empty(), "in line");
    }
}
