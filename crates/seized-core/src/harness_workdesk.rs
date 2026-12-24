//! The workdesk (T10.34; spec HPRJ-038, HPRJ-040, HWS-036, HWS-023~, HWS-032~): a 3D
//! document worked in the X/Y plane, with a global grid that control points snap to, a
//! local radial grid for points typed in polar coordinates, active dimensions on its paths'
//! segments, control points placed at a distance along a segment, segments bent by an
//! inserted point, and workspaces created from it. Points are typed in Cartesian or polar
//! coordinates, absolute or relative to the previous point.
//!
//! Z is locked: moving a control point in a workdesk keeps its height; Z stays editable as
//! a property. Active dimensions are not stored objects: each segment of a path between
//! neighbouring points has one, worked out from the path, and the path keeps the ones the
//! user deleted, flipped or spaced out by segment number.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_project as hpj;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The global grid of a workdesk (HPRJ-038): name, step, line pattern and thickness,
/// background and line colour.
pub const GRID_NAME_KEY: &str = "harness_workdesk.grid_name";
pub const GRID_DISTANCE_KEY: &str = "harness_workdesk.grid_distance";
pub const GRID_PATTERN_KEY: &str = "harness_workdesk.grid_pattern";
pub const GRID_THICKNESS_KEY: &str = "harness_workdesk.grid_thickness";
pub const GRID_COLOR_KEY: &str = "harness_workdesk.grid_color";
pub const GRID_LINE_COLOR_KEY: &str = "harness_workdesk.grid_line_color";
/// The value active dimensions show (HPRJ-038): [`SHOW_SEGMENT`] or [`SHOW_DISTANCE`].
pub const DIMENSION_VALUE_KEY: &str = "harness_workdesk.dimension_value";
pub const SHOW_SEGMENT: &str = "segment";
pub const SHOW_DISTANCE: &str = "distance";

/// The local radial grid of a workdesk (HPRJ-038): name, number of sectors, stepping
/// ([`STEP_FIXED`]: circles [`RADIAL_CIRCLES_KEY`] mm apart; [`STEP_RELATIVE`]: that many
/// circles across the distance from the path's first to its last point), background colour,
/// line pattern, thickness and colour.
pub const RADIAL_NAME_KEY: &str = "harness_workdesk.radial_name";
pub const RADIAL_SEGMENTS_KEY: &str = "harness_workdesk.radial_segments";
pub const RADIAL_STEPPING_KEY: &str = "harness_workdesk.radial_stepping";
pub const RADIAL_CIRCLES_KEY: &str = "harness_workdesk.radial_circles";
pub const RADIAL_COLOR_KEY: &str = "harness_workdesk.radial_color";
pub const RADIAL_PATTERN_KEY: &str = "harness_workdesk.radial_pattern";
pub const RADIAL_THICKNESS_KEY: &str = "harness_workdesk.radial_thickness";
pub const RADIAL_LINE_COLOR_KEY: &str = "harness_workdesk.radial_line_color";
pub const STEP_FIXED: &str = "fixed";
pub const STEP_RELATIVE: &str = "relative";
/// A radial grid's defaults: 12 sectors, circles 10 mm apart.
pub const DEFAULT_SEGMENTS: i64 = 12;
/// HLIB-067: the rays a new workdesk's radial grid has (4 to 360).
pub const RAYS_SETTING: &str = "user.harness.radial_rays";
pub const DEFAULT_CIRCLES: f64 = 10.0;

/// The workdesk settings' defaults for new workdesks (HPRJ-038).
pub const GRID_DISTANCE_SETTING: &str = "project.harness_workdesk_grid_distance";
pub const DIMENSION_VALUE_SETTING: &str = "project.harness_workdesk_dimension_value";

/// A path's deleted, flipped and spaced active dimensions, by segment number (HWS-036).
pub const DIM_DELETED_KEY: &str = "harness_path.dimensions_deleted";
pub const DIM_FLIPPED_KEY: &str = "harness_path.dimensions_flipped";
/// `segment=space` per line, mm.
pub const DIM_SPACE_KEY: &str = "harness_path.dimensions_space";

