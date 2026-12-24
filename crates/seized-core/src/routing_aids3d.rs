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
/// Where a tie sits on its host, or a protection starts and ends: `x,y,z` each, `;`-separated.
pub const AT_KEY: &str = "accessory3d_at";
/// Bundle diameter limits (RTE-007), mm.
pub const MIN_DIAMETER_KEY: &str = "accessory3d_min_bundle_diameter";
pub const MAX_DIAMETER_KEY: &str = "accessory3d_max_bundle_diameter";
/// The same of an accessory's part, mm.
pub const PART_MIN_BUNDLE_KEY: &str = "part.minimum_bundle_diameter";
pub const PART_MAX_BUNDLE_KEY: &str = "part.maximum_bundle_diameter";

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

/// The next gradient a key gives point `k` (RTE-014): along X, Y and Z and against them, as
/// long as the way to its neighbour, then again the one its neighbours give.
pub fn next_gradient(points: &[CurvePoint], k: usize) -> Vec3 {
    let near = if k + 1 < points.len() {
        k + 1
    } else {
        k.saturating_sub(1)
    };
    let span = (points[near].at - points[k].at).length().max(1.0);
    let steps = [
        v3(1.0, 0.0, 0.0),
        v3(0.0, 1.0, 0.0),
        v3(0.0, 0.0, 1.0),
        v3(-1.0, 0.0, 0.0),
        v3(0.0, -1.0, 0.0),
        v3(0.0, 0.0, -1.0),
    ];
    let now = points[k].gradient;
    if now.length() < 1e-9 {
        return steps[0] * span;
    }
    let is = |d: &Vec3| (now.normalized() - *d).length() < 1e-6;
    match steps.iter().position(is) {
        Some(n) if n + 1 < steps.len() => steps[n + 1] * span,
        Some(_) => v3(0.0, 0.0, 0.0),
        None => steps[0] * span,
    }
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

/// The way from the middle of a side of cuboid `c` to what lies beside it, in the layout space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub from: Vec3,
    pub to: Vec3,
}

impl Gap {
    pub fn length(&self) -> f64 {
        (self.to - self.from).length()
    }
}

