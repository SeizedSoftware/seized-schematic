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
    let Some((w, turn)) = default_window(doc, part, u) else {
        return Vec::new();
    };
    let t = placing(w, at, direction + turn);
    graphics::elements(doc, w.id)
        .into_iter()
        .filter(|o| o.class != crate::props::class::TEXT)
        .filter_map(graphics::shape_of)
        .map(|s| s.transform(&t))
        .collect()
}

/// Window `window`'s drawing placed on page `page` (HPRT-038, HPRJ-086: a drawing header or
/// any symbol), its connecting point at `at` along `direction`: its shapes as elements and
/// its texts, those with a formula showing its value in `env` (the placed text keeps the
/// formula, so it stays a replaceable value; texts without one are fixed titles).
pub fn place(
    doc: &Document,
    window: ObjectId,
    page: ObjectId,
    at: Point,
    direction: f64,
    env: &crate::formula::Env,
) -> Result<Vec<Change>, String> {
    let w = doc
        .get(window)
        .filter(|o| o.class == WINDOW_CLASS)
        .ok_or("No such 2D window")?;
    let t = placing(w, at, direction);
    let mut out = Vec::new();
    for o in graphics::elements(doc, window) {
        let Some(shape) = graphics::shape_of(o) else {
            continue;
        };
        let mut copy = o.clone();
        copy.id = ObjectId::new();
        copy.parent = Some(page);
        // Groups stay in the library window; the placed drawing is loose elements.
        copy.props.remove(crate::groups::GROUP_KEY, 0);
        copy.props
            .insert_raw(graphics::GEOMETRY_KEY, 0, Value::Shape(shape.transform(&t)));
        if let Some(f) = crate::formula::Formula::of(o) {
            let shown = crate::formula::show(
                &f,
                &crate::formula::Env {
                    object: Some(o),
                    ..*env
                },
            );
            copy.props.insert_raw(
                crate::text::CONTENT_KEY,
                0,
                Value::MlText(crate::value::MlText::single(
                    crate::value::Lang::new("en"),
                    shown,
                )),
            );
        }
        out.push(Change::Insert(copy));
    }
    Ok(out)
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

/// The changes transforming elements `ids` (groups resolved) by `t` (HLIB-058): shapes
/// transformed; texts keep reading left to right and scale their size.
pub fn transform(doc: &Document, ids: &[ObjectId], t: &Transform) -> Vec<Change> {
    let layers = crate::layers::Layers::of(doc);
    let mut out = Vec::new();
    for id in resolve(doc, ids) {
        let Some(o) = doc.get(id) else { continue };
        let Some(s) = graphics::shape_of(o) else {
            continue;
        };
        out.push(graphics::set_shape(id, s.transform(t)));
        for (k, v) in crate::text::transform_props(o, layers.of_element(o), t) {
            out.push(Change::set(id, k, v));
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
}