/// The keys a workspace made from a workdesk leaves behind (HPRJ-040).
pub const WORKDESK_KEYS: [&str; 15] = [
    GRID_NAME_KEY,
    GRID_DISTANCE_KEY,
    GRID_PATTERN_KEY,
    GRID_THICKNESS_KEY,
    GRID_COLOR_KEY,
    GRID_LINE_COLOR_KEY,
    DIMENSION_VALUE_KEY,
    RADIAL_NAME_KEY,
    RADIAL_SEGMENTS_KEY,
    RADIAL_STEPPING_KEY,
    RADIAL_CIRCLES_KEY,
    RADIAL_COLOR_KEY,
    RADIAL_PATTERN_KEY,
    RADIAL_THICKNESS_KEY,
    RADIAL_LINE_COLOR_KEY,
];

/// Whether `document` is a workdesk.
pub fn is_workdesk(doc: &Document, document: ObjectId) -> bool {
    doc.get(document).and_then(hpj::kind) == Some(hpj::DocKind::Workdesk)
}

/// The 3D document object `id` lies in.
pub fn document_of(doc: &Document, mut id: ObjectId) -> Option<ObjectId> {
    for _ in 0..16 {
        let o = doc.get(id)?;
        if o.class == hpj::DOCUMENT_CLASS {
            return Some(id);
        }
        id = o.parent?;
    }
    None
}

/// The grid step of workdesk `document`: its own, else `default` (the settings').
pub fn grid_distance(doc: &Document, document: ObjectId, default: f64) -> f64 {
    doc.get(document)
        .and_then(|o| o.get(GRID_DISTANCE_KEY))
        .and_then(Value::as_dec)
        .filter(|d| *d > 0.0)
        .unwrap_or(default)
}

/// Point `p` on the grid of step `step` in X and Y; Z as it is (HPRJ-038).
pub fn snap(p: [f64; 3], step: f64) -> [f64; 3] {
    if step <= 0.0 {
        return p;
    }
    [
        (p[0] / step).round() * step,
        (p[1] / step).round() * step,
        p[2],
    ]
}

fn position(c: &Object) -> [f64; 3] {
    hpa::CP_POSITION_KEYS.map(|k| c.get(k).and_then(Value::as_dec).unwrap_or(0.0))
}

fn set_position(id: ObjectId, p: [f64; 3]) -> Vec<Change> {
    hpa::CP_POSITION_KEYS
        .iter()
        .zip(p)
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect()
}

/// Point `p` where document `document` lets it be put (HPRJ-038): in a workdesk on the grid
/// (`default_step` when the workdesk has no step of its own), at `height` when it has one.
pub fn on_grid(
    doc: &Document,
    document: ObjectId,
    p: [f64; 3],
    height: Option<f64>,
    default_step: f64,
) -> [f64; 3] {
    if !is_workdesk(doc, document) {
        return p;
    }
    let s = snap(p, grid_distance(doc, document, default_step));
    [s[0], s[1], height.unwrap_or(p[2])]
}

/// The changes moving control point `cp` to `to` (HPRJ-038): in a workdesk onto the grid
/// (`default_step` when the workdesk has no step of its own) and at its own height.
pub fn move_control_point(
    doc: &Document,
    cp: ObjectId,
    to: [f64; 3],
    default_step: f64,
) -> Result<Vec<Change>, String> {
    let c = doc
        .get(cp)
        .filter(|o| o.class == hpa::CONTROL_POINT_CLASS)
        .ok_or("No such control point")?;
    let to = document_of(doc, cp).map_or(to, |d| {
        on_grid(doc, d, to, Some(position(c)[2]), default_step)
    });
    Ok(set_position(cp, to))
}

/// A workdesk's local radial grid (HPRJ-038).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radial {
    pub segments: i64,
    pub relative: bool,
    /// Fixed: the distance between circles, mm; relative: the number of circles.
    pub circles: f64,
}