/// How far the left, right, lower and upper side of cut-out `c` are from their neighbours
/// (RTE-017): the nearest of the boxes with corners `boxes` beside the side, else the edge of
/// the one it lies in, the panel.
pub fn gaps(c: &Cuboid, boxes: &[[Vec3; 8]]) -> Vec<Gap> {
    let bounds = |corners: &[Vec3; 8], along: fn(&Vec3) -> f64| {
        let v = corners.iter().map(|p| along(&c.local(*p)));
        v.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
    };
    let boxes: Vec<[(f64, f64); 2]> = boxes
        .iter()
        .map(|b| [bounds(b, |p| p.x), bounds(b, |p| p.y)])
        .collect();
    let size = [c.size.x, c.size.y];
    let mut out = Vec::new();
    for (k, side) in [(0, 0.0), (0, size[0]), (1, 0.0), (1, size[1])] {
        let sign = if side > 0.0 { 1.0 } else { -1.0 };
        let beside = boxes.iter().filter_map(|b| {
            let across = b[1 - k];
            let near = if sign > 0.0 { b[k].0 } else { b[k].1 };
            let gap = (near - side) * sign;
            let level = across.0 < size[1 - k] && across.1 > 0.0;
            (level && gap >= 0.0).then_some(gap)
        });
        let around = boxes.iter().filter_map(|b| {
            let holds = |j: usize| b[j].0 <= 0.0 && b[j].1 >= size[j];
            let edge = if sign > 0.0 { b[k].1 } else { b[k].0 };
            (holds(0) && holds(1)).then_some((edge - side) * sign)
        });
        let nearest = beside.reduce(f64::min).or(around.reduce(f64::min));
        let Some(gap) = nearest.filter(|g| *g > 1e-6) else {
            continue;
        };
        let at = |along: f64| {
            let middle = size[1 - k] / 2.0;
            let (x, y) = if k == 0 {
                (along, middle)
            } else {
                (middle, along)
            };
            c.frame.apply(v3(x, y, c.size.z))
        };
        out.push(Gap {
            from: at(side),
            to: at(side + sign * gap),
        });
    }
    out
}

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

    fn values(&self) -> [(&'static str, Value); 4] {
        let (t, q) = (self.frame.translation, self.frame.rotation);
        let frame = format!("{},{},{},{},{},{},{}", t.x, t.y, t.z, q.w, q.x, q.y, q.z);
        [
            (FRAME_KEY, Value::Text(frame)),
            (SIZE_KEYS[0], Value::Dec(self.size.x)),
            (SIZE_KEYS[1], Value::Dec(self.size.y)),
            (SIZE_KEYS[2], Value::Dec(self.size.z)),
        ]
    }

    fn write(&self, o: &mut Object) {
        for (k, v) in self.values() {
            o.props.insert_raw(k, 0, v);
        }
    }

    /// The corner of its front face at the right (`right`) and the top (`top`).
    pub fn corner(&self, right: bool, top: bool) -> Vec3 {
        let of = |far: bool, size: f64| if far { size } else { 0.0 };
        self.frame.apply(v3(
            of(right, self.size.x),
            of(top, self.size.y),
            self.size.z,
        ))
    }

    /// Resizing by a corner of the front face (RTE-016, RTE-017): the side the corner has
    /// along its own axis `axis` (0 to 2) moved by `by` along that axis.
    pub fn resized(
        &self,
        (right, top): (bool, bool),
        axis: usize,
        by: f64,
    ) -> Result<Cuboid, String> {
        let mut c = *self;
        let (size, unit, far) = match axis {
            0 => (&mut c.size.x, v3(1.0, 0.0, 0.0), right),
            1 => (&mut c.size.y, v3(0.0, 1.0, 0.0), top),
            _ => (&mut c.size.z, v3(0.0, 0.0, 1.0), true),
        };
        *size += if far { by } else { -by };
        if *size <= 0.0 {
            return Err("Enter a width, height and depth above 0".into());
        }
        if !far {
            c.frame.translation = self.frame.apply(unit * by);
        }
        Ok(c)
    }

    /// The changes storing it on aid `id`.
    pub fn set(&self, id: ObjectId) -> Vec<Change> {
        self.values()
            .into_iter()
            .map(|(k, v)| Change::set(id, k, v))
            .collect()
    }

    /// Where a ray from `origin` along `dir` enters it.
    pub fn hit(&self, origin: Vec3, dir: Vec3) -> Option<Vec3> {
        let back = self.frame.inverse();
        let (o, d) = (back.apply(origin), back.apply_direction(dir));
        let t = seized_geom::view3d::ray_box(o, d, v3(0.0, 0.0, 0.0), self.size)?;
        Some(origin + dir * t)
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
pub(crate) fn in_space(doc: &Document, o: &Object, space: ObjectId) -> bool {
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
            let c = cuboid_of(doc, o)?;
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

/// The cut-out of a wiring comb in the comb's section (RTE-011, MD-057): its low corner,
/// across the comb and up from its back, and its width and depth.
pub(crate) type CombCutout = ((f64, f64), (f64, f64));

/// The cut-out of a wiring comb `length` long on its front surface `front` (RTE-011). Its
/// frame is in the comb's coordinates, so that it moves with it.
pub(crate) fn comb_cutout(
    front: ObjectId,
    length: f64,
    ((y, z), (width, depth)): CombCutout,
) -> Result<Object, String> {
    let c = Cuboid {
        frame: Rigid {
            translation: v3(0.0, y, z),
            rotation: seized_geom::model3d::Quat::IDENTITY,
        },
        size: v3(length, width, depth),
    };
    cuboid_object(CUTOUT_CLASS, front, &c)
}

/// The cut-outs of wiring comb `comb`.
pub(crate) fn cutouts_of(doc: &Document, comb: ObjectId) -> Vec<ObjectId> {
    let below = doc.subtree(comb).into_iter();
    below
        .filter(|id| doc.get(*id).is_some_and(|o| o.class == CUTOUT_CLASS))
        .collect()
}

/// The first cut-out of wiring comb `comb`.
pub(crate) fn comb_cutout_of(doc: &Document, comb: ObjectId) -> Option<CombCutout> {
    let cut = Cuboid::of(doc.get(*cutouts_of(doc, comb).first()?)?)?;
    let at = cut.frame.translation;
    Some(((at.y, at.z), (cut.size.y, cut.size.z)))
}

/// Where cuboid aid `o` lies in its layout space: a comb's cut-out goes with the comb.
pub fn cuboid_of(doc: &Document, o: &Object) -> Option<Cuboid> {
    let mut c = Cuboid::of(o)?;
    c.frame = crate::placement3d::carrier(doc, o).then_inner(&c.frame);
    Some(c)
}

/// The routing aids of layout space `space`: those in it and the cut-outs of its combs.
pub fn aids_in(doc: &Document, space: ObjectId) -> Vec<&Object> {
    let combs = doc
        .of_class(CUTOUT_CLASS)
        .filter(|o| o.parent != Some(space) && in_space(doc, o, space));
    let own = doc.children(space).filter(|o| is_aid(o));
    own.chain(combs).collect()
}

/// The device tags of the cut-outs that `changes` place (RTE-011).
pub fn tag_cutouts(
    doc: &Document,
    changes: &[Change],
    c: &crate::device_tag::Completion,
) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for change in changes {
        if let Change::Insert(o) = change
            && o.class == CUTOUT_CLASS
        {
            out.extend(own_device(doc, o.id, "wiring_cut_out", c)?.1);
        }
    }
    Ok(out)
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

/// The lines a tie or protection can sit on (RTE-007): routing paths and curves, those of
/// freely routed connections too.
pub fn host_lines(doc: &Document, space: ObjectId) -> Vec<(ObjectId, Vec<Vec3>)> {
    let paths = crate::routing3d::manual_paths(doc, space)
        .into_iter()
        .map(|p| (p.source, vec![p.a, p.b]));
    let shapes = doc
        .children(space)
        .filter_map(|o| Some((o.id, crate::free_route3d::shape_line(o)?)));
    paths.chain(shapes).collect()
}

/// How far along `line` the point of it nearest `p` lies: its segment, and the way along
/// that from 0 to 1.
fn place_on(line: &[Vec3], p: Vec3) -> f64 {
    let mut best = (f64::INFINITY, 0.0);
    for (k, w) in line.windows(2).enumerate() {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
        let off = (w[0] + d * t - p).length();
        if off < best.0 {
            best = (off, k as f64 + t);
        }
    }
    best.1
}

/// The point of `line` at place `t`, see [`place_on`].
fn at_place(line: &[Vec3], t: f64) -> Vec3 {
    let k = (t.floor() as usize).min(line.len().saturating_sub(2));
    line[k] + (line[k + 1] - line[k]) * (t - k as f64)
}

/// The piece of `line` from the point nearest `a` to the one nearest `b`.
fn piece(line: &[Vec3], a: Vec3, b: Vec3) -> Vec<Vec3> {
    let (from, to) = (place_on(line, a), place_on(line, b));
    let (lo, hi) = (from.min(to), from.max(to));
    let mut out = vec![at_place(line, lo)];
    out.extend(
        line.iter()
            .enumerate()
            .filter(|(k, _)| (*k as f64) > lo && (*k as f64) < hi)
            .map(|(_, p)| *p),
    );
    out.push(at_place(line, hi));
    if from > to {
        out.reverse();
    }
    out
}

/// The hosts a protection from `a` on one host to `b` on another runs along (RTE-007): the
/// fewest paths and curves of `lines` that touch one another within `tolerance`.
pub fn contiguous(
    lines: &[(ObjectId, Vec<Vec3>)],
    a: ObjectId,
    b: ObjectId,
    tolerance: f64,
) -> Result<Vec<ObjectId>, String> {
    let touch = |x: &[Vec3], y: &[Vec3]| {
        let ends = |l: &[Vec3]| [l[0], l[l.len() - 1]];
        let on = |p: Vec3, l: &[Vec3]| (at_place(l, place_on(l, p)) - p).length() <= tolerance;
        ends(x).into_iter().any(|p| on(p, y)) || ends(y).into_iter().any(|p| on(p, x))
    };
    let index = |id| lines.iter().position(|(x, _)| *x == id).ok_or(NO_HOST);
    let (from, to) = (index(a)?, index(b)?);
    let mut came: Vec<Option<usize>> = vec![None; lines.len()];
    came[from] = Some(from);
    let mut open = std::collections::VecDeque::from([from]);
    while let Some(k) = open.pop_front() {
        if k == to {
            let mut out = vec![lines[k].0];
            let mut k = k;
            while k != from {
                k = came[k].unwrap_or(from);
                out.push(lines[k].0);
            }
            out.reverse();
            return Ok(out);
        }
        for n in 0..lines.len() {
            if came[n].is_none() && touch(&lines[k].1, &lines[n].1) {
                came[n] = Some(k);
                open.push_back(n);
            }
        }
    }
    Err("The routing paths and curves between start and end do not touch".into())
}

/// The points accessory `o` was placed at (RTE-007).
fn placed_at(o: &Object) -> Vec<Vec3> {
    o.text(AT_KEY)
        .split(';')
        .filter_map(|p| {
            let mut v = p.split(',').map(|x| x.trim().parse::<f64>());
            Some(v3(v.next()?.ok()?, v.next()?.ok()?, v.next()?.ok()?))
        })
        .collect()
}

/// The line tie or protection `o` surrounds, by the `lines` of its space: a protection's
/// from its start to its end, a tie's a short piece of its host. Without a place of its own
/// it sits in the middle of its host.
pub fn surrounded(o: &Object, lines: &[(ObjectId, Vec<Vec3>)]) -> Vec<Vec3> {
    let hosts: Vec<&Vec<Vec3>> = crate::topology::ids(o.text(HOSTS_KEY))
        .iter()
        .filter_map(|id| lines.iter().find(|(x, _)| x == id).map(|(_, l)| l))
        .filter(|l| l.len() > 1)
        .collect();
    let (Some(first), Some(last)) = (hosts.first(), hosts.last()) else {
        return Vec::new();
    };
    let at = placed_at(o);
    let middle = at_place(first, (first.len() - 1) as f64 / 2.0);
    let start = at.first().copied().unwrap_or(middle);
    if o.text(ACCESSORY_KIND_KEY) == "tie" {
        let t = place_on(first, start);
        let k = (t.floor() as usize).min(first.len() - 2);
        let along = (first[k + 1] - first[k]).normalized() * (TIE_WIDTH / 2.0);
        let p = at_place(first, t);
        return vec![p - along, p + along];
    }
    let end = at.get(1).copied().unwrap_or(last[last.len() - 1]);
    let mut out = Vec::new();
    let mut from = start;
    for (k, line) in hosts.iter().enumerate() {
        let to = match hosts.get(k + 1) {
            // Where it touches the next one.
            Some(next) => {
                let of = |p: Vec3| (at_place(next, place_on(next, p)) - p).length();
                let ends = [line[0], line[line.len() - 1]];
                let own = ends.into_iter().min_by(|a, b| of(*a).total_cmp(&of(*b)));
                let theirs = [next[0], next[next.len() - 1]];
                let off = |p: Vec3| (at_place(line, place_on(line, p)) - p).length();
                let other = theirs
                    .into_iter()
                    .min_by(|a, b| off(*a).total_cmp(&off(*b)));
                match (own, other) {
                    (Some(p), Some(q)) if of(p) > off(q) => q,
                    (Some(p), _) => p,
                    _ => end,
                }
            }
            None => end,
        };
        out.extend(piece(line, from, to));
        from = to;
    }
    out.dedup_by(|a, b| (*a - *b).length() < 1e-6);
    out
}

/// How wide a tie is drawn, mm.
const TIE_WIDTH: f64 = 5.0;

const NO_HOST: &str = "Place it on a routing path or curve";

/// A tie (one host) or protection (several contiguous hosts) placed at `at`, a point or a
/// start and an end, with bundle diameter limits.
pub fn binding(
    space: ObjectId,
    kind: &str,
    hosts: &[ObjectId],
    at: &[Vec3],
    limits: (f64, f64),
) -> Result<Object, String> {
    if !matches!(kind, "tie" | "protection") {
        return Err(format!("{kind} is no tie or protection"));
    }
    if hosts.is_empty() {
        return Err(NO_HOST.into());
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
    let at: Vec<String> = at
        .iter()
        .map(|p| format!("{},{},{}", p.x, p.y, p.z))
        .collect();
    o.props.insert_raw(AT_KEY, 0, Value::Text(at.join(";")));
    o.props
        .insert_raw(MIN_DIAMETER_KEY, 0, Value::Dec(limits.0));
    o.props
        .insert_raw(MAX_DIAMETER_KEY, 0, Value::Dec(limits.1));
    Ok(o)
}

/// Whether `o` is a routing aid placed in a layout space: a curve, piping run, range, cut-out
/// or accessory.
pub fn is_aid(o: &Object) -> bool {
    [
        CURVE_CLASS,
        crate::free_route3d::RUN_CLASS,
        RANGE_CLASS,
        CUTOUT_CLASS,
        ACCESSORY_CLASS,
    ]
    .contains(&o.class.as_str())
}

/// The function definition of an accessory of kind `kind` (RTE-007).
fn device_definition(kind: &str) -> &'static str {
    match kind {
        "clamp" => "cable_hose_fastening",
        "tie" => "cable_hose_tie",
        _ => "cable_hose_protection",
    }
}

/// A function of the definition named `definition` below `parent`, with the next free tag U1,
/// U2 and so on.
fn own_device(
    doc: &Document,
    parent: ObjectId,
    definition: &str,
    c: &crate::device_tag::Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let definition = crate::function_definitions::library()
        .definitions
        .iter()
        .map(|d| d.key.as_str())
        .find(|k| k.rsplit('/').next() == Some(definition))
        .ok_or("No definition for the routing aid")?;
    let key = crate::identifier::Block::Device.key();
    let taken: std::collections::BTreeSet<&str> = doc
        .of_class(crate::function::CLASS)
        .map(|f| f.text(key))
        .collect();
    let tag = (1..)
        .map(|n| format!("U{n}"))
        .find(|t| !taken.contains(t.as_str()))
        .unwrap_or_default();
    let tag = [(crate::identifier::Block::Device, tag)];
    crate::function::create(doc, parent, definition, &tag, c)
}

/// The device of an accessory of kind `kind` with part `number` and variant (RTE-007): its
/// reports list the part. It belongs to `parent`: the accessory, or the project for a clamp
/// drawn by its part's 3D macro, which is an item like any other.
pub fn device_of(
    doc: &Document,
    parent: ObjectId,
    kind: &str,
    (number, variant): &(String, String),
    c: &crate::device_tag::Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (id, mut out) = own_device(doc, parent, device_definition(kind), c)?;
    let row = crate::part_reference::Row::new(number, variant);
    out.extend(crate::part_reference::new_references(id, &[row])?);
    Ok((id, out))
}

/// The device tag of routing aid `o`, when it is a device.
pub fn tag_of<'d>(doc: &'d Document, o: &Object) -> Option<&'d str> {
    let mut functions = doc
        .children(o.id)
        .filter(|f| f.class == crate::function::CLASS);
    let tag = functions
        .next()?
        .text(crate::identifier::Block::Device.key());
    (!tag.is_empty()).then_some(tag)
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

    #[test]
    fn a_protection_runs_along_contiguous_paths() {
        // RTE-007: from the middle of the first path to the middle of the last.
        let ids = [ObjectId::new(), ObjectId::new(), ObjectId::new()];
        let line = |a: (f64, f64), b: (f64, f64)| vec![v3(a.0, a.1, 0.0), v3(b.0, b.1, 0.0)];
        let lines = [
            (ids[0], line((0.0, 0.0), (100.0, 0.0))),
            (ids[1], line((100.0, 100.0), (100.0, 0.0))),
            (ids[2], line((500.0, 0.0), (600.0, 0.0))),
        ];
        let hosts = contiguous(&lines, ids[0], ids[1], 1.0).unwrap();
        assert_eq!(hosts, ids[..2]);
        assert!(contiguous(&lines, ids[0], ids[2], 1.0).is_err());
        let at = [v3(40.0, 0.0, 0.0), v3(100.0, 30.0, 0.0)];
        let o = binding(ObjectId::new(), "protection", &hosts, &at, (0.0, 20.0)).unwrap();
        let corner = v3(100.0, 0.0, 0.0);
        assert_eq!(surrounded(&o, &lines), [at[0], corner, at[1]]);
        let tie = binding(ObjectId::new(), "tie", &ids[..1], &at[..1], (0.0, 20.0)).unwrap();
        let around = surrounded(&tie, &lines);
        assert_eq!((around[0] + around[1]) * 0.5, at[0]);
    }

    #[test]
    fn a_range_grows_at_the_corner_that_is_dragged() {
        // RTE-016: the opposite corner stays.
        let c = Cuboid {
            frame: Rigid::IDENTITY,
            size: v3(100.0, 50.0, 20.0),
        };
        let wider = c.resized((true, true), 0, 30.0).unwrap();
        assert_eq!((wider.size.x, wider.corner(false, false).x), (130.0, 0.0));
        let left = c.resized((false, true), 0, -30.0).unwrap();
        assert_eq!((left.size.x, left.corner(false, false).x), (130.0, -30.0));
        assert_eq!(left.corner(true, true), c.corner(true, true));
        assert!(c.resized((true, true), 1, -50.0).is_err());
        let hit = c.hit(v3(50.0, 25.0, 100.0), v3(0.0, 0.0, -1.0));
        assert_eq!(hit, Some(v3(50.0, 25.0, 20.0)));
    }

    #[test]
    fn the_gradient_key_goes_round_the_axes_and_back() {
        let mut p = four();
        for _ in 0..6 {
            p[1].gradient = next_gradient(&p, 1);
            assert!((p[1].gradient.length() - 100.0).abs() < 1e-9);
        }
        assert_eq!(next_gradient(&p, 1), v3(0.0, 0.0, 0.0));
    }

    #[test]
    fn a_cut_out_shows_how_far_its_neighbours_are() {
        // RTE-017: the nearest neighbour of each side, else the panel's edge.
        let c = Cuboid {
            frame: crate::edit3d::shift(v3(100.0, 100.0, 0.0)),
            size: v3(50.0, 20.0, 2.0),
        };
        let cube = |lo: (f64, f64), hi: (f64, f64)| {
            std::array::from_fn(|k| {
                let of = |bit: usize, lo: f64, hi: f64| if k & bit == 0 { lo } else { hi };
                v3(of(1, lo.0, hi.0), of(2, lo.1, hi.1), of(4, 0.0, 10.0))
            })
        };
        let boxes = [
            cube((0.0, 0.0), (400.0, 300.0)),
            cube((200.0, 90.0), (220.0, 130.0)),
            cube((180.0, 200.0), (190.0, 210.0)),
        ];
        let got: Vec<f64> = gaps(&c, &boxes).iter().map(Gap::length).collect();
        assert_eq!(got, [100.0, 50.0, 100.0, 180.0]);
        assert_eq!(gaps(&c, &boxes)[1].from, v3(150.0, 110.0, 2.0));
    }
}
