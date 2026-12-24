//! Routing aids (T8.17, ADR-0133; spec RTE-007, RTE-011, RTE-014…017): curves, routing
//! ranges, wiring cut-outs, clamps, ties and protections in a layout space, each a source
//! of paths of the routing network or a check on what is routed through it.

use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::routing3d::{Entry, Path};
use crate::value::Value;

/// A curve (RTE-014): its points, start to end.
pub const CURVE_CLASS: &str = "routing_curve3d";
/// `x,y,z,gx,gy,gz,bending` per point, `;`-separated.
pub const CURVE_POINTS_KEY: &str = "curve3d_points";
/// A routing range (RTE-016).
pub const RANGE_CLASS: &str = "routing_range3d";
/// A wiring cut-out (RTE-017).
pub const CUTOUT_CLASS: &str = "wiring_cutout3d";
/// A clamp, tie or protection (RTE-007).
pub const ACCESSORY_CLASS: &str = "routing_accessory3d";

/// A cuboid aid's frame (its bottom-left corner and axes, layout space coordinates) and
/// size, as `x,y,z,qw,qx,qy,qz` and three decimals.
pub const FRAME_KEY: &str = "aid3d_frame";
pub const SIZE_KEYS: [&str; 3] = ["aid3d_width", "aid3d_height", "aid3d_depth"];
/// A cut-out's extra length (RTE-017); none: the project's default.
pub const EXTRA_LENGTH_KEY: &str = "cutout3d_extra_length";
/// The project's extra length of wiring cut-outs (RTE-017).
pub const CUTOUT_EXTRA_SETTING: &str = "project.routing3d.cutout_extra_length";
/// Routing ranges are crossed along their axes instead of directly (RTE-016, RTE-027).
pub const ORTHOGONAL_RANGES_SETTING: &str = "project.routing3d.orthogonal_ranges";
/// An accessory's kind: `clamp`, `tie` or `protection`.
pub const ACCESSORY_KIND_KEY: &str = "accessory3d_kind";
/// A tie's or protection's host: the paths or curves it sits on, space-separated ids.
pub const HOSTS_KEY: &str = "accessory3d_hosts";
/// Bundle diameter limits (RTE-007), mm.
pub const MIN_DIAMETER_KEY: &str = "accessory3d_min_bundle_diameter";
pub const MAX_DIAMETER_KEY: &str = "accessory3d_max_bundle_diameter";

/// How far a cut-out's path reaches out of its front and rear faces (mm, ADR-0133).
pub const APPROACH: f64 = 10.0;

/// Straight pieces per curve segment.
const SAMPLES: usize = 8;

fn dec(o: &Object, k: &str) -> Option<f64> {
    match o.get(k) {
        Some(Value::Dec(x)) => Some(*x),
        Some(Value::Coord(x)) => Some(*x),
        Some(Value::Int(n)) => Some(*n as f64),
        _ => None,
    }
}

// --- Curves (RTE-014, RTE-015) -----------------------------------------------------------

/// A point of a curve: position, gradient (zero: from the neighbours) and bending factor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvePoint {
    pub at: Vec3,
    pub gradient: Vec3,
    pub bending: f64,
}

impl CurvePoint {
    pub fn at(at: Vec3) -> CurvePoint {
        CurvePoint {
            at,
            gradient: v3(0.0, 0.0, 0.0),
            bending: 1.0,
        }
    }
}

/// The points of curve `o`.
pub fn curve_points(o: &Object) -> Vec<CurvePoint> {
    o.text(CURVE_POINTS_KEY)
        .split(';')
        .filter_map(|p| {
            let v: Vec<f64> = p.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let [x, y, z, gx, gy, gz, b] = <[f64; 7]>::try_from(v).ok()?;
            Some(CurvePoint {
                at: v3(x, y, z),
                gradient: v3(gx, gy, gz),
                bending: b,
            })
        })
        .collect()
}