/// Workdesk `document`'s radial grid, its defaults where it has no values.
pub fn radial(doc: &Document, document: ObjectId) -> Radial {
    let o = doc.get(document);
    Radial {
        segments: o
            .and_then(|o| o.get(RADIAL_SEGMENTS_KEY))
            .and_then(Value::as_int)
            .filter(|n| *n > 0)
            .unwrap_or(DEFAULT_SEGMENTS),
        relative: o.is_some_and(|o| o.text(RADIAL_STEPPING_KEY) == STEP_RELATIVE),
        circles: o
            .and_then(|o| o.get(RADIAL_CIRCLES_KEY))
            .and_then(Value::as_dec)
            .filter(|n| *n > 0.0)
            .unwrap_or(DEFAULT_CIRCLES),
    }
}

impl Radial {
    /// The distance between circles: fixed, or the path's span from its `first` to its
    /// `last` point divided into the number of circles.
    pub fn spacing(&self, first: [f64; 3], last: [f64; 3]) -> f64 {
        if self.relative {
            let span = ((last[0] - first[0]).powi(2) + (last[1] - first[1]).powi(2)).sqrt();
            span / self.circles
        } else {
            self.circles
        }
    }

    /// Polar `radius` and `angle` (degrees) on this grid: the radius on a circle `spacing`
    /// apart (none when the spacing is 0), the angle on a sector boundary.
    pub fn snap(&self, radius: f64, angle: f64, spacing: f64) -> (f64, f64) {
        let sector = 360.0 / self.segments as f64;
        let r = if spacing > 1e-9 {
            (radius / spacing).round() * spacing
        } else {
            radius
        };
        (r, (angle / sector).round() * sector)
    }
}

/// How typed coordinates are read (HPRJ-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Coords {
    /// X, Y, Z.
    #[default]
    Cartesian,
    /// Radius, angle in degrees from X counter-clockwise, Z.
    Polar,
}

/// Whether typed coordinates count from the origin or from the previous point (HPRJ-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Measure {
    #[default]
    Absolute,
    Relative,
}

/// The point typed values `v` give (HPRJ-038): Cartesian `x y z` or polar `radius angle z`,
/// from the origin or from `previous` (relative; Z added too).
pub fn typed_point(
    previous: Option<[f64; 3]>,
    coords: Coords,
    measure: Measure,
    v: [f64; 3],
) -> [f64; 3] {
    let d = match coords {
        Coords::Cartesian => v,
        Coords::Polar => {
            let (s, c) = v[1].to_radians().sin_cos();
            [v[0] * c, v[0] * s, v[2]]
        }
    };
    match (measure, previous) {
        (Measure::Relative, Some(p)) => [p[0] + d[0], p[1] + d[1], p[2] + d[2]],
        _ => d,
    }
}

/// What an active dimension shows (HPRJ-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// The path's length along the segment, in square brackets (the default).
    Segment,
    /// The straight distance between the segment's control points.
    Distance,
}

/// What workdesk `document`'s dimensions show: its own choice, else `default`.
pub fn shown(doc: &Document, document: ObjectId, default: &str) -> Shown {
    let own = doc
        .get(document)
        .map(|o| o.text(DIMENSION_VALUE_KEY))
        .filter(|t| !t.is_empty())
        .unwrap_or(default);
    if own == SHOW_DISTANCE {
        Shown::Distance
    } else {
        Shown::Segment
    }
}

/// An active dimension: segment `segment` of `path`, between its points `segment` and
/// `segment + 1` (the start, the control points, the end).
#[derive(Debug, Clone, PartialEq)]
pub struct Dimension {
    pub path: ObjectId,
    pub segment: usize,
    /// Along the path, mm.
    pub length: f64,
    /// Straight, mm.
    pub distance: f64,
    pub flipped: bool,
    /// Offset from the object, mm.
    pub space: f64,
}

impl Dimension {
    /// The text shown (HPRJ-038).
    pub fn text(&self, shown: Shown) -> String {
        match shown {
            Shown::Segment => format!("[{:.1}]", self.length),
            Shown::Distance => format!("{:.1}", self.distance),
        }
    }
}