fn points_text(points: &[CurvePoint]) -> String {
    points
        .iter()
        .map(|p| {
            format!(
                "{},{},{},{},{},{},{}",
                p.at.x, p.at.y, p.at.z, p.gradient.x, p.gradient.y, p.gradient.z, p.bending
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn check(points: &[CurvePoint]) -> Result<(), String> {
    if points.len() < 3 {
        return Err("A curve needs a start point and at least two more points".into());
    }
    if points
        .iter()
        .any(|p| p.bending < 0.0 || !p.bending.is_finite())
    {
        return Err("A bending factor is not negative".into());
    }
    Ok(())
}

/// A new curve in `space` through `points` (RTE-014).
pub fn curve(space: ObjectId, points: &[CurvePoint]) -> Result<Object, String> {
    check(points)?;
    let mut o = Object::new(CURVE_CLASS);
    o.parent = Some(space);
    o.props
        .insert_raw(CURVE_POINTS_KEY, 0, Value::Text(points_text(points)));
    Ok(o)
}

/// The change giving curve `id` `points`, checked (RTE-014: no negative bending factor).
pub fn set_curve(id: ObjectId, points: &[CurvePoint]) -> Result<Change, String> {
    check(points)?;
    Ok(Change::set(
        id,
        CURVE_POINTS_KEY,
        Value::Text(points_text(points)),
    ))
}

/// The tangent at point `k`: its gradient times its bending factor, or the Catmull–Rom
/// direction from its neighbours when its gradient is zero.
fn tangent(points: &[CurvePoint], k: usize) -> Vec3 {
    let p = points[k];
    let g = if p.gradient.length() > 1e-12 {
        p.gradient
    } else {
        let prev = points[k.saturating_sub(1)].at;
        let next = points[(k + 1).min(points.len() - 1)].at;
        (next - prev) * 0.5
    };
    g * p.bending
}

/// The curve's polyline (RTE-014): each segment a cubic Hermite spline in [`SAMPLES`] pieces.
pub fn polyline(points: &[CurvePoint]) -> Vec<Vec3> {
    if points.len() < 2 {
        return points.iter().map(|p| p.at).collect();
    }
    let mut out = vec![points[0].at];
    for k in 0..points.len() - 1 {
        let (p0, p1) = (points[k].at, points[k + 1].at);
        let (m0, m1) = (tangent(points, k), tangent(points, k + 1));
        for s in 1..=SAMPLES {
            let t = s as f64 / SAMPLES as f64;
            let (t2, t3) = (t * t, t * t * t);
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            out.push(p0 * h00 + m0 * h10 + p1 * h01 + m1 * h11);
        }
    }
    out
}

/// The direction the curve leaves its first point or enters its last (`at_end`): the
/// spline's tangent there.
pub fn end_direction(points: &[CurvePoint], at_end: bool) -> Vec3 {
    let d = tangent(points, if at_end { points.len() - 1 } else { 0 });
    d * (1.0 / d.length().max(1e-12))
}

/// New control point (RTE-015): `at` inserted between the two neighbouring points nearest
/// it along the curve.
pub fn add_point(points: &[CurvePoint], at: Vec3) -> Vec<CurvePoint> {
    let line = polyline(points);
    let nearest = (0..line.len())
        .min_by(|a, b| {
            (line[*a] - at)
                .length()
                .total_cmp(&(line[*b] - at).length())
        })
        .unwrap_or(0);
    // Sample i lies in segment i / SAMPLES (the last sample in the last segment).
    let segment = (nearest.saturating_sub(1) / SAMPLES).min(points.len().saturating_sub(2));
    let mut out = points.to_vec();
    out.insert(segment + 1, CurvePoint::at(at));
    out
}

/// Align curve run tangentially (RTE-015): the first or last point's gradient along `edge`,
/// reversed with `reverse` (Shift), keeping the gradient's length.
pub fn align_end(
    points: &[CurvePoint],
    at_end: bool,
    edge: Vec3,
    reverse: bool,
) -> Vec<CurvePoint> {
    let mut out = points.to_vec();
    let k = if at_end { out.len() - 1 } else { 0 };
    let neighbour = if at_end { out[k - 1].at } else { out[1].at };
    let span = (out[k].at - neighbour).length();
    let dir = edge * (1.0 / edge.length().max(1e-12));
    // The curve runs from start to end: at the end it arrives along the edge, at the start
    // it leaves along it.
    out[k].gradient = dir * (if reverse { -span } else { span });
    out
}

/// The paths of the curves of `space`: their polylines' pieces.
pub fn curve_paths(doc: &Document, space: ObjectId) -> Vec<Path> {
    doc.children(space)
        // ADR-0136: a free curve belongs to its connection alone.
        .filter(|o| o.class == CURVE_CLASS && !crate::free_route3d::is_free(o))
        .flat_map(|o| {
            let line = polyline(&curve_points(o));
            line.windows(2)
                .map(|w| Path {
                    a: w[0],
                    b: w[1],
                    source: o.id,
                    automatic: false,
                    entry: Entry::Along,
                    fixed_length: None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

// --- Cuboid aids: ranges, cut-outs, clamps -------------------------------------------------

/// A cuboid aid: frame and size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cuboid {
    pub frame: Rigid,
    pub size: Vec3,
}

impl Cuboid {
    /// The cuboid stored on aid `o`.
    pub fn of(o: &Object) -> Option<Cuboid> {
        let v: Vec<f64> = o
            .text(FRAME_KEY)
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        let [x, y, z, qw, qx, qy, qz] = <[f64; 7]>::try_from(v).ok()?;
        let size = SIZE_KEYS.map(|k| dec(o, k).unwrap_or(0.0));
        Some(Cuboid {
            frame: Rigid {
                translation: v3(x, y, z),
                rotation: seized_geom::model3d::Quat {
                    w: qw,
                    x: qx,
                    y: qy,
                    z: qz,
                },
            },
            size: v3(size[0], size[1], size[2]),
        })
    }

    fn write(&self, o: &mut Object) {
        let (t, q) = (self.frame.translation, self.frame.rotation);
        o.props.insert_raw(
            FRAME_KEY,
            0,
            Value::Text(format!(
                "{},{},{},{},{},{},{}",
                t.x, t.y, t.z, q.w, q.x, q.y, q.z
            )),
        );
        for (k, v) in SIZE_KEYS
            .iter()
            .zip([self.size.x, self.size.y, self.size.z])
        {
            o.props.insert_raw(k, 0, Value::Dec(v));
        }
    }

    /// `p` in the cuboid's own coordinates.
    fn local(&self, p: Vec3) -> Vec3 {
        self.frame.inverse().apply(p)
    }

    /// Whether `p` lies in the cuboid, within `tol`.
    pub fn contains(&self, p: Vec3, tol: f64) -> bool {
        let l = self.local(p);
        (-tol..=self.size.x + tol).contains(&l.x)
            && (-tol..=self.size.y + tol).contains(&l.y)
            && (-tol..=self.size.z + tol).contains(&l.z)
    }

    /// The way from `a` to `b` inside: direct, or along the axes when `orthogonal`.
    pub fn distance(&self, a: Vec3, b: Vec3, orthogonal: bool) -> f64 {
        let d = self.local(b) - self.local(a);
        if orthogonal {
            d.x.abs() + d.y.abs() + d.z.abs()
        } else {
            d.length()
        }
    }

    /// The centre line through the cuboid along its depth (Z), from [`APPROACH`] before its
    /// front face to as far behind its rear: a panel is thinner than the network's merge
    /// tolerance, and a path within it alone would merge into one node.
    fn through(&self) -> (Vec3, Vec3) {
        let c = |z: f64| {
            self.frame
                .apply(v3(self.size.x / 2.0, self.size.y / 2.0, z))
        };
        (c(self.size.z + APPROACH), c(-APPROACH))
    }

    /// The centre line along its width (X).
    fn along(&self) -> (Vec3, Vec3) {
        let c = |x: f64| {
            self.frame
                .apply(v3(x, self.size.y / 2.0, self.size.z / 2.0))
        };
        (c(0.0), c(self.size.x))
    }
}

fn cuboid_object(class: &str, space: ObjectId, c: &Cuboid) -> Result<Object, String> {
    if c.size.x <= 0.0 || c.size.y <= 0.0 || c.size.z <= 0.0 {
        return Err("Enter a width, height and depth above 0".into());
    }
    let mut o = Object::new(class);
    o.parent = Some(space);
    c.write(&mut o);
    Ok(o)
}

/// A routing range (RTE-016) in `space`.
pub fn range(space: ObjectId, c: &Cuboid) -> Result<Object, String> {
    cuboid_object(RANGE_CLASS, space, c)
}

/// The routing ranges of `space`.
pub fn ranges(doc: &Document, space: ObjectId) -> Vec<(ObjectId, Cuboid)> {
    doc.children(space)
        .filter(|o| o.class == RANGE_CLASS)
        .filter_map(|o| Some((o.id, Cuboid::of(o)?)))
        .collect()
}

/// A wiring cut-out (RTE-017) in `space` (its depth the panel's thickness), with `extra`
/// length or the project default.
pub fn cutout(space: ObjectId, c: &Cuboid, extra: Option<f64>) -> Result<Object, String> {
    let mut o = cuboid_object(CUTOUT_CLASS, space, c)?;
    if let Some(e) = extra {
        if e < 0.0 {
            return Err("The extra length is not negative".into());
        }
        o.props.insert_raw(EXTRA_LENGTH_KEY, 0, Value::Dec(e));
    }
    Ok(o)
}

/// The extra length cut-out `o` adds (RTE-017).
pub fn extra_length(o: &Object, default: f64) -> f64 {
    dec(o, EXTRA_LENGTH_KEY).unwrap_or(default)
}

/// A clamp (RTE-007) in `space`: guides connections along its width.
pub fn clamp(space: ObjectId, c: &Cuboid) -> Result<Object, String> {
    let mut o = cuboid_object(ACCESSORY_CLASS, space, c)?;
    o.props
        .insert_raw(ACCESSORY_KIND_KEY, 0, Value::Text("clamp".into()));
    Ok(o)
}

/// Whether `o` lies in layout space `space`: directly, or below an item of it (a comb's
/// cut-out).
fn in_space(doc: &Document, o: &Object, space: ObjectId) -> bool {
    let mut at = o.parent;
    let mut depth = 0;
    while let Some(p) = at.filter(|_| depth < 256) {
        if p == space {
            return true;
        }
        at = doc.get(p).and_then(|x| x.parent);
        depth += 1;
    }
    false
}

/// The paths of the cut-outs (front to rear) and clamps (along) of `space`.
pub fn cuboid_paths(doc: &Document, space: ObjectId) -> Vec<Path> {
    doc.of_class(CUTOUT_CLASS)
        .chain(doc.of_class(ACCESSORY_CLASS))
        .filter(|o| in_space(doc, o, space))
        .filter_map(|o| {
            let c = Cuboid::of(o)?;
            let (a, b) = match o.class.as_str() {
                CUTOUT_CLASS => c.through(),
                ACCESSORY_CLASS if o.text(ACCESSORY_KIND_KEY) == "clamp" => c.along(),
                _ => return None,
            };
            Some(Path {
                a,
                b,
                source: o.id,
                automatic: false,
                // Wires go through a cut-out or clamp, not into its side.
                entry: Entry::Ends,
                fixed_length: None,
            })
        })
        .collect()
}

/// Every path the aids of `space` contribute to the network.
pub fn paths(doc: &Document, space: ObjectId) -> Vec<Path> {
    let mut out = curve_paths(doc, space);
    out.extend(cuboid_paths(doc, space));
    out
}

/// A wiring comb (RTE-011) from `start` to `end` on mounting surface `surface`: the rail, and
/// below it a wiring cut-out through its whole length, leading connections from the front to
/// the rear: the profile's width and height, or the width and depth its comb outline
/// defines (`cutout`, MD-057). Its id and the changes.
pub fn wiring_comb(
    doc: &Document,
    surface: &Object,
    profile: (f64, f64),
    cutout: Option<(f64, f64)>,
    points: ((f64, f64), (f64, f64)),
    store: &mut crate::mechanics3d::Store<'_>,
) -> Result<(ObjectId, Vec<Change>), String> {
    use crate::mechanics3d as m3;
    let (comb, mut changes) = m3::length_item(
        surface,
        m3::LengthKind::WiringComb,
        profile,
        points,
        m3::LengthHandle::Center,
        store,
    )?;
    let item = changes
        .iter()
        .find_map(|c| match c {
            Change::Insert(o) if o.id == comb => Some(o.clone()),
            _ => None,
        })
        .ok_or("the comb was not created")?;
    let parent = item
        .parent
        .and_then(|p| doc.get(p))
        .map(|p| crate::placement3d::world(doc, p))
        .unwrap_or(Rigid::IDENTITY);
    let (width, depth) = cutout.unwrap_or(profile);
    let size = v3(dec(&item, m3::LENGTH_KEY).unwrap_or(0.0), width, depth);
    let mut cut = cuboid_object(
        CUTOUT_CLASS,
        comb,
        &Cuboid {
            frame: parent.then_inner(&crate::placement3d::placement(&item)),
            size,
        },
    )?;
    cut.parent = Some(comb);
    changes.push(Change::Insert(cut));
    Ok((comb, changes))
}

/// The changes keeping comb `comb`'s cut-outs as long as the comb when its length becomes
/// `length` (MD-057: dragged to length, the cut-out follows).
pub fn comb_length(doc: &Document, comb: ObjectId, length: f64) -> Vec<Change> {
    doc.children(comb)
        .filter(|o| o.class == CUTOUT_CLASS)
        .map(|o| Change::set(o.id, SIZE_KEYS[0], Value::Dec(length)))
        .collect()
}

// --- Checks (ADR-0133) ------------------------------------------------------------------------

/// The check run's bundle issues (RTE-007): ties and protections whose bundle lies outside
/// their limits.
pub fn bundle_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<crate::check::Issue> {
    let doc = ctx.doc;
    crate::layout_space::layout_spaces(doc)
        .into_iter()
        .flat_map(|s| bundles(doc, s.id))
        .filter(|b| !b.fits())
        .filter(|b| doc.get(b.accessory).is_some_and(|o| ctx.in_scope(o)))
        .map(|b| {
            crate::check::Issue::new(
                b.accessory,
                crate::check::numbers::BUNDLE_DIAMETER,
                [
                    format!("{:.1}", b.diameter),
                    format!("{:.1}", b.limits.0),
                    format!("{:.1}", b.limits.1),
                ],
            )
        })
        .collect()
}

/// The check run's range issues (RTE-016): items lying in or protruding into a routing
/// range, which routing does not consider.
pub fn range_issues(ctx: &crate::check::CheckContext<'_>) -> Vec<crate::check::Issue> {
    use crate::collision3d::Obb;
    let doc = ctx.doc;
    let mut out = Vec::new();
    for space in crate::layout_space::layout_spaces(doc) {
        for (rid, c) in ranges(doc, space.id) {
            let range = Obb::new(&c.frame, v3(0.0, 0.0, 0.0), c.size);
            for item in crate::placement3d::items_in(doc, space.id) {
                let Some((lo, hi)) = crate::collision3d::stored_bounds(doc, item) else {
                    continue;
                };
                let b = Obb::new(&crate::placement3d::world(doc, item), lo, hi);
                if b.overlaps(&range) && ctx.in_scope(item) {
                    out.push(
                        crate::check::Issue::new(
                            item.id,
                            crate::check::numbers::RANGE_INTRUSION,
                            [crate::devices3d::label(doc, item), rid.to_string()],
                        )
                        .with([rid]),
                    );
                }
            }
        }
    }
    out
}

// --- Ties and protections (RTE-007) --------------------------------------------------------

/// A tie (one host) or protection (several contiguous hosts) with bundle diameter limits.
pub fn binding(
    space: ObjectId,
    kind: &str,
    hosts: &[ObjectId],
    limits: (f64, f64),
) -> Result<Object, String> {
    if !matches!(kind, "tie" | "protection") {
        return Err(format!("{kind} is no tie or protection"));
    }
    if hosts.is_empty() {
        return Err("Place it on a routing path or curve".into());
    }
    if limits.0 < 0.0 || limits.1 < limits.0 {
        return Err("The maximum bundle diameter is at least the minimum".into());
    }
    let mut o = Object::new(ACCESSORY_CLASS);
    o.parent = Some(space);
    o.props
        .insert_raw(ACCESSORY_KIND_KEY, 0, Value::Text(kind.into()));
    o.props.insert_raw(
        HOSTS_KEY,
        0,
        Value::Text(
            hosts
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" "),
        ),
    );
    o.props
        .insert_raw(MIN_DIAMETER_KEY, 0, Value::Dec(limits.0));
    o.props
        .insert_raw(MAX_DIAMETER_KEY, 0, Value::Dec(limits.1));
    Ok(o)
}

/// A tie's or protection's bundle (RTE-007): its diameter √(Σ dᵢ²) over the connections
/// routed through a host, and those without an outside diameter.
#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    pub accessory: ObjectId,
    pub diameter: f64,
    pub limits: (f64, f64),
    pub unknown: Vec<ObjectId>,
}

impl Bundle {
    pub fn fits(&self) -> bool {
        self.diameter >= self.limits.0 - 1e-9 && self.diameter <= self.limits.1 + 1e-9
    }
}

/// The bundles of the ties and protections of `space` (RTE-007).
pub fn bundles(doc: &Document, space: ObjectId) -> Vec<Bundle> {
    let routed: Vec<&Object> = doc
        .of_class(crate::routing::CLASS)
        .filter(|r| r.text(crate::route3d::SPACE_KEY) == space.to_string())
        .collect();
    doc.children(space)
        .filter(|o| o.class == ACCESSORY_CLASS && o.text(ACCESSORY_KIND_KEY) != "clamp")
        .map(|o| {
            let hosts: Vec<&str> = o.text(HOSTS_KEY).split_whitespace().collect();
            let mut sum = 0.0;
            let mut unknown = Vec::new();
            for r in &routed {
                let track = r.text(crate::topology::TRACK_IDS_KEY);
                if !track.split_whitespace().any(|t| hosts.contains(&t)) {
                    continue;
                }
                let k =
                    ObjectId::parse(r.text(crate::routing::ROUTED_KEY)).and_then(|id| doc.get(id));
                match k.and_then(|k| crate::route3d::wire_diameter(doc, k)) {
                    Some(d) => sum += d * d,
                    None => unknown.push(r.id),
                }
            }
            Bundle {
                accessory: o.id,
                diameter: sum.sqrt(),
                limits: (
                    dec(o, MIN_DIAMETER_KEY).unwrap_or(0.0),
                    dec(o, MAX_DIAMETER_KEY).unwrap_or(f64::MAX),
                ),
                unknown,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four() -> Vec<CurvePoint> {
        [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (200.0, 100.0)]
            .map(|(x, y)| CurvePoint::at(v3(x, y, 0.0)))
            .to_vec()
    }

    #[test]
    fn a_four_point_curve_changes_shape_with_its_gradient_and_refuses_negative_bending() {
        // RTE-014 AC.
        let space = ObjectId::new();
        let pts = four();
        let line = polyline(&pts);
        assert_eq!(line.len(), 1 + 3 * SAMPLES);
        assert_eq!(line[0], pts[0].at);
        assert_eq!(*line.last().unwrap(), pts[3].at);
        assert!(
            line.iter().any(|p| (*p - pts[1].at).length() < 1e-9),
            "through its points"
        );
        let mut edited = pts.clone();
        edited[1].gradient = v3(0.0, 300.0, 0.0);
        let changed = polyline(&edited);
        assert!(
            line.iter()
                .zip(&changed)
                .any(|(a, b)| (*a - *b).length() > 1.0)
        );
        let mut bad = pts.clone();
        bad[2].bending = -0.5;
        assert!(curve(space, &bad).is_err());
        assert!(set_curve(space, &bad).is_err());
        assert!(curve(space, &pts[..2]).is_err(), "start and two more");
        let o = curve(space, &edited).unwrap();
        assert_eq!(curve_points(&o), edited);
    }

    #[test]
    fn a_curve_end_aligned_with_a_vertical_edge_takes_its_direction() {
        // RTE-015 AC: the bottom end along a vertical edge, reversed with Shift.
        let pts = four();
        let up = v3(0.0, 0.0, 1.0);
        let aligned = align_end(&pts, false, up, false);
        assert!((end_direction(&aligned, false) - up).length() < 1e-6);
        let reversed = align_end(&pts, false, up, true);
        assert!((end_direction(&reversed, false) + up).length() < 1e-6);
        // A new control point lands between its neighbours.
        let more = add_point(&pts, v3(150.0, 100.0, 0.0));
        assert_eq!(more.len(), 5);
        assert_eq!(more[3].at, v3(150.0, 100.0, 0.0));
    }

    #[test]
    fn ranges_measure_direct_or_orthogonal_and_cutouts_lead_through() {
        let c = Cuboid {
            frame: Rigid::IDENTITY,
            size: v3(100.0, 100.0, 50.0),
        };
        assert!(c.contains(v3(10.0, 10.0, 10.0), 0.0));
        assert!(!c.contains(v3(10.0, 10.0, 60.0), 0.0));
        let (a, b) = (v3(0.0, 0.0, 0.0), v3(30.0, 40.0, 0.0));
        assert!((c.distance(a, b, false) - 50.0).abs() < 1e-9);
        assert!((c.distance(a, b, true) - 70.0).abs() < 1e-9);
        let (front, rear) = c.through();
        assert_eq!(front, v3(50.0, 50.0, 50.0 + APPROACH));
        assert_eq!(rear, v3(50.0, 50.0, -APPROACH));
        let space = ObjectId::new();
        let o = cutout(space, &c, Some(5.0)).unwrap();
        assert_eq!(extra_length(&o, 2.0), 5.0);
        assert_eq!(extra_length(&cutout(space, &c, None).unwrap(), 2.0), 2.0);
        assert!(
            range(
                space,
                &Cuboid {
                    size: v3(0.0, 1.0, 1.0),
                    ..c
                }
            )
            .is_err()
        );
    }
}