fn numbers(o: &Object, key: &str) -> Vec<usize> {
    o.text(key)
        .split_whitespace()
        .filter_map(|t| t.parse().ok())
        .collect()
}

fn spaces(o: &Object) -> Vec<(usize, f64)> {
    o.text(DIM_SPACE_KEY)
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            Some((k.trim().parse().ok()?, v.trim().parse().ok()?))
        })
        .collect()
}

/// The length of evaluated `polyline` between the vertices nearest `a` and `b`.
fn along(
    polyline: &[seized_geom::view3d::Vec3],
    a: seized_geom::view3d::Vec3,
    b: seized_geom::view3d::Vec3,
) -> f64 {
    let nearest = |q: seized_geom::view3d::Vec3| {
        polyline
            .iter()
            .enumerate()
            .min_by(|x, y| (*x.1 - q).length().total_cmp(&(*y.1 - q).length()))
            .map_or(0, |(k, _)| k)
    };
    let (i, j) = (nearest(a), nearest(b));
    let (i, j) = (i.min(j), i.max(j));
    polyline[i..=j]
        .windows(2)
        .map(|w| (w[1] - w[0]).length())
        .sum()
}

/// Path `o`'s active dimensions (HWS-036), one per segment, without the deleted ones. The
/// length along a rounded or spline path is measured on its evaluated line between the
/// points nearest the segment's control points.
pub fn dimensions(doc: &Document, o: &Object) -> Vec<Dimension> {
    let pts = hpa::points(doc, o);
    let ev = hpa::evaluate(doc, o);
    let deleted = numbers(o, DIM_DELETED_KEY);
    let flipped = numbers(o, DIM_FLIPPED_KEY);
    let spaces = spaces(o);
    pts.windows(2)
        .enumerate()
        .filter(|(k, _)| !deleted.contains(k))
        .map(|(k, w)| Dimension {
            path: o.id,
            segment: k,
            length: along(&ev.polyline, w[0].at, w[1].at),
            distance: (w[1].at - w[0].at).length(),
            flipped: flipped.contains(&k),
            space: spaces
                .iter()
                .find(|(s, _)| *s == k)
                .map_or(0.0, |(_, v)| *v),
        })
        .collect()
}

fn set_numbers(id: ObjectId, key: &str, mut v: Vec<usize>) -> Change {
    v.sort_unstable();
    v.dedup();
    let t: Vec<String> = v.iter().map(usize::to_string).collect();
    Change::set(id, key, Value::Text(t.join(" ")))
}

/// Delete (HWS-036): path `o`'s dimension of segment `segment` goes.
pub fn delete_dimension(o: &Object, segment: usize) -> Change {
    let mut v = numbers(o, DIM_DELETED_KEY);
    v.push(segment);
    set_numbers(o.id, DIM_DELETED_KEY, v)
}

/// Regenerate (HWS-036): path `o`'s deleted dimensions come back.
pub fn regenerate(o: &Object) -> Change {
    Change::set(o.id, DIM_DELETED_KEY, Value::Text(String::new()))
}

/// Flipped (HWS-036): the dimension of segment `segment` on the other side, or back.
pub fn set_flipped(o: &Object, segment: usize, on: bool) -> Change {
    let mut v = numbers(o, DIM_FLIPPED_KEY);
    v.retain(|k| *k != segment);
    if on {
        v.push(segment);
    }
    set_numbers(o.id, DIM_FLIPPED_KEY, v)
}

/// Additional space (HWS-036) of the dimension of segment `segment`, mm, not negative.
pub fn set_space(o: &Object, segment: usize, space: f64) -> Result<Change, String> {
    if space.is_nan() || space < 0.0 {
        return Err("The additional space cannot be negative".into());
    }
    let mut v = spaces(o);
    v.retain(|(k, _)| *k != segment);
    if space > 0.0 {
        v.push((segment, space));
    }
    v.sort_by_key(|(k, _)| *k);
    let t: Vec<String> = v.iter().map(|(k, s)| format!("{k}={s}")).collect();
    Ok(Change::set(o.id, DIM_SPACE_KEY, Value::Text(t.join("\n"))))
}

/// Which neighbouring point stays where it is while a segment's length changes (HWS-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Right,
}

/// The changes moving point `k` of path `o` (0 its start, then its control points, then its
/// end) to `to`: a control point or a free end moves; an end on a pin or auxiliary pin is
/// fixed.
pub fn move_point(
    doc: &Document,
    o: &Object,
    k: usize,
    to: [f64; 3],
) -> Result<Vec<Change>, String> {
    let cps = hpa::control_points(doc, o.id);
    let last = cps.len() + 1;
    let side = match k {
        0 => Some(EndSide::A),
        k if k == last => Some(EndSide::B),
        _ => None,
    };
    match side {
        None => Ok(set_position(cps[k - 1].id, to)),
        Some(s) => match hpa::end(o, s) {
            End::Free(_) => {
                let key = hpa::END_AT_KEYS[s.index()];
                Ok(vec![Change::set(
                    o.id,
                    key,
                    Value::Text(format!("{} {} {}", to[0], to[1], to[2])),
                )])
            }
            _ => Err("That end sits on a pin and cannot move".into()),
        },
    }
}

/// Segment length (HWS-036): segment `segment` of path `o` becomes `length` long, the
/// `anchor` side staying and the other point moving along the segment's direction.
pub fn set_segment_length(
    doc: &Document,
    o: &Object,
    segment: usize,
    length: f64,
    anchor: Anchor,
) -> Result<Vec<Change>, String> {
    if length.is_nan() || length <= 0.0 {
        return Err("A segment length must be more than 0".into());
    }
    let pts = hpa::points(doc, o);
    let (a, b) = match (pts.get(segment), pts.get(segment + 1)) {
        (Some(a), Some(b)) => (a.at, b.at),
        _ => return Err(format!("The path has no segment {}", segment + 1)),
    };
    let d = b - a;
    if d.length() < 1e-9 {
        return Err("The segment has no direction".into());
    }
    let u = d * (1.0 / d.length());
    let (k, to) = match anchor {
        Anchor::Left => (segment + 1, a + u * length),
        Anchor::Right => (segment, b - u * length),
    };
    move_point(doc, o, k, [to.x, to.y, to.z])
}

/// A control point `distance` mm along path `o` from its point `from`, toward the next point
/// (`forward`) or the previous (HWS-023~: offset placement in the workdesk). Within the
/// segment only.
pub fn point_along(
    doc: &Document,
    o: &Object,
    from: usize,
    distance: f64,
    forward: bool,
) -> Result<Vec<Change>, String> {
    let pts = hpa::points(doc, o);
    let to = if forward {
        from.checked_add(1)
    } else {
        from.checked_sub(1)
    };
    let (a, b) = match (pts.get(from), to.and_then(|t| pts.get(t))) {
        (Some(a), Some(b)) => (a.at, b.at),
        _ => return Err("There is no segment on that side of the point".into()),
    };
    let d = b - a;
    if distance.is_nan() || distance <= 0.0 || distance >= d.length() {
        return Err(format!(
            "The distance must be between 0 and {:.1} mm",
            d.length()
        ));
    }
    let p = a + d * (distance / d.length());
    Ok(hpa::add_control_point(doc, o, [p.x, p.y, p.z]))
}

/// Bend path segment (HWS-032~): segment `segment` of path `o` gets a control point at its
/// middle moved by `offset`, so the segment bends there.
pub fn bend_segment(
    doc: &Document,
    o: &Object,
    segment: usize,
    offset: [f64; 3],
) -> Result<Vec<Change>, String> {
    let pts = hpa::points(doc, o);
    let (a, b) = match (pts.get(segment), pts.get(segment + 1)) {
        (Some(a), Some(b)) => (a.at, b.at),
        _ => return Err(format!("The path has no segment {}", segment + 1)),
    };
    let m = (a + b) * 0.5;
    let at = [m.x + offset[0], m.y + offset[1], m.z + offset[2]];
    // The new point goes into this segment, whatever segment passes nearest the bent spot.
    let mut out: Vec<Change> = hpa::control_points(doc, o.id)
        .into_iter()
        .enumerate()
        .filter(|(n, _)| *n >= segment)
        .map(|(n, c)| Change::set(c.id, hpa::CP_ORDER_KEY, Value::Int(n as i64 + 1)))
        .collect();
    let mut c = Object::new(hpa::CONTROL_POINT_CLASS);
    c.parent = Some(o.id);
    c.props
        .insert_raw(hpa::CP_ORDER_KEY, 0, Value::Int(segment as i64));
    for (k, v) in hpa::CP_POSITION_KEYS.iter().zip(at) {
        c.props.insert_raw(k, 0, Value::Dec(v));
    }
    out.push(Change::Insert(c));
    Ok(out)
}

/// Create > Workspace (HPRJ-040): a workspace `name` beside workdesk `workdesk`, a copy of
/// it without its grid and dimension choice and linked to it in neither direction.
pub fn workspace_from(
    doc: &Document,
    workdesk: ObjectId,
    name: &str,
) -> Result<(ObjectId, Vec<Change>), String> {
    if !is_workdesk(doc, workdesk) {
        return Err("Only a workdesk makes a workspace".into());
    }
    let parent = doc
        .get(workdesk)
        .and_then(|o| o.parent)
        .ok_or("No variant")?;
    // The name is checked as a new workspace's would be.
    hpj::add_document(doc, parent, hpj::DocKind::Workspace, name, "", 0)?;
    let (id, mut changes) = hpj::copy_subtree(doc, workdesk, name.trim());
    for c in &mut changes {
        if let Change::Insert(o) = c
            && o.id == id
        {
            o.props.insert_raw(
                hpj::KIND_KEY,
                0,
                Value::Text(hpj::DocKind::Workspace.key().into()),
            );
            for k in WORKDESK_KEYS {
                o.props.remove(k, 0);
            }
        }
        if let Change::Insert(o) = c
            && o.class == hd::PATH_CLASS
        {
            for k in [DIM_DELETED_KEY, DIM_FLIPPED_KEY, DIM_SPACE_KEY] {
                o.props.remove(k, 0);
            }
        }
    }
    Ok((id, changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_points_and_the_radial_grid() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        let p = Some([10.0, 10.0, 5.0]);
        assert!(near(
            typed_point(p, Coords::Cartesian, Measure::Relative, [5.0, 0.0, 0.0]),
            [15.0, 10.0, 5.0]
        ));
        assert!(near(
            typed_point(p, Coords::Polar, Measure::Absolute, [10.0, 90.0, 0.0]),
            [0.0, 10.0, 0.0]
        ));
        assert!(near(
            typed_point(p, Coords::Polar, Measure::Relative, [10.0, 180.0, 0.0]),
            [0.0, 10.0, 5.0]
        ));
        // Fixed stepping: circles 10 apart, 12 sectors of 30 degrees.
        let fixed = Radial {
            segments: 12,
            relative: false,
            circles: 10.0,
        };
        assert_eq!(
            fixed.snap(23.0, 50.0, fixed.spacing([0.0; 3], [0.0; 3])),
            (20.0, 60.0)
        );
        // Relative stepping: 4 circles across a 100 mm span.
        let relative = Radial {
            segments: 4,
            relative: true,
            circles: 4.0,
        };
        let spacing = relative.spacing([0.0; 3], [100.0, 0.0, 0.0]);
        assert_eq!(spacing, 25.0);
        assert_eq!(relative.snap(60.0, 100.0, spacing), (50.0, 90.0));
    }

    #[test]
    fn snapping_keeps_the_height() {
        assert_eq!(snap([12.4, -7.6, 3.0], 5.0), [10.0, -10.0, 3.0]);
        assert_eq!(snap([1.0, 2.0, 3.0], 0.0), [1.0, 2.0, 3.0]);
    }
}
